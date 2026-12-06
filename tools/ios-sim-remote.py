#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""
Low-latency web-based remote controller for the booted iOS Simulator.

- Persistent `axe serve` process for ~15 ms tap/swipe/type/button latency
  (no per-event process startup or CoreSimulator lookup).
- Shared `axe stream-video --fps 30 --quality 50 --scale 0.35 --format raw`
  producer + HTTP/1.1 keep-alive `/frame?after=<seq>` endpoint rendered onto a
  `<canvas>` via `createImageBitmap`, guaranteeing zero frame-queue backlog.
"""

import argparse
import http.server
import json
import shlex
import socket
import socketserver
import struct
import subprocess
import threading
import time
from urllib.parse import parse_qs, urlparse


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


def get_display_size(udid: str) -> tuple[int, int, str]:
    out = subprocess.check_output(
        ["axe", "--output", "json", "displays", "--udid", udid], text=True
    )
    res = json.loads(out)["data"]["result"]
    screen = res["activeScreen"]
    return int(screen["width"]), int(screen["height"]), res.get("name", "iOS Simulator")


class AxeSession:
    """Persistent `axe serve` subprocess for instant (~15 ms) HID input injection."""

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
        # Consume initial ready line
        self._proc.stdout.readline()

    def send(self, command: str) -> None:
        with self._lock:
            if self._proc is None or self._proc.poll() is not None:
                self._start()
            assert self._proc is not None and self._proc.stdin is not None and self._proc.stdout is not None
            try:
                self._proc.stdin.write(command + "\n")
                self._proc.stdin.flush()
                self._proc.stdout.readline()
            except BrokenPipeError:
                self._start()


class FrameHub:
    """Single shared `axe stream-video` producer storing only the newest JPEG frame."""

    def __init__(self, udid: str, fps: int = 30, quality: int = 50, scale: float = 0.35):
        self.udid = udid
        self.fps = fps
        self.quality = quality
        self.scale = scale
        self._cond = threading.Condition()
        self._frame: bytes | None = None
        self._seq = 0
        self._stop = False
        self._thread = threading.Thread(target=self._run, daemon=True)
        self._thread.start()

    def _run(self) -> None:
        while not self._stop:
            proc = subprocess.Popen(
                [
                    "axe",
                    "stream-video",
                    "--udid",
                    self.udid,
                    "--fps",
                    str(self.fps),
                    "--quality",
                    str(self.quality),
                    "--scale",
                    str(self.scale),
                    "--format",
                    "raw",
                ],
                stdout=subprocess.PIPE,
                stderr=subprocess.DEVNULL,
            )
            try:
                assert proc.stdout is not None
                while not self._stop:
                    hdr = proc.stdout.read(4)
                    if len(hdr) < 4:
                        break
                    (size,) = struct.unpack(">I", hdr)
                    if size <= 0 or size > 20_000_000:
                        break
                    buf = bytearray()
                    while len(buf) < size:
                        chunk = proc.stdout.read(size - len(buf))
                        if not chunk:
                            break
                        buf.extend(chunk)
                    if len(buf) != size:
                        break
                    with self._cond:
                        self._frame = bytes(buf)
                        self._seq += 1
                        self._cond.notify_all()
            finally:
                proc.terminate()
                try:
                    proc.wait(timeout=2)
                except subprocess.TimeoutExpired:
                    proc.kill()
            if not self._stop:
                time.sleep(0.3)

    def latest(self, after_seq: int, timeout: float = 1.5) -> tuple[int, bytes | None]:
        with self._cond:
            if self._seq <= after_seq:
                self._cond.wait(timeout=timeout)
            return self._seq, self._frame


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
    max-width: 100%; max-height: 100%; border-radius: 18px;
    border: 1px solid #2a2e39; box-shadow: 0 12px 36px rgba(0,0,0,0.6);
    touch-action: none; user-select: none; background: #000;
  }
  .ripple {
    position: fixed; width: 24px; height: 24px; border-radius: 50%;
    border: 2px solid #2563eb; background: rgba(37, 99, 235, 0.25);
    pointer-events: none; transform: translate(-50%, -50%) scale(0.5);
    animation: pop 0.24s ease-out forwards;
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
    <div class="title"><span class="dot"></span><span id="devName">__DEV_NAME__</span></div>
    <div id="status" style="color:#8b93a7">Connecting…</div>
  </div>
  <div class="stage">
    <canvas id="screen"></canvas>
  </div>
  <div class="controls">
    <form class="row" id="typeForm">
      <input id="typeInput" type="text" placeholder="Type text to iOS…" autocomplete="off" />
      <button type="submit" class="primary icon-btn">Send</button>
      <button type="button" class="icon-btn" onclick="sendKey(42)">⌫</button>
      <button type="button" class="icon-btn" onclick="sendKey(40)">↵</button>
    </form>
    <div class="row">
      <button onclick="sendAction('/button', {name:'home'})">Home</button>
      <button onclick="sendAction('/appearance', {})">Dark / Light</button>
      <button onclick="sendAction('/relaunch', {})">Relaunch Alpaca</button>
    </div>
  </div>
</div>
<script>
const W = __WIDTH__;
const H = __HEIGHT__;
const canvas = document.getElementById('screen');
const ctx = canvas.getContext('2d', { alpha: false });
const statusEl = document.getElementById('status');

let seq = 0;
let framesThisSec = 0;
let lastFpsAt = performance.now();

async function pumpFrames() {
  while (true) {
    try {
      const res = await fetch('/frame?after=' + seq, { cache: 'no-store' });
      if (res.status === 204) continue;
      if (!res.ok) { await new Promise(r => setTimeout(r, 250)); continue; }
      const nextSeq = Number(res.headers.get('X-Seq') || seq);
      const blob = await res.blob();
      const bmp = await createImageBitmap(blob);
      if (canvas.width !== bmp.width || canvas.height !== bmp.height) {
        canvas.width = bmp.width;
        canvas.height = bmp.height;
      }
      ctx.drawImage(bmp, 0, 0);
      bmp.close();
      seq = nextSeq;
      framesThisSec++;
      const now = performance.now();
      if (now - lastFpsAt >= 1000) {
        statusEl.textContent = framesThisSec + ' FPS';
        framesThisSec = 0;
        lastFpsAt = now;
      }
    } catch (e) {
      statusEl.textContent = 'Reconnecting…';
      await new Promise(r => setTimeout(r, 300));
    }
  }
}
pumpFrames();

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
  setTimeout(() => el.remove(), 260);
}

function sendAction(path, body) {
  fetch(path, {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(body),
  }).catch(() => {});
}

function sendKey(code) { sendAction('/key', { code }); }

let down = null;
canvas.addEventListener('pointerdown', (e) => {
  e.preventDefault();
  canvas.setPointerCapture(e.pointerId);
  down = { clientX: e.clientX, clientY: e.clientY, t: performance.now(), dev: toDeviceCoords(e.clientX, e.clientY) };
});

canvas.addEventListener('pointerup', (e) => {
  if (!down) return;
  e.preventDefault();
  const upDev = toDeviceCoords(e.clientX, e.clientY);
  const dist = Math.hypot(e.clientX - down.clientX, e.clientY - down.clientY);
  const dt = Math.max(0.06, Math.min(1.0, (performance.now() - down.t) / 1000));
  showRipple(e.clientX, e.clientY);
  if (dist < 10) {
    sendAction('/tap', { x: upDev.x, y: upDev.y });
  } else {
    sendAction('/swipe', { x1: down.dev.x, y1: down.dev.y, x2: upDev.x, y2: upDev.y, duration: Number(dt.toFixed(2)) });
  }
  down = null;
});

canvas.addEventListener('pointercancel', () => { down = null; });

document.getElementById('typeForm').addEventListener('submit', (e) => {
  e.preventDefault();
  const inp = document.getElementById('typeInput');
  const text = inp.value;
  if (!text) return;
  inp.value = '';
  sendAction('/type', { text });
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
            if parsed.path in ("/", "/index.html"):
                self.send_response(200)
                self.send_header("Content-Type", "text/html; charset=utf-8")
                self.send_header("Content-Length", str(len(html_bytes)))
                self.end_headers()
                self.wfile.write(html_bytes)
                return

            if parsed.path == "/frame":
                qs = parse_qs(parsed.query)
                after = int(qs.get("after", ["0"])[0])
                seq, frame = hub.latest(after, timeout=1.0)
                if not frame or seq == after:
                    self.send_response(204)
                    self.send_header("Content-Length", "0")
                    self.end_headers()
                    return
                self.send_response(200)
                self.send_header("Content-Type", "image/jpeg")
                self.send_header("Cache-Control", "no-store")
                self.send_header("X-Seq", str(seq))
                self.send_header("Content-Length", str(len(frame)))
                self.end_headers()
                self.wfile.write(frame)
                return

            self.send_error(404)

        def do_POST(self) -> None:
            length = int(self.headers.get("Content-Length", "0"))
            raw = self.rfile.read(length) if length > 0 else b"{}"
            body = json.loads(raw.decode("utf-8") or "{}")
            path = urlparse(self.path).path

            if path == "/tap":
                axe.send(f"tap -x {int(body['x'])} -y {int(body['y'])}")
            elif path == "/swipe":
                axe.send(
                    f"swipe --start-x {int(body['x1'])} --start-y {int(body['y1'])} "
                    f"--end-x {int(body['x2'])} --end-y {int(body['y2'])} "
                    f"--duration {float(body.get('duration', 0.2)):.2f}"
                )
            elif path == "/type":
                text = str(body.get("text", ""))
                if text:
                    axe.send(f"type {shlex.quote(text)}")
            elif path == "/key":
                axe.send(f"key {int(body['code'])}")
            elif path == "/button":
                axe.send(f"button {shlex.quote(str(body.get('name', 'home')))}")
            elif path == "/appearance":
                appearance_state["dark"] = not appearance_state["dark"]
                mode = "dark" if appearance_state["dark"] else "light"
                subprocess.run(["xcrun", "simctl", "ui", udid, "appearance", mode], check=False)
            elif path == "/relaunch":
                subprocess.run(["xcrun", "simctl", "terminate", udid, bundle_id], check=False)
                subprocess.run(["xcrun", "simctl", "launch", udid, bundle_id], check=False)
            else:
                self.send_error(404)
                return

            resp = b'{"ok":true}'
            self.send_response(200)
            self.send_header("Content-Type", "application/json")
            self.send_header("Content-Length", str(len(resp)))
            self.end_headers()
            self.wfile.write(resp)

    return Handler


class ThreadingHTTPServer(socketserver.ThreadingMixIn, http.server.HTTPServer):
    daemon_threads = True
    allow_reuse_address = True


def main() -> None:
    parser = argparse.ArgumentParser(description="Low-latency web remote controller for iOS Simulator")
    parser.add_argument("--udid", help="Simulator UDID (defaults to first booted simulator)")
    parser.add_argument("--host", default="0.0.0.0")
    parser.add_argument("--port", type=int, default=8765)
    parser.add_argument("--fps", type=int, default=30)
    parser.add_argument("--quality", type=int, default=50)
    parser.add_argument("--scale", type=float, default=0.35)
    parser.add_argument("--bundle-id", default="nl.mattix.alpaca.ios")
    args = parser.parse_args()

    udid = args.udid or detect_booted_udid()
    width, height, name = get_display_size(udid)
    axe = AxeSession(udid)
    hub = FrameHub(udid=udid, fps=args.fps, quality=args.quality, scale=args.scale)
    handler = make_handler(udid, width, height, name, hub, axe, args.bundle_id)
    server = ThreadingHTTPServer((args.host, args.port), handler)
    print(f"iOS Simulator Remote ({name}, {width}x{height}) listening on http://{args.host}:{args.port}", flush=True)
    try:
        server.serve_forever()
    except KeyboardInterrupt:
        pass


if __name__ == "__main__":
    main()
