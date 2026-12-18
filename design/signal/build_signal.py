# SPDX-License-Identifier: GPL-3.0-or-later
# /// script
# requires-python = ">=3.11"
# dependencies = ["pillow==13.0.0", "resvg-py==0.5.0"]
# ///
"""Alpaca Signal. Native plug-in surface, switchable analysis and a MAKI meter."""
import math
import sys
from pathlib import Path
import xml.etree.ElementTree as ET

sys.dont_write_bytecode = True
HERE = Path(__file__).resolve().parent
sys.path.append(str(HERE.parent / "wal"))
import maki
from art import ROOT, alpaca, dot, gradient, label, path, rect, symbol
import make
from make import ELEMENTS, FILES, INFO, WAL, rgb, sprite, text, widget
from layout import ACROSS, BOTTOM, DOWN, FILL, RIGHT, group, layer
from panels import WHITE, browser, key, layout, mark, materials, equalizer_bank, queue, tabs, tools

OUT = ROOT / 'mobile/skins'
AMBER, MILK, DIM = '#ff893c', '#f3f5f6', '#abb2b7'
GLASS, BLACK = '#0b0e11', '#060709'


def ring(x, y, radius, stroke, weight=1):
    return f'<circle cx="{x}" cy="{y}" r="{radius}" stroke="{stroke}" stroke-width="{weight}" fill="none"/>'


def surface(p, name, x, y, w, h, content, **attrs):
    sprite(name, w, h, content)
    return layer(p, name, x, y, w, h, **attrs)


def housing(height):
    g = gradient('face', ['#35373a', '#24272a', '#1d1f22'])
    g += rect(0, 0, 432, height, 0, 'url(#face)')
    # Fine, directional grain. Keep it well below the contrast of the labels.
    for y in range(1, height, 2):
        g += f'<g opacity=".028">{rect(0, y, 432, .45, 0, "#ffffff")}</g>'
    return g + rect(0, 0, 432, 1, 0, '#4a4b4e') + rect(0, height-1, 432, 1, 0, BLACK)


def header():
    p = group('header')
    sprite('fascia', 432, 50, housing(50))
    layer(p, 'fascia', 0, 0, 0, 50, **ACROSS)
    logo = alpaca(0, 1, 25) + label(30, 21, 'Alpaca', 19, MILK, -.8, 'start')
    sprite('brand', 105, 28, logo)
    widget(p, 'layer', 'brand', 13, 10, 105, 28, image='brand', move='1')
    for name, title, x, w, tip in [
        ('art', 'ART', -316, 46, 'Album artwork'),
        ('vis', 'VIS', -270, 44, 'Live visualizer'),
        ('scope', 'METERS', -226, 64, 'Audio meters and spectrum'),
        ('tracks', 'QUEUE', -162, 64, 'Queue above the player'),
        ('effects', 'DSP', -98, 48, 'Effects above the player'),
    ]:
        opts = {}
        for attr, state, c in [('image', 'idle', '#bfc3c6'), ('activeImage', 'active', AMBER),
                               ('downImage', 'down', WHITE)]:
            g = label(w/2, 28, title, 12, c, .7)
            g += rect(w/2-9, 36, 18, 2, 1, c if state != 'idle' else '#111214')
            opts[attr] = sprite(name+'.'+state, w, 48, g)
        widget(p, 'button', 'source.'+name, x, 0, w, 48, tooltip=tip, **opts, **RIGHT)
    key(p, 'menu', -48, 1, 44, 46, 'Main menu', action='MENU', **RIGHT)


