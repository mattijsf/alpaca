# SPDX-License-Identifier: GPL-3.0-or-later
# /// script
# requires-python = ">=3.11"
# dependencies = ["pillow==13.0.0", "resvg-py==0.5.0"]
# ///
"""Build Folio with the common Walkit Studio compiler and native WAL checks."""
import sys
import xml.etree.ElementTree as ET
from pathlib import Path

sys.dont_write_bytecode = True
HERE = Path(__file__).resolve().parent
sys.path.append(str(HERE.parent / 'wal'))
import make
import maki
from make import ELEMENTS, FILES, INFO, WAL, rgb, sprite, text, widget
from layout import ACROSS, BOTTOM, DOWN, FILL, RIGHT, group, layer
from art import ROOT, alpaca_launcher, dot, label, rect
from printwork import (BLACK, BLUE, EDGE, GREY, PANEL, PAPER, RUST, WHITE, icon,
                       jacket, record, scale, shadow, sleeve_edge)


def swatches():
    palette = dict(background=PAPER, panel=PANEL, control='#e6e3d9', lit='#d4ddfc',
                   edge='#c2c2b9', text=BLACK, dim=GREY, accent=BLUE, onaccent=WHITE)
    colors = {'wasabi.list.background': PAPER, 'wasabi.list.text': BLACK,
              'wasabi.list.text.current': BLUE, 'wasabi.list.text.selected': BLACK,
              'wasabi.list.text.selected.background': palette['lit'], 'wasabi.window.background': PAPER,
              'wasabi.border.sunken': EDGE, 'wasabi.scrollbar.background': PANEL,
              'wasabi.list.column.background': PANEL, 'alpaca.fileinfo.glass': PAPER,
              'alpaca.fileinfo.readout': BLUE}
    for prefix in ('alpaca.list.', 'alpaca.rack.'):
        colors.update({prefix + key: value for key, value in palette.items()})
    for key, value in colors.items():
        ET.SubElement(ELEMENTS, 'color', id=key, value=rgb(value))
    for key, color in [('paper', PAPER), ('ink', BLACK), ('blue', BLUE), ('rule', EDGE), ('white', WHITE)]:
        sprite(key, 4, 4, rect(0, 0, 4, 4, 0, color))


def printed(p, name, x, y, w, h, svg, **attrs):
    return layer(p, name, x, y, w, h, sprite(name, w, h, svg), **attrs)


def button(p, name, x, y, w, h, tip, graphic, action='', *, cfg=False, active=False, **attrs):
    if action:
        attrs['action'] = action
    if cfg:
        attrs['cfgattrib'] = make.config(name)
    for attr, state in [('image', 'idle'), ('downImage', 'press'), ('activeImage', 'on')]:
        if state == 'on' and not (cfg or active):
            continue
        attrs[attr] = sprite(name+'.'+state, w, h, graphic(state))
    if active and not action:
        attrs['hoverImage'] = attrs['activeImage']
    return widget(p, 'togglebutton' if cfg else 'button', name, x, y, w, h, tooltip=tip, **attrs)


def key(p, name, x, y, glyph, tip, action='', w=48, h=48, size=22, ink=BLACK, **attrs):
    def drawing(state):
        g = icon(glyph, w/2, h/2, size, ink if state == 'idle' else BLUE)
        if state == 'press':
            return dot(w/2, h/2, min(w,h)*.43, '#d6dffb') + g
        if state == 'on':
            return g + dot(w/2, h-7, 2.2, BLUE)
        return g
    if not attrs.get('cfg') and not attrs.get('active'):
        attrs['hoverImage'] = sprite(name+'.hover', w, h,
                                     dot(w/2, h/2, min(w,h)*.42, '#e3e7f6') + drawing('hover'))
    return button(p, name, x, y, w, h, tip, drawing, action, **attrs)


