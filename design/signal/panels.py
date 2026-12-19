# SPDX-License-Identifier: GPL-3.0-or-later
"""Signal's player controls and embedded panels."""
import xml.etree.ElementTree as ET

from make import WAL, ELEMENTS, PLAYLIST, config, fader, native_holder, rgb, sprite, text, widget
from layout import ACROSS, BOTTOM, DOWN, FILL, RIGHT, group, layer
from art import dot, label, path, rect, symbol

PAPER, PANEL, RAIL = '#101012', '#202024', '#434349'
WHITE, GRAY, TANGERINE = '#f7f7f9', '#aaaab3', '#ff8048'


def materials(accent=TANGERINE, paper=PAPER, panel=PANEL):
    for key, color in {
        'wasabi.list.background': paper, 'wasabi.list.text': WHITE,
        'wasabi.list.text.current': accent, 'wasabi.list.text.selected': WHITE,
        'wasabi.list.text.selected.background': '#383438', 'wasabi.window.background': paper,
        'wasabi.border.sunken': RAIL, 'wasabi.scrollbar.background': PANEL,
        'wasabi.list.column.background': PANEL,
    }.items():
        ET.SubElement(ELEMENTS, 'color', id=key, value=rgb(color))
    for name, ink in [('paper', paper), ('panel', panel), ('line', '#2a2a2d'),
                      ('progress', WHITE), ('marker', accent)]:
        sprite(name, 4, 4, rect(0, 0, 4, 4, 0, ink))
    for name, size in [('seek', 12), ('volume', 18), ('balance', 18), ('band', 19)]:
        for state, ink in [('cap', WHITE), ('hot', TANGERINE)]:
            sprite(name+'.'+state, size, size, dot(size/2, size/2, size/2, ink))


def mark(icon, x, y, n, ink):
    if icon == 'menu':
        return ''.join(dot(x+i, y, 2.15, ink) for i in (-8, 0, 8))
    if icon == 'pause':
        return ''.join(rect(x+i, y-12, 8, 24, 2.5, ink) for i in (-11, 3))
    if icon == 'star':
        shape = path('M12 2L15.1 8.6L22 9.5L17 14.6L18.3 22L12 18.4L5.7 22L7 14.6L2 9.5L9 8.6Z',
                     ink, 1.6, ink if ink == TANGERINE else 'none')
    elif icon in ('next', 'prev'):
        shape = (path('M4 5Q4 3 6 4L17 11Q18.5 12 17 13L6 20Q4 21 4 19Z', ink, 1, ink)
                 + rect(17.5, 3.5, 3.5, 17, 1.6, ink))
        if icon == 'prev':
            shape = '<g transform="translate(24 0) scale(-1 1)">' + shape + '</g>'
    else:
        return symbol(icon, x, y, n, ink)
    return f'<g transform="translate({x-n/2} {y-n/2}) scale({n/24})">{shape}</g>'


def key(p, name, x, y, w, h, tip, *, icon=None, size=22, ink=WHITE, title='',
        action='', cfg='', selected=False, primary=False, **attrs):
    if action:
        attrs['action'] = action
    if cfg:
        attrs['cfgattrib'] = config(cfg)
    states = [('image', 'idle', ink), ('downImage', 'down', TANGERINE)]
    if selected or cfg:
        states.append(('activeImage', 'lit', TANGERINE))
    for attr, state, color in states:
        g = ''
        if primary:
            g = dot(w/2, h/2, 33 if state == 'down' else 36, TANGERINE)
            color = PAPER
        if title:
            g += label(w/2, h/2+5, title, 15, color, -.25)
        else:
            g += mark(icon or name, w/2, h/2, size, color)
        attrs[attr] = sprite(('star' if icon == 'star' else name)+'.'+state, w, h, g)
    return widget(p, 'togglebutton' if cfg else 'button', name, x, y, w, h, tooltip=tip, **attrs)