def screen():
    p = group('playing')
    # The host owns the pixels and gestures inside this exact rectangle.
    # No HUD or transparent button covers the native Metal or GL surface.
    layer(p, 'back', 0, 0, 0, 0, 'well', **FILL)
    widget(p, 'windowholder', 'visualizer', 8, 4, -16, -8, hold='guid:avs',
           autofocus='0', autoclose='1', autoopen='1', autoavailable='0', **FILL)
    widget(p, 'group', 'scope', 8, 4, -16, -8, visible='0', **FILL)
    widget(p, 'group', 'art', 8, 4, -16, -8, visible='0', **FILL)
    for name, kind in [('tracks', 'queue'), ('effects', 'rack')]:
        widget(p, 'windowholder', 'player.'+name, 0, 0, 0, 0, hold='guid:alpaca.'+kind, visible='0', **FILL)
    p = group('art')
    widget(p, 'group', 'sleeve', 50, 0, 316, 316)
    p = group('sleeve')
    layer(p, 'fallback', 0, 0, 0, 0, 'missing', **FILL)
    widget(p, 'AlbumArt', 'album', 0, 0, 0, 0, **FILL)
    p = group('scope')
    widget(p, 'windowholder', 'alpaca.scope.inline', 0, 0, 0, 0, hold='guid:alpaca.scope', **FILL)
    widget(p, 'group', 'scope.basic', 0, 0, 0, 0, **FILL)
    p = group('scope.basic')
    grid = rect(0, 0, 344, 240, 0, '#071211')
    for i in range(11):
        grid += rect(34.4*i, 0, .6, 240, 0, '#183633')
    for i in range(9):
        grid += rect(0, 30*i, 344, .65, 0, '#26443f')
    for i in range(50):
        grid += rect(6.88*i, 72, .6, 5, 0, '#31544b')
    sprite('grid', 344, 240, grid)
    layer(p, 'grid', 0, 0, 0, 0, **FILL)
    widget(p, 'vis', 'trace', 0, 0, 0, 60, relath='2', mode='2', oscstyle='solid',
           colorallosc=rgb('#8dffe6'), ghost='1', **ACROSS)
    widget(p, 'vis', 'analyzer', 0, 60, 0, 40, relaty='2', relath='2', mode='1', peaks='1', bandwidth='thin',
           colorallbands=rgb('#37b79a'), colorbandpeak=rgb('#ffd08c'), ghost='1', **ACROSS)
    widget(p, 'button', 'scope.swap', 0, 0, 0, 0, tooltip='Switch to artwork', **FILL)
    surface(p, 'osc.legend', 9, 6, 116, 16, label(0, 11, 'OSC', 10, '#7dbdb3', 1.4, 'start'))


def dial():
    # The rim is stationary. MAKI moves only the luminous mark on the face.
    cx, cy = 371, 206
    g = gradient('lip', ['#82888a', '#3e4346', '#121315', '#5a5d5e'])
    g += gradient('shaft', ['#e3e3df', '#8d9193', '#45494d', '#808385', '#b0b3b0'])
    g += dot(cx, cy+2, 37, '#0f1011') + dot(cx, cy, 36, 'url(#lip)')
    g += dot(cx, cy, 34.8, BLACK) + dot(cx, cy+1, 31.7, 'url(#shaft)')
    g += dot(cx, cy, 30.7, '#c2c2bf')
    def at(r, a):
        return f'{cx+math.sin(a)*r:.3f} {cy-math.cos(a)*r:.3f}'
    for i in range(360):
        a = i*math.pi/180
        value = int(146 + 38*math.cos(2*a-1) + 22*math.sin(4*a+.62) + 6*math.cos(8*a))
        tone = f'#{value:02x}{value+2:02x}{value+3:02x}'
        g += path(f'M{cx} {cy}L{at(29.9, a)}L{at(29.9, a+0.022)}Z', 'none', 0, tone)
    for i in range(1, 42):
        g += '<g opacity=".11">' + ring(cx, cy, i*.7, '#333738', .27) + '</g>'
    for i in range(31):
        a = math.radians(-135 + 9*i)
        g += path(f'M{at(39,a)}L{at(44 if i%5==0 else 41,a)}',
                  '#d1d1ca' if i%5==0 else '#84878b', 1 if i%5 else 1.5)
    return g