def header():
    p = group('header')
    # Share the launcher artwork with File Info at every density.
    size = 38
    logo = sprite('fileinfo.brand', size, size, alpaca_launcher(size, background=BLACK))
    widget(p, 'layer', 'brand', 22, 10, size, size, image=logo, move='1')
    key(p, 'menu', -58, 5, 'menu', 'Main menu', 'MENU', **RIGHT)
    widget(p, 'group', 'views', 108, 0, 216, 60)
    widget(p, 'group', 'section', 0, 0, 0, 60, visible='0', **ACROSS)
    layer(p, 'mast.rule', 22, 59, -44, 1, 'rule', **ACROSS)
    p = group('views')
    for i, (name, title) in enumerate([('art','Sleeve'), ('vis','Vis'), ('scope','Meters')]):
        def draw(state):
            c = {'idle': GREY, 'on': BLUE, 'press': BLACK}[state]
            return label(36, 35, title, 15, c, -.32)
        button(p, 'source.'+name, 72*i, 1, 72, 54, title, draw, active=True)
    layer(p, 'view.mark', 16, 57, 40, 3, 'blue')
    p = group('section')
    text(p, 'section.name', '', 108, 11, -216, 36, 20, BLACK, bold='1', align='center', **ACROSS)
    key(p, 'expand', -110, 6, 'fold', 'Expand the list', **RIGHT)
    key(p, 'collapse', -110, 6, 'extend', 'Show player controls', visible='0', **RIGHT)


def stage():
    p = group('stage')
    widget(p, 'group', 'art', 0, 0, 0, 0, **FILL)
    widget(p, 'windowholder', 'visualizer', 0, 0, 0, 0, hold='guid:avs', **FILL,
           autofocus='0', autoclose='1', autoopen='1', autoavailable='0')
    widget(p, 'group', 'meters', 0, 0, 0, 0, visible='0', **FILL)
    p = group('art')
    # Both the printed art and the live image share one exact square and hit target.
    sprite('record', 420, 420, scale(record(), 0, 0, 420/320))
    sprite('jacket', 420, 420, scale(jacket(), 0, 0, 420/320))
    sprite('edge', 420, 420, scale(sleeve_edge(), 0, 0, 420/320))
    sprite('soft', 352, 360, shadow())
    widget(p, 'group', 'vinyl', 137, 54, 272, 272)
    layer(p, 'shade', 10, 32, 312, 318, 'soft')
    widget(p, 'group', 'sleeve', 22, 48, 284, 284)
    p = group('vinyl')
    layer(p, 'disc', 0, 0, 0, 0, 'record', **FILL)
    widget(p, 'button', 'disc.tap', 0, 0, 0, 0, tooltip='Play or pause', **FILL)
    p = group('sleeve')
    layer(p, 'fallback', 0, 0, 0, 0, 'jacket', **FILL)
    widget(p, 'AlbumArt', 'album', 0, 0, 0, 0, **FILL)
    layer(p, 'paper.edge', 0, 0, 0, 0, 'edge', **FILL)
    widget(p, 'button', 'enlarge', 0, 0, 0, 0, tooltip='Expand or restore the sleeve', **FILL)
    p = group('meters')
    widget(p, 'windowholder', 'alpaca.scope.inline', 0, 0, 0, 0, hold='guid:alpaca.scope', **FILL)
    widget(p, 'group', 'fallback.scope', 0, 0, 0, 0, **FILL)
    p = group('fallback.scope')
    widget(p, 'vis', 'wave', 20, 0, -40, 50, relath='2', mode='2', oscstyle='solid',
           colorallosc=rgb(BLUE), ghost='1', **ACROSS)
    widget(p, 'vis', 'spectrum', 20, 50, -40, 48, relaty='2', relath='2', mode='1', peaks='1',
           bandwidth='thin', colorallbands=rgb(BLACK), colorbandpeak=rgb(RUST), ghost='1', **ACROSS)


