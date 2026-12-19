# SPDX-License-Identifier: GPL-3.0-or-later
"""Original vector artwork for Folio. Coordinates are physical parts of the skin."""
import math
from random import Random

from art import dot, label, path, rect, gradient

PAPER = '#f6f3eb'
PANEL = '#eeeae0'
BLACK = '#141613'
BLUE = '#183dcd'
RUST = '#f14b26'
GREY = '#5c605c'
EDGE = '#cdcdc3'
WHITE = '#fffdf5'


def ring(x, y, r, color, weight=1):
    return f'<circle cx="{x}" cy="{y}" r="{r}" fill="none" stroke="{color}" stroke-width="{weight}"/>'


def scale(g, x, y, amount):
    return f'<g transform="translate({x} {y}) scale({amount})">{g}</g>'


def solid(d, c):
    return f'<path d="{d}" fill="{c}"/>'


def jacket():
    # Three inks, two ridges. An original cut-paper sleeve for tracks without a cover.
    cream, ink, cobalt, orange = '#ffeac1', '#101921', '#193bb9', '#fb4c22'
    g = rect(0, 0, 320, 320, 0, cream)
    g += dot(202, 112, 78, orange)
    g += solid('M0 115L19 104L34 111L89 68L103 70L117 59L138 80L154 86L175 114L204 125L227 146L320 171V320H0Z', cobalt)
    g += solid('M24 144L89 68L103 70L117 59L138 80L154 86L174 113L148 100L127 80L133 104L110 80L103 91L92 83L68 120L70 106Z', cream)
    g += solid('M89 68L103 70L117 59L138 80L117 62L103 72Z', cobalt)
    g += solid('M0 136L33 111L77 147L109 135L142 157L165 151L182 136L198 137L248 108L265 111L299 79L320 82V320H0Z', ink)
    g += solid('M133 174L185 145L196 146L250 110L228 135L239 132L206 161L264 134L297 82L286 112L320 95V194L220 208Z', cobalt)
    # A distant strip of water between the two headlands.
    g += solid('M0 171 Q89 167 167 176 T320 169V320H0Z', cream)
    rng = Random(21)
    for _ in range(125):
        x, y = rng.randrange(320), rng.uniform(175, 217)
        g += rect(x, round(y, 1), rng.randrange(5, 56), .7, 0, cobalt)
    g += solid('M0 134Q55 135 94 174T186 204Q246 226 320 198V320H0Z', cobalt)
    g += solid('M0 170Q78 231 150 229T320 161V320H0Z', ink)
    # Silhouettes, including the fleece scallops and thin inward-pointing ears.
    animal = solid('M0 43Q-3 31 5 31Q3 26 9 23Q12 18 18 21Q25 16 31 21Q37 17 42 21L45 7L42 1L46 3L47 -4L50 2L55 3L58 7L64 10L62 14L54 14L53 33Q55 43 48 45L47 63H44L42 46L38 64H35L35 45Q28 51 20 47L15 63H12L14 45L10 44L5 61H2L5 41Z', ink)
    animal += dot(54, 7.7, .85, cream)
    g += scale(animal, 105, 156, 1.23) + scale(animal, 64, 183, .72)
    # Contours follow the slope of the paper cut rather than a repeating texture.
    for i in range(18):
        y = 257 + i*4.4
        g += path(f'M-10 {y-16} Q83 {y+4} 160 {y-10}T336 {y-75+i*1.6}', cobalt, 1.6)
    for x, y, k in [(35, 44, .75), (53, 38, .48), (64, 47, .36)]:
        g += scale(path('M0 0 Q7 0 11 5 Q15 0 22 1', ink, 2.4), x, y, k)
    return g