def readouts(p):
    # A moving clip reveals the LED bank without stretching its segments.
    glass = rect(0, 0, 412, 123, 6, '#050608', '#424449', 1)
    glass += rect(2, 2, 408, 119, 5, GLASS) + rect(7, 42, 398, 1, 0, '#282b2e')
    bank = ''
    for i in range(48):
        color = '#ff5941' if i >= 45 else '#ffb444' if i >= 39 else '#7cdbb1'
        glass += rect(7+i*5, 8, 4, 9, .45, '#262d2c' if i < 39 else '#362823')
        bank += rect(i*5, 0, 4, 9, .45, color)
    for i in range(0, 49, 3):
        x = 7+5*i
        glass += rect(x, 20, .8, 3 if i%6 else 5, 0, '#818789')
        if i in (0,12,24,36,42,48):
            glass += label(x+(.9 if i else 5), 36, str(i-48), 9, DIM, .1)
    glass += label(257, 16, 'PK', 9, DIM, .3, 'start')
    glass += label(257, 36, 'dB', 9, DIM, .1, 'start')
    glass += rect(288, 8, 1, 26, 0, '#303338')
    surface(p, 'glass', 10, 4, 412, 123, glass)
    q = group('meter.live')
    surface(q, 'diodes', 0, 0, 240, 9, bank)
    widget(p, 'group', 'meter.live', 17, 12, 240, 9, visible='0')
    surface(p, 'held', 17, 12, 3, 9, rect(0, 0, 3, 9, 0, '#ffefbf'), visible='0')
    for name, mode, visible in [('elapsed', 'timeelapsed', '1'), ('left', 'timeremaining', '0')]:
        text(p, name, mode, 296, 4, 118, 41, 30, AMBER, align='right',
             forcefixed='1', bold='1', timeroffstyle='1', visible=visible)
    widget(p, 'button', 'time.swap', 298, 3, 124, 43, tooltip='Elapsed or remaining time')
    p = group('headline')
    layer(p, 'bezel', 17, 8, 64, 64, 'thumbnail')
    widget(p, 'AlbumArt', 'thumb', 17, 8, 64, 64)
    widget(p, 'group', 'captions', 0, 0, 432, 81)
    captions = group('captions')
    text(captions, 'title', 'songname', 90, 2, 275, 24, 22, MILK, bold='1', ticker='1')
    text(captions, 'artist', 'songartist', 91, 26, 274, 18, 17, '#d4d7d9', ticker='1')
    text(captions, 'albumname', 'songalbum', 91, 44, 274, 18, 16, '#abb2b7', ticker='1')
    text(captions, 'stream.details', '', 91, 62, 274, 17, 14, '#88c4bc', ticker='1')
    widget(p, 'button', 'thumb.art', 10, 0, 76, 80, tooltip='Show album cover')
    widget(p, 'button', 'stream.dsp', 86, 62, 284, 19, tooltip='Open DSP')
    for state, ink in [('normal', DIM), ('down', AMBER)]:
        sprite('info.'+state, 50, 64, ring(25, 32, 11, ink, 1.6) +
               dot(25, 27, 1.5, ink) + rect(23.8, 31, 2.4, 7, 1, ink))
    widget(p, 'button', 'details', 370, 8, 50, 64, action='TRACKINFO', tooltip='File info',
           image='info.normal', downImage='info.down')
    widget(p, 'button', 'empty', 11, 0, 410, 72, tooltip='Choose music', visible='0')


def transport(p):
    g = rect(0, 0, 286, 64, 8, '#090a0b', '#494c50')
    surface(p, 'keys', 11, 173, 286, 64, g)
    for name, x, w in [('prev', 14, 64), ('play', 80, 82), ('pause', 80, 82),
                       ('stop', 164, 64), ('next', 230, 64)]:
        main = name in ('play', 'pause')
        colors = ['#ffa060', '#ff8337', '#ec6318'] if main else ['#53565b', '#414449', '#323539']
        rim = '#ffc18a' if main else '#818489'
        ink = '#27160c' if main else MILK
        opts = {}
        for attr, st, dy in [('image', 'idle', 0), ('downImage', 'down', 2)]:
            keycap = gradient('keytop', colors if not dy else colors[::-1])
            keycap += rect(0, 2, w, 56, 5, '#752d0e' if main else '#18191b')
            keycap += rect(.5, dy+.5, w-1, 54, 4, 'url(#keytop)', rim, .7)
            keycap += mark(name, w/2, 27+dy, 29 if main else 22, ink)
            opts[attr] = sprite(name+'.'+st, w, 58, keycap)
        widget(p, 'button', name, x, 176, w, 58, tooltip=name.title(),
               action=name.upper(), visible='0' if name == 'pause' else '1', **opts)
    for n, x, title in [('shuffle', 20, 'Shuffle'), ('repeat', 116, 'Repeat'), ('open', 212, 'Open')]:
        opts = {}
        for attr, state, ink in [('image', 'idle', '#d2d6d9'), ('activeImage', 'on', AMBER),
                                 ('downImage', 'down', WHITE)]:
            k = symbol('eject' if n == 'open' else n, 38, 15, 20, ink)
            k += label(38, 41, title.upper(), 10, ink, .6)
            opts[attr] = sprite(n+'.'+state, 76, 48, k)
        if n == 'open':
            widget(p, 'button', n, x, 244, 76, 48, tooltip='Play file or folder', action='EJECT', **opts)
        else:
            widget(p, 'togglebutton', n, x, 244, 76, 48, tooltip=title, cfgattrib=make.config(n), **opts)