def edition():
    p = group('edition')
    layer(p, 'index.rule', 22, 0, 388, 1, 'ink')
    text(p, 'format', '', 22, 5, 270, 31, 14, BLUE, bold='1', ticker='1')
    widget(p, 'button', 'format.dsp', 12, 1, 267, 41, tooltip='Effects rack')
    # Peak bars are clipped strips. No bitmap is generated or recolored per tick.
    stripes = ''.join(rect(i*5, 0, 3.8, 4, 0, RUST if i >= 19 else BLUE) for i in range(22))
    back = ''.join(rect(i*5, 0, 3.8, 4, 0, EDGE) for i in range(22))
    sprite('lit.bars', 110, 4, stripes)
    sprite('unlit.bars', 110, 4, back)
    for name, pos in [('l', 15), ('r', 22)]:
        layer(p, 'vu.'+name, 301, pos, 110, 4, 'unlit.bars')
        widget(p, 'group', 'bar.'+name, 301, pos, 110, 4, visible='0')
        layer(group('bar.'+name), 'lit.'+name, 0, 0, 110, 4, 'lit.bars')
    widget(p, 'button', 'vu.meters', 287, 1, 135, 41, tooltip='Inspect meters')


def controls():
    p = group('deck')
    widget(p, 'group', 'edition', 0, 0, 432, 44)
    widget(p, 'group', 'body', 0, 44, 432, 300)
    p = group('body')
    widget(p, 'group', 'type', 0, 0, 432, 90)
    key(p, 'details', 370, 0, 'info', 'File info and rating', 'TRACKINFO', size=23)
    widget(p, 'button', 'empty', 14, 0, 404, 90, visible='0', tooltip='Choose music in Library')
    t = group('type')
    text(t, 'title', 'songname', 21, 0, 345, 39, 33, BLACK, bold='1', ticker='1')
    text(t, 'artist', 'songartist', 22, 40, 388, 26, 21, BLACK, ticker='1')
    text(t, 'release', 'songalbum', 22, 67, 388, 22, 17, GREY, ticker='1')
    # A graduated paper rule. Major ticks denote tenths, the blade is the actual slider.
    ticks = rect(0, 11, 388, 3, 0, '#b5b7ae')
    for i in range(81):
        n = 9 if i%8 == 0 else 6 if i%4 == 0 else 3
        ticks += rect(.3 + 386*i/80, 10-n, 1, n, 0, GREY if i%8 == 0 else '#aeafa5')
    printed(p, 'ruler', 22, 102, 388, 15, ticks)
    widget(p, 'progressgrid', 'progress', 22, 113, 388, 3, middle='blue', ghost='1')
    for state, c in [('idle', BLUE), ('drag', BLACK)]:
        sprite('blade.'+state, 14, 26, rect(5, 0, 4, 24, .6, c) + rect(0, 0, 14, 4, .6, c))
    widget(p, 'slider', 'seek', 15, 91, 402, 46, action='SEEK', low='0', high='10000',
           thumb='blade.idle', downThumb='blade.drag', tooltip='Seek')
    for name, display in [('elapsed', 'timeelapsed'), ('remaining', 'timeremaining')]:
        text(p, name, display, 22, 129, 96, 25, 16, BLACK, forcefixed='1', timeroffstyle='1',
             visible='1' if name == 'elapsed' else '0')
    widget(p, 'button', 'time.swap', 8, 133, 100, 34, tooltip='Elapsed or remaining')
    text(p, 'duration', 'songlength', 315, 129, 95, 25, 16, GREY, align='right')
    text(p, 'ordinal', '', 126, 128, 180, 27, 14, GREY, align='center')
    widget(p, 'button', 'index.queue', 128, 128, 176, 33, tooltip='View play queue')
    for name, x in [('shuffle', 9), ('prev', 85), ('next', 279), ('repeat', 355)]:
        toggle = name in ('shuffle', 'repeat')
        key(p, name, x, 170, name, 'Previous' if name=='prev' else name.title(),
            '' if toggle else name.upper(), w=68, h=68, cfg=toggle, size=24 if toggle else 31)
    for name in ('play', 'pause'):
        def draw(state):
            return dot(44, 44, 37 if state=='press' else 41, BLACK if state=='press' else BLUE) + icon(name, 44, 44, 32, WHITE)
        hover = sprite(name+'.hover', 88, 88, dot(44, 44, 43, BLUE)+icon(name, 44, 44, 32, WHITE))
        button(p, name, 172, 160, 88, 88, name.title(), draw, name.upper(), hoverImage=hover,
               visible='0' if name=='pause' else '1')
    key(p, 'stop', 315, 251, 'stop', 'Stop', 'STOP', size=20)
    key(p, 'open', 369, 251, 'open', 'Play file or folder', 'EJECT', size=20)
    layer(p, 'divider', 308, 265, 1, 20, 'rule')
    widget(p, 'group', 'level', 0, 251, 304, 48)
    widget(p, 'group', 'balance', 0, 251, 304, 48, visible='0')
    for name, glyph, action in [('level', 'speaker', 'VOLUME'), ('balance', 'pan', 'PAN')]:
        v = group(name)
        key(v, name+'.swap', 10, 0, glyph, 'Show balance' if name=='level' else 'Show volume', size=21,
            ink=BLUE if name=='balance' else BLACK)
        layer(v, name+'.rail', 67, 23, 167, 2, 'rule')
        if name == 'level':
            layer(v, 'volume.fill', 67, 23, 84, 2, 'ink')
            text(v, 'volume.value', '', 244, 0, 51, 48, 15, BLACK, align='right')
        else:
            layer(v, 'center', 150, 15, 1, 18, 'blue')
            printed(v, 'balance.label', 244, 0, 51, 48, label(27, 29, 'L / R', 14, BLUE))
        sprite(name+'.dot', 14, 14, dot(7, 7, 7, BLACK if name=='level' else BLUE))
        widget(v, 'slider', name+'.slider', 60, 0, 181, 48, action=action, thumb=name+'.dot', tooltip=action.title())
    # Preview is placed above the finger, clear of the active slider's travel.
    widget(p, 'group', 'preview', 20, 44, 100, 40, visible='0')
    v = group('preview')
    printed(v, 'label.stock', 0, 0, 100, 40, rect(0, 0, 100, 40, 4, BLUE))
    text(v, 'destination', '', 0, 0, 100, 40, 20, WHITE, align='center', bold='1')


