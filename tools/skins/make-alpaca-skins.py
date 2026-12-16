#!/usr/bin/env python3
"""Generate Alpaca's three modern (.wal) and classic (.wsz) skin pairs.

Modern (.wal) skins use a unified single-window Spotify / Big Bento layout:
  - Resizable 860x560 shell (minimum 680x440) + 520x26 Shade bar
  - Left/center: Media Library (guid:{6B0EDF80-C9A5-11D3-9F26-00C04F39FFC6})
  - Right sidebar: Integrated 10-band Equalizer + Playlist / Up Next queue
  - Bottom Now-Playing bar: Album Art, Song Ticker & Info, Transport, Seek, Vis, Volume/Balance

Classic (.wsz) counterparts provide the complete 18-file classic Winamp set.

Pure Python 3 standard library only; deterministic output.
"""

import math
import os
import struct
import zipfile
import zlib

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(HERE))
OUT_DIR = os.path.join(ROOT, "core", "resources", "skins")

FIXED_TIME = (2026, 12, 11, 0, 0, 0)
CLEAR = (0, 0, 0, 0)


def hex_rgb(s):
    s = s.lstrip("#")
    return (int(s[0:2], 16), int(s[2:4], 16), int(s[4:6], 16))


def rgba(c, a=255):
    if len(c) == 4:
        return c
    return (c[0], c[1], c[2], a)


def mix(c1, c2, t):
    t = max(0.0, min(1.0, t))
    return tuple(int(round(c1[i] * (1.0 - t) + c2[i] * t)) for i in range(3))


def rgb_str(c):
    return f"{c[0]},{c[1]},{c[2]}"


THEMES = [
    {
        "slug": "alpaca-studio",
        "name": "Alpaca Studio",
        "style": "studio",
        "bg": hex_rgb("#18191C"),
        "panel": hex_rgb("#111215"),
        "card": hex_rgb("#23252A"),
        "title": hex_rgb("#1E2025"),
        "btn": hex_rgb("#2C2E35"),
        "btn_hi": hex_rgb("#383B44"),
        "btn_down": hex_rgb("#1F2126"),
        "edge": hex_rgb("#32353D"),
        "hi": hex_rgb("#3E424C"),
        "lo": hex_rgb("#0E0F11"),
        "ink": hex_rgb("#F2F4F8"),
        "ink_dim": hex_rgb("#9BA1AE"),
        "ink_faint": hex_rgb("#5A606D"),
        "accent": hex_rgb("#3B82F6"),
        "accent_hi": hex_rgb("#60A5FA"),
        "accent_dim": hex_rgb("#1E3A5F"),
        "accent_dark": hex_rgb("#15253D"),
        "accent_2": hex_rgb("#93C5FD"),
        "gammasets": [
            ("Studio Blue", "0,0,0"),
            ("Studio Teal", "-30,30,10"),
            ("Studio Violet", "18,-25,25"),
            ("Studio Amber", "45,-5,-55"),
        ],
    },
    {
        "slug": "alpaca-hifi",
        "name": "Alpaca Hi-Fi",
        "style": "hifi",
        "bg": hex_rgb("#1E1B18"),
        "panel": hex_rgb("#12100E"),
        "card": hex_rgb("#282420"),
        "title": hex_rgb("#231F1C"),
        "btn": hex_rgb("#312C27"),
        "btn_hi": hex_rgb("#3E3832"),
        "btn_down": hex_rgb("#221E1A"),
        "edge": hex_rgb("#3F3932"),
        "hi": hex_rgb("#4E473E"),
        "lo": hex_rgb("#100E0C"),
        "ink": hex_rgb("#F5EFE6"),
        "ink_dim": hex_rgb("#A89F91"),
        "ink_faint": hex_rgb("#696156"),
        "accent": hex_rgb("#F59E0B"),
        "accent_hi": hex_rgb("#FBBF24"),
        "accent_dim": hex_rgb("#78350F"),
        "accent_dark": hex_rgb("#451A03"),
        "accent_2": hex_rgb("#FDE68A"),
        "gammasets": [
            ("Warm Amber", "0,0,0"),
            ("McIntosh Blue", "-55,-10,55"),
            ("Champagne Gold", "10,8,-20"),
            ("Ruby Tube", "35,-45,-45"),
        ],
    },
    {
        "slug": "alpaca-neo",
        "name": "Alpaca Neo",
        "style": "neo",
        "bg": hex_rgb("#0B1120"),
        "panel": hex_rgb("#060A14"),
        "card": hex_rgb("#111A2E"),
        "title": hex_rgb("#0E1629"),
        "btn": hex_rgb("#18243E"),
        "btn_hi": hex_rgb("#223254"),
        "btn_down": hex_rgb("#0F172A"),
        "edge": hex_rgb("#233454"),
        "hi": hex_rgb("#334B75"),
        "lo": hex_rgb("#04070E"),
        "ink": hex_rgb("#E2E8F0"),
        "ink_dim": hex_rgb("#7C8EA6"),
        "ink_faint": hex_rgb("#475569"),
        "accent": hex_rgb("#2DD4BF"),
        "accent_hi": hex_rgb("#5EEAD4"),
        "accent_dim": hex_rgb("#115E59"),
        "accent_dark": hex_rgb("#0A3634"),
        "accent_2": hex_rgb("#38BDF8"),
        "gammasets": [
            ("Cyber Teal", "0,0,0"),
            ("Electric Cyan", "-20,10,35"),
            ("Synthwave Magenta", "45,-30,30"),
            ("Acid Lime", "-15,35,-40"),
        ],
    },
]


# ---------------------------------------------------------------------------
# 5x6 Crisp Pixel Bitmap Font
# ---------------------------------------------------------------------------
FONT_5X6 = {
    "A": [0x0E, 0x11, 0x1F, 0x11, 0x11],
    "B": [0x1E, 0x11, 0x1E, 0x11, 0x1E],
    "C": [0x0F, 0x10, 0x10, 0x10, 0x0F],
    "D": [0x1E, 0x11, 0x11, 0x11, 0x1E],
    "E": [0x1F, 0x10, 0x1E, 0x10, 0x1F],
    "F": [0x1F, 0x10, 0x1E, 0x10, 0x10],
    "G": [0x0F, 0x10, 0x13, 0x11, 0x0F],
    "H": [0x11, 0x11, 0x1F, 0x11, 0x11],
    "I": [0x0E, 0x04, 0x04, 0x04, 0x0E],
    "J": [0x07, 0x02, 0x02, 0x12, 0x0C],
    "K": [0x11, 0x12, 0x1C, 0x12, 0x11],
    "L": [0x10, 0x10, 0x10, 0x10, 0x1F],
    "M": [0x11, 0x1B, 0x15, 0x11, 0x11],
    "N": [0x11, 0x19, 0x15, 0x13, 0x11],
    "O": [0x0E, 0x11, 0x11, 0x11, 0x0E],
    "P": [0x1E, 0x11, 0x1E, 0x10, 0x10],
    "Q": [0x0E, 0x11, 0x11, 0x15, 0x0F],
    "R": [0x1E, 0x11, 0x1E, 0x12, 0x11],
    "S": [0x0F, 0x10, 0x0E, 0x01, 0x1E],
    "T": [0x1F, 0x04, 0x04, 0x04, 0x04],
    "U": [0x11, 0x11, 0x11, 0x11, 0x0E],
    "V": [0x11, 0x11, 0x11, 0x0A, 0x04],
    "W": [0x11, 0x11, 0x15, 0x1B, 0x11],
    "X": [0x11, 0x0A, 0x04, 0x0A, 0x11],
    "Y": [0x11, 0x0A, 0x04, 0x04, 0x04],
    "Z": [0x1F, 0x02, 0x04, 0x08, 0x1F],
    "0": [0x0E, 0x13, 0x15, 0x19, 0x0E],
    "1": [0x04, 0x0C, 0x04, 0x04, 0x0E],
    "2": [0x1E, 0x01, 0x0E, 0x10, 0x1F],
    "3": [0x1E, 0x01, 0x0E, 0x01, 0x1E],
    "4": [0x11, 0x11, 0x1F, 0x01, 0x01],
    "5": [0x1F, 0x10, 0x1E, 0x01, 0x1E],
    "6": [0x0F, 0x10, 0x1E, 0x11, 0x0E],
    "7": [0x1F, 0x01, 0x02, 0x04, 0x04],
    "8": [0x0E, 0x11, 0x0E, 0x11, 0x0E],
    "9": [0x0E, 0x11, 0x0F, 0x01, 0x1E],
    " ": [0x00, 0x00, 0x00, 0x00, 0x00],
    "-": [0x00, 0x00, 0x0E, 0x00, 0x00],
    "+": [0x00, 0x04, 0x0E, 0x04, 0x00],
    ".": [0x00, 0x00, 0x00, 0x00, 0x04],
    ":": [0x00, 0x04, 0x00, 0x04, 0x00],
    ",": [0x00, 0x00, 0x00, 0x04, 0x08],
    "!": [0x04, 0x04, 0x04, 0x00, 0x04],
    "?": [0x0E, 0x01, 0x06, 0x00, 0x04],
    "/": [0x01, 0x02, 0x04, 0x08, 0x10],
    "\\": [0x10, 0x08, 0x04, 0x02, 0x01],
    "(": [0x02, 0x04, 0x04, 0x04, 0x02],
    ")": [0x08, 0x04, 0x04, 0x04, 0x08],
    "[": [0x06, 0x04, 0x04, 0x04, 0x06],
    "]": [0x0C, 0x04, 0x04, 0x04, 0x0C],
    "_": [0x00, 0x00, 0x00, 0x00, 0x1F],
    "=": [0x00, 0x1F, 0x00, 0x1F, 0x00],
    "*": [0x00, 0x15, 0x0E, 0x15, 0x00],
    "&": [0x0C, 0x12, 0x0C, 0x13, 0x0D],
    "%": [0x19, 0x1A, 0x04, 0x0B, 0x13],
    "$": [0x0F, 0x14, 0x0E, 0x05, 0x1E],
    "#": [0x0A, 0x1F, 0x0A, 0x1F, 0x0A],
    "@": [0x0E, 0x17, 0x17, 0x10, 0x0F],
    '"': [0x0A, 0x0A, 0x00, 0x00, 0x00],
    "'": [0x04, 0x04, 0x00, 0x00, 0x00],
    "^": [0x04, 0x0A, 0x00, 0x00, 0x00],
    "…": [0x00, 0x00, 0x00, 0x00, 0x15],
    "Å": [0x04, 0x0E, 0x11, 0x1F, 0x11],
    "Ö": [0x0A, 0x0E, 0x11, 0x11, 0x0E],
    "Ä": [0x0A, 0x0E, 0x1F, 0x11, 0x11],
}


def glyph_width(c):
    if c == " ":
        return 3
    rows = FONT_5X6.get(c.upper(), FONT_5X6[" "])
    cols = 0
    for r in rows:
        for b in range(5):
            if r & (16 >> b):
                cols = max(cols, b + 1)
    return max(cols, 3)


def text_width(s):
    if not s:
        return 0
    return sum(glyph_width(c) + 1 for c in s) - 1


def draw_pixel_text(img, x, y, s, color):
    cx = x
    for c in s:
        rows = FONT_5X6.get(c.upper(), FONT_5X6[" "])
        for ry, bits in enumerate(rows):
            for rx in range(5):
                if bits & (16 >> rx):
                    img.put(cx + rx, y + ry, color)
        cx += glyph_width(c) + 1