def deck():
    p = group('deck')
    g = housing(300)
    # Seek rail and ruler on the same axis as the slider's travel.
    g += rect(17, 137, 335, 6, 3, '#090a0b') + rect(17, 143, 335, 1, 0, '#41454a')
    for i in range(51):
        g += rect(17+334*i/50, 148, 1, 6 if i%5==0 else 3, 0, '#95999a' if i%5==0 else '#616569')
    g += dial()
    surface(p, 'worktop', 0, 0, 432, 300, g)
    readouts(p)
    widget(p, 'group', 'headline', 0, 46, 432, 81)
    widget(p, 'progressgrid', 'progress', 17, 138, 335, 4, middle='marker', ghost='1')
    tip = rect(1, 1, 10, 18, 2, '#0b0d0e') + rect(2, 2, 8, 16, 1, '#e8e9e9')
    tip += rect(5, 4, 2, 12, .5, '#494c52')
    sprite('scrub', 12, 20, tip)
    widget(p, 'slider', 'seek', 11, 118, 347, 44, action='SEEK', thumb='scrub',
           downThumb='scrub', tooltip='Seek')
    text(p, 'duration', 'songlength', 360, 127, 57, 25, 17, '#d6d9dc', align='right')
    transport(p)
    surface(p, 'pointer', 368, 179, 6, 6, dot(3, 3, 3, BLACK) + dot(3, 3, 1.85, AMBER))
    widget(p, 'button', 'sound', 324, 163, 94, 85, tooltip='Drag for volume. Tap for playback options.')
    text(p, 'percent', '', 348, 247, 46, 33, 17, MILK, bold='1', align='center')
    widget(p, 'button', 'options.volume', 354, 248, 34, 34, tooltip='Volume and balance')
    key(p, 'softer', 310, 245, 44, 48, 'Volume down', icon='remove', size=18)
    key(p, 'louder', 388, 245, 44, 48, 'Volume up', icon='add', size=18)


def dsp():
    """One rack for all stages, including both EQs."""
    p = group('mixer')
    sprite('dsp.top', 432, 46, housing(46))
    layer(p, 'dsp.top', 0, 0, 0, 46, **ACROSS)
    mark_rack = ''.join(rect(2, 10+i*8, 24, 6, 1, 'none', AMBER, 1.4) +
                        dot(6, 13+i*8, 1.3, AMBER) for i in range(3))
    surface(p, 'dsp.title', 14, 1, 202, 44,
            mark_rack + label(40, 29, 'Effects rack', 18, MILK, -.3, 'start'))
    widget(p, 'group', 'rack', 0, 46, 0, -46, **FILL)
    p = group('rack')
    # Winamp has a native ten-band EQ. Alpaca replaces it with its own rack.
    widget(p, 'group', 'bank', 36, 0, 360, 0, **DOWN)
    equalizer_bank()
    WAL.find("groupdef[@id='bank']/button[@id='presets']").attrib.update(action='MENU', param='presets')
    # Older Alpaca releases can still reach the rack through Preferences.
    surface(p, 'rack.help', 48, 72, 336, 66,
            label(168, 22, 'Effects rack', 18, MILK) +
            label(168, 49, 'Open Effects in Preferences or update Alpaca.', 13, DIM), visible='0')
    widget(p, 'windowholder', 'rack.host', 0, 0, 0, 0, hold='guid:alpaca.rack', **FILL)
    ET.SubElement(ELEMENTS, 'color', id='alpaca.rack.accent', value=rgb(AMBER))