def navigation():
    p = group('navigation')
    layer(p, 'nav.rule', 22, 0, 388, 1, 'ink')
    for i, (name, title) in enumerate([('player','Player'), ('library','Library'), ('queue','Queue'), ('dsp','DSP')]):
        def draw(state):
            c = {'idle': GREY, 'press': BLACK, 'on': BLUE}[state]
            return icon(name, 50, 22, 21, c) + label(50, 50, title, 13, c, -.15)
        button(p, 'tab.'+name, 16+100*i, 2, 100, 62, title, draw, active=True)
    layer(p, 'mark', 22, 0, 88, 4, 'blue')
    p = group('mini')
    layer(p, 'mini.paper', 0, 0, 0, 0, 'panel', **FILL)
    layer(p, 'mini.default', 17, 12, 50, 50, 'jacket')
    widget(p, 'AlbumArt', 'mini.art', 17, 12, 50, 50)
    text(p, 'mini.title', 'songname', 79, 10, -201, 28, 19, BLACK, ticker='1', bold='1', **ACROSS)
    text(p, 'mini.artist', 'songartist', 79, 38, -201, 23, 16, GREY, ticker='1', **ACROSS)
    widget(p, 'button', 'mini.back', 0, 0, -119, 74, tooltip='Back to player', **ACROSS)
    for name in ('play','pause','next'):
        key(p, 'mini.'+name, -64 if name=='next' else -120, 9, name, name.title(), name.upper(),
            w=56, h=56, ink=BLACK if name=='next' else BLUE, size=24,
            visible='0' if name=='pause' else '1', **RIGHT)
    widget(p, 'progressgrid', 'mini.progress', 0, 0, 0, 3, middle='blue', ghost='1', **ACROSS)