def record():
    # The grooves stay stationary. The highlights model light reflecting in two cones.
    g = dot(160, 160, 160, '#111113') + ring(160, 160, 159, '#575558', .8)
    def xy(a, r):
        return f'{160 + math.sin(a)*r:.2f} {160 - math.cos(a)*r:.2f}'
    for i in range(540):
        a = i * math.tau / 540
        glare = abs(math.cos(a - .89))**25 + .26 * abs(math.cos(a + .57))**6
        v = int(18 + 43*glare + 16 * abs(math.cos(a + 1.38))**24)
        g += solid(f'M160 160L{xy(a,157)}L{xy(a+.014,157)}Z', f'#{v:02x}{v+1:02x}{v+4:02x}')
    for i in range(117):
        r = 62 + i * .8
        g += f'<g opacity="{.36 if i%4 else .18}">' + ring(160, 160, r, '#000000', .49) + '</g>'
    for r in (63, 66, 94, 120, 139, 154):
        g += ring(160, 160, r, '#111113', 1.9) + ring(160, 160, r-1, '#666569', .4)
    for r in (72, 81, 103, 113, 144, 156):
        g += ring(160, 160, r, '#797778', .22)
    g += dot(160, 160, 59, RUST) + ring(160, 160, 58, '#ba391a', .9)
    g += ring(160, 160, 55, '#f78353', .7) + ring(160, 160, 21, '#d33715', 1)
    g += label(197, 165, 'A', 16, BLACK, -.6) + dot(160, 160, 4, BLACK)
    return g


def sleeve_edge():
    g = gradient('spine', ['#000000', '#dddddd', '#ffffff', '#313131', '#000000'], True)
    g += '<g opacity=".17">' + rect(0, 0, 6, 320, 0, 'url(#spine)') + '</g>'
    g += '<g opacity=".23">' + rect(.4, .4, 319.2, 319.2, 0, 'none', '#231e1a', .8) + '</g>'
    return g


def shadow():
    # Keep the top edge crisp. A soft cast shadow falls below the paper.
    g = '<g opacity=".11">' + rect(17, 20, 320, 320, 0, '#201d13') + '</g>'
    for i in range(1, 15):
        r = i * .72
        g += '<g opacity=".010">' + rect(18-r, 22-r, 320+r*2, 320+r*2, r, '#201d13') + '</g>'
    return g


ICONS = {
    'next': 'M20 3H23V21H20Z M3 3L18 12L3 21Z',
    'prev': 'M1 3H4V21H1Z M21 3L6 12L21 21Z',
    'pause': 'M4 2H10V22H4Z M14 2H20V22H14Z',
    'play': 'M5 1L23 12L5 23Z',
    'stop': 'M5 5H19V19H5Z',
    'open': 'M1 15L12 3L23 15Z M1 18H23V21H1Z',
    'speaker': 'M2 9H6L12 4V20L6 15H2Z',
    'shuffle': 'M2 6H5C12 6 12 18 18 18H22M18 14L22 18L18 22 M2 18H5Q7 18 9 15 M14 9Q16 6 18 6H22 M18 2L22 6L18 10',
    'repeat': 'M17 2L21 6L17 10 M21 6H7Q3 6 3 10V12 M7 22L3 18L7 14 M3 18H17Q21 18 21 14V12',
    'player': 'M4 17V7M9 21V3M14 15V9M19 19V5',
    'library': 'M3 4H7V20H3Z M11 4V20 M15 5L19 4L23 19L19 20Z',
    'queue': 'M2 5H22 M2 12H12 M2 19H12 M16 11L23 15L16 19Z',
    'dsp': 'M4 20V12M4 7V4 M12 20V17M12 12V4 M20 20V10M20 5V4 M2 8H6V11H2Z M10 13H14V16H10Z M18 6H22V9H18Z',
    'close': 'M5 5L19 19M5 19L19 5',
    'extend': 'M5 10L12 3L19 10 M5 21L12 14L19 21',
    'fold': 'M5 3L12 10L19 3 M5 14L12 21L19 14',
    'power': 'M12 2V12 M7 5A9 9 0 1 0 17 5',
    'pan': 'M12 3V21M2 12H7M17 12H22M4 10L2 12L4 14M20 10L22 12L20 14',
}


def icon(name, x, y, n, c):
    if name == 'info':
        g = ring(12, 12, 10, c, 1.9) + rect(10.9, 10.5, 2.2, 7, .8, c) + dot(12, 7, 1.4, c)
    elif name == 'menu':
        g = ''.join(dot(i, 12, 2.1, c) for i in (3, 12, 21))
    elif name in ('next', 'prev', 'play', 'pause', 'stop', 'speaker', 'open'):
        g = solid(ICONS[name], c)
        if name == 'speaker':
            g += path('M15.5 8Q20 12 15.5 16M18.5 5Q26 12 18.5 19', c, 1.7)
    else:
        g = path(ICONS[name], c, 1.85)
    return scale(g, x-n/2, y-n/2, n/24)