def slider_cap():
    g = gradient('al', ['#b2b5b7', '#5a5e63', '#383b3f', '#232529', '#66696c'])
    g += rect(0, 1, 26, 31, 4, '#060709') + rect(1, 1, 24, 28, 3, 'url(#al)')
    for y in (6, 9, 21, 24):
        g += rect(5, y, 16, 1, .5, '#141618') + rect(5, y+1, 16, .6, .3, '#767a7b')
    g += rect(1, 13, 24, 6, 0, '#101112') + rect(2, 14.5, 22, 3, .6, AMBER)
    sprite('rack.cap', 26, 32, g)
    g = gradient('rim', ['#a8acb0', '#575b60', '#383a40', '#61666a'])
    g += rect(0, 0, 28, 22, 3, BLACK) + rect(1, 1, 26, 19, 2, 'url(#rim)')
    g += rect(11, 1, 6, 19, 0, BLACK) + rect(12.5, 2, 3, 17, .5, AMBER)
    sprite('rack.thumb', 28, 22, g)
    # A machined channel and engraved scale on either side of each fader.
    channel = rect(0, 0, 32, 242, 0, '#1c1e21') + rect(1, 0, 30, 240, 0, '#212326')
    channel += rect(12, 0, 8, 242, 3, '#060708', '#40444a')
    for i in range(25):
        w = 8 if i%6 == 0 else 5 if i%3 == 0 else 2.5
        ink = AMBER if i == 12 else '#b6b9ba' if i%6 == 0 else '#737779'
        for x in (10-w, 22):
            channel += rect(x, i*10, w, 1.6 if i%6 == 0 else .9, .35, ink)
    sprite('rack.channel', 32, 242, channel)


def file_info_art():
    """Blank key caps leave source names, translated text and hit areas to the host."""
    sprite('fileinfo.face', 432, 50, housing(50))
    sprite('fileinfo.brand', 105, 28, alpaca(0, 1, 25) + label(30, 21, 'Alpaca', 19, MILK, -.8, 'start'))
    for role, color in [('glass', GLASS),
                        ('readout', '#88c4bc')]:
        ET.SubElement(ELEMENTS, 'color', id='alpaca.fileinfo.' + role, value=rgb(color))
    for state in ['key', 'active', 'down']:
        colors = ['#53565b', '#414449', '#323539']
        rim = '#818489'
        if state == 'active':
            colors = ['#ffa060', '#ff8337', '#ec6318']
            rim = '#ffc18a'
        dy = 2 if state == 'down' else 0
        g = gradient('face', colors[::-1] if dy else colors)
        g += rect(0, 2, 112, 38, 4, '#18191b')
        g += rect(.5, dy+.5, 111, 36, 4, 'url(#face)', rim, .7)
        sprite('fileinfo.' + state, 112, 40, g)
    for state, ink, dy in [('close', MILK, 0), ('pressed', AMBER, 1)]:
        g = gradient('closekey', ['#505358', '#34373a'][::-1 if dy else 1])
        g += rect(0, 0, 36, 34, 5, BLACK, '#54595e', .8)
        g += rect(2, 2+dy, 32, 29, 3, 'url(#closekey)', '#707479', .55)
        g += path(f'M12 {11+dy}l12 12M12 {23+dy}l12 -12', ink, 2)
        sprite('fileinfo.' + state, 36, 34, g)


