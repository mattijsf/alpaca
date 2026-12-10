#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""
Low-latency (~30 FPS) web-based remote controller for the booted iOS Simulator.

- Captures raw IOSurface BGRA frames via `axe stream-video --format bgra --fps 30`
  and encodes to compact JPEGs (~20 KB) with `ffmpeg` SIMD MJPEG (~28-30 FPS,
  2x faster than Apple ImageIO JPEG encoding).
- Pushes frames and receives touch/swipe/type/button commands over a single
  RFC-6455 WebSocket (`/ws`) with zero frame-queue backlog and `TCP_NODELAY`.
- Feeds input into a persistent `axe serve` process for minimal touch latency.
"""

import argparse
import base64
import hashlib
import http.server
import json
import queue
import shlex
import socket
import socketserver
import struct
import subprocess
import threading
import time
from urllib.parse import urlparse

WS_MAGIC = "258EAFA5-E914-47DA-95CA-C5AB0DC85B11"


def detect_booted_udid() -> str:
    out = subprocess.check_output(
        ["xcrun", "simctl", "list", "devices", "booted", "-j"], text=True
    )
    data = json.loads(out)
    for devices in data.get("devices", {}).values():
        for dev in devices:
            if dev.get("state") == "Booted":
                return dev["udid"]
    raise RuntimeError("No booted iOS Simulator found.")


def get_display_info(udid: str) -> tuple[int, int, int, str]:
    out = subprocess.check_output(
        ["axe", "--output", "json", "displays", "--udid", udid], text=True
    )
    res = json.loads(out)["data"]["result"]
    screen = res["activeScreen"]
    return (
        int(screen["width"]),
        int(screen["height"]),
        int(screen.get("scale", 3)),
        res.get("name", "iOS Simulator"),
    )


class AxeSession:
    """Persistent `axe serve` subprocess for instant HID input injection."""

    def __init__(self, udid: str):
        self.udid = udid
        self._lock = threading.Lock()
        self._proc: subprocess.Popen[str] | None = None
        self._start()

    def _start(self) -> None:
        self._proc = subprocess.Popen(
            ["axe", "serve", "--udid", self.udid],
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            stderr=subprocess.DEVNULL,
            text=True,
            bufsize=1,
        )
        assert self._proc.stdout is not None
        self._proc.stdout.readline()

    def send(self, command: str) -> dict:
        with self._lock:
            if self._proc is None or self._proc.poll() is not None:
                self._start()
            assert self._proc is not None and self._proc.stdin is not None and self._proc.stdout is not None
            try:
                self._proc.stdin.write(command + "\n")
                self._proc.stdin.flush()
                line = self._proc.stdout.readline()
                return json.loads(line) if line.strip() else {}
            except (BrokenPipeError, json.JSONDecodeError):
                self._start()
                return {}


class FrameHub:
    """Captures raw BGRA at 30 FPS and encodes via ffmpeg SIMD MJPEG."""

    def __init__(self, udid: str, pt_w: int, pt_h: int, scale: int, fps: int = 30):
        self.udid = udid
        self.crop_w = pt_w * scale
        self.crop_h = pt_h * scale
        # CoreSimulator IOSurface BGRA frames are 16-pixel aligned in both width and height
        self.raw_w = (self.crop_w + 15) & ~15
        self.raw_h = (self.crop_h + 15) & ~15
        self.out_w = pt_w
        self.fps = fps
        self._cond = threading.Condition()
        self._frame: bytes | None = None
        self._seq = 0
        self._stop = False
        self._thread = threading.Thread(target=self._run, daemon=True)
        self._thread.start()

    def _run(self) -> None:
        while not self._stop:
            axe = subprocess.Popen(
                [
                    "axe",
                    "stream-video",
                    "--udid",
                    self.udid,
                    "--fps",
                    str(self.fps),
                    "--format",
                    "bgra",
                ],
                stdout=subprocess.PIPE,
                stderr=subprocess.DEVNULL,
            )
            ff = subprocess.Popen(
                [
                    "ffmpeg",
                    "-loglevel",
                    "error",
                    "-f",
                    "rawvideo",
                    "-pix_fmt",
                    "bgra",
                    "-s",
                    f"{self.raw_w}x{self.raw_h}",
                    "-r",
                    str(self.fps),
                    "-i",
                    "pipe:0",
                    "-vf",
                    f"crop={self.crop_w}:{self.crop_h}:0:0,scale={self.out_w}:-2",
                    "-c:v",
                    "mjpeg",
                    "-q:v",
                    "7",
                    "-f",
                    "image2pipe",
                    "pipe:1",
                ],
                stdin=axe.stdout,
                stdout=subprocess.PIPE,
                stderr=subprocess.DEVNULL,
            )
            try:
                assert ff.stdout is not None
                buf = bytearray()
                while not self._stop:
                    chunk = ff.stdout.read(32768)
                    if not chunk:
                        break
                    buf.extend(chunk)
                    while True:
                        soi = buf.find(b"\xff\xd8")
                        if soi < 0:
                            buf.clear()
                            break
                        if soi > 0:
                            del buf[:soi]
                        eoi = buf.find(b"\xff\xd9", 2)
                        if eoi < 0:
                            break
                        frame = bytes(buf[: eoi + 2])
                        del buf[: eoi + 2]
                        with self._cond:
                            self._frame = frame
                            self._seq += 1
                            self._cond.notify_all()
            finally:
                for p in (ff, axe):
                    p.terminate()
                    try:
                        p.wait(timeout=2)
                    except subprocess.TimeoutExpired:
                        p.kill()
            if not self._stop:
                time.sleep(0.3)

    def latest(self, after_seq: int, timeout: float = 1.0) -> tuple[int, bytes | None]:
        with self._cond:
            if self._seq <= after_seq:
                self._cond.wait(timeout=timeout)
            return self._seq, self._frame


def ws_send_frame(sock: socket.socket, opcode: int, payload: bytes) -> None:
    n = len(payload)
    if n < 126:
        hdr = struct.pack("!BB", 0x80 | opcode, n)
    elif n < 65536:
        hdr = struct.pack("!BBH", 0x80 | opcode, 126, n)
    else:
        hdr = struct.pack("!BBQ", 0x80 | opcode, 127, n)
    sock.sendall(hdr + payload)


def recv_exact(sock: socket.socket, n: int) -> bytes | None:
    buf = bytearray()
    while len(buf) < n:
        chunk = sock.recv(n - len(buf))
        if not chunk:
            return None
        buf.extend(chunk)
    return bytes(buf)


def ws_recv_frame(sock: socket.socket) -> tuple[int, bytes] | None:
    hdr = recv_exact(sock, 2)
    if not hdr:
        return None
    b1, b2 = hdr[0], hdr[1]
    opcode = b1 & 0x0F
    masked = (b2 & 0x80) != 0
    length = b2 & 0x7F
    if length == 126:
        ext = recv_exact(sock, 2)
        if not ext:
            return None
        (length,) = struct.unpack("!H", ext)
    elif length == 127:
        ext = recv_exact(sock, 8)
        if not ext:
            return None
        (length,) = struct.unpack("!Q", ext)
    mask = recv_exact(sock, 4) if masked else None
    payload = recv_exact(sock, length)
    if payload is None:
        return None
    if mask:
        payload = bytes(b ^ mask[i & 3] for i, b in enumerate(payload))
    return opcode, payload


HTML_PAGE = """<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8" />
<meta name="viewport" content="width=device-width, initial-scale=1, maximum-scale=1, user-scalable=no, viewport-fit=cover" />
<title>Alpaca iOS Simulator Remote</title>
<style>
  :root { color-scheme: dark; }
  * { box-sizing: border-box; -webkit-tap-highlight-color: transparent; }
  html, body {
    margin: 0; padding: 0; height: 100%; width: 100%;
    background: #0d0e11; color: #f2f4f8;
    font-family: -apple-system, BlinkMacSystemFont, "Segoe UI", Roboto, sans-serif;
    overflow: hidden; overscroll-behavior: none;
  }
  .app {
    display: flex; flex-direction: column; height: 100dvh; width: 100vw;
    padding: env(safe-area-inset-top) 0 env(safe-area-inset-bottom) 0;
  }
  .topbar {
    display: flex; align-items: center; justify-content: space-between;
    padding: 8px 14px; background: #14161b; border-bottom: 1px solid #262932;
    font-size: 13px; gap: 8px;
  }
  .title { font-weight: 600; display: flex; align-items: center; gap: 8px; }
  .dot { width: 8px; height: 8px; border-radius: 50%; background: #34c759; display: inline-block; }
  .stage {
    flex: 1; min-height: 0; display: flex; align-items: center; justify-content: center;
    padding: 8px; position: relative; touch-action: none; user-select: none;
  }
  #screen {
    display: block; border-radius: 18px;
    border: 1px solid #2a2e39; box-shadow: 0 12px 36px rgba(0,0,0,0.6);
    touch-action: none; user-select: none; -moz-user-select: none;
    background: #000; cursor: pointer;
  }
  .ripple {
    position: fixed; width: 24px; height: 24px; border-radius: 50%;
    border: 2px solid #2563eb; background: rgba(37, 99, 235, 0.25);
    pointer-events: none; transform: translate(-50%, -50%) scale(0.5);
    animation: pop 0.22s ease-out forwards;
  }
  @keyframes pop { to { transform: translate(-50%, -50%) scale(1.4); opacity: 0; } }
  .controls {
    display: flex; flex-direction: column; gap: 8px;
    padding: 8px 12px 10px; background: #14161b; border-top: 1px solid #262932;
  }
  .row { display: flex; gap: 8px; align-items: center; }
  button {
    appearance: none; border: 1px solid #2c313d; background: #1d2028; color: #f2f4f8;
    border-radius: 999px; padding: 8px 13px; font-size: 13px; font-weight: 500;
    cursor: pointer; flex: 1; white-space: nowrap;
  }
  button:active { background: #2563eb; border-color: #2563eb; }
  button.primary { background: #2563eb; border-color: #2563eb; font-weight: 600; }
  input[type="text"] {
    flex: 1; background: #1d2028; border: 1px solid #2c313d; color: #f2f4f8;
    border-radius: 10px; padding: 8px 12px; font-size: 14px; outline: none;
  }
  input[type="text"]:focus { border-color: #2563eb; }
  .icon-btn { flex: 0 0 auto; padding: 8px 12px; }
</style>
</head>
<body>
<div class="app">
  <div class="topbar">
    <div class="title"><span class="dot"></span><span>__DEV_NAME__</span></div>
    <div id="status" style="color:#8b93a7">Connecting…</div>
  </div>
  <div class="stage">
    <canvas id="screen"></canvas>
  </div>
  <div class="controls">
    <form class="row" id="typeForm">
      <input id="typeInput" type="text" placeholder="Type text to iOS…" autocomplete="off" />
      <button type="submit" class="primary icon-btn">Send</button>
      <button type="button" class="icon-btn" onclick="wsSend({type:'key',code:42})">⌫</button>
      <button type="button" class="icon-btn" onclick="wsSend({type:'key',code:40})">↵</button>
    </form>
    <div class="row">
      <button onclick="wsSend({type:'button',name:'home'})">Home</button>
      <button onclick="wsSend({type:'appearance'})">Dark / Light</button>
      <button onclick="wsSend({type:'relaunch'})">Relaunch Alpaca</button>
    </div>
  </div>
</div>
<script>
const W = __WIDTH__;
const H = __HEIGHT__;
const stage = document.querySelector('.stage');
const canvas = document.getElementById('screen');
const ctx = canvas.getContext('2d', { alpha: false });
const statusEl = document.getElementById('status');

function layoutCanvas() {
  const pad = 16;
  const availW = Math.max(1, stage.clientWidth - pad);
  const availH = Math.max(1, stage.clientHeight - pad);
  const scale = Math.min(availW / W, availH / H);
  canvas.style.width = Math.max(1, Math.floor(W * scale)) + 'px';
  canvas.style.height = Math.max(1, Math.floor(H * scale)) + 'px';
}
layoutCanvas();
window.addEventListener('resize', layoutCanvas);
if (typeof ResizeObserver !== 'undefined') {
  new ResizeObserver(layoutCanvas).observe(stage);
}

let ws = null;
let decoding = false;
let pendingBuf = null;
let framesThisSec = 0;
let lastFpsAt = performance.now();

function decodeWithImage(blob) {
  return new Promise((resolve, reject) => {
    const url = URL.createObjectURL(blob);
    const img = new Image();
    img.onload = () => { URL.revokeObjectURL(url); resolve(img); };
    img.onerror = (err) => { URL.revokeObjectURL(url); reject(err); };
    img.src = url;
  });
}

async function drawLatest() {
  if (decoding || !pendingBuf) return;
  decoding = true;
  const buf = pendingBuf;
  pendingBuf = null;
  try {
    const blob = new Blob([buf], { type: 'image/jpeg' });
    let frame = null;
    if (typeof createImageBitmap === 'function') {
      try {
        frame = await createImageBitmap(blob);
      } catch (_) {
        frame = await decodeWithImage(blob);
      }
    } else {
      frame = await decodeWithImage(blob);
    }
    const fw = frame.width || frame.naturalWidth;
    const fh = frame.height || frame.naturalHeight;
    if (fw > 0 && fh > 0 && (canvas.width !== fw || canvas.height !== fh)) {
      canvas.width = fw;
      canvas.height = fh;
      layoutCanvas();
    }
    ctx.drawImage(frame, 0, 0);
    if (typeof frame.close === 'function') frame.close();
    framesThisSec++;
    const now = performance.now();
    if (now - lastFpsAt >= 1000) {
      statusEl.textContent = framesThisSec + ' FPS · WS';
      framesThisSec = 0;
      lastFpsAt = now;
    }
  } catch (_) {
    // Ignore transient frame decode failure
  } finally {
    decoding = false;
    if (pendingBuf) drawLatest();
  }
}

function connect() {
  const proto = location.protocol === 'https:' ? 'wss:' : 'ws:';
  ws = new WebSocket(proto + '//' + location.host + '/ws');
  ws.binaryType = 'arraybuffer';
  ws.onopen = () => { statusEl.textContent = 'Connected · WS'; };
  ws.onmessage = (ev) => {
    if (ev.data instanceof ArrayBuffer) {
      pendingBuf = ev.data;
      drawLatest();
    }
  };
  ws.onerror = () => {
    try { ws.close(); } catch (_) {}
  };
  ws.onclose = () => {
    statusEl.textContent = 'Reconnecting…';
    setTimeout(connect, 400);
  };
}
connect();

function wsSend(msg) {
  if (ws && ws.readyState === WebSocket.OPEN) {
    ws.send(JSON.stringify(msg));
  }
}

function toDeviceCoords(clientX, clientY) {
  const r = canvas.getBoundingClientRect();
  const nx = Math.max(0, Math.min(1, (clientX - r.left) / r.width));
  const ny = Math.max(0, Math.min(1, (clientY - r.top) / r.height));
  return { x: Math.round(nx * W), y: Math.round(ny * H) };
}

function showRipple(x, y) {
  const el = document.createElement('div');
  el.className = 'ripple';
  el.style.left = x + 'px';
  el.style.top = y + 'px';
  document.body.appendChild(el);
  setTimeout(() => el.remove(), 240);
}

let activePointer = null;
let lastMoveAt = 0;
let lastDev = null;

canvas.addEventListener('contextmenu', (e) => e.preventDefault());

canvas.addEventListener('pointerdown', (e) => {
  if (e.pointerType === 'mouse' && e.button !== 0) return;
  e.preventDefault();
  try { canvas.setPointerCapture(e.pointerId); } catch (_) {}
  activePointer = e.pointerId;
  const dev = toDeviceCoords(e.clientX, e.clientY);
  lastDev = dev;
  lastMoveAt = performance.now();
  showRipple(e.clientX, e.clientY);
  wsSend({ type: 'touch_down', x: dev.x, y: dev.y });
});

canvas.addEventListener('pointermove', (e) => {
  if (activePointer !== e.pointerId) return;
  e.preventDefault();
  const now = performance.now();
  if (now - lastMoveAt < 33) return;
  const dev = toDeviceCoords(e.clientX, e.clientY);
  if (lastDev && dev.x === lastDev.x && dev.y === lastDev.y) return;
  lastMoveAt = now;
  lastDev = dev;
  wsSend({ type: 'touch_move', x: dev.x, y: dev.y });
});

function finishPointer(e) {
  if (activePointer !== e.pointerId) return;
  e.preventDefault();
  try { canvas.releasePointerCapture(e.pointerId); } catch (_) {}
  const dev = toDeviceCoords(e.clientX, e.clientY);
  activePointer = null;
  lastDev = null;
  wsSend({ type: 'touch_up', x: dev.x, y: dev.y });
}

canvas.addEventListener('pointerup', finishPointer);
canvas.addEventListener('pointercancel', finishPointer);
canvas.addEventListener('lostpointercapture', finishPointer);
window.addEventListener('pointerup', finishPointer);

document.getElementById('typeForm').addEventListener('submit', (e) => {
  e.preventDefault();
  const inp = document.getElementById('typeInput');
  const text = inp.value;
  if (!text) return;
  inp.value = '';
  wsSend({ type: 'type', text });
});
</script>
</body>
</html>
"""


def make_handler(
    udid: str,
    width: int,
    height: int,
    dev_name: str,
    hub: FrameHub,
    axe: AxeSession,
    bundle_id: str,
):
    html_bytes = (
        HTML_PAGE.replace("__WIDTH__", str(width))
        .replace("__HEIGHT__", str(height))
        .replace("__DEV_NAME__", dev_name)
        .encode("utf-8")
    )
    appearance_state = {"dark": True}
    contact_state = {"token": None}
    cmd_q: queue.Queue[dict] = queue.Queue()

    def handle_msg(msg: dict) -> None:
        t = msg.get("type")
        if t == "touch_down":
            res = axe.send(f"touch -x {int(msg['x'])} -y {int(msg['y'])} --down --input-mode selected")
            contact_state["token"] = res.get("data", {}).get("result", {}).get("token")
        elif t == "touch_move":
            tok = contact_state["token"]
            if tok:
                axe.send(f"touch -x {int(msg['x'])} -y {int(msg['y'])} --down --input-mode selected --contact-token {tok}")
        elif t == "touch_up":
            tok = contact_state["token"]
            contact_state["token"] = None
            if tok:
                axe.send(f"touch -x {int(msg['x'])} -y {int(msg['y'])} --up --input-mode selected --contact-token {tok}")
        elif t == "tap":
            axe.send(f"tap -x {int(msg['x'])} -y {int(msg['y'])}")
        elif t == "swipe":
            axe.send(
                f"swipe --start-x {int(msg['x1'])} --start-y {int(msg['y1'])} "
                f"--end-x {int(msg['x2'])} --end-y {int(msg['y2'])} "
                f"--duration {float(msg.get('duration', 0.18)):.2f}"
            )
        elif t == "type":
            text = str(msg.get("text", ""))
            if text:
                axe.send(f"type {shlex.quote(text)}")
        elif t == "key":
            axe.send(f"key {int(msg['code'])}")
        elif t == "button":
            axe.send(f"button {shlex.quote(str(msg.get('name', 'home')))}")
        elif t == "appearance":
            appearance_state["dark"] = not appearance_state["dark"]
            mode = "dark" if appearance_state["dark"] else "light"
            subprocess.run(["xcrun", "simctl", "ui", udid, "appearance", mode], check=False)
        elif t == "relaunch":
            subprocess.run(["xcrun", "simctl", "terminate", udid, bundle_id], check=False)
            subprocess.run(["xcrun", "simctl", "launch", udid, bundle_id], check=False)

    def input_worker() -> None:
        while True:
            msg = cmd_q.get()
            # Coalesce queued touch_move events so live dragging never lags behind
            if msg.get("type") == "touch_move":
                while True:
                    try:
                        nxt = cmd_q.get_nowait()
                        if nxt.get("type") == "touch_move":
                            msg = nxt
                        else:
                            handle_msg(msg)
                            msg = nxt
                            break
                    except queue.Empty:
                        break
            handle_msg(msg)

    threading.Thread(target=input_worker, daemon=True).start()

    class Handler(http.server.BaseHTTPRequestHandler):
        protocol_version = "HTTP/1.1"

        def setup(self) -> None:
            super().setup()
            try:
                self.connection.setsockopt(socket.IPPROTO_TCP, socket.TCP_NODELAY, 1)
            except OSError:
                pass

        def log_message(self, fmt: str, *args) -> None:
            return

        def do_GET(self) -> None:
            parsed = urlparse(self.path)
            if parsed.path == "/ws" and self.headers.get("Upgrade", "").lower() == "websocket":
                key = self.headers.get("Sec-WebSocket-Key", "")
                accept = base64.b64encode(hashlib.sha1((key + WS_MAGIC).encode("ascii")).digest()).decode("ascii")
                resp = (
                    "HTTP/1.1 101 Switching Protocols\r\n"
                    "Upgrade: websocket\r\n"
                    "Connection: Upgrade\r\n"
                    f"Sec-WebSocket-Accept: {accept}\r\n\r\n"
                ).encode("ascii")
                self.connection.sendall(resp)
                self._run_ws()
                return

            if parsed.path in ("/", "/index.html"):
                self.send_response(200)
                self.send_header("Content-Type", "text/html; charset=utf-8")
                self.send_header("Cache-Control", "no-store")
                self.send_header("Content-Length", str(len(html_bytes)))
                self.end_headers()
                self.wfile.write(html_bytes)
                return

            self.send_error(404)

        def _run_ws(self) -> None:
            sock = self.connection
            send_lock = threading.Lock()
            stop_evt = threading.Event()

            def push_frames() -> None:
                seq = 0
                try:
                    while not stop_evt.is_set():
                        seq, frame = hub.latest(seq, timeout=1.0)
                        if not frame:
                            continue
                        with send_lock:
                            ws_send_frame(sock, 0x2, frame)
                except OSError:
                    stop_evt.set()

            pusher = threading.Thread(target=push_frames, daemon=True)
            pusher.start()
            try:
                while not stop_evt.is_set():
                    pkt = ws_recv_frame(sock)
                    if pkt is None:
                        break
                    opcode, payload = pkt
                    if opcode == 0x8:  # Close
                        break
                    if opcode == 0x9:  # Ping
                        with send_lock:
                            ws_send_frame(sock, 0xA, payload)
                    elif opcode == 0x1:  # Text JSON command
                        try:
                            msg = json.loads(payload.decode("utf-8"))
                            cmd_q.put(msg)
                        except Exception:
                            pass
            except OSError:
                pass
            finally:
                stop_evt.set()
                self.close_connection = True

    return Handler


class ThreadingHTTPServer(socketserver.ThreadingMixIn, http.server.HTTPServer):
    daemon_threads = True
    allow_reuse_address = True


def main() -> None:
    parser = argparse.ArgumentParser(description="Low-latency WebSocket remote controller for iOS Simulator")
    parser.add_argument("--udid", help="Simulator UDID (defaults to first booted simulator)")
    parser.add_argument("--host", default="0.0.0.0")
    parser.add_argument("--port", type=int, default=8765)
    parser.add_argument("--fps", type=int, default=30)
    parser.add_argument("--bundle-id", default="nl.mattix.alpaca.ios")
    args = parser.parse_args()

    udid = args.udid or detect_booted_udid()
    pt_w, pt_h, scale, name = get_display_info(udid)
    axe = AxeSession(udid)
    hub = FrameHub(udid=udid, pt_w=pt_w, pt_h=pt_h, scale=scale, fps=args.fps)
    handler = make_handler(udid, pt_w, pt_h, name, hub, axe, args.bundle_id)
    server = ThreadingHTTPServer((args.host, args.port), handler)
    print(f"iOS Simulator Remote ({name}, {pt_w}x{pt_h}@{scale}x, WS+BGRA->ffmpeg) listening on http://{args.host}:{args.port}", flush=True)
    try:
        server.serve_forever()
    except KeyboardInterrupt:
        pass


if __name__ == "__main__":
    main()