def draw_pixel_text_centered(img, x, y, w, s, color):
    tw = text_width(s)
    draw_pixel_text(img, x + (w - tw) // 2, y, s, color)


# ---------------------------------------------------------------------------
# Anti-Aliased RGBA Canvas
# ---------------------------------------------------------------------------
class Canvas:
    def __init__(self, w, h, color=CLEAR):
        self.w = w
        self.h = h
        c = rgba(color)
        self.px = bytearray(c) * (w * h)

    def put(self, x, y, color):
        if 0 <= x < self.w and 0 <= y < self.h:
            i = (y * self.w + x) * 4
            c = rgba(color)
            self.px[i : i + 4] = bytes(c)

    def blend(self, x, y, color, alpha=None):
        if not (0 <= x < self.w and 0 <= y < self.h):
            return
        c = rgba(color)
        a = c[3] if alpha is None else int(round(c[3] * alpha))
        if a <= 0:
            return
        i = (y * self.w + x) * 4
        if a >= 255:
            self.px[i : i + 4] = bytes((c[0], c[1], c[2], 255))
            return
        da = self.px[i + 3]
        if da == 0:
            self.px[i : i + 4] = bytes((c[0], c[1], c[2], a))
            return
        sa = a / 255.0
        inv = 1.0 - sa
        oa = sa + (da / 255.0) * inv
        r = int(round((c[0] * sa + self.px[i] * (da / 255.0) * inv) / oa))
        g = int(round((c[1] * sa + self.px[i + 1] * (da / 255.0) * inv) / oa))
        b = int(round((c[2] * sa + self.px[i + 2] * (da / 255.0) * inv) / oa))
        self.px[i : i + 4] = bytes((min(255, r), min(255, g), min(255, b), min(255, int(round(oa * 255)))))

    def get(self, x, y):
        if 0 <= x < self.w and 0 <= y < self.h:
            i = (y * self.w + x) * 4
            return tuple(self.px[i : i + 4])
        return CLEAR

    def fill(self, x, y, w, h, color):
        c = bytes(rgba(color))
        x0, y0 = max(0, x), max(0, y)
        x1, y1 = min(self.w, x + w), min(self.h, y + h)
        if x1 <= x0 or y1 <= y0:
            return
        row = c * (x1 - x0)
        for py in range(y0, y1):
            i = (py * self.w + x0) * 4
            self.px[i : i + len(row)] = row

    def hline(self, x, y, w, color):
        self.fill(x, y, w, 1, color)

    def vline(self, x, y, h, color):
        self.fill(x, y, 1, h, color)

    def edges(self, x, y, w, h, tl, br):
        self.hline(x, y, w, tl)
        self.vline(x, y, h, tl)
        self.hline(x, y + h - 1, w, br)
        self.vline(x + w - 1, y, h, br)

    def raised(self, x, y, w, h, face, hi, lo):
        self.fill(x, y, w, h, face)
        self.edges(x, y, w, h, hi, lo)

    def sunken(self, x, y, w, h, face, hi, lo):
        self.fill(x, y, w, h, face)
        self.edges(x, y, w, h, lo, hi)

    def brushed_fill(self, x, y, w, h, base_color, strength=3):
        x0, y0 = max(0, x), max(0, y)
        x1, y1 = min(self.w, x + w), min(self.h, y + h)
        br, bg, bb = base_color[0], base_color[1], base_color[2]
        for py in range(y0, y1):
            row_seed = ((py * 2654435761) & 0xFF) / 255.0 - 0.5
            for px in range(x0, x1):
                h_val = (((px * 374761393 + py * 668265263) ^ 0x5BD1E995) & 0xFF) / 255.0 - 0.5
                d = int(round((row_seed * 0.65 + h_val * 0.35) * strength * 2))
                self.put(
                    px,
                    py,
                    (max(0, min(255, br + d)), max(0, min(255, bg + d)), max(0, min(255, bb + d)), 255),
                )

    def aa_round_rect(self, x, y, w, h, r, fill_color, border_color=None, border_w=1.0):
        x0, y0 = max(0, int(math.floor(x - 1))), max(0, int(math.floor(y - 1)))
        x1, y1 = min(self.w, int(math.ceil(x + w + 1))), min(self.h, int(math.ceil(y + h + 1)))
        cx = x + w * 0.5
        cy = y + h * 0.5
        hx = max(0.0, w * 0.5 - r)
        hy = max(0.0, h * 0.5 - r)
        for py in range(y0, y1):
            dy = abs((py + 0.5) - cy) - hy
            for px in range(x0, x1):
                dx = abs((px + 0.5) - cx) - hx
                dist = math.hypot(max(dx, 0.0), max(dy, 0.0)) + min(max(dx, dy), 0.0) - r
                cov = max(0.0, min(1.0, 0.5 - dist))
                if cov <= 0.0:
                    continue
                if border_color is not None and dist > -border_w - 0.5:
                    t = max(0.0, min(1.0, (dist + border_w + 0.5)))
                    c = mix(fill_color[:3], border_color[:3], t)
                    self.blend(px, py, (c[0], c[1], c[2], 255), cov)
                else:
                    self.blend(px, py, fill_color, cov)

    def aa_circle(self, cx, cy, r, color):
        x0, y0 = max(0, int(math.floor(cx - r - 1))), max(0, int(math.floor(cy - r - 1)))
        x1, y1 = min(self.w, int(math.ceil(cx + r + 1))), min(self.h, int(math.ceil(cy + r + 1)))
        for py in range(y0, y1):
            for px in range(x0, x1):
                dist = math.hypot((px + 0.5) - cx, (py + 0.5) - cy) - r
                cov = max(0.0, min(1.0, 0.5 - dist))
                if cov > 0.0:
                    self.blend(px, py, color, cov)

    def aa_ring(self, cx, cy, r, thickness, color):
        half_t = thickness * 0.5
        outer = r + half_t + 1
        x0, y0 = max(0, int(math.floor(cx - outer))), max(0, int(math.floor(cy - outer)))
        x1, y1 = min(self.w, int(math.ceil(cx + outer))), min(self.h, int(math.ceil(cy + outer)))
        for py in range(y0, y1):
            for px in range(x0, x1):
                dist = abs(math.hypot((px + 0.5) - cx, (py + 0.5) - cy) - r) - half_t
                cov = max(0.0, min(1.0, 0.5 - dist))
                if cov > 0.0:
                    self.blend(px, py, color, cov)

    def aa_line(self, x0, y0, x1, y1, thickness, color):
        minx = max(0, int(math.floor(min(x0, x1) - thickness - 1)))
        maxx = min(self.w, int(math.ceil(max(x0, x1) + thickness + 1)))
        miny = max(0, int(math.floor(min(y0, y1) - thickness - 1)))
        maxy = min(self.h, int(math.ceil(max(y0, y1) + thickness + 1)))
        vx, vy = x1 - x0, y1 - y0
        len2 = vx * vx + vy * vy
        half_t = thickness * 0.5
        for py in range(miny, maxy):
            for px in range(minx, maxx):
                wx, wy = (px + 0.5) - x0, (py + 0.5) - y0
                t = 0.0 if len2 == 0 else max(0.0, min(1.0, (wx * vx + wy * vy) / len2))
                dist = math.hypot(wx - t * vx, wy - t * vy) - half_t
                cov = max(0.0, min(1.0, 0.5 - dist))
                if cov > 0.0:
                    self.blend(px, py, color, cov)

    def aa_poly(self, pts, color):
        minx = max(0, int(math.floor(min(p[0] for p in pts))))
        maxx = min(self.w, int(math.ceil(max(p[0] for p in pts))))
        miny = max(0, int(math.floor(min(p[1] for p in pts))))
        maxy = min(self.h, int(math.ceil(max(p[1] for p in pts))))
        n = len(pts)
        offsets = (0.125, 0.375, 0.625, 0.875)
        for py in range(miny, maxy):
            for px in range(minx, maxx):
                hits = 0
                for oy in offsets:
                    sy = py + oy
                    for ox in offsets:
                        sx = px + ox
                        inside = False
                        j = n - 1
                        for i in range(n):
                            xi, yi = pts[i]
                            xj, yj = pts[j]
                            if ((yi > sy) != (yj > sy)) and (sx < (xj - xi) * (sy - yi) / (yj - yi + 1e-12) + xi):
                                inside = not inside
                            j = i
                        if inside:
                            hits += 1
                if hits > 0:
                    self.blend(px, py, color, hits / 16.0)

    def to_png(self):
        def chunk(kind, data):
            return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data) & 0xFFFFFFFF)

        ihdr = struct.pack(">IIBBBBB", self.w, self.h, 8, 6, 0, 0, 0)
        stride = self.w * 4
        raw = b"".join(b"\x00" + bytes(self.px[y * stride : (y + 1) * stride]) for y in range(self.h))
        return b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", ihdr) + chunk(b"IDAT", zlib.compress(raw, 9)) + chunk(b"IEND", b"")

    def to_bmp(self, bg=(0, 0, 0)):
        row_bytes = ((self.w * 3 + 3) // 4) * 4
        pad = b"\x00" * (row_bytes - self.w * 3)
        rows = []
        for y in range(self.h - 1, -1, -1):
            row = bytearray()
            base = y * self.w * 4
            for x in range(self.w):
                i = base + x * 4
                r, g, b, a = self.px[i], self.px[i + 1], self.px[i + 2], self.px[i + 3]
                if a < 255:
                    t = a / 255.0
                    r = int(round(r * t + bg[0] * (1.0 - t)))
                    g = int(round(g * t + bg[1] * (1.0 - t)))
                    b = int(round(b * t + bg[2] * (1.0 - t)))
                row.extend((b, g, r))
            row.extend(pad)
            rows.append(bytes(row))
        pixels = b"".join(rows)
        info = struct.pack("<IIIHHIIIIII", 40, self.w, self.h, 1, 24, 0, len(pixels), 2835, 2835, 0, 0)
        header = struct.pack("<2sIHHI", b"BM", 14 + 40 + len(pixels), 0, 0, 14 + 40)
        return header + info + pixels


def write_zip(path, files):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with zipfile.ZipFile(path, "w", zipfile.ZIP_DEFLATED, compresslevel=9) as z:
        for name in sorted(files):
            info = zipfile.ZipInfo(name, FIXED_TIME)
            info.compress_type = zipfile.ZIP_DEFLATED
            info.external_attr = 0o100644 << 16
            z.writestr(info, files[name])


# ---------------------------------------------------------------------------
# Vector Icons
# ---------------------------------------------------------------------------
def draw_aa_icon(img, kind, cx, cy, color, size=10.0):
    s = size * 0.5
    if kind == "play":
        img.aa_poly([(cx - s * 0.65, cy - s * 0.85), (cx + s * 0.9, cy), (cx - s * 0.65, cy + s * 0.85)], color)
    elif kind == "pause":
        bw = max(2.0, s * 0.42)
        gap = max(1.5, s * 0.35)
        img.aa_round_rect(cx - gap - bw, cy - s * 0.8, bw, s * 1.6, 0.7, color)
        img.aa_round_rect(cx + gap, cy - s * 0.8, bw, s * 1.6, 0.7, color)
    elif kind == "stop":
        img.aa_round_rect(cx - s * 0.72, cy - s * 0.72, s * 1.44, s * 1.44, 1.0, color)
    elif kind == "prev":
        img.aa_round_rect(cx - s * 0.85, cy - s * 0.78, 1.8, s * 1.56, 0.5, color)
        img.aa_poly([(cx + s * 0.05, cy - s * 0.75), (cx - s * 0.65, cy), (cx + s * 0.05, cy + s * 0.75)], color)
        img.aa_poly([(cx + s * 0.82, cy - s * 0.75), (cx + s * 0.12, cy), (cx + s * 0.82, cy + s * 0.75)], color)
    elif kind == "next":
        img.aa_poly([(cx - s * 0.82, cy - s * 0.75), (cx - s * 0.12, cy), (cx - s * 0.82, cy + s * 0.75)], color)
        img.aa_poly([(cx - s * 0.05, cy - s * 0.75), (cx + s * 0.65, cy), (cx - s * 0.05, cy + s * 0.75)], color)
        img.aa_round_rect(cx + s * 0.85 - 1.8, cy - s * 0.78, 1.8, s * 1.56, 0.5, color)
    elif kind == "shuffle":
        img.aa_line(cx - s * 0.85, cy + s * 0.45, cx + s * 0.65, cy - s * 0.45, 1.4, color)
        img.aa_line(cx - s * 0.85, cy - s * 0.45, cx + s * 0.65, cy + s * 0.45, 1.4, color)
        img.aa_poly([(cx + s * 0.45, cy - s * 0.75), (cx + s * 0.95, cy - s * 0.45), (cx + s * 0.45, cy - s * 0.15)], color)
        img.aa_poly([(cx + s * 0.45, cy + s * 0.15), (cx + s * 0.95, cy + s * 0.45), (cx + s * 0.45, cy + s * 0.75)], color)
    elif kind == "repeat":
        img.aa_line(cx - s * 0.7, cy - s * 0.45, cx + s * 0.6, cy - s * 0.45, 1.4, color)
        img.aa_line(cx - s * 0.7, cy - s * 0.45, cx - s * 0.7, cy + s * 0.1, 1.4, color)
        img.aa_poly([(cx + s * 0.4, cy - s * 0.78), (cx + s * 0.9, cy - s * 0.45), (cx + s * 0.4, cy - s * 0.12)], color)
        img.aa_line(cx - s * 0.6, cy + s * 0.45, cx + s * 0.7, cy + s * 0.45, 1.4, color)
        img.aa_line(cx + s * 0.7, cy - s * 0.1, cx + s * 0.7, cy + s * 0.45, 1.4, color)
        img.aa_poly([(cx - s * 0.4, cy + s * 0.12), (cx - s * 0.9, cy + s * 0.45), (cx - s * 0.4, cy + s * 0.78)], color)
    elif kind == "close":
        img.aa_line(cx - s * 0.65, cy - s * 0.65, cx + s * 0.65, cy + s * 0.65, 1.5, color)
        img.aa_line(cx + s * 0.65, cy - s * 0.65, cx - s * 0.65, cy + s * 0.65, 1.5, color)
    elif kind == "shade":
        img.aa_line(cx - s * 0.7, cy, cx + s * 0.7, cy, 1.5, color)
    elif kind == "unshade":
        img.aa_round_rect(cx - s * 0.65, cy - s * 0.55, s * 1.3, s * 1.1, 0.8, (0, 0, 0, 0), border_color=color, border_w=1.3)
    elif kind == "menu":
        for dy in (-2.5, 0.0, 2.5):
            img.aa_line(cx - 3.0, cy + dy, cx + 3.0, cy + dy, 1.2, color)
    elif kind == "up":
        img.aa_poly([(cx - 3.0, cy + 1.5), (cx, cy - 2.0), (cx + 3.0, cy + 1.5)], color)
    elif kind == "down":
        img.aa_poly([(cx - 3.0, cy - 1.5), (cx, cy + 2.0), (cx + 3.0, cy - 1.5)], color)
    elif kind == "left":
        img.aa_poly([(cx + 1.5, cy - 3.0), (cx - 2.0, cy), (cx + 1.5, cy + 3.0)], color)
    elif kind == "right":
        img.aa_poly([(cx - 1.5, cy - 3.0), (cx + 2.0, cy), (cx - 1.5, cy + 3.0)], color)
    elif kind == "popout":
        sc = size / 10.0
        img.aa_round_rect(cx - s * 0.65, cy - s * 0.55, s * 1.3, s * 1.1, 1.0 * sc, (0, 0, 0, 0), border_color=color, border_w=1.2 * sc)
        img.aa_line(cx, cy, cx + s * 0.7, cy - s * 0.7, 1.3 * sc, color)
    elif kind == "wrench":
        sc = size / 10.0
        # Crisp 6-tooth settings gear with hollow center
        r_mid = s * 0.56
        img.aa_ring(cx, cy, r_mid, 1.8 * sc, color)
        for k in range(6):
            ang = k * math.pi / 3.0
            x0, y0 = cx + math.cos(ang) * (r_mid + 0.4 * sc), cy + math.sin(ang) * (r_mid + 0.4 * sc)
            x1, y1 = cx + math.cos(ang) * (s * 0.92), cy + math.sin(ang) * (s * 0.92)
            img.aa_line(x0, y0, x1, y1, 1.7 * sc, color)


def draw_pixel_icon(img, kind, cx, cy, color):
    if kind == "play":
        for i in range(4):
            img.vline(cx - 2 + i, cy - 3 + i, 7 - 2 * i, color)
    elif kind == "pause":
        img.fill(cx - 3, cy - 3, 2, 7, color)
        img.fill(cx + 1, cy - 3, 2, 7, color)
    elif kind == "stop":
        img.fill(cx - 3, cy - 3, 6, 6, color)
    elif kind == "prev":
        img.vline(cx - 4, cy - 3, 7, color)
        for i in range(3):
            img.vline(cx - 1 - i, cy - i, 1 + 2 * i, color)
            img.vline(cx + 3 - i, cy - i, 1 + 2 * i, color)
    elif kind == "next":
        for i in range(3):
            img.vline(cx - 3 + i, cy - i, 1 + 2 * i, color)
            img.vline(cx + 1 + i, cy - i, 1 + 2 * i, color)
        img.vline(cx + 4, cy - 3, 7, color)
    elif kind == "eject":
        for i in range(3):
            img.hline(cx - i, cy - 3 + i, 1 + 2 * i, color)
        img.hline(cx - 3, cy + 1, 7, color)
        img.hline(cx - 3, cy + 2, 7, color)
    elif kind == "close":
        for i in range(-2, 3):
            img.put(cx + i, cy + i, color)
            img.put(cx + i, cy - i, color)
    elif kind == "shade":
        img.hline(cx - 2, cy, 5, color)
        img.hline(cx - 2, cy + 1, 5, color)
    elif kind == "min":
        img.hline(cx - 2, cy + 2, 5, color)
    elif kind == "up":
        for i in range(3):
            img.hline(cx - i, cy - 1 + i, 1 + 2 * i, color)
    elif kind == "down":
        for i in range(3):
            img.hline(cx - i, cy + 1 - i, 1 + 2 * i, color)
    elif kind == "left":
        for i in range(3):
            img.vline(cx - 1 + i, cy - i, 1 + 2 * i, color)
    elif kind == "right":
        for i in range(3):
            img.vline(cx + 1 - i, cy - i, 1 + 2 * i, color)
    elif kind == "menu":
        for dy in (-2, 0, 2):
            img.hline(cx - 2, cy + dy, 5, color)


def fill_surface(img, x, y, w, h, color, theme):
    if theme["style"] == "hifi":
        img.brushed_fill(x, y, w, h, color, strength=3)
    else:
        img.fill(x, y, w, h, color)


def read_png_rgba(path):
    """Minimal pure-Python RGBA/RGB PNG decoder."""
    with open(path, "rb") as f:
        data = f.read()
    assert data[:8] == b"\x89PNG\r\n\x1a\n"
    pos = 8
    w = h = bit_depth = color_type = 0
    idat = bytearray()
    while pos < len(data):
        length = struct.unpack(">I", data[pos : pos + 4])[0]
        kind = data[pos + 4 : pos + 8]
        chunk = data[pos + 8 : pos + 8 + length]
        pos += 12 + length
        if kind == b"IHDR":
            w, h, bit_depth, color_type = struct.unpack(">IIBB", chunk[:10])
        elif kind == b"IDAT":
            idat.extend(chunk)
        elif kind == b"IEND":
            break
    assert bit_depth == 8 and color_type in (2, 6), f"Unsupported PNG format {bit_depth}/{color_type}"
    bpp = 4 if color_type == 6 else 3
    raw = zlib.decompress(bytes(idat))
    stride = w * bpp
    recon = bytearray(h * stride)

    def paeth(a, b, c):
        p = a + b - c
        pa, pb, pc = abs(p - a), abs(p - b), abs(p - c)
        return a if (pa <= pb and pa <= pc) else (b if pb <= pc else c)

    idx = 0
    for y in range(h):
        ftype = raw[idx]
        idx += 1
        row_start = y * stride
        for x in range(stride):
            val = raw[idx]
            idx += 1
            a = recon[row_start + x - bpp] if x >= bpp else 0
            b = recon[row_start - stride + x] if y > 0 else 0
            c = recon[row_start - stride + x - bpp] if (x >= bpp and y > 0) else 0
            if ftype == 1:
                val = (val + a) & 0xFF
            elif ftype == 2:
                val = (val + b) & 0xFF
            elif ftype == 3:
                val = (val + ((a + b) >> 1)) & 0xFF
            elif ftype == 4:
                val = (val + paeth(a, b, c)) & 0xFF
            recon[row_start + x] = val

    out = Canvas(w, h, CLEAR)
    for y in range(h):
        for x in range(w):
            p = y * stride + x * bpp
            out.put(x, y, (recon[p], recon[p + 1], recon[p + 2], recon[p + 3] if bpp == 4 else 255))
    return out


def downsample_canvas(src, tw, th):
    """Area-average downsample for crisp icons."""
    dst = Canvas(tw, th, CLEAR)
    sx_step = src.w / tw
    sy_step = src.h / th
    for dy in range(th):
        y0 = int(math.floor(dy * sy_step))
        y1 = max(y0 + 1, int(math.ceil((dy + 1) * sy_step)))
        for dx in range(tw):
            x0 = int(math.floor(dx * sx_step))
            x1 = max(x0 + 1, int(math.ceil((dx + 1) * sx_step)))
            r_sum = g_sum = b_sum = a_sum = cnt = 0
            for sy in range(y0, min(src.h, y1)):
                for sx in range(x0, min(src.w, x1)):
                    r, g, b, a = src.get(sx, sy)
                    r_sum += r * a
                    g_sum += g * a
                    b_sum += b * a
                    a_sum += a
                    cnt += 1
            if a_sum > 0:
                dst.put(dx, dy, (r_sum // a_sum, g_sum // a_sum, b_sum // a_sum, a_sum // cnt))
    return dst


_APP_ICON = None


def get_app_icon(size=18):
    global _APP_ICON
    if _APP_ICON is None:
        icon_path = os.path.join(ROOT, "core", "resources", "icon.png")
        _APP_ICON = read_png_rgba(icon_path)
    return downsample_canvas(_APP_ICON, size, size)


def draw_alpaca_mark(img, x, y, color, accent, s=1):
    size = 14 * s
    icon = get_app_icon(size)
    for py in range(size):
        for px in range(size):
            img.blend(x + px, y + py, icon.get(px, py))


# ---------------------------------------------------------------------------
# Unified Single-Window Modern (.wal) Skin Generation (Spotify / Big Bento)
# ---------------------------------------------------------------------------
SHELL_W, SHELL_H = 880, 560
SHADE_W, SHADE_H = 520, 26
SIDEBAR_W = 286
NOWBAR_H = 84

EQ_PREAMP_X = 24
EQ_BAND_X = [64 + 20 * i for i in range(10)]
EQ_LABELS = ["60", "170", "310", "600", "1K", "3K", "6K", "12K", "14K", "16K"]
EQ_SLIDER_Y, EQ_SLIDER_H = 44, 54
EQ_LEVELS = [("max", "+12", 0), ("flat", "0", (EQ_SLIDER_H - 9) // 2), ("min", "-12", EQ_SLIDER_H - 9)]

FRAMED = [
    ("vis", "MILKDROP", "black", 420, 280),
]

FRAME_MAP = {
    "frame.tl": (0, 0, 7, 22),
    "frame.t": (7, 0, 61, 22),
    "frame.tr": (68, 0, 7, 22),
    "frame.l": (75, 0, 7, 1),
    "frame.r": (83, 0, 8, 1),
    "frame.bl": (0, 22, 7, 8),
    "frame.b": (7, 22, 61, 8),
    "frame.br": (68, 22, 7, 8),
    "frame.m.panel": (91, 0, 1, 1),
    "frame.m.black": (92, 0, 1, 1),
    "frame.grip": (93, 0, 2, 3),
    "frame.resizer": (95, 0, 8, 8),
}

WASABI_MAP = {
    "wasabi.frame.layout.top.left": (0, 0, 15, 20),
    "wasabi.frame.layout.top": (15, 0, 15, 20),
    "wasabi.frame.layout.top.right": (30, 0, 15, 20),
    "wasabi.frame.layout.left": (45, 0, 5, 15),
    "wasabi.frame.layout.right": (50, 0, 5, 15),
    "wasabi.frame.layout.bottom.left": (0, 15, 15, 5),
    "wasabi.frame.layout.bottom": (15, 15, 15, 5),
    "wasabi.frame.layout.bottom.right": (30, 15, 15, 5),
    "wasabi.frame.layout.resize": (55, 0, 12, 12),
    "wasabi.titlebar.left.active": (0, 20, 10, 9),
    "wasabi.titlebar.center.active": (10, 20, 1, 9),
    "wasabi.titlebar.right.active": (11, 20, 10, 9),
    "wasabi.titlebar.left.inactive": (0, 29, 10, 9),
    "wasabi.titlebar.center.inactive": (10, 29, 1, 9),
    "wasabi.titlebar.right.inactive": (11, 29, 10, 9),
    "wasabi.frame.layout.sysmenu": (21, 20, 14, 9),
    "wasabi.frame.layout.sysmenu.pressed": (21, 29, 14, 9),
    "wasabi.frame.layout.close": (35, 20, 14, 9),
    "wasabi.frame.layout.close.pressed": (35, 29, 14, 9),
    "wasabi.scrollbar.horizontal.left": (0, 40, 17, 13),
    "wasabi.scrollbar.horizontal.left.hover": (0, 53, 17, 13),
    "wasabi.scrollbar.horizontal.left.pressed": (0, 66, 17, 13),
    "wasabi.scrollbar.horizontal.right": (17, 40, 17, 13),
    "wasabi.scrollbar.horizontal.right.hover": (17, 53, 17, 13),
    "wasabi.scrollbar.horizontal.right.pressed": (17, 66, 17, 13),
    "wasabi.scrollbar.horizontal.button": (34, 40, 41, 13),
    "wasabi.scrollbar.horizontal.button.hover": (34, 53, 41, 13),
    "wasabi.scrollbar.horizontal.button.pressed": (34, 66, 41, 13),
    "wasabi.scrollbar.vertical.left": (75, 40, 13, 17),
    "wasabi.scrollbar.vertical.left.hover": (88, 40, 13, 17),
    "wasabi.scrollbar.vertical.left.pressed": (101, 40, 13, 17),
    "wasabi.scrollbar.vertical.right": (75, 57, 13, 17),
    "wasabi.scrollbar.vertical.right.hover": (88, 57, 13, 17),
    "wasabi.scrollbar.vertical.right.pressed": (101, 57, 13, 17),
    "wasabi.scrollbar.vertical.button": (114, 40, 13, 41),
    "wasabi.scrollbar.vertical.button.hover": (127, 40, 13, 41),
    "wasabi.scrollbar.vertical.button.pressed": (140, 40, 13, 41),
    "wasabi.scrollbar.vertical.grip": (153, 40, 6, 8),
    "wasabi.scrollbar.horizontal.grip": (160, 40, 8, 6),
    "wasabi.scrollbar.vertical.background": (153, 50, 15, 10),
    "wasabi.scrollbar.vertical.background.middle": (153, 50, 15, 10),
    "wasabi.scrollbar.horizontal.background": (153, 50, 15, 10),
    "wasabi.scrollbar.horizontal.background.middle": (153, 50, 15, 10),
    "wasabi.scrollbar.vertical.background.inverted": (153, 50, 15, 10),
    "wasabi.scrollbar.horizontal.background.inverted": (153, 50, 15, 10),
    "wasabi.list.background": (80, 80, 17, 17),
    "wasabi.window.background": (100, 80, 19, 19),
    "wasabi.button.pressed.center": (49, 89, 15, 15),
}
for _prefix, _x0 in (("wasabi.button.", 0), ("wasabi.button.pressed.", 40)):
    for _name, (_x, _y, _w, _h) in (
        ("top.left", (0, 0, 9, 9)), ("top", (9, 0, 15, 9)), ("top.right", (24, 0, 9, 9)),
        ("left", (0, 9, 9, 15)), ("middle", (9, 9, 15, 15)), ("right", (24, 9, 9, 15)),
        ("bottom.left", (0, 24, 9, 9)), ("bottom", (9, 24, 15, 9)), ("bottom.right", (24, 24, 9, 9)),
    ):
        WASABI_MAP[_prefix + _name] = (_x0 + _x, 80 + _y, _w, _h)


def modern_shell_grid_png(t, s=1):
    """9-slice shell frame (100x130): top 28px titlebar, middle bg, bottom 84px Now-Playing deck."""
    img = Canvas(100 * s, 130 * s, t["bg"])
    fill_surface(img, 0, 0, 100 * s, 130 * s, t["bg"], t)
    # Top titlebar (28px)
    fill_surface(img, 0, 0, 100 * s, 28 * s, t["title"], t)
    img.fill(0, 0, 100 * s, s, t["hi"])
    img.fill(0, 27 * s, 100 * s, s, t["edge"])
    # Bottom Now-Playing bar (84px: y=46..130)
    fill_surface(img, 0, 46 * s, 100 * s, 84 * s, t["card"], t)
    img.fill(0, 46 * s, 100 * s, s, t["edge"])
    if t["style"] == "neo":
        img.fill(0, 47 * s, 100 * s, s, t["accent_dim"])
    img.fill(0, 129 * s, 100 * s, s, t["lo"])
    # Left & Right outer borders
    img.fill(0, 0, s, 130 * s, t["edge"])
    img.fill(99 * s, 0, s, 130 * s, t["edge"])
    return img


def modern_panel_card_png(t, s=1):
    """9-slice recessed card (30x30) for Media Library, EQ, Queue, Album Art."""
    img = Canvas(30 * s, 30 * s, CLEAR)
    img.aa_round_rect(0.5 * s, 0.5 * s, 29 * s, 29 * s, 6.0 * s, t["panel"], border_color=t["edge"], border_w=1.0 * s)
    return img


def _maki_pack(classes_hex, methods, variables, constants, bindings, code):
    out = bytearray(b"FG")
    out.extend(struct.pack("<Hi", 1027, 23))
    out.extend(struct.pack("<i", len(classes_hex)))
    for h in classes_hex:
        b = bytes.fromhex(h)
        d1, d2, d3 = struct.unpack(">IHH", b[:8])
        out.extend(struct.pack("<IHH", d1, d2, d3) + b[8:])
    out.extend(struct.pack("<i", len(methods)))
    for cls_idx, name in methods:
        nb = name.encode("latin1")
        out.extend(struct.pack("<HHH", cls_idx, 0, len(nb)) + nb)
    out.extend(struct.pack("<i", len(variables)))
    for type_off, is_obj, is_glob, is_sys, init_val in variables:
        u1 = init_val & 0xFFFF
        u2 = (init_val >> 16) & 0xFFFF
        out.extend(struct.pack("<BBHHHHHBB", type_off, is_obj, 0, u1, u2, 0, 0, is_glob, is_sys))
    out.extend(struct.pack("<i", len(constants)))
    for idx, s in constants:
        sb = s.encode("latin1")
        out.extend(struct.pack("<iH", idx, len(sb)) + sb)
    out.extend(struct.pack("<i", len(bindings)))
    for v, m, off in bindings:
        out.extend(struct.pack("<iii", v, m, off))
    out.extend(struct.pack("<i", len(code)))
    out.extend(code)
    return bytes(out)


def _build_tab_group_maki(tab_specs, fx_guid=None):
    """Compile a MAKI script for a tabbed group with 900ms Alt-hold keycap hints.

    tab_specs: list of (tab_btn_id, panel_id, hint_group_id, hotkey_str)
    If fx_guid is set, the last tab is treated as optional and only shown if System.getwac(fx_guid) is valid.
    """
    n = len(tab_specs)
    classes_hex = [
        "d6f50f6493fa49b793f1ba66efae3e98",  # 0: System
        "45be95e520724191935cbb5ff9f117fd",  # 1: Group
        "4ee3e199c6364bec97cd78bc9c8628b0",  # 2: GuiObject
        "698eddcd8f1e4fec9b12f944f909ff45",  # 3: Button
        "5d0c5bb67de14b1fa70f8d1659941941",  # 4: Timer
    ]
    methods = [
        (0, "onscriptloaded"),   # 0
        (0, "getscriptgroup"),   # 1
        (1, "getobject"),        # 2
        (2, "show"),             # 3
        (2, "hide"),             # 4
        (3, "onleftclick"),      # 5
        (3, "setactivated"),     # 6
        (0, "onkeydown"),        # 7
        (0, "iskeydown"),        # 8
        (4, "setdelay"),         # 9
        (4, "start"),            # 10
        (4, "stop"),             # 11
        (4, "ontimer"),          # 12
        (0, "getwac"),           # 13
        (0, "isobjectvalid"),    # 14
        (2, "isvisible"),        # 15
    ]
    variables = [
        (0, 1, 1, 1, 0),  # 0: System
        (1, 1, 0, 0, 0),  # 1: g
        (4, 1, 1, 0, 0),  # 2: Timer t
        (2, 0, 1, 0, 0),  # 3: Int fx_avail
        (2, 0, 1, 0, 0),  # 4: Int hints_shown
        (6, 0, 0, 0, 0),  # 5: String key param for onKeyDown
    ]
    v_tabs = []
    v_panels = []
    v_hints = []
    for _ in range(n):
        v_tabs.append(len(variables))
        variables.append((3, 1, 1, 0, 0))
    for _ in range(n):
        v_panels.append(len(variables))
        variables.append((1, 1, 1, 0, 0))
    for _ in range(n):
        v_hints.append(len(variables))
        variables.append((2, 1, 1, 0, 0))

    v_fx_lbl = len(variables)
    variables.append((2, 1, 1, 0, 0))

    constants = []
    c_tabs, c_panels, c_hints, c_keys = [], [], [], []
    for tid, pid, hid, hkey in tab_specs:
        for lst, s in ((c_tabs, tid), (c_panels, pid), (c_hints, hid), (c_keys, hkey)):
            idx = len(variables)
            variables.append((6, 0, 1, 0, 0))
            constants.append((idx, s))
            lst.append(idx)

    def add_str(s):
        idx = len(variables)
        variables.append((6, 0, 1, 0, 0))
        constants.append((idx, s))
        return idx

    def add_int(v):
        idx = len(variables)
        variables.append((2, 0, 1, 0, v))
        return idx

    c_alt = add_str("alt")
    c_fx_lbl = add_str("stage.tab.fx.lbl")
    c_fx_guid = add_str(fx_guid or "")
    i_0 = add_int(0)
    i_1 = add_int(1)
    i_18 = add_int(18)
    i_900 = add_int(900)
    i_80 = add_int(80)

    code = bytearray()

    def emit(op, arg=None):
        code.append(op)
        if arg is not None:
            code.extend(struct.pack("<i", arg))

    def jump_placeholder(op):
        pos = len(code)
        emit(op, 0)
        return pos

    def patch(pos):
        struct.pack_into("<i", code, pos + 1, len(code) - (pos + 5))

    def emit_find(dst, str_idx):
        emit(0x01, dst)
        emit(0x01, 1)
        emit(0x01, str_idx)
        emit(0x18, 2)
        emit(0x30)
        emit(0x02)

    def emit_switch(active_idx):
        for i in range(n):
            emit(0x01, v_panels[i])
            emit(0x18, 3 if i == active_idx else 4)
        for i in range(n):
            emit(0x01, v_tabs[i])
            emit(0x01, i_1 if i == active_idx else i_0)
            emit(0x18, 6)

    def emit_show_hints(show):
        for i in range(n):
            if show and fx_guid and i == n - 1:
                emit(0x01, 3)  # fx_avail
                jp = jump_placeholder(0x10)
                emit(0x01, v_hints[i])
                emit(0x18, 3)
                patch(jp)
            else:
                emit(0x01, v_hints[i])
                emit(0x18, 3 if show else 4)
        emit(0x01, 4)
        emit(0x01, i_1 if show else i_0)
        emit(0x30)
        emit(0x02)

    bindings = []

    # System.onScriptLoaded
    bindings.append((0, 0, len(code)))
    emit(0x28)
    emit(0x01, 1)
    emit(0x01, 0)
    emit(0x18, 1)  # getscriptgroup
    emit(0x30)
    emit(0x02)
    emit(0x01, 2)
    emit(0x60, 4)  # new Timer
    emit(0x30)
    emit(0x02)
    for i in range(n):
        emit_find(v_tabs[i], c_tabs[i])
        emit_find(v_panels[i], c_panels[i])
        emit_find(v_hints[i], c_hints[i])
    if fx_guid:
        emit_find(v_fx_lbl, c_fx_lbl)
        emit(0x01, 0)  # receiver for isobjectvalid
        emit(0x01, 0)  # receiver for getwac
        emit(0x01, c_fx_guid)
        emit(0x18, 13)  # getwac
        emit(0x18, 14)  # isobjectvalid
        jp = jump_placeholder(0x10)
        emit(0x01, 3)
        emit(0x01, i_1)
        emit(0x30)
        emit(0x02)
        emit(0x01, v_tabs[n - 1])
        emit(0x18, 3)
        emit(0x01, v_fx_lbl)
        emit(0x18, 3)
        patch(jp)
    emit_switch(0)
    emit(0x21)

    # Tab clicks
    for i in range(n):
        bindings.append((v_tabs[i], 5, len(code)))
        emit(0x28)
        emit_switch(i)
        emit(0x21)

    # System.onKeyDown(key)
    bindings.append((0, 7, len(code)))
    emit(0x03, 5)  # POP_TO key
    emit(0x28)
    # if key == "alt": if !hints_shown -> setdelay(900), start()
    emit(0x01, 5)
    emit(0x01, c_alt)
    emit(0x08)  # EQ
    j_not_alt = jump_placeholder(0x10)
    emit(0x01, 4)  # hints_shown
    j_already = jump_placeholder(0x11)  # JUMP_IF
    emit(0x01, 2)
    emit(0x01, i_900)
    emit(0x18, 9)   # setdelay(900)
    emit(0x01, 2)
    emit(0x18, 10)  # start()
    patch(j_already)
    emit(0x21)
    patch(j_not_alt)

    # if System.isKeyDown(18): check hotkeys
    emit(0x01, 0)
    emit(0x01, i_18)
    emit(0x18, 8)
    j_no_mod = jump_placeholder(0x10)
    for i in range(n):
        emit(0x01, 5)
        emit(0x01, c_keys[i])
        emit(0x08)
        j_next = jump_placeholder(0x10)
        if fx_guid and i == n - 1:
            emit(0x01, 3)
            j_no_fx = jump_placeholder(0x10)
            emit_switch(i)
            patch(j_no_fx)
        else:
            emit_switch(i)
        emit(0x21)
        patch(j_next)
    patch(j_no_mod)
    emit(0x21)

    # Timer.onTimer
    bindings.append((2, 12, len(code)))
    emit(0x28)
    emit(0x01, 0)
    emit(0x01, i_18)
    emit(0x18, 8)  # isKeyDown(18)
    j_rel = jump_placeholder(0x10)
    # Alt still held -> show hints if not shown, poll at 80ms
    emit(0x01, 4)
    j_vis = jump_placeholder(0x11)
    emit_show_hints(True)
    emit(0x01, 2)
    emit(0x01, i_80)
    emit(0x18, 9)
    patch(j_vis)
    emit(0x21)
    patch(j_rel)
    # Alt released -> hide hints, stop timer
    emit(0x01, 2)
    emit(0x18, 11)  # stop()
    emit(0x01, 4)
    j_hid = jump_placeholder(0x10)
    emit_show_hints(False)
    patch(j_hid)
    emit(0x21)

    return _maki_pack(classes_hex, methods, variables, constants, bindings, code)


def build_panel_tabs_maki():
    return _build_tab_group_maki([
        ("tab.eq", "panel.eq", "hint.eq", "alt+q"),
        ("tab.vis", "panel.vis", "hint.vis", "alt+v"),
        ("tab.video", "panel.video", "hint.video", "alt+d"),
        ("tab.info", "panel.info", "hint.info", "alt+i"),
    ])


def build_stage_tabs_maki():
    return _build_tab_group_maki([
        ("stage.tab.lib", "stage.lib", "hint.lib", "alt+l"),
        ("stage.tab.vis", "stage.vis", "hint.vis.st", "alt+m"),
        ("stage.tab.fx", "stage.fx", "hint.fx", "alt+e"),
    ], fx_guid="{A1B2C3D4-0001-4000-8000-414C50414341}")


def modern_keycap_png(t, s=1):
    w, h = 14 * s, 12 * s
    img = Canvas(w, h, CLEAR)
    img.aa_round_rect(0.5 * s, 0.5 * s, w - s, h - s, 2.5 * s, t["accent_dark"], border_color=t["accent_hi"], border_w=1.0 * s)
    return img


def modern_split_v_bg(t, s=1):
    img = Canvas(6 * s, 8 * s, t["bg"])
    fill_surface(img, 0, 0, 6 * s, 8 * s, t["bg"], t)
    return img


def modern_split_v_grip(t, s=1):
    img = Canvas(6 * s, 24 * s, CLEAR)
    for r in range(5):
        img.aa_circle(3.0 * s, (4 + r * 4) * s, 1.0 * s, t["ink_faint"])
    return img


def modern_split_h_bg(t, s=1):
    img = Canvas(8 * s, 6 * s, t["bg"])
    fill_surface(img, 0, 0, 8 * s, 6 * s, t["bg"], t)
    return img


def modern_split_h_grip(t, s=1):
    img = Canvas(24 * s, 6 * s, CLEAR)
    for c in range(5):
        img.aa_circle((4 + c * 4) * s, 3.0 * s, 1.0 * s, t["ink_faint"])
    return img


def modern_side_panel_bg(t, s=1):
    """276x146 Multi-Content top-right card with 24px tab header."""
    w, h = 276 * s, 146 * s
    img = Canvas(w, h, t["panel"])
    img.aa_round_rect(0.5 * s, 0.5 * s, w - s, h - s, 6.0 * s, t["panel"], border_color=t["edge"], border_w=1.0 * s)
    img.fill(s, 23 * s, w - 2 * s, s, t["edge"])
    return img


def modern_eq_panel_bg(t, s=1):
    """276x122 EQ panel background inside panel.eq (labels rendered as TrueType <text>)."""
    w, h = 276 * s, 122 * s
    img = Canvas(w, h, CLEAR)
    # EQ curve well
    img.aa_round_rect(8 * s, 22 * s, 194 * s, 16 * s, 4.0 * s, mix(t["panel"], t["lo"], 0.6), border_color=t["edge"], border_w=1.0 * s)
    # Slider tracks
    for x in [EQ_PREAMP_X] + EQ_BAND_X:
        cx = x + 6
        img.aa_round_rect((cx - 1.5) * s, (EQ_SLIDER_Y + 2) * s, 3 * s, (EQ_SLIDER_H - 4) * s, 1.5 * s, mix(t["panel"], t["lo"], 0.7))
        img.fill((x + 1) * s, (EQ_SLIDER_Y + EQ_SLIDER_H // 2) * s, 2 * s, s, t["ink_faint"])
        img.fill((x + 9) * s, (EQ_SLIDER_Y + EQ_SLIDER_H // 2) * s, 2 * s, s, t["ink_faint"])
    return img


def modern_brand_badge(t, s=1):
    return get_app_icon(18 * s)


def modern_seek_track(t, s=1):
    img = Canvas(12 * s, 6 * s, CLEAR)
    img.fill(0, 1 * s, 12 * s, 4 * s, t["panel"])
    img.fill(0, 0, 12 * s, s, t["edge"])
    img.fill(0, 5 * s, 12 * s, s, t["hi"])
    return img


def modern_shade_bg(t, s=1):
    img = Canvas(SHADE_W * s, SHADE_H * s, t["title"])
    fill_surface(img, 0, 0, SHADE_W * s, SHADE_H * s, t["title"], t)
    img.fill(0, 0, SHADE_W * s, s, t["hi"])
    img.fill(0, 0, s, SHADE_H * s, t["hi"])
    img.fill(0, (SHADE_H - 1) * s, SHADE_W * s, s, t["edge"])
    img.fill((SHADE_W - 1) * s, 0, s, SHADE_H * s, t["edge"])
    draw_alpaca_mark(img, 8 * s, 7 * s, t["ink"], t["accent"], s=s)
    img.aa_round_rect(144 * s, 4 * s, 250 * s, 18 * s, 5 * s, t["panel"], border_color=t["edge"], border_w=1.0 * s)
    img.aa_round_rect(400 * s, 4 * s, 68 * s, 18 * s, 5 * s, t["panel"], border_color=t["edge"], border_w=1.0 * s)
    return img


def modern_button(t, kind, w, h, state="normal", s=1):
    img = Canvas(w * s, h * s, CLEAR)
    if state == "down":
        fill, border, ic = t["btn_down"], t["accent"], t["accent_hi"]
    elif state == "active":
        fill, border, ic = t["accent_dark"], t["accent"], t["accent_hi"]
    else:
        fill, border, ic = t["btn"], t["edge"], t["ink"]
    r = min(6.0, h * 0.35) * s
    img.aa_round_rect(0.5 * s, 0.5 * s, (w - 1) * s, (h - 1) * s, r, fill, border_color=border, border_w=1.0 * s)
    if state == "normal" and t["style"] == "hifi":
        img.fill(3 * s, 1 * s, (w - 6) * s, s, t["hi"])
    draw_aa_icon(img, kind, w * 0.5 * s, h * 0.5 * s, ic, size=min(w, h) * 0.46 * s)
    return img


def modern_play_button(t, w, h, down=False, s=1):
    img = Canvas(w * s, h * s, CLEAR)
    fill = t["accent_hi"] if down else t["accent"]
    border = t["accent_2"] if down else t["accent_hi"]
    img.aa_round_rect(0.5 * s, 0.5 * s, (w - 1) * s, (h - 1) * s, h * 0.48 * s, fill, border_color=border, border_w=1.0 * s)
    draw_aa_icon(img, "play", (w * 0.5 + 1.0) * s, h * 0.5 * s, t["lo"], size=h * 0.45 * s)
    return img


def modern_pill_blank(t, w, h, state="normal", s=1):
    img = Canvas(w * s, h * s, CLEAR)
    if state == "lit":
        fill, border = t["accent_dark"], t["accent"]
    elif state == "down":
        fill, border = t["btn_down"], t["accent"]
    else:
        fill, border = t["btn"], t["edge"]
    img.aa_round_rect(0.5 * s, 0.5 * s, (w - 1) * s, (h - 1) * s, 4.0 * s, fill, border_color=border, border_w=1.0 * s)
    return img


def modern_led_blank(t, w, h, state="off", s=1):
    img = Canvas(w * s, h * s, CLEAR)
    if state == "lit":
        fill, border, led = t["accent_dark"], t["accent"], t["accent_hi"]
    elif state == "down":
        fill, border, led = t["btn_down"], t["edge"], t["accent_dim"]
    else:
        fill, border, led = t["btn"], t["edge"], t["ink_faint"]
    img.aa_round_rect(0.5 * s, 0.5 * s, (w - 1) * s, (h - 1) * s, 3.5 * s, fill, border_color=border, border_w=1.0 * s)
    img.aa_circle(5.5 * s, h * 0.5 * s, 1.8 * s, led)
    return img


def modern_thumb(t, w, h, down=False, s=1):
    img = Canvas(w * s, h * s, CLEAR)
    fill = t["ink"] if down else t["accent"]
    border = t["accent_hi"] if down else t["accent_2"]
    img.aa_round_rect(0.5 * s, 0.5 * s, (w - 1) * s, (h - 1) * s, min(w, h) * 0.45 * s, fill, border_color=border, border_w=1.0 * s)
    return img


def modern_eq_level_blank(t, down=False, s=1):
    img = Canvas(20 * s, 10 * s, CLEAR)
    if down:
        img.aa_round_rect(0.5 * s, 0.5 * s, 19 * s, 9 * s, 2.5 * s, t["btn_down"], border_color=t["accent"], border_w=1.0 * s)
    return img


def modern_frame_png(t):
    img = Canvas(103, 30, CLEAR)
    img.fill(0, 0, 75, 22, t["bg"])
    img.hline(0, 0, 75, t["hi"])
    img.fill(0, 1, 75, 19, t["title"])
    img.hline(0, 20, 75, t["edge"])
    img.vline(0, 0, 22, t["edge"])
    img.vline(74, 0, 22, t["edge"])
    img.hline(7, 21, 61, t["lo"])
    img.put(67, 21, t["hi"])
    img.fill(75, 0, 16, 1, t["bg"])
    img.put(75, 0, t["edge"])
    img.put(82, 0, t["lo"])
    img.put(83, 0, t["hi"])
    img.put(90, 0, t["edge"])
    img.fill(0, 22, 75, 8, t["bg"])
    img.hline(7, 22, 61, t["hi"])
    img.vline(0, 22, 7, t["edge"])
    img.vline(74, 22, 8, t["edge"])
    img.hline(0, 29, 75, t["lo"])
    img.put(91, 0, t["panel"])
    img.put(92, 0, (0, 0, 0))
    img.put(93, 0, t["accent_dim"])
    img.put(94, 2, t["accent_dim"])
    img.fill(95, 0, 8, 8, t["bg"])
    img.put(95, 0, t["hi"])
    img.vline(102, 0, 8, t["edge"])
    img.hline(95, 7, 8, t["lo"])
    for r, c in ((6, 6), (6, 4), (4, 6), (6, 2), (4, 4), (2, 6)):
        img.put(95 + c, r - 1, t["ink_faint"])
    return img


def modern_titles_png(t):
    img = Canvas(max(text_width(title) for _, title, _, _, _ in FRAMED), 5 * len(FRAMED), CLEAR)
    for i, (_, title, _, _, _) in enumerate(FRAMED):
        draw_pixel_text(img, 0, 5 * i, title, t["accent_hi"])
    return img


def modern_wasabi_png(t):
    img = Canvas(170, 115, CLEAR)
    for x in (0, 15, 30):
        img.fill(x, 0, 15, 14, t["title"])
        img.hline(x, 0, 15, t["hi"])
        img.hline(x, 14, 15, t["edge"])
        img.fill(x, 15, 15, 5, t["bg"])
    img.vline(0, 0, 14, t["edge"])
    img.vline(44, 0, 15, t["edge"])
    img.fill(45, 0, 10, 15, t["bg"])
    img.vline(45, 0, 15, t["edge"])
    img.vline(49, 0, 15, t["lo"])
    img.vline(50, 0, 15, t["hi"])
    img.vline(54, 0, 15, t["edge"])
    img.hline(5, 15, 36, t["hi"])
    img.vline(0, 15, 5, t["edge"])
    img.vline(44, 15, 5, t["edge"])
    img.hline(0, 19, 45, t["lo"])
    img.put(4, 15, t["lo"])
    for r in range(12):
        for c in range(12):
            if r + c >= 11 and (r + c) % 3 == 0 and r % 3 == 2:
                img.put(55 + c, r, t["ink_faint"])
    for y, line in ((20, t["accent_dim"]), (29, t["ink_faint"])):
        img.fill(0, y, 21, 9, CLEAR)
        img.hline(1, y + 3, 20, line)
        img.hline(1, y + 5, 20, line)
    for y, down in ((20, False), (29, True)):
        for x, kind in ((21, "menu"), (35, "close")):
            img.aa_round_rect(x, y, 14, 9, 2.0, t["accent_dark"] if down else t["btn_hi"])
            draw_aa_icon(img, kind, x + 7, y + 4.5, t["accent_hi"] if down else t["ink"], size=6.0)
    faces = (
        (t["btn"], t["hi"], t["lo"], t["ink"]),
        (t["btn_hi"], t["hi"], t["lo"], t["ink"]),
        (t["btn_down"], t["lo"], t["hi"], t["accent"]),
    )
    for i, (face, hi, lo, mark) in enumerate(faces):
        y = 40 + 13 * i
        for x, w, kind in ((0, 17, "left"), (17, 17, "right"), (34, 41, None)):
            img.raised(x, y, w, 13, face, hi, lo)
            if kind:
                draw_aa_icon(img, kind, x + 8.5, y + 6.5, mark, size=6.0)
        x = 75 + 13 * i
        for y2, kind in ((40, "up"), (57, "down")):
            img.raised(x, y2, 13, 17, face, hi, lo)
            draw_aa_icon(img, kind, x + 6.5, y2 + 8.5, mark, size=6.0)
        img.aa_round_rect(114 + 13 * i + 2, 41, 9, 39, 3.0, face, border_color=t["edge"], border_w=1.0)
    for r in (1, 4, 7):
        img.hline(153, 40 + r, 6, t["ink_faint"])
    for c in (1, 4, 7):
        img.vline(160 + c, 40, 6, t["ink_dim"])
    img.fill(153, 50, 15, 10, t["panel"])
    for x, face, hi, lo in ((0, t["btn"], t["hi"], t["lo"]), (40, t["btn_down"], t["lo"], t["hi"])):
        img.fill(x, 80, 33, 33, face)
        img.edges(x, 80, 33, 33, hi, lo)
    img.fill(80, 80, 17, 17, t["panel"])
    img.fill(100, 80, 19, 19, t["lo"])
    img.fill(101, 81, 17, 17, t["bg"])
    return img


def modern_title_font_png(t):
    img = Canvas(155, 33, CLEAR)
    rows = [
        "ABCDEFGHIJKLMNOPQRSTUVWXYZ\"@",
        "0123456789….:()-'!_+\\/[]^&%,=$#",
        "ÅÖÄ?*",
    ]
    for r, chars in enumerate(rows):
        for i, c in enumerate(chars):
            rows_bits = FONT_5X6.get(c, FONT_5X6[" "])
            for ry, bits in enumerate(rows_bits):
                for rx in range(5):
                    if bits & (16 >> rx):
                        img.put(i * 5 + rx, r * 11 + 3 + ry, t["accent_hi"])
    return img


def modern_skin_xml(t):
    gammas = "\n".join(
        f'  <gammaset id="{gid}">\n    <gammagroup id="accent" value="{gval}"/>\n  </gammaset>'
        for gid, gval in t["gammasets"]
    )
    wasabi_elems = [
        '    <bitmapfont id="studio.component.title" file="img/title-font.png" charwidth="5" charheight="11" hspacing="0" vspacing="0"/>'
    ]
    for id_, (x, y, w, h) in WASABI_MAP.items():
        wasabi_elems.append(f'    <bitmap id="{id_}" file="img/wasabi.png" x="{x}" y="{y}" w="{w}" h="{h}"/>')

    frame_elems = [
        f'    <bitmap id="{id_}" file="img/frame.png" x="{x}" y="{y}" w="{w}" h="{h}"/>'
        for id_, (x, y, w, h) in FRAME_MAP.items()
    ]
    groups = []
    framed_layouts = {}
    for i, (prefix, title, well, w, h) in enumerate(FRAMED):
        tw = text_width(title)
        left = (tw + 1) // 2
        right = tw - left
        frame_elems.append(f'    <bitmap id="{prefix}.title.l" file="img/titles.png" x="0" y="{5 * i}" w="{left}" h="5"/>')
        frame_elems.append(f'    <bitmap id="{prefix}.title.r" file="img/titles.png" x="{left}" y="{5 * i}" w="{right}" h="5"/>')
        groups.append(
            f'  <groupdef id="{prefix}.title.left">\n'
            f'    <layer id="{prefix}.grip.left" x="21" y="9" w="-{21 + left + 6}" relatw="1" h="3" image="frame.grip" tile="1"/>\n'
            f'    <layer id="{prefix}.title.l" x="-{left}" relatx="1" y="8" image="{prefix}.title.l"/>\n'
            f'  </groupdef>\n'
            f'  <groupdef id="{prefix}.title.right">\n'
            f'    <layer id="{prefix}.title.r" x="0" y="8" image="{prefix}.title.r"/>\n'
            f'    <layer id="{prefix}.grip.right" x="{right + 6}" y="9" w="-{right + 6 + 47}" relatw="1" h="3" image="frame.grip" tile="1"/>\n'
            f'  </groupdef>'
        )
        framed_layouts[prefix] = (
            f'    <layout id="normal" background="frame.m.{well}" w="{w}" h="{h}" minimum_w="260" minimum_h="160">\n'
            f'      <grid id="{prefix}.frame" x="0" y="0" w="0" h="0" relatw="1" relath="1"\n'
            f'        topleft="frame.tl" top="frame.t" topright="frame.tr" left="frame.l" middle="frame.m.{well}"\n'
            f'        right="frame.r" bottomleft="frame.bl" bottom="frame.b" bottomright="frame.br"/>\n'
            f'      <group id="{prefix}.title.left" x="0" y="0" w="50" relatw="%" h="20"/>\n'
            f'      <group id="{prefix}.title.right" x="50" relatx="%" y="0" w="50" relatw="%" h="20"/>\n'
            f'      <layer id="{prefix}.titlebar" x="0" y="0" w="-24" relatw="1" h="20" move="1"/>\n'
            f'      <button id="{prefix}.close" action="CLOSE" x="-18" relatx="1" y="4" image="close" downImage="close.down" tooltip="Close"/>\n'
            f'{{CONTENT}}\n'
            f'      <layer id="{prefix}.resize" x="-8" relatx="1" y="-8" relaty="1" image="frame.resizer" resize="bottomright"/>\n'
            f'    </layout>'
        )

    eq_level_xml = "\n".join(
        f'    <button id="eq.{name}" x="38" y="{EQ_SLIDER_Y + yoff}" image="eq.{name}" downImage="eq.{name}.down"/>\n'
        f'    <text id="eq.{name}.lbl" text="{lbl}" x="38" y="{EQ_SLIDER_Y + yoff - 1}" w="20" h="11" fontsize="9" color="{rgb_str(t["ink_dim"])}" align="center" ghost="1"/>'
        for name, lbl, yoff in EQ_LEVELS
    )
    eq_bands_xml = "\n".join(
        f'    <slider id="eq.{i + 1}" action="EQ_BAND" param="{i + 1}" x="{x}" y="{EQ_SLIDER_Y}" w="12" h="{EQ_SLIDER_H}" orientation="vertical" thumb="eq.thumb" downThumb="eq.thumb.down" tooltip="{lbl} Hz"/>\n'
        f'    <text id="eq.{i + 1}.lbl" text="{lbl}" x="{x - 4}" y="101" w="20" h="12" fontsize="9" color="{rgb_str(t["ink_dim"])}" align="center" ghost="1"/>'
        for i, (x, lbl) in enumerate(zip(EQ_BAND_X, EQ_LABELS))
    )

    vis_layout = framed_layouts["vis"].replace(
        "{CONTENT}",
        '      <component id="vis.holder" x="8" y="24" w="-16" h="-32" relatw="1" relath="1" noshowcmdbar="1" autoopen="1" autoclose="1" param="guid:{0000000A-000C-0010-FF7B-01014263450C}"/>',
    )

    return f"""<?xml version="1.0" encoding="UTF-8"?>
<WinampAbstractionLayer version="1.35">
  <skininfo>
    <version>1.0</version>
    <name>{t["name"]}</name>
    <comment>Alpaca unified modern skin</comment>
    <author>Alpaca</author>
  </skininfo>

{gammas}

  <elements>
    <bitmap id="shell.tl" file="img/shell-grid.png" x="0" y="0" w="12" h="28"/>
    <bitmap id="shell.t"  file="img/shell-grid.png" x="12" y="0" w="76" h="28"/>
    <bitmap id="shell.tr" file="img/shell-grid.png" x="88" y="0" w="12" h="28"/>
    <bitmap id="shell.l"  file="img/shell-grid.png" x="0" y="28" w="12" h="18"/>
    <bitmap id="shell.m"  file="img/shell-grid.png" x="12" y="28" w="76" h="18"/>
    <bitmap id="shell.r"  file="img/shell-grid.png" x="88" y="28" w="12" h="18"/>
    <bitmap id="shell.bl" file="img/shell-grid.png" x="0" y="46" w="12" h="84"/>
    <bitmap id="shell.b"  file="img/shell-grid.png" x="12" y="46" w="76" h="84"/>
    <bitmap id="shell.br" file="img/shell-grid.png" x="88" y="46" w="12" h="84"/>

    <bitmap id="card.tl" file="img/card.png" x="0" y="0" w="8" h="8"/>
    <bitmap id="card.t"  file="img/card.png" x="8" y="0" w="14" h="8"/>
    <bitmap id="card.tr" file="img/card.png" x="22" y="0" w="8" h="8"/>
    <bitmap id="card.l"  file="img/card.png" x="0" y="8" w="8" h="14"/>
    <bitmap id="card.m"  file="img/card.png" x="8" y="8" w="14" h="14"/>
    <bitmap id="card.r"  file="img/card.png" x="22" y="8" w="8" h="14"/>
    <bitmap id="card.bl" file="img/card.png" x="0" y="22" w="8" h="8"/>
    <bitmap id="card.b"  file="img/card.png" x="8" y="22" w="14" h="8"/>
    <bitmap id="card.br" file="img/card.png" x="22" y="22" w="8" h="8"/>

    <bitmap id="brand.badge" file="img/brand-badge.png"/>
    <bitmap id="seek.track" file="img/seek-track.png"/>
    <bitmap id="shade.bg" file="img/shade-bg.png"/>
    <bitmap id="side.panel.bg" file="img/side-panel-bg.png"/>
    <bitmap id="tab.btn" file="img/tab.png"/>
    <bitmap id="tab.btn.down" file="img/tab-down.png"/>
    <bitmap id="tab.btn.lit" file="img/tab-lit.png" gammagroup="accent"/>
    <bitmap id="stage.tab.btn" file="img/stage-tab.png"/>
    <bitmap id="stage.tab.btn.down" file="img/stage-tab-down.png"/>
    <bitmap id="stage.tab.btn.lit" file="img/stage-tab-lit.png" gammagroup="accent"/>
    <bitmap id="split.v.bg" file="img/split-v-bg.png"/>
    <bitmap id="split.v.grip" file="img/split-v-grip.png"/>
    <bitmap id="split.h.bg" file="img/split-h-bg.png"/>
    <bitmap id="split.h.grip" file="img/split-h-grip.png"/>
    <bitmap id="keycap.bg" file="img/keycap.png" gammagroup="accent"/>
    <bitmap id="eq.panel.bg" file="img/eq-panel-bg.png"/>
    <bitmap id="close" file="img/close.png"/>
    <bitmap id="close.down" file="img/close-down.png"/>
    <bitmap id="prefs.btn" file="img/prefs-btn.png"/>
    <bitmap id="prefs.btn.down" file="img/prefs-btn-down.png"/>
    <bitmap id="shade.btn" file="img/shade-btn.png"/>
    <bitmap id="shade.btn.down" file="img/shade-btn-down.png"/>
    <bitmap id="unshade.btn" file="img/unshade-btn.png"/>
    <bitmap id="unshade.btn.down" file="img/unshade-btn-down.png"/>
    <bitmap id="prev" file="img/prev.png"/>
    <bitmap id="prev.down" file="img/prev-down.png"/>
    <bitmap id="play" file="img/play.png" gammagroup="accent"/>
    <bitmap id="play.down" file="img/play-down.png" gammagroup="accent"/>
    <bitmap id="pause" file="img/pause.png"/>
    <bitmap id="pause.down" file="img/pause-down.png"/>
    <bitmap id="stop" file="img/stop.png"/>
    <bitmap id="stop.down" file="img/stop-down.png"/>
    <bitmap id="next" file="img/next.png"/>
    <bitmap id="next.down" file="img/next-down.png"/>
    <bitmap id="mini.prev" file="img/mini-prev.png"/>
    <bitmap id="mini.prev.down" file="img/mini-prev-down.png"/>
    <bitmap id="mini.play" file="img/mini-play.png"/>
    <bitmap id="mini.play.down" file="img/mini-play-down.png"/>
    <bitmap id="mini.pause" file="img/mini-pause.png"/>
    <bitmap id="mini.pause.down" file="img/mini-pause-down.png"/>
    <bitmap id="mini.stop" file="img/mini-stop.png"/>
    <bitmap id="mini.stop.down" file="img/mini-stop-down.png"/>
    <bitmap id="mini.next" file="img/mini-next.png"/>
    <bitmap id="mini.next.down" file="img/mini-next-down.png"/>
    <bitmap id="shuffle" file="img/shuffle.png"/>
    <bitmap id="shuffle.down" file="img/shuffle-down.png"/>
    <bitmap id="shuffle.lit" file="img/shuffle-lit.png" gammagroup="accent"/>
    <bitmap id="repeat" file="img/repeat.png"/>
    <bitmap id="repeat.down" file="img/repeat-down.png"/>
    <bitmap id="repeat.lit" file="img/repeat-lit.png" gammagroup="accent"/>
    <bitmap id="vis" file="img/vis.png"/>
    <bitmap id="vis.down" file="img/vis-down.png"/>
    <bitmap id="seek.thumb" file="img/seek-thumb.png" gammagroup="accent"/>
    <bitmap id="seek.thumb.down" file="img/seek-thumb-down.png"/>
    <bitmap id="volume.thumb" file="img/volume-thumb.png" gammagroup="accent"/>
    <bitmap id="volume.thumb.down" file="img/volume-thumb-down.png"/>
    <bitmap id="balance.thumb" file="img/balance-thumb.png" gammagroup="accent"/>
    <bitmap id="balance.thumb.down" file="img/balance-thumb-down.png"/>
    <bitmap id="eq.thumb" file="img/eq-thumb.png" gammagroup="accent"/>
    <bitmap id="eq.thumb.down" file="img/eq-thumb-down.png"/>
    <bitmap id="eq.on" file="img/eq-on.png"/>
    <bitmap id="eq.on.lit" file="img/eq-on-lit.png" gammagroup="accent"/>
    <bitmap id="eq.on.down" file="img/eq-on-down.png"/>
    <bitmap id="eq.auto" file="img/eq-auto.png"/>
    <bitmap id="eq.auto.lit" file="img/eq-auto-lit.png" gammagroup="accent"/>
    <bitmap id="eq.auto.down" file="img/eq-auto-down.png"/>
    <bitmap id="eq.presets" file="img/eq-presets.png"/>
    <bitmap id="eq.presets.down" file="img/eq-presets-down.png"/>
    <bitmap id="eq.max" file="img/eq-max.png"/>
    <bitmap id="eq.max.down" file="img/eq-max-down.png"/>
    <bitmap id="eq.flat" file="img/eq-flat.png"/>
    <bitmap id="eq.flat.down" file="img/eq-flat-down.png"/>
    <bitmap id="eq.min" file="img/eq-min.png"/>
    <bitmap id="eq.min.down" file="img/eq-min-down.png"/>
{chr(10).join(wasabi_elems)}
{chr(10).join(frame_elems)}
    <color id="wasabi.window.background" value="{rgb_str(t['panel'])}"/>
    <color id="wasabi.border.sunken" value="{rgb_str(t['edge'])}"/>
    <color id="wasabi.scrollbar.background" value="{rgb_str(t['lo'])}"/>
    <color id="wasabi.list.text" value="{rgb_str(t['ink'])}"/>
    <color id="wasabi.list.text.selected" value="{rgb_str(t['ink'])}"/>
    <color id="wasabi.list.text.selected.background" value="{rgb_str(t['accent_dim'])}" gammagroup="accent"/>
    <color id="wasabi.list.text.current" value="{rgb_str(t['accent_hi'])}" gammagroup="accent"/>
    <color id="wasabi.list.column.background" value="{rgb_str(t['btn'])}"/>
    <color id="wasabi.list.column.text" value="{rgb_str(t['ink_dim'])}"/>
    <color id="pledit.text" value="{rgb_str(t['ink'])}"/>
    <color id="pledit.text.current" value="{rgb_str(t['accent_hi'])}" gammagroup="accent"/>
    <color id="pledit.normalbg" value="{rgb_str(t['panel'])}"/>
    <color id="pledit.selectedbg" value="{rgb_str(t['accent_dim'])}" gammagroup="accent"/>
    <color id="pledit.mbBg" value="{rgb_str(t['panel'])}"/>
    <color id="pledit.mbFg" value="{rgb_str(t['ink'])}"/>
  </elements>

{chr(10).join(groups)}

  <groupdef id="stage.lib" w="0" relatw="1" h="0" relath="1">
    <component id="ml.list" x="0" y="0" w="0" h="0" relatw="1" relath="1"
      noshowcmdbar="1" autoopen="1" autoclose="1" param="guid:{{6B0EDF80-C9A5-11D3-9F26-00C04F39FFC6}}"/>
  </groupdef>

  <groupdef id="stage.vis" w="0" relatw="1" h="0" relath="1">
    <component id="stage.vis.comp" x="0" y="0" w="0" h="0" relatw="1" relath="1"
      noshowcmdbar="1" autoopen="1" autoclose="1" param="guid:{{0000000A-000C-0010-FF7B-01014263450C}}"/>
  </groupdef>

  <groupdef id="stage.fx" w="0" relatw="1" h="0" relath="1">
    <component id="stage.fx.comp" x="0" y="0" w="0" h="0" relatw="1" relath="1"
      noshowcmdbar="1" autoopen="1" autoclose="1" param="guid:{{A1B2C3D4-0001-4000-8000-414C50414341}}"/>
  </groupdef>

  <groupdef id="hint.lib" w="14" h="12" background="keycap.bg">
    <text id="hint.lib.t" text="L" x="-1" y="-1" w="14" h="13" fontsize="9" bold="1" color="{rgb_str(t['accent_hi'])}" align="center" ghost="1"/>
  </groupdef>
  <groupdef id="hint.vis.st" w="14" h="12" background="keycap.bg">
    <text id="hint.vis.st.t" text="M" x="-1" y="-1" w="14" h="13" fontsize="9" bold="1" color="{rgb_str(t['accent_hi'])}" align="center" ghost="1"/>
  </groupdef>
  <groupdef id="hint.fx" w="14" h="12" background="keycap.bg">
    <text id="hint.fx.t" text="E" x="-1" y="-1" w="14" h="13" fontsize="9" bold="1" color="{rgb_str(t['accent_hi'])}" align="center" ghost="1"/>
  </groupdef>
  <groupdef id="hint.eq" w="14" h="12" background="keycap.bg">
    <text id="hint.eq.t" text="Q" x="-1" y="-1" w="14" h="13" fontsize="9" bold="1" color="{rgb_str(t['accent_hi'])}" align="center" ghost="1"/>
  </groupdef>
  <groupdef id="hint.vis" w="14" h="12" background="keycap.bg">
    <text id="hint.vis.t" text="V" x="-1" y="-1" w="14" h="13" fontsize="9" bold="1" color="{rgb_str(t['accent_hi'])}" align="center" ghost="1"/>
  </groupdef>
  <groupdef id="hint.video" w="14" h="12" background="keycap.bg">
    <text id="hint.video.t" text="D" x="-1" y="-1" w="14" h="13" fontsize="9" bold="1" color="{rgb_str(t['accent_hi'])}" align="center" ghost="1"/>
  </groupdef>
  <groupdef id="hint.info" w="14" h="12" background="keycap.bg">
    <text id="hint.info.t" text="I" x="-1" y="-1" w="14" h="13" fontsize="9" bold="1" color="{rgb_str(t['accent_hi'])}" align="center" ghost="1"/>
  </groupdef>

  <groupdef id="main.stage">
    <grid id="ml.card" x="0" y="0" w="0" h="0" relatw="1" relath="1"
      topleft="card.tl" top="card.t" topright="card.tr" left="card.l" middle="card.m"
      right="card.r" bottomleft="card.bl" bottom="card.b" bottomright="card.br"/>
    <button id="stage.tab.lib" x="8" y="6" image="stage.tab.btn" downImage="stage.tab.btn.down" activeImage="stage.tab.btn.lit" tooltip="Media Library (Alt+L)"/>
    <text id="stage.tab.lib.lbl" text="LIBRARY" x="8" y="8" w="96" h="14" fontsize="9" bold="1" color="{rgb_str(t['ink'])}" align="center" ghost="1"/>
    <group id="hint.lib" x="85" y="9" w="14" h="12" visible="0"/>
    <button id="stage.tab.vis" x="108" y="6" image="stage.tab.btn" downImage="stage.tab.btn.down" activeImage="stage.tab.btn.lit" tooltip="Milkdrop Visualizer (Alt+M)"/>
    <text id="stage.tab.vis.lbl" text="MILKDROP" x="108" y="8" w="96" h="14" fontsize="9" bold="1" color="{rgb_str(t['ink'])}" align="center" ghost="1"/>
    <group id="hint.vis.st" x="185" y="9" w="14" h="12" visible="0"/>
    <button id="stage.tab.fx" x="208" y="6" image="stage.tab.btn" downImage="stage.tab.btn.down" activeImage="stage.tab.btn.lit" tooltip="Effect Rack (Alt+E)" visible="0"/>
    <text id="stage.tab.fx.lbl" text="EFFECTS" x="208" y="8" w="96" h="14" fontsize="9" bold="1" color="{rgb_str(t['ink'])}" align="center" ghost="1" visible="0"/>
    <group id="hint.fx" x="285" y="9" w="14" h="12" visible="0"/>

    <group id="stage.lib" x="6" y="28" w="-12" relatw="1" h="-34" relath="1"/>
    <group id="stage.vis" x="6" y="28" w="-12" relatw="1" h="-34" relath="1" visible="0"/>
    <group id="stage.fx" x="6" y="28" w="-12" relatw="1" h="-34" relath="1" visible="0"/>
    <script id="stage.tabs.script" file="scripts/stage-tabs.maki"/>
  </groupdef>

  <groupdef id="panel.eq" w="276" h="122" background="eq.panel.bg">
    <button id="eq.on" action="EQ_TOGGLE" x="10" y="4" image="eq.on" activeImage="eq.on.lit" downImage="eq.on.down" tooltip="Equalizer on/off"/>
    <text id="eq.on.lbl" text="ON" x="18" y="5" w="22" h="12" fontsize="9" bold="1" color="{rgb_str(t['ink'])}" align="center" ghost="1"/>
    <button id="eq.auto" action="EQ_AUTO" x="48" y="4" image="eq.auto" activeImage="eq.auto.lit" downImage="eq.auto.down" tooltip="Auto-load presets"/>
    <text id="eq.auto.lbl" text="AUTO" x="56" y="5" w="32" h="12" fontsize="9" bold="1" color="{rgb_str(t['ink'])}" align="center" ghost="1"/>
    <eqvis id="eq.curve" x="10" y="24" w="190" h="12"
      colortop="{rgb_str(t['accent_2'])}" colormiddle="{rgb_str(t['accent'])}"
      colorbottom="{rgb_str(t['accent_dim'])}" colorpreamp="{rgb_str(t['ink_dim'])}" gammagroup="accent"/>
    <button id="eq.presets" action="MENU" param="presets" x="208" y="22" image="eq.presets" downImage="eq.presets.down" tooltip="Presets"/>
    <text id="eq.presets.lbl" text="PRESETS" x="208" y="24" w="58" h="12" fontsize="9" bold="1" color="{rgb_str(t['ink_dim'])}" align="center" ghost="1"/>
{eq_level_xml}
    <script id="eq.script" file="scripts/eq.maki"/>
    <slider id="eq.preamp" action="EQ_BAND" param="preamp" x="{EQ_PREAMP_X}" y="{EQ_SLIDER_Y}" w="12" h="{EQ_SLIDER_H}"
      orientation="vertical" thumb="eq.thumb" downThumb="eq.thumb.down" tooltip="Preamp"/>
    <text id="eq.preamp.lbl" text="PRE" x="{EQ_PREAMP_X - 4}" y="101" w="20" h="12" fontsize="9" color="{rgb_str(t['ink_dim'])}" align="center" ghost="1"/>
{eq_bands_xml}
  </groupdef>

  <groupdef id="panel.vis" w="0" relatw="1" h="0" relath="1">
    <component id="panel.vis.comp" x="6" y="4" w="-12" relatw="1" h="-10" relath="1" noshowcmdbar="1" autoopen="1" autoclose="1"
      param="guid:{{0000000A-000C-0010-FF7B-01014263450C}}"/>
  </groupdef>

  <groupdef id="panel.video" w="0" relatw="1" h="0" relath="1">
    <component id="panel.vid.comp" x="6" y="4" w="-12" relatw="1" h="-10" relath="1" noshowcmdbar="1" autoopen="1" autoclose="1"
      param="guid:{{F0816D7B-FFFC-4343-80F2-E8199AA15CC3}}"/>
  </groupdef>

  <groupdef id="panel.info" w="0" relatw="1" h="0" relath="1">
    <grid id="info.art.card" x="10" y="10" w="76" h="76"
      topleft="card.tl" top="card.t" topright="card.tr" left="card.l" middle="card.m"
      right="card.r" bottomleft="card.bl" bottom="card.b" bottomright="card.br"/>
    <albumart id="info.albumart" x="12" y="12" w="72" h="72"/>
    <text id="info.title" display="songname" ticker="1" x="96" y="14" w="-106" relatw="1" h="18"
      fontsize="13" bold="1" color="{rgb_str(t['ink'])}" align="left" default="Alpaca"/>
    <text id="info.meta" display="songinfo" x="96" y="38" w="-106" relatw="1" h="16"
      fontsize="11" color="{rgb_str(t['ink_dim'])}" align="left"/>
    <text id="info.time" display="time" timeroffstyle="1" x="96" y="62" w="-106" relatw="1" h="20"
      fontsize="16" bold="1" color="{rgb_str(t['accent_hi'])}" gammagroup="accent" align="left"/>
  </groupdef>

  <groupdef id="side.panel">
    <grid id="side.card" x="0" y="0" w="0" h="0" relatw="1" relath="1"
      topleft="card.tl" top="card.t" topright="card.tr" left="card.l" middle="card.m"
      right="card.r" bottomleft="card.bl" bottom="card.b" bottomright="card.br"/>
    <button id="tab.eq" x="8" y="3" image="tab.btn" downImage="tab.btn.down" activeImage="tab.btn.lit" tooltip="Equalizer (Alt+Q)"/>
    <text id="tab.eq.lbl" text="EQ" x="8" y="5" w="62" h="14" fontsize="9" bold="1" color="{rgb_str(t['ink'])}" align="center" ghost="1"/>
    <group id="hint.eq" x="53" y="6" w="14" h="12" visible="0"/>
    <button id="tab.vis" x="74" y="3" image="tab.btn" downImage="tab.btn.down" activeImage="tab.btn.lit" tooltip="Visualizer (Alt+V)"/>
    <text id="tab.vis.lbl" text="VIS" x="74" y="5" w="62" h="14" fontsize="9" bold="1" color="{rgb_str(t['ink'])}" align="center" ghost="1"/>
    <group id="hint.vis" x="119" y="6" w="14" h="12" visible="0"/>
    <button id="tab.video" x="140" y="3" image="tab.btn" downImage="tab.btn.down" activeImage="tab.btn.lit" tooltip="Video (Alt+D)"/>
    <text id="tab.video.lbl" text="VID" x="140" y="5" w="62" h="14" fontsize="9" bold="1" color="{rgb_str(t['ink'])}" align="center" ghost="1"/>
    <group id="hint.video" x="185" y="6" w="14" h="12" visible="0"/>
    <button id="tab.info" x="206" y="3" image="tab.btn" downImage="tab.btn.down" activeImage="tab.btn.lit" tooltip="File Info (Alt+I)"/>
    <text id="tab.info.lbl" text="INFO" x="206" y="5" w="62" h="14" fontsize="9" bold="1" color="{rgb_str(t['ink'])}" align="center" ghost="1"/>
    <group id="hint.info" x="251" y="6" w="14" h="12" visible="0"/>

    <group id="panel.eq" x="0" y="24" w="276" h="122"/>
    <group id="panel.vis" x="0" y="24" w="0" relatw="1" h="-24" relath="1" visible="0"/>
    <group id="panel.video" x="0" y="24" w="0" relatw="1" h="-24" relath="1" visible="0"/>
    <group id="panel.info" x="0" y="24" w="0" relatw="1" h="-24" relath="1" visible="0"/>
    <script id="panel.tabs.script" file="scripts/panel-tabs.maki"/>
  </groupdef>

  <groupdef id="pl.pane">
    <grid id="pl.card" x="0" y="0" w="0" h="0" relatw="1" relath="1"
      topleft="card.tl" top="card.t" topright="card.tr" left="card.l" middle="card.m"
      right="card.r" bottomleft="card.bl" bottom="card.b" bottomright="card.br"/>
    <component id="pl.list" x="6" y="6" w="-12" relatw="1" h="-12" relath="1"
      param="guid:{{45F3F7C1-A6F3-4ee6-A15E-125E92FC3F8D}}"/>
  </groupdef>

  <groupdef id="right.pane">
    <frame id="side.split" x="0" y="0" w="0" relatw="1" h="0" relath="1"
      orientation="h" from="t" height="146" minheight="146" maxheight="320" resizable="1"
      top="side.panel" bottom="pl.pane" hbitmap="split.h.bg" hgrabber="split.h.grip"/>
  </groupdef>

  <groupdef id="transport.deck" w="226" h="36">
    <togglebutton id="shuffle" action="SHUFFLE" x="0" y="6"
      image="shuffle" downImage="shuffle.down" activeImage="shuffle.lit" tooltip="Shuffle"/>
    <button id="prev" action="PREV" x="30" y="5" image="prev" downImage="prev.down" tooltip="Previous"/>
    <button id="play" action="PLAY" x="62" y="2" image="play" downImage="play.down" tooltip="Play"/>
    <button id="pause" action="PAUSE" x="100" y="5" image="pause" downImage="pause.down" tooltip="Pause"/>
    <button id="stop" action="STOP" x="132" y="5" image="stop" downImage="stop.down" tooltip="Stop"/>
    <button id="next" action="NEXT" x="164" y="5" image="next" downImage="next.down" tooltip="Next"/>
    <togglebutton id="repeat" action="REPEAT" x="196" y="6"
      image="repeat" downImage="repeat.down" activeImage="repeat.lit" tooltip="Repeat"/>
  </groupdef>

  <groupdef id="nowplaying.bar">
    <grid id="art.card" x="12" y="10" w="64" h="64"
      topleft="card.tl" top="card.t" topright="card.tr" left="card.l" middle="card.m"
      right="card.r" bottomleft="card.bl" bottom="card.b" bottomright="card.br"/>
    <albumart id="albumart" x="14" y="12" w="60" h="60"/>

    <text id="songname" display="songname" ticker="1" x="86" y="18" w="200" h="18"
      fontsize="15" bold="1" color="{rgb_str(t['ink'])}" align="left" default="Alpaca"/>
    <text id="info" display="songinfo" x="86" y="40" w="200" h="14"
      fontsize="11" color="{rgb_str(t['ink_dim'])}" align="left"/>

    <group id="transport.deck" x="327" y="8" w="226" h="36"/>

    <layer id="seek.track.bg" x="296" y="57" w="-544" relatw="1" h="6" image="seek.track" tile="1"/>
    <slider id="seek" action="SEEK" x="294" y="54" w="-540" relatw="1" h="12"
      thumb="seek.thumb" downThumb="seek.thumb.down" tooltip="Seek"/>

    <text id="time" display="time" timeroffstyle="1" x="-236" relatx="1" y="14" w="78" h="22"
      fontsize="20" bold="1" color="{rgb_str(t['accent_hi'])}" gammagroup="accent" align="right"/>
    <vis id="vis" x="-150" relatx="1" y="14" w="136" h="22" mode="1" peaks="1"
      colorallbands="{rgb_str(t['accent'])}" colorbandpeak="{rgb_str(t['ink'])}"
      colorallosc="{rgb_str(t['accent_hi'])}" gammagroup="accent"/>

    <layer id="bal.track.bg" x="-228" relatx="1" y="57" w="46" h="6" image="seek.track" tile="1"/>
    <slider id="balance" action="PAN" x="-230" relatx="1" y="54" w="50" h="12"
      thumb="balance.thumb" downThumb="balance.thumb.down" tooltip="Balance"/>
    <layer id="vol.track.bg" x="-170" relatx="1" y="57" w="118" h="6" image="seek.track" tile="1"/>
    <slider id="volume" action="VOLUME" x="-172" relatx="1" y="54" w="122" h="12"
      thumb="volume.thumb" downThumb="volume.thumb.down" tooltip="Volume"/>
    <button id="vistoggle" action="TOGGLE" param="avs" x="-40" relatx="1" y="51" image="vis" downImage="vis.down" tooltip="Pop out Milkdrop"/>
  </groupdef>

  <container id="main" name="Alpaca" default_x="0" default_y="0" default_visible="1">
    <layout id="normal" background="shell.m" w="{SHELL_W}" h="{SHELL_H}" minimum_w="680" minimum_h="440">
      <grid id="shell.frame" x="0" y="0" w="0" h="0" relatw="1" relath="1"
        topleft="shell.tl" top="shell.t" topright="shell.tr" left="shell.l" middle="shell.m"
        right="shell.r" bottomleft="shell.bl" bottom="shell.b" bottomright="shell.br"/>

      <layer id="titlebar" x="0" y="0" w="-64" relatw="1" h="28" move="1"/>
      <layer id="brand" x="8" y="5" image="brand.badge" ghost="1"/>
      <text id="brand.title" text="ALPACA" x="30" y="6" w="80" h="16" fontsize="12" bold="1" color="{rgb_str(t['ink'])}" align="left" ghost="1"/>
      <button id="prefs" action="MENU" param="wa5:options" x="-58" relatx="1" y="7" image="prefs.btn" downImage="prefs.btn.down" tooltip="Preferences &amp; Options"/>
      <button id="shade" action="SWITCH" param="shade" x="-40" relatx="1" y="7" image="shade.btn" downImage="shade.btn.down" tooltip="Shade Mode"/>
      <button id="close" action="CLOSE" x="-22" relatx="1" y="7" image="close" downImage="close.down" tooltip="Close"/>

      <!-- Main Split: Tabbed Main Stage (left) | Draggable Right Sidebar (Multi-Content + Playlist) -->
      <frame id="main.split" x="10" y="34" w="-20" relatw="1" h="-124" relath="1"
        orientation="v" from="r" width="276" minwidth="276" maxwidth="480" resizable="1"
        left="main.stage" right="right.pane" vbitmap="split.v.bg" vgrabber="split.v.grip"/>

      <!-- Bottom Spotify-style Now-Playing Deck -->
      <group id="nowplaying.bar" x="0" y="-84" relaty="1" w="0" relatw="1" h="84"/>

      <layer id="main.resize.r" x="-4" relatx="1" y="28" w="4" h="-36" relath="1" resize="right"/>
      <layer id="main.resize.b" x="0" y="-4" relaty="1" w="-8" relatw="1" h="4" resize="bottom"/>
      <layer id="main.resize" x="-8" relatx="1" y="-8" relaty="1" image="frame.resizer" resize="bottomright"/>
    </layout>

    <layout id="shade" background="shade.bg" w="{SHADE_W}" h="{SHADE_H}">
      <layer id="shade.titlebar" x="0" y="0" w="480" h="26" move="1"/>
      <button id="shade.prev" action="PREV" x="28" y="4" image="mini.prev" downImage="mini.prev.down" tooltip="Previous"/>
      <button id="shade.play" action="PLAY" x="49" y="4" image="mini.play" downImage="mini.play.down" tooltip="Play"/>
      <button id="shade.pause" action="PAUSE" x="70" y="4" image="mini.pause" downImage="mini.pause.down" tooltip="Pause"/>
      <button id="shade.stop" action="STOP" x="91" y="4" image="mini.stop" downImage="mini.stop.down" tooltip="Stop"/>
      <button id="shade.next" action="NEXT" x="112" y="4" image="mini.next" downImage="mini.next.down" tooltip="Next"/>
      <text id="shade.songname" display="songname" ticker="1" x="150" y="6" w="238" h="14"
        fontsize="12" color="{rgb_str(t['ink'])}" align="left" default="Alpaca"/>
      <text id="shade.time" display="time" timeroffstyle="1" x="404" y="6" w="60" h="14"
        fontsize="13" bold="1" color="{rgb_str(t['accent_hi'])}" gammagroup="accent" align="center"/>
      <button id="unshade" action="SWITCH" param="normal" x="484" y="4" image="unshade.btn" downImage="unshade.btn.down" tooltip="Normal Mode"/>
      <button id="shade.close" action="CLOSE" x="500" y="4" image="close" downImage="close.down" tooltip="Close"/>
    </layout>
  </container>

  <container id="avs" name="Milkdrop" dynamic="1" component="guid:{{0000000A-000C-0010-FF7B-01014263450C}}" default_x="{SHELL_W}" default_y="0" default_visible="0">
{vis_layout}
  </container>
</WinampAbstractionLayer>
"""


def build_modern_files(t):
    files = {
        "skin.xml": modern_skin_xml(t).encode(),
        "img/frame.png": modern_frame_png(t).to_png(),
        "img/titles.png": modern_titles_png(t).to_png(),
        "img/wasabi.png": modern_wasabi_png(t).to_png(),
        "img/title-font.png": modern_title_font_png(t).to_png(),
        "scripts/eq.maki": open(os.path.join(HERE, "eq.maki"), "rb").read(),
        "scripts/panel-tabs.maki": build_panel_tabs_maki(),
        "scripts/stage-tabs.maki": build_stage_tabs_maki(),
    }
    for s, suffix in ((1, ""), (2, "@2x")):
        files.update(
            {
                f"img/shell-grid{suffix}.png": modern_shell_grid_png(t, s=s).to_png(),
                f"img/card{suffix}.png": modern_panel_card_png(t, s=s).to_png(),
                f"img/brand-badge{suffix}.png": modern_brand_badge(t, s=s).to_png(),
                f"img/seek-track{suffix}.png": modern_seek_track(t, s=s).to_png(),
                f"img/shade-bg{suffix}.png": modern_shade_bg(t, s=s).to_png(),
                f"img/split-v-bg{suffix}.png": modern_split_v_bg(t, s=s).to_png(),
                f"img/split-v-grip{suffix}.png": modern_split_v_grip(t, s=s).to_png(),
                f"img/split-h-bg{suffix}.png": modern_split_h_bg(t, s=s).to_png(),
                f"img/split-h-grip{suffix}.png": modern_split_h_grip(t, s=s).to_png(),
                f"img/side-panel-bg{suffix}.png": modern_side_panel_bg(t, s=s).to_png(),
                f"img/keycap{suffix}.png": modern_keycap_png(t, s=s).to_png(),
                f"img/tab{suffix}.png": modern_pill_blank(t, 62, 18, "normal", s=s).to_png(),
                f"img/tab-down{suffix}.png": modern_pill_blank(t, 62, 18, "down", s=s).to_png(),
                f"img/tab-lit{suffix}.png": modern_pill_blank(t, 62, 18, "lit", s=s).to_png(),
                f"img/stage-tab{suffix}.png": modern_pill_blank(t, 96, 18, "normal", s=s).to_png(),
                f"img/stage-tab-down{suffix}.png": modern_pill_blank(t, 96, 18, "down", s=s).to_png(),
                f"img/stage-tab-lit{suffix}.png": modern_pill_blank(t, 96, 18, "lit", s=s).to_png(),
                f"img/eq-panel-bg{suffix}.png": modern_eq_panel_bg(t, s=s).to_png(),
                f"img/close{suffix}.png": modern_button(t, "close", 14, 14, "normal", s=s).to_png(),
                f"img/close-down{suffix}.png": modern_button(t, "close", 14, 14, "down", s=s).to_png(),
                f"img/prefs-btn{suffix}.png": modern_button(t, "wrench", 14, 14, "normal", s=s).to_png(),
                f"img/prefs-btn-down{suffix}.png": modern_button(t, "wrench", 14, 14, "down", s=s).to_png(),
                f"img/shade-btn{suffix}.png": modern_button(t, "shade", 14, 14, "normal", s=s).to_png(),
                f"img/shade-btn-down{suffix}.png": modern_button(t, "shade", 14, 14, "down", s=s).to_png(),
                f"img/unshade-btn{suffix}.png": modern_button(t, "unshade", 14, 14, "normal", s=s).to_png(),
                f"img/unshade-btn-down{suffix}.png": modern_button(t, "unshade", 14, 14, "down", s=s).to_png(),
                f"img/play{suffix}.png": modern_play_button(t, 32, 32, False, s=s).to_png(),
                f"img/play-down{suffix}.png": modern_play_button(t, 32, 32, True, s=s).to_png(),
                f"img/seek-thumb{suffix}.png": modern_thumb(t, 20, 12, False, s=s).to_png(),
                f"img/seek-thumb-down{suffix}.png": modern_thumb(t, 20, 12, True, s=s).to_png(),
                f"img/volume-thumb{suffix}.png": modern_thumb(t, 12, 12, False, s=s).to_png(),
                f"img/volume-thumb-down{suffix}.png": modern_thumb(t, 12, 12, True, s=s).to_png(),
                f"img/balance-thumb{suffix}.png": modern_thumb(t, 10, 12, False, s=s).to_png(),
                f"img/balance-thumb-down{suffix}.png": modern_thumb(t, 10, 12, True, s=s).to_png(),
                f"img/eq-thumb{suffix}.png": modern_thumb(t, 12, 8, False, s=s).to_png(),
                f"img/eq-thumb-down{suffix}.png": modern_thumb(t, 12, 8, True, s=s).to_png(),
                f"img/eq-presets{suffix}.png": modern_pill_blank(t, 58, 16, "off", s=s).to_png(),
                f"img/eq-presets-down{suffix}.png": modern_pill_blank(t, 58, 16, "down", s=s).to_png(),
                f"img/vis{suffix}.png": modern_button(t, "popout", 24, 18, "normal", s=s).to_png(),
                f"img/vis-down{suffix}.png": modern_button(t, "popout", 24, 18, "down", s=s).to_png(),
            }
        )
        for kind in ("prev", "pause", "stop", "next"):
            files[f"img/{kind}{suffix}.png"] = modern_button(t, kind, 26, 26, "normal", s=s).to_png()
            files[f"img/{kind}-down{suffix}.png"] = modern_button(t, kind, 26, 26, "down", s=s).to_png()
        for kind in ("prev", "play", "pause", "stop", "next"):
            files[f"img/mini-{kind}{suffix}.png"] = modern_button(t, kind, 18, 18, "normal", s=s).to_png()
            files[f"img/mini-{kind}-down{suffix}.png"] = modern_button(t, kind, 18, 18, "down", s=s).to_png()
        for kind in ("shuffle", "repeat"):
            files[f"img/{kind}{suffix}.png"] = modern_button(t, kind, 24, 24, "normal", s=s).to_png()
            files[f"img/{kind}-down{suffix}.png"] = modern_button(t, kind, 24, 24, "down", s=s).to_png()
            files[f"img/{kind}-lit{suffix}.png"] = modern_button(t, kind, 24, 24, "active", s=s).to_png()
        for label, name, w in (("ON", "eq-on", 32), ("AUTO", "eq-auto", 42)):
            files[f"img/{name}{suffix}.png"] = modern_led_blank(t, w, 14, "off", s=s).to_png()
            files[f"img/{name}-lit{suffix}.png"] = modern_led_blank(t, w, 14, "lit", s=s).to_png()
            files[f"img/{name}-down{suffix}.png"] = modern_led_blank(t, w, 14, "down", s=s).to_png()
        for name, label, _ in EQ_LEVELS:
            files[f"img/eq-{name}{suffix}.png"] = modern_eq_level_blank(t, False, s=s).to_png()
            files[f"img/eq-{name}-down{suffix}.png"] = modern_eq_level_blank(t, True, s=s).to_png()
    return files


# ---------------------------------------------------------------------------
# Classic (.wsz) Skin Generation
# ---------------------------------------------------------------------------
def classic_title_strip(img, x, y, w, h, name, active, t, left=6, right=None):
    fill_surface(img, x, y, w, h, t["title"] if active else t["bg"], t)
    img.hline(x, y, w, t["hi"])
    img.hline(x, y + h - 1, w, t["edge"])
    tc = t["accent_hi"] if active else t["ink_faint"]
    gc = t["accent_dim"] if active else t["edge"]
    tw = text_width(name)
    tx = x + (w - tw) // 2
    draw_pixel_text(img, tx, y + (h - 5) // 2, name, tc)
    r_end = x + w - 2 if right is None else right
    g0, g1 = x + left, tx - 4
    if g1 > g0:
        img.hline(g0, y + h // 2 - 1, g1 - g0, gc)
        img.hline(g0, y + h // 2 + 1, g1 - g0, gc)
    g2, g3 = tx + tw + 4, r_end
    if g3 > g2:
        img.hline(g2, y + h // 2 - 1, g3 - g2, gc)
        img.hline(g2, y + h // 2 + 1, g3 - g2, gc)


def classic_text_bmp(t):
    img = Canvas(155, 18, t["panel"])
    rows = [
        "ABCDEFGHIJKLMNOPQRSTUVWXYZ\"@",
        "0123456789….:()-'!_+\\/[]^&%,=$#",
        "ÅÖÄ?*",
    ]
    for r, chars in enumerate(rows):
        for i, c in enumerate(chars):
            bits_list = FONT_5X6.get(c, FONT_5X6[" "])
            for ry, bits in enumerate(bits_list):
                for rx in range(5):
                    if bits & (16 >> rx):
                        img.put(i * 5 + rx, r * 6 + ry, t["ink"])
    return img


def classic_numbers_bmp(t):
    SEG = {
        "0": (1, 1, 1, 0, 1, 1, 1), "1": (0, 0, 1, 0, 0, 1, 0),
        "2": (1, 0, 1, 1, 1, 0, 1), "3": (1, 0, 1, 1, 0, 1, 1),
        "4": (0, 1, 1, 1, 0, 1, 0), "5": (1, 1, 0, 1, 0, 1, 1),
        "6": (1, 1, 0, 1, 1, 1, 1), "7": (1, 0, 1, 0, 0, 1, 0),
        "8": (1, 1, 1, 1, 1, 1, 1), "9": (1, 1, 1, 1, 0, 1, 1),
        " ": (0, 0, 0, 0, 0, 0, 0), "-": (0, 0, 0, 1, 0, 0, 0),
    }
    img = Canvas(108, 13, t["panel"])
    rects = (
        (2, 1, 5, 2), (1, 2, 2, 4), (6, 2, 2, 4),
        (2, 6, 5, 2), (1, 7, 2, 4), (6, 7, 2, 4), (2, 11, 5, 2),
    )
    for i, ch in enumerate("0123456789 -"):
        ox = i * 9
        for on, (rx, ry, rw, rh) in zip(SEG[ch], rects):
            if on:
                img.fill(ox + rx, ry, rw, rh, t["accent_hi"])
    return img


def classic_small_btn(img, x, y, kind, down, t):
    face = t["btn_down"] if down else t["btn"]
    img.fill(x, y, 9, 9, face)
    img.edges(x, y, 9, 9, t["lo"] if down else t["hi"], t["hi"] if down else t["lo"])
    draw_pixel_icon(img, kind, x + 4, y + 4, t["accent_hi"] if down else t["ink"])


def classic_titlebar_bmp(t):
    img = Canvas(344, 87, t["bg"])
    for i, active in enumerate((True, False)):
        classic_title_strip(img, 27, 15 * i, 275, 14, "ALPACA", active, t, left=18, right=244)
        classic_small_btn(img, 27 + 6, 15 * i + 3, "menu", False, t)
        classic_small_btn(img, 27 + 244, 15 * i + 3, "min", False, t)
        classic_small_btn(img, 27 + 254, 15 * i + 3, "shade", False, t)
        classic_small_btn(img, 27 + 264, 15 * i + 3, "close", False, t)
    for i, active in enumerate((True, False)):
        y = 29 + 15 * i
        fill_surface(img, 27, y, 275, 14, t["title"] if active else t["bg"], t)
        img.hline(27, y, 275, t["hi"])
        img.hline(27, y + 13, 275, t["edge"])
        draw_alpaca_mark(img, 27 + 5, y + 1, t["ink"], t["accent"])
        img.fill(27 + 79, y + 3, 154, 8, t["panel"])
        classic_small_btn(img, 27 + 244, y + 3, "min", False, t)
        classic_small_btn(img, 27 + 254, y + 3, "shade", False, t)
        classic_small_btn(img, 27 + 264, y + 3, "close", False, t)
    for col, kind in ((0, "close"), (9, "shade"), (18, "min")):
        classic_small_btn(img, col, 0, kind, False, t)
        classic_small_btn(img, col, 9, kind, True, t)
    classic_small_btn(img, 0, 18, "menu", False, t)
    classic_small_btn(img, 9, 18, "menu", True, t)
    for x, held in ((304, False), (312, True)):
        img.fill(x, 0, 8, 43, t["btn"])
        for idx, ch in enumerate("OAIDV"):
            draw_pixel_text(img, x + 2, 3 + idx * 8, ch, t["accent_hi"] if held else t["ink_dim"])
    return img


def classic_cbuttons_bmp(t):
    img = Canvas(136, 36, t["bg"])
    btns = ((0, 23, "prev"), (23, 23, "play"), (46, 23, "pause"), (69, 23, "stop"), (92, 22, "next"), (114, 22, "eject"))
    for x, w, kind in btns:
        for row, down in ((0, False), (18, True)):
            face = t["btn_down"] if down else t["btn"]
            img.raised(x, row, w, 18, face, t["lo"] if down else t["hi"], t["hi"] if down else t["lo"])
            draw_pixel_icon(img, kind, x + w // 2, row + 9, t["accent_hi"] if down else t["ink"])
    return img


def classic_playpaus_bmp(t):
    img = Canvas(42, 9, t["panel"])
    draw_pixel_icon(img, "play", 4, 4, t["accent_hi"])
    draw_pixel_icon(img, "pause", 13, 4, t["ink_dim"])
    draw_pixel_icon(img, "stop", 22, 4, t["ink_faint"])
    return img


def classic_monoster_bmp(t):
    img = Canvas(58, 24, t["panel"])
    draw_pixel_text(img, 0, 3, "STEREO", t["accent_hi"])
    draw_pixel_text(img, 0, 15, "STEREO", t["ink_faint"])
    draw_pixel_text(img, 31, 3, "MONO", t["accent_hi"])
    draw_pixel_text(img, 31, 15, "MONO", t["ink_faint"])
    return img


def classic_posbar_bmp(t):
    img = Canvas(307, 10, t["bg"])
    img.sunken(0, 2, 248, 6, t["panel"], t["hi"], t["lo"])
    for x, down in ((248, False), (278, True)):
        img.raised(x, 0, 29, 10, t["accent"] if not down else t["ink"], t["accent_hi"], t["accent_dim"])
    return img


def classic_slider_sheet(t, w, track_x, track_w, center_zero=False):
    h = 420 + 13
    img = Canvas(w, h, t["bg"])
    for k in range(28):
        y = k * 15
        fill_surface(img, 0, y, w, 15, t["bg"], t)
        img.sunken(track_x, y + 5, track_w, 4, t["panel"], t["hi"], t["lo"])
        if center_zero:
            mid = track_x + track_w // 2
            pos = int(round(k / 27.0 * (track_w - 2)))
            x0, x1 = min(mid, track_x + pos), max(mid, track_x + pos)
            img.hline(x0, y + 6, max(1, x1 - x0), t["accent"])
            img.hline(x0, y + 7, max(1, x1 - x0), t["accent"])
        else:
            fill_w = int(round(k / 27.0 * (track_w - 2)))
            if fill_w > 0:
                img.hline(track_x + 1, y + 6, fill_w, t["accent"])
                img.hline(track_x + 1, y + 7, fill_w, t["accent"])
    for x, down in ((0, False), (15, True)):
        img.raised(x, 422, 14, 11, t["accent"] if not down else t["ink"], t["accent_hi"], t["accent_dim"])
    return img


def classic_shufrep_bmp(t):
    img = Canvas(92, 85, t["bg"])
    for name, x0, w in (("REPEAT", 0, 28), ("SHUFFLE", 28, 47)):
        for row, (lit, down) in enumerate(((False, False), (False, True), (True, False), (True, True))):
            y = row * 15
            face = t["accent_dark"] if lit else (t["btn_down"] if down else t["btn"])
            img.raised(x0, y, w, 15, face, t["lo"] if down else t["hi"], t["hi"] if down else t["lo"])
            draw_pixel_text_centered(img, x0, y + 5, w, name[:3] if w == 28 else name, t["accent_hi"] if lit else t["ink_dim"])
    for label, x0 in (("EQ", 0), ("PL", 23)):
        for row, (lit, down) in enumerate(((False, False), (False, True), (True, False), (True, True))):
            y = 61 + (row // 2) * 12
            x = x0 + (row % 2) * 46
            face = t["accent_dark"] if lit else (t["btn_down"] if down else t["btn"])
            img.raised(x, y, 23, 12, face, t["lo"] if down else t["hi"], t["hi"] if down else t["lo"])
            draw_pixel_text_centered(img, x, y + 4, 23, label, t["accent_hi"] if lit else t["ink_dim"])
    return img


def classic_main_bmp(t):
    img = Canvas(275, 116, t["bg"])
    fill_surface(img, 0, 0, 275, 116, t["bg"], t)
    img.edges(0, 0, 275, 116, t["hi"], t["lo"])
    img.sunken(24, 22, 236, 44, t["panel"], t["hi"], t["lo"])
    img.sunken(110, 22, 154, 16, t["panel"], t["hi"], t["lo"])
    draw_pixel_text(img, 130, 43, "KBPS", t["ink_dim"])
    draw_pixel_text(img, 174, 43, "KHZ", t["ink_dim"])
    draw_alpaca_mark(img, 253, 91, t["ink_dim"], t["accent"])
    return img


def classic_eqmain_bmp(t):
    img = Canvas(275, 315, t["bg"])
    fill_surface(img, 0, 0, 275, 116, t["bg"], t)
    img.edges(0, 0, 275, 116, t["hi"], t["lo"])
    img.hline(0, 14, 275, t["edge"])
    img.sunken(16, 36, 247, 67, t["panel"], t["hi"], t["lo"])
    img.vline(74, 40, 59, t["edge"])
    for y, lbl in ((37, "+12"), (67, "0"), (95, "-12")):
        draw_pixel_text(img, 66 - text_width(lbl), y, lbl, t["ink_dim"])
    draw_pixel_text_centered(img, 21, 106, 14, "PRE", t["ink_dim"])
    for i, lbl in enumerate(EQ_LABELS):
        nudge = -1 if lbl == "310" else (1 if lbl == "600" else 0)
        draw_pixel_text_centered(img, 78 + 18 * i + nudge, 106, 14, lbl, t["ink_dim"])
    classic_small_btn(img, 0, 116, "close", False, t)
    classic_small_btn(img, 0, 125, "close", True, t)
    for y, active in ((134, True), (149, False)):
        classic_title_strip(img, 0, y, 275, 14, "EQUALIZER", active, t, left=6, right=254)
        classic_small_btn(img, 254, y + 3, "shade", False, t)
        classic_small_btn(img, 264, y + 3, "close", False, t)
    for i, (down, lit) in enumerate(((False, False), (False, True), (True, False), (True, True))):
        x = 10 + 59 * i
        for bw, lbl in ((25, "ON"), (33, "AUTO")):
            face = t["btn_down"] if down else t["btn"]
            img.raised(x, 119, bw, 12, face, t["lo"] if down else t["hi"], t["hi"] if down else t["lo"])
            img.fill(x + 3, 123, 3, 4, t["accent_hi"] if lit else t["lo"])
            draw_pixel_text(img, x + 8, 123, lbl, t["accent_hi"] if lit else t["ink_dim"])
            x += bw
    for k in range(28):
        fx = 13 + 15 * (k if k < 14 else k - 14)
        fy = 164 if k < 14 else 229
        img.fill(fx, fy, 14, 63, t["panel"])
        img.fill(fx + 5, fy + 2, 3, 59, t["edge"])
        img.hline(fx + 2, fy + 30, 10, t["ink_faint"])
        mid = 54 - int(round(k / 27.0 * 48))
        top, bot = sorted((30, mid))
        img.fill(fx + 6, fy + top, 1, bot - top + 1, t["accent"])
    for y, c in ((164, t["ink"]), (176, t["accent_hi"])):
        img.fill(0, y, 11, 11, t["panel"])
        img.aa_round_rect(0, y + 2, 11, 7, 2.0, c)
    for y, down in ((164, False), (176, True)):
        img.raised(224, y, 44, 12, t["btn_down"] if down else t["btn"], t["lo"] if down else t["hi"], t["hi"] if down else t["lo"])
        draw_pixel_text_centered(img, 224, y + 4, 44, "PRESETS", t["accent_hi"] if down else t["ink_dim"])
    img.sunken(0, 294, 113, 19, t["panel"], t["hi"], t["lo"])
    for x in range(2, 112, 4):
        img.put(x, 303, t["edge"])
    for r in range(19):
        img.put(115, 294 + r, mix(t["accent_hi"], t["accent_dim"], abs(r - 9) / 9.0))
    img.hline(0, 314, 113, t["ink_faint"])
    return img


def classic_eq_ex_bmp(t):
    img = Canvas(275, 82, t["bg"])
    classic_title_strip(img, 0, 0, 275, 14, "EQUALIZER", True, t, left=6, right=254)
    classic_title_strip(img, 0, 15, 275, 14, "EQUALIZER", False, t, left=6, right=254)
    img.sunken(61, 4, 97, 7, t["panel"], t["hi"], t["lo"])
    img.sunken(164, 4, 42, 7, t["panel"], t["hi"], t["lo"])
    return img


def classic_pledit_bmp(t):
    img = Canvas(280, 186, t["bg"])
    for y, active in ((0, True), (21, False)):
        face = t["title"] if active else t["bg"]
        line = t["accent_dim"] if active else t["ink_faint"]
        for x, w in ((0, 25), (26, 100), (127, 25), (153, 25)):
            fill_surface(img, x, y, w, 20, face, t)
            img.hline(x, y, w, t["hi"])
            img.hline(x, y + 14, w, t["edge"])
        img.vline(0, y + 15, 5, t["hi"])
        img.hline(0, y + 19, 11, t["bg"])
        img.vline(177, y + 15, 5, t["edge"])
        tw = text_width("PLAYLIST")
        tx = 26 + (100 - tw) // 2
        img.hline(6, y + 6, 18, line)
        img.hline(6, y + 8, 18, line)
        img.hline(26, y + 6, tx - 30, line)
        img.hline(26, y + 8, tx - 30, line)
        draw_pixel_text(img, tx, y + 5, "PLAYLIST", t["accent_hi"] if active else t["ink_dim"])
        img.hline(tx + tw + 4, y + 6, 125 - (tx + tw + 4), line)
        img.hline(tx + tw + 4, y + 8, 125 - (tx + tw + 4), line)
        img.hline(127, y + 6, 24, line)
        img.hline(127, y + 8, 24, line)
        classic_small_btn(img, 158, y + 3, "shade", False, t)
        classic_small_btn(img, 167, y + 3, "close", False, t)
    img.fill(0, 42, 12, 29, t["bg"])
    img.vline(0, 42, 29, t["hi"])
    img.vline(11, 42, 29, t["lo"])
    img.fill(31, 42, 20, 29, t["bg"])
    img.vline(35, 42, 29, t["lo"])
    img.fill(36, 42, 8, 29, t["panel"])
    img.vline(50, 42, 29, t["edge"])
    for x, c in ((52, t["accent"]), (61, t["ink"])):
        img.fill(x, 53, 8, 18, t["panel"])
        img.aa_round_rect(x + 1, 53, 6, 18, 1.5, c)
    classic_small_btn(img, 52, 42, "close", True, t)
    classic_small_btn(img, 62, 42, "shade", True, t)
    classic_small_btn(img, 150, 42, "shade", True, t)
    for y, active in ((42, True), (57, False)):
        face = t["title"] if active else t["bg"]
        for x, w in ((72, 25), (99, 50)):
            fill_surface(img, x, y, w, 14, face, t)
            img.hline(x, y, w, t["hi"])
            img.hline(x, y + 13, w, t["edge"])
    for bx, bw in ((0, 125), (126, 150)):
        fill_surface(img, bx, 72, bw, 38, t["bg"], t)
        img.hline(bx, 72, bw, t["lo"])
        img.hline(bx, 73, bw, t["hi"])
        img.hline(bx, 109, bw, t["edge"])
    for x, lbl in ((14, "ADD"), (43, "REM"), (72, "SEL"), (101, "MISC")):
        img.raised(x, 80, 22, 18, t["btn"], t["hi"], t["lo"])
        draw_pixel_text_centered(img, x, 86, 22, lbl, t["ink_dim"])
    bx = 126
    img.sunken(bx + 5, 80, 94, 10, t["panel"], t["hi"], t["lo"])
    img.sunken(bx + 62, 93, 37, 10, t["panel"], t["hi"], t["lo"])
    for i, kind in enumerate(("prev", "play", "pause", "stop", "next", "eject")):
        draw_pixel_icon(img, kind, bx + 6 + 9 * i + 4, 98, t["ink_dim"])
    img.raised(bx + 106, 80, 22, 18, t["btn"], t["hi"], t["lo"])
    draw_pixel_text_centered(img, bx + 106, 86, 22, "LIST", t["ink_dim"])
    draw_pixel_icon(img, "up", bx + 139, 76, t["ink_dim"])
    draw_pixel_icon(img, "down", bx + 139, 81, t["ink_dim"])
    for i in range(4):
        for j in range(4 - i):
            img.put(bx + 145 - 3 * j, 106 - 3 * i, t["ink_faint"])
    return img


def classic_gen_bmp(t):
    img = Canvas(194, 126, t["bg"])
    for row, active in ((0, True), (42, False)):
        fill_surface(img, 0, row, 194, 20, t["title"] if active else t["bg"], t)
        img.hline(0, row, 194, t["hi"])
        img.hline(0, row + 19, 194, t["edge"])
        draw_pixel_text(img, 30, row + 7, "ALPACA", t["accent_hi"] if active else t["ink_faint"])
        classic_small_btn(img, 148, row + 5, "close", False, t)
    rows = ("ABCDEFGHIJKLMNOPQRSTUVWXYZ", "0123456789….:()-'!_+\\/[]^&%,=$#")
    for r, chars in enumerate(rows):
        for i, c in enumerate(chars):
            bits_list = FONT_5X6.get(c, FONT_5X6[" "])
            for ry, bits in enumerate(bits_list):
                for rx in range(5):
                    if bits & (16 >> rx):
                        img.put(i * 6 + rx, 88 + r * 14 + ry, t["accent_hi"])
    return img


def classic_genex_bmp(t):
    img = Canvas(106, 112, t["bg"])
    for y, down in ((0, False), (15, True)):
        img.raised(0, y, 47, 15, t["btn_down"] if down else t["btn"], t["lo"] if down else t["hi"], t["hi"] if down else t["lo"])
    for i, (face, hi, lo, mark) in enumerate(
        ((t["btn"], t["hi"], t["lo"], t["ink"]), (t["btn_down"], t["lo"], t["hi"], t["accent"]))
    ):
        x = 50 + 15 * i
        img.raised(x, 0, 14, 14, face, hi, lo)
        draw_pixel_icon(img, "up", x + 7, 7, mark)
        img.raised(x, 15, 14, 14, face, hi, lo)
        draw_pixel_icon(img, "down", x + 7, 22, mark)
    return img


def classic_viscolor_txt(t):
    lines = [
        f"{t['panel'][0]},{t['panel'][1]},{t['panel'][2]} // 0: bg",
        f"{t['edge'][0]},{t['edge'][1]},{t['edge'][2]} // 1: grid",
    ]
    for i in range(16):
        c = mix(t["accent_hi"], t["accent_dim"], i / 15.0)
        lines.append(f"{c[0]},{c[1]},{c[2]} // spec {i}")
    for i in range(5):
        c = mix(t["ink"], t["accent"], i / 4.0)
        lines.append(f"{c[0]},{c[1]},{c[2]} // osc {i}")
    lines.append(f"{t['ink'][0]},{t['ink'][1]},{t['ink'][2]} // 23: peak")
    return "\n".join(lines) + "\n"


def classic_pledit_txt(t):
    def hx(c):
        return f"#{c[0]:02X}{c[1]:02X}{c[2]:02X}"

    return (
        "[Text]\n"
        f"Normal={hx(t['ink'])}\n"
        f"Current={hx(t['accent_hi'])}\n"
        f"NormalBG={hx(t['panel'])}\n"
        f"SelectedBG={hx(t['accent_dim'])}\n"
        "Font=Arial\n"
    )


def build_classic_files(t):
    bg = t["bg"]
    return {
        "main.bmp": classic_main_bmp(t).to_bmp(bg),
        "titlebar.bmp": classic_titlebar_bmp(t).to_bmp(bg),
        "cbuttons.bmp": classic_cbuttons_bmp(t).to_bmp(bg),
        "playpaus.bmp": classic_playpaus_bmp(t).to_bmp(bg),
        "monoster.bmp": classic_monoster_bmp(t).to_bmp(bg),
        "posbar.bmp": classic_posbar_bmp(t).to_bmp(bg),
        "volume.bmp": classic_slider_sheet(t, 68, 4, 60, False).to_bmp(bg),
        "balance.bmp": classic_slider_sheet(t, 68, 4, 60, True).to_bmp(bg),
        "shufrep.bmp": classic_shufrep_bmp(t).to_bmp(bg),
        "text.bmp": classic_text_bmp(t).to_bmp(t["panel"]),
        "numbers.bmp": classic_numbers_bmp(t).to_bmp(t["panel"]),
        "eqmain.bmp": classic_eqmain_bmp(t).to_bmp(bg),
        "eq_ex.bmp": classic_eq_ex_bmp(t).to_bmp(bg),
        "pledit.bmp": classic_pledit_bmp(t).to_bmp(bg),
        "pledit.txt": classic_pledit_txt(t).encode(),
        "gen.bmp": classic_gen_bmp(t).to_bmp(bg),
        "genex.bmp": classic_genex_bmp(t).to_bmp(bg),
        "viscolor.txt": classic_viscolor_txt(t).encode(),
    }


def main():
    for t in THEMES:
        modern_path = os.path.join(OUT_DIR, f"{t['slug']}-modern.wal")
        classic_path = os.path.join(OUT_DIR, f"{t['slug']}-classic.wsz")
        write_zip(modern_path, build_modern_files(t))
        write_zip(classic_path, build_classic_files(t))
        print(f"Wrote {os.path.basename(modern_path)} and {os.path.basename(classic_path)}")


if __name__ == "__main__":
    main()