def tools():
    p = group('tools')
    g = rect(0, 0, 328, 134, 20, PANEL) + symbol('speaker', 25, 34, 20, WHITE)
    g += rect(51, 32, 218, 4, 2, '#616168') + rect(16, 66, 296, 1, 0, RAIL)
    sprite('sheet', 328, 134, g)
    layer(p, 'sheet', 0, 0, 328, 134)
    fader(p, 'volume', 'VOLUME', 43, 9, 234, 50, 'Volume')
    key(p, 'dismiss', 277, 10, 48, 48, 'Close', icon='close', size=19)
    widget(p, 'group', 'balance', 54, 78, 220, 44)
    balance = group('balance')
    track = label(15, 27, 'L', 14, GRAY) + label(205, 27, 'R', 14, GRAY)
    track += rect(35, 20, 150, 4, 2, '#616168') + rect(109, 16, 2, 12, 1, GRAY)
    sprite('pan.rail', 220, 44, track)
    layer(balance, 'pan.rail', 0, 0, 220, 44)
    fader(balance, 'pan', 'PAN', 26, 0, 168, 44, 'Balance')
    fade = key(p, 'crossfade', 256, 78, 44, 44, 'Crossfade', cfg='crossfade', icon='fade')
    fade.set('visible', '0')
    key(p, 'stop', 276, 78, 44, 44, 'Stop', action='STOP')


def queue():
    p = group('queue')
    sprite('heading', 140, 50, label(0, 35, 'Play queue', 23, WHITE, -.65, 'start'))
    layer(p, 'heading', 20, 6, 140, 50)
    text(p, 'length', 'pe_info', 152, 8, -214, 45, 16, GRAY, align='right', **ACROSS)
    key(p, 'add', -58, 8, 48, 44, 'Open music', action='EJECT', size=25, **RIGHT)
    native_holder(p, 'playlist', PLAYLIST, 8, 64, -16, -72)
    return p


def equalizer_bank():
    p = group('bank')
    key(p, 'eq.power', 7, 9, 54, 46, 'Equalizer on or off', icon='power',
        action='EQ_TOGGLE', selected=True)
    key(p, 'presets', 266, 9, 84, 46, 'EQ presets', action='EQ_PRESETS', title='Presets')
    widget(p, 'eqvis', 'curve', 75, 12, 178, 40, colortop=rgb(TANGERINE),
           colormiddle=rgb(WHITE), colorbottom=rgb(TANGERINE), colorpreamp=rgb(GRAY))
    sprite('pre', 336, 46, label(6, 28, 'Preamp', 14, WHITE, 0, 'start') +
           rect(87, 21, 234, 4, 2, RAIL))
    layer(p, 'pre', 12, 64, 336, 46)
    fader(p, 'preamp', 'EQ_BAND', 90, 65, 252, 44, 'Preamp', param='preamp')
    sprite('rail', 24, 160, rect(10, 0, 4, 160, 2, RAIL) + rect(6, 79.5, 12, 1, 0, GRAY))
    captions = ''
    for i, freq in enumerate(['60', '170', '310', '600', '1k', '3k', '6k', '12k', '14k', '16k']):
        x = 27 + 34*i
        layer(p, 'rail.'+freq, x-12, 127, 24, -182, 'rail', **DOWN)
        fader(p, f'band.{i+1}', 'EQ_BAND', x-16, 119, 32, -166, freq+' Hz', param=str(i+1),
              orientation='vertical', **DOWN)
        captions += label(x, 19, freq, 11, GRAY)
    sprite('freq', 360, 30, captions)
    layer(p, 'freq', 0, -42, 360, 30, **BOTTOM)


