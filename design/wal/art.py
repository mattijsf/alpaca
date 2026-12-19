# SPDX-License-Identifier: GPL-3.0-or-later
"""Vector artwork shared by the modern skins."""

from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
CREAM = "#fff1d2"


def rect(x, y, w, h, r, color, stroke="none", line=1):
    return (f'<rect x="{x}" y="{y}" width="{w}" height="{h}" rx="{r}" fill="{color}" '
            f'stroke="{stroke}" stroke-width="{line}"/>')


def label(x, y, text, size=11, color=CREAM, spacing=0, anchor="middle", weight=700):
    return (f'<text x="{x}" y="{y}" text-anchor="{anchor}" font-family="Liberation Sans" '
            f'font-size="{size}" letter-spacing="{spacing}" font-weight="{weight}" '
            f'fill="{color}">{text}</text>')


def path(d, stroke, line=1.7, fill="none"):
    return (f'<path d="{d}" stroke="{stroke}" stroke-width="{line}" fill="{fill}" '
            'stroke-linecap="round" stroke-linejoin="round"/>')


def dot(x, y, radius, color):
    return f'<circle cx="{x}" cy="{y}" r="{radius}" fill="{color}"/>'


def gradient(name, colors, horizontal=False):
    axis = 'x2="1" y2="0"' if horizontal else 'x2="0" y2="1"'
    stops = ''.join(f'<stop offset="{i/(len(colors)-1)}" stop-color="{color}"/>'
                    for i, color in enumerate(colors))
    return f'<linearGradient id="{name}" {axis}>{stops}</linearGradient>'


def _alpaca_layers():
    svg = (ROOT / "apps/mac/icon/alpaca.svg").read_text()
    return svg[svg.index("<defs>"):svg.index("</svg>")]


def alpaca_launcher(size, *, background=None):
    """Keep the Pixel's circular crop and optionally change just the launcher's backplate."""
    layers = _alpaca_layers()
    if background is not None:
        layers = layers.replace('fill="url(#plate)"', f'fill="{background}"')
    # The Pixel shows the central 72 units of the 108-unit adaptive icon.
    return (f'<g transform="scale({size / 72}) translate(-18 -18)">'
            '<defs><clipPath id="launcher"><circle cx="54" cy="54" r="36"/></clipPath></defs>'
            f'<g clip-path="url(#launcher)">{layers}</g></g>')


def alpaca(x, y, size):
    """Use the app's foreground paths for every skin."""
    head = _alpaca_layers()
    head = '\n'.join(line for line in head.splitlines() if 'fill="url(#plate)"' not in line)
    return f'<g transform="translate({x} {y}) scale({size/60}) translate(-24 -24)">{head}</g>'


# Symbols live on a 24 unit grid. Filled transport keys and single-weight inscriptions.
SOLID = {
    'play': 'M6 3 Q6 1.5 8 2.6 L22 11 Q23.5 12 22 13 L8 21.4 Q6 22.5 6 21Z',
    'pause': 'M5 4H10V20H5Z M14 4H19V20H14Z',
    'stop': 'M5 5H19V19H5Z',
    'prev': 'M3 4H6V20H3Z M20 4L7 12L20 20Z',
    'next': 'M21 4H18V20H21Z M4 4L17 12L4 20Z',
    'eject': 'M3 14L12 4L21 14Z M3 17H21V20H3Z',
}
LINES = {
    'speaker': 'M3 9H7L12 5V19L7 15H3Z M15.5 8.5Q19 12 15.5 15.5 M18 5Q25 12 18 19',
    'shuffle': 'M2 6H5C12 6 12 18 19 18H22M18 14L22 18L18 22 M2 18H5Q7 18 9 15 M14 9Q16 6 19 6H22 M18 2L22 6L18 10',
    'repeat': 'M17 2L21 6L17 10 M21 6H7Q3 6 3 10V12 M7 22L3 18L7 14 M3 18H17Q21 18 21 14V12',
    'fade': 'M2 5H5C13 5 11 19 19 19H22 M2 19H5C13 19 11 5 19 5H22',
    'library': 'M3 4H7V20H3Z M11 4V20 M15 5L19 4L22 19L18 20Z',
    'queue': 'M2 5H22 M2 12H12 M2 19H12 M16 11L22 15L16 19Z',
    'eq': 'M4 20V12M4 7V4 M12 20V17M12 12V4M20 20V10M20 5V4 M2 8H6V11H2Z M10 13H14V16H10Z M18 6H22V9H18Z',
    'effects': 'M2 12H6L10 3L14 21L18 12H22',
    'vis': 'M3 16V9M7.5 20V4M12 15V10M16.5 18V6M21 14V10',
    'menu': 'M3 5H21M3 12H21M3 19H21',
    'open': 'M2 6Q2 4 4 4H10L13 7H20V10M2 6V20H19L22 10H6L2 20',
    'close': 'M5 5L19 19M19 5L5 19',
    'min': 'M4 17H20',
    'shade': 'M3 6H21V18H3Z M12 12H18V15H12Z',
    'expand': 'M3 10V4H10 M14 4H21V10 M21 14V20H14 M10 20H3V14',
    'add': 'M4 12H20M12 4V20',
    'remove': 'M4 12H20',
    'select': 'M2 6L5 9L10 3M13 6H22 M2 17L5 20L10 14M13 17H22',
    'misc': 'M5 5H19M5 10H15M5 15H11M5 20H7M19 11V21M16 18L19 21L22 18',
    'list': 'M4 3H15L20 8V21H4Z M14 3V9H20 M8 13H16 M8 17H14',
    'power': 'M12 2V11M6 5A9 9 0 1 0 18 5',
    'info': 'M12 10V17M12 6V6.4 M22 12A10 10 0 1 1 2 12A10 10 0 1 1 22 12Z',
    'settings': 'M12 8.5A3.5 3.5 0 1 1 11.99 8.5 M10 2H14L15 5L17 6L20 5L22 9L20 11V13L22 15L20 19L17 18L15 19L14 22H10L9 19L7 18L4 19L2 15L4 13V11L2 9L4 5L7 6L9 5Z',
}


def symbol(key, x, y, size, ink):
    shape = path(SOLID[key], ink, .6, ink) if key in SOLID else path(LINES[key], ink, 2)
    return f'<g transform="translate({x-size/2} {y-size/2}) scale({size/24})">{shape}</g>'