def desktop_library():
    # Winamp hosts its browser over these shortcuts. Alpaca desktop opens a
    # separate native window. Android supplies the whole inline browser.
    p = group('alpaca.library.inline')
    widget(p, 'group', 'library.actions', 0, 0, 300, 150)
    make.native_holder(p, 'native.ml', make.LIBRARY)
    menu = group('library.actions')
    for i, (name, glyph, title, action) in enumerate([
            ('full.library', 'library', 'Open Media Library', 'TOGGLE'),
            ('play.file', 'open', 'Open files', 'EJECT'),
            ('append.files', 'queue', 'Add to queue', 'PE_ADD')]):
        def draw(state):
            c = BLUE if not i or state == 'press' else BLACK
            bg = '#d4ddfc' if state == 'press' else PAPER
            return (rect(0, 0, 300, 50, 0, bg) + rect(0, 49, 300, 1, 0, EDGE) +
                    icon(glyph, 18, 25, 22, c) + label(42, 31, title, 17, c, -.2, 'start') +
                    label(284, 31, '›', 22, c))
        button(menu, name, 0, i*50, 300, 50, title, draw, action, **({'param': 'ml'} if i == 0 else {}))


def panels():
    desktop_library()
    p = group('queue')
    make.native_holder(p, 'playlist', make.PLAYLIST, h=-44)
    widget(p, 'group', 'queue.tools', 0, -44, 380, 44, **BOTTOM)
    tools = group('queue.tools')
    for i, (name, title) in enumerate([('add','Add'), ('rem','Remove'), ('sel','Select'),
                                       ('misc','Sort'), ('list','Lists')]):
        button(tools, 'queue.'+name, 76*i, 0, 76, 44, title,
               lambda s: label(38, 27, title, 14, BLUE if s=='idle' else BLACK), 'PE_'+name.upper())
    widget(p, 'windowholder', 'alpaca.queue.inline', 0, 0, 0, 0, hold='guid:alpaca.queue', **FILL)
    p = group('effects')
    widget(p, 'group', 'bank', 36, 0, 360, 0, **DOWN)
    widget(p, 'windowholder', 'rack.host', 0, 0, 0, 0, hold='guid:alpaca.rack', **FILL)
    # Native ten-band fallback, with the same inks as the host rack.
    p = group('bank')
    key(p, 'eq.power', 2, 2, 'power', 'Equalizer on or off', 'EQ_TOGGLE', active=True)
    widget(p, 'eqvis', 'curve', 56, 8, 122, 34, colortop=rgb(BLUE), colormiddle=rgb(BLACK),
           colorbottom=rgb(BLUE), colorpreamp=rgb(GREY))
    button(p, 'presets', 184, 2, 80, 48, 'EQ presets',
           lambda s: label(40, 30, 'Presets', 15, BLUE if s=='idle' else BLACK), 'EQ_PRESETS')
    button(p, 'open.rack', 264, 2, 96, 48, 'Alpaca effects rack',
           lambda s: label(48, 30, 'Open rack', 15, BLUE if s=='idle' else BLACK), 'MENU', param='alpaca:effects')
    printed(p, 'preamp.rail', 10, 52, 340, 42, label(0, 26, 'Preamp', 15, BLACK, 0, 'start')+rect(85, 20, 252, 2, 0, EDGE))
    widget(p, 'slider', 'preamp', 86, 52, 270, 42, action='EQ_BAND', param='preamp', thumb='rack.thumb')
    strip = ''
    for i, f in enumerate(['60','170','310','600','1k','3k','6k','12k','14k','16k']):
        x = 27 + 34*i
        layer(p, 'scale.'+f, x-16, 106, 32, -162, 'rack.channel', **DOWN)
        widget(p, 'slider', 'eq.'+f, x-16, 90, 32, -130, action='EQ_BAND', param=str(i+1),
               thumb='rack.cap', orientation='vertical', **DOWN)
        strip += label(x, 20, f, 11, BLACK)
    printed(p, 'bands', 0, -36, 360, 30, strip, **BOTTOM)