def rack_art():
    """The host binds these optional high-density sprites to the actual plug-in controls."""
    palette = dict(background='#0d0f11', panel='#25282b', control='#1c1e21',
                   lit='#363b40', edge='#42474c', text=MILK, dim='#abb4bc')
    for role, color in palette.items():
        ET.SubElement(ELEMENTS, 'color', id='alpaca.rack.'+role, value=rgb(color))
    h = 44
    plate = housing(h)
    for x in [4, 428]:
        for y in [5, h-5]:
            plate += dot(x, y, 2.4, '#505457') + dot(x, y-.5, 2.1, '#101214')
            plate += path(f'M{x-1} {y+1}l2 -2', '#757779', .7)
    plate += rect(44, 8, 1, 28, 0, '#16181a')
    sprite('rack.face', 432, h, plate)
    for state, ink in [('on', AMBER), ('off', DIM)]:
        g = rect(1, 1, 26, 26, 3, BLACK, '#54595e', .8)
        g += rect(3, 3, 22, 21, 2, palette['control'])
        g += mark('power', 14, 13, 14, ink)
        g += rect(7, 22, 14, 2, .5, ink if state == 'on' else '#090b0c')
        sprite('rack.'+state, 28, 28, g)
    slider_cap()


def build():
    name = 'Alpaca Signal'
    INFO.find('name').text = name
    INFO.find('version').text = '1.5.5'
    INFO.find('comment').text = 'A live MilkDrop or AVS surface, audio meters, artwork, linked peak meter and volume dial.'
    materials(AMBER, '#0d0f11', '#25282b')
    sprite('well', 4, 4, rect(0, 0, 4, 4, 0, BLACK))
    sleeve = rect(0, 0, 192, 192, 0, '#1e2125')
    for r in range(52, 94, 4):
        sleeve += ring(96, 96, r, '#3c3e43', 1)
    # Render each use at its actual layout size. The cover spans up to 416 units on a phone.
    sleeve += alpaca(56, 56, 80)
    for image, side in [('missing', 416), ('thumbnail', 64)]:
        sprite(image, side, side, f'<g transform="scale({side/192})">{sleeve}</g>')
    header()
    screen()
    deck()
    tools()
    # The deck already has a stop key. Keep the options sheet free of duplicates.
    sheet = WAL.find("groupdef[@id='tools']")
    sheet.remove(sheet.find("button[@id='stop']"))
    playlist = queue()
    widget(playlist, 'windowholder', 'alpaca.queue.inline',
           0, 0, 0, 0, hold='guid:alpaca.queue', **FILL)
    dsp()
    browser()
    library = WAL.find("groupdef[@id='alpaca.library.inline']")
    library.find("button[@id='full.library']").set('visible', '0')
    make.native_holder(library, 'native.ml', make.LIBRARY)
    tabs(AMBER, 'DSP')
    rack_art()
    file_info_art()
    p = layout()
    # Reserve the main content area for the host's on-demand File Info surface.
    widget(p, 'windowholder', 'alpaca.fileinfo.inline', 0, 0, 0, 0,
           hold='guid:alpaca.fileinfo', ghost='1', **FILL)
    maki.script(FILES, 'signal', (HERE / 'signal.m').read_bytes())
    FILES['readme.txt'] = ('Alpaca Signal  •  GPL-3.0-or-later\n'
                           'Winamp uses its own Library, playlist and ten-band EQ. Tap the volume percentage for balance.\n'
                           'In Alpaca, the following additional controls are available.\n'
                           'VIS uses the host visualizer. Tap the picture for another preset, double tap for fullscreen, or hold for options.\n'
                           'METERS shows the waveform and spectrum. Android also offers stereo, levels and a spectrogram.\n'
                           'Tap the plot to hold a reading. Drag to inspect frequency or time.\n'
                           'ART shows the cover. Tap the thumbnail for artwork, the format for DSP and the info button for file details.\n'
                           'The player remembers your tab, display and clock. Use the stars in File Info to rate the song, or tap the same star to clear it.\n'
                           'Use the top Queue or DSP tab to keep the controls in reach, and the bottom tabs for full height.\n'
                           'Open plays a file or folder, replacing the queue. Use Add in Queue to append.\n'
                           'DSP opens the live effects rack. Tap an effect name to reveal its controls.\n'
                           'The meter follows the louder channel of the host tap and holds peaks briefly.\n'
                           'Drag up or down on the dial to change volume. Tap for more controls. Tap the mini player to return from Library.\n').encode()
    make.write_wal(OUT / (name + '.wal'))


if __name__ == '__main__':
    build()