def browser():
    p = group('alpaca.library.inline')
    key(p, 'full.library', 76, 276, 208, 48, 'Open Media Library', action='TOGGLE',
        param='ml', title='Open Media Library', ink=TANGERINE)
    p = group('ribbon')
    layer(p, 'panel', 0, 0, 0, 0, **FILL)
    # A separate cut keeps the grooves distinct at thumbnail size.
    g = rect(0, 0, 50, 50, 0, '#ff6032')
    for r in range(30, 3, -4):
        g += dot(25-r*.22, 25-r*.16, r, PAPER) + dot(25-r*.22, 25-r*.16, r-2.5, '#ff6032')
    sprite('small.print', 50, 50, g + dot(25, 25, 4, PAPER) + dot(25, 25, 1, WHITE))
    layer(p, 'small.print', 14, 12, 50, 50)
    widget(p, 'AlbumArt', 'thumbnail', 14, 12, 50, 50)
    text(p, 'mini.title', 'songname', 77, 11, -185, 26, 19, WHITE, bold='1', ticker='1', **ACROSS)
    text(p, 'mini.artist', 'songalbum', 77, 36, -185, 23, 16, GRAY, ticker='1', **ACROSS)
    widget(p, 'button', 'return.player', 0, 0, -105, 74, tooltip='Return to player', **ACROSS)
    key(p, 'mini.play', -105, 10, 50, 54, 'Play', icon='play', size=24, action='PLAY', **RIGHT)
    key(p, 'mini.pause', -105, 10, 50, 54, 'Pause', icon='pause', action='PAUSE', visible='0', **RIGHT)
    key(p, 'mini.next', -55, 10, 50, 54, 'Next', icon='next', size=24, action='NEXT', **RIGHT)
    widget(p, 'progressgrid', 'mini.progress', 0, 0, 0, 2, middle='marker', ghost='1', **ACROSS)


def tabs(accent=TANGERINE, effects='Equalizer'):
    p = group('navigation')
    for i, (name, title, icon) in enumerate([('now', 'Player', 'vis'), ('library', 'Library', 'library'),
                                              ('queue', 'Queue', 'queue'), ('eq', effects, 'eq')]):
        opts = {}
        for attr, state, ink in [('image', 'idle', GRAY), ('activeImage', 'lit', accent),
                                 ('downImage', 'press', WHITE)]:
            g = symbol(icon, 45, 25, 23, ink) + label(45, 52, title, 12, ink, -.1)
            opts[attr] = sprite('nav.'+name+'.'+state, 90, 66, g)
        widget(p, 'button', 'tab.'+name, 108*i + 9, 0, 90, 66, tooltip=title, **opts)
    layer(p, 'indicator', 43, 0, 22, 2, 'marker')


def layout():
    main = ET.SubElement(WAL, 'container', id='main', name='Alpaca', default_visible='1')
    p = ET.SubElement(main, 'layout', id='normal', w='432', h='740', background='paper', minimum_w='432',
                      minimum_h='500', maximum_w='1600', maximum_h='1200')
    layer(p, 'alpaca.portrait', 0, 0, 0, 0, 'paper', **FILL)
    widget(p, 'group', 'header', 0, 0, 0, 50, **ACROSS)
    widget(p, 'group', 'playing', 0, 50, 432, 324, relatw='0', relath='0')
    widget(p, 'group', 'queue', 0, 0, 432, 600, visible='0')
    for name in ['mixer', 'alpaca.library.inline']:
        widget(p, 'group', name, 0, 0, 432, 600, visible='0', relatw='0', relath='0')
    widget(p, 'group', 'ribbon', 0, 600, 432, 74, visible='0')
    widget(p, 'group', 'deck', 0, 374, 432, 300)
    widget(p, 'group', 'tools', 16, 292, 328, 134, visible='0')
    layer(p, 'alpaca.landscape', 0, -66, 1, 1, 'line', **BOTTOM, relatw='0')
    widget(p, 'group', 'navigation', 0, 674, 432, 66)
    widget(p, 'layer', 'resize', -12, -12, 12, 12, resize='bottomright', **RIGHT, **BOTTOM)
    ET.SubElement(p, 'script', id='fit', file='scripts/signal.maki')
    return p