def trim():
    plate = rect(0, 0, 432, 48, 0, PANEL)+rect(0, 47, 432, 1, 0, EDGE)
    sprite('rack.face', 432, 48, plate)
    for name, ink, bg in [('on', WHITE, BLUE), ('off', GREY, PAPER)]:
        sprite('rack.'+name, 28, 28, dot(14, 14, 13, bg)+icon('power',14,14,16,ink))
    g = rect(14, 0, 4, 242, 0, '#b1b2ac')
    for i in range(25):
        n = 10 if i%6==0 else 6 if i%3==0 else 3
        for x in (11-n, 21):
            g += rect(x, i*10, n, 1.6 if i%6==0 else 1, 0, BLUE if i==12 else GREY)
    sprite('rack.channel', 32, 242, g)
    sprite('rack.thumb', 22, 22, dot(11, 11, 10, BLUE)+dot(11, 11, 2, PAPER))
    cap = rect(0, 2, 28, 28, 3, BLACK)+rect(1, 0, 26, 27, 2, BLUE)+rect(1, 13, 26, 2, 0, WHITE)
    sprite('rack.cap', 28, 30, cap)
    sprite('fileinfo.face', 432, 48, plate)
    for name, c in [('key', PANEL), ('active', BLUE), ('down', '#d2daf8')]:
        sprite('fileinfo.'+name, 112, 40, rect(.5, .5, 111, 39, 2, c, EDGE if name=='key' else c))
    for name, c in [('close', BLACK), ('pressed', BLUE)]:
        sprite('fileinfo.'+name, 36, 34, icon('close',18,17,21,c))


def build():
    INFO.find('name').text = 'Alpaca Folio'
    INFO.find('version').text = '1.0'
    INFO.find('comment').text = 'A record sleeve player with a listening desk and expandable library.'
    swatches()
    sprite('panel', 4, 4, rect(0, 0, 4, 4, 0, PANEL))
    header()
    stage()
    edition()
    controls()
    navigation()
    trim()
    panels()
    main = ET.SubElement(WAL, 'container', id='main', name='Alpaca Folio', default_visible='1')
    p = ET.SubElement(main, 'layout', id='normal', w='432', h='860', background='paper',
                      minimum_w='432', minimum_h='584', maximum_w='1800', maximum_h='1500')
    layer(p, 'alpaca.portrait', 0, 0, 0, 0, 'paper', **FILL)
    layer(p, 'alpaca.landscape', 0, 0, 1, 1, 'paper')
    widget(p, 'group', 'header', 0, 0, 432, 60)
    widget(p, 'group', 'stage', 0, 60, 432, 392)
    for name in ['queue', 'effects', 'alpaca.library.inline']:
        widget(p, 'group', name, 0, 60, 432, 662, visible='0')
    layer(p, 'seam', 0, 0, 1, 0, 'rule', visible='0', **DOWN)
    widget(p, 'group', 'deck', 0, 452, 432, 344)
    widget(p, 'group', 'mini', 0, 722, 432, 74, visible='0')
    widget(p, 'group', 'navigation', 0, 796, 432, 64)
    widget(p, 'windowholder', 'alpaca.fileinfo.inline', 0, 0, 0, 0, hold='guid:alpaca.fileinfo', ghost='1', **FILL)
    widget(p, 'layer', 'resize', -12, -12, 12, 12, resize='bottomright', **RIGHT, **BOTTOM)
    ET.SubElement(p, 'script', id='folio', file='scripts/folio.maki')
    maki.script(FILES, 'folio', (HERE / 'folio.m').read_bytes())
    notes = (HERE / 'README.md').read_text(encoding='utf-8')
    FILES['readme.txt'] = notes.partition('## Downloads')[0].encode()
    make.write_wal(ROOT / 'mobile/skins/Alpaca Folio.wal')
    p.attrib.update(w='990', h='620')
    make.write_wal(ROOT / 'core/resources/skins/Alpaca Folio.wal')


if __name__ == '__main__':
    build()
