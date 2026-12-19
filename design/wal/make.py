# SPDX-License-Identifier: GPL-3.0-or-later
"""Build one modern skin per process and check its resources before writing it."""
import io
import sys
import xml.etree.ElementTree as ET

from PIL import Image
from resvg_py import svg_to_bytes

from art import ROOT

sys.path.append(str(ROOT / 'apps/android/skin'))
from alpaca import package

WAL = ET.Element('WinampAbstractionLayer', version='1.0')
INFO = ET.SubElement(WAL, 'skininfo')
for field in ('name', 'version', 'author', 'comment'):
    ET.SubElement(INFO, field)
INFO.find('author').text = 'Alpaca'
ELEMENTS = ET.SubElement(WAL, 'elements')
FILES = {}
DENSITIES = (1, 2, 3)
FONTS = [str(ROOT / 'core/resources/fonts' / f'LiberationSans{cut}.ttf') for cut in ('', '-Bold')]


def rgb(color):
    return ','.join(str(c) for c in bytes.fromhex(color[1:]))


def sprite(name, w, h, content):
    """Render the vector master at 4x and sample it separately for each density."""
    if f'img/{name}.png' in FILES:
        return name
    svg = (f'<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}">'
           f'{content}</svg>')
    png = svg_to_bytes(svg_string=svg, zoom=4, skip_system_fonts=True, font_files=FONTS)
    master = Image.open(io.BytesIO(png))
    for scale in DENSITIES:
        suffix = '' if scale == 1 else f'@{scale}x'
        im = master.resize((scale*w, scale*h), Image.Resampling.LANCZOS)
        buf = io.BytesIO()
        im.save(buf, format='PNG')
        FILES[f'img/{name}{suffix}.png'] = buf.getvalue()
    ET.SubElement(ELEMENTS, 'bitmap', id=name, file=f'img/{name}.png')
    return name


PLAYLIST = '{45F3F7C1-A6F3-4EE6-A15E-125E92FC3F8D}'
LIBRARY = '{6B0EDF80-C9A5-11D3-9F26-00C04F39FFC6}'


def config(name):
    if name in ('shuffle', 'repeat'):
        return PLAYLIST + ';' + name.title()
    return 'Alpaca;' + name


def native_holder(parent, name, guid, x=0, y=0, w=0, h=0):
    return widget(parent, 'windowholder', name, x, y, w, h, hold='guid:' + guid,
                  relatw='1', relath='1', autofocus='0', wantfocus='1',
                  autoclose='1', autoopen='1', autoavailable='0', visible='1')


def widget(parent, tag, name, x, y, w, h, **attrs):
    # Winamp normally derives the hit region from opaque pixels in the button image.
    if tag in ('button', 'togglebutton'):
        attrs.setdefault('rectrgn', '1')
    if tag == 'windowholder' and attrs.get('hold') == 'guid:avs':
        attrs.setdefault('visible', '0')
    return ET.SubElement(parent, tag, id=name, x=str(x), y=str(y), w=str(w), h=str(h), **attrs)


def text(parent, name, display, x, y, w, h, size, color, **attrs):
    widget(parent, 'text', name, x, y, w, h, display=display, fontsize=str(size),
           color=rgb(color), valign='center', **attrs)


def fader(parent, name, action, x, y, w, h, tip, **attrs):
    cap = {'PAN': 'balance', 'SEEK': 'seek', 'EQ_BAND': 'band', 'VOLUME': 'volume'}[action]
    widget(parent, 'slider', name, x, y, w, h, action=action, thumb=cap+'.cap',
           downThumb=cap+'.hot', hoverThumb=cap+'.hot', tooltip=tip, **attrs)


def write_wal(destination):
    """Validate opt-in native features before shipping any generated skin."""
    for layout in WAL.iter('layout'):
        if WAL.find(f"./elements/bitmap[@id='{layout.get('background')}']") is None:
            raise ValueError(f"{layout.get('id')} needs an explicit layout background")
    for holder in WAL.iter('windowholder'):
        if holder.get('hold', '').lower() == 'guid:avs' and holder.get('visible') != '0':
            raise ValueError('Defer native visualizers until explicitly selected')
    for node in WAL.iter('togglebutton'):
        name = node.get('id')
        if name in ('shuffle', 'repeat') and node.get('cfgattrib') != config(name):
            raise ValueError(f'{name} needs a native Winamp configuration binding')
    for node in WAL.iter('script'):
        if node.get('file') not in FILES:
            raise ValueError(f"Missing script {node.get('file')}")
    for bitmap in WAL.iter('bitmap'):
        image = bitmap.get('file')
        master = Image.open(io.BytesIO(FILES[image]))
        for density in DENSITIES[1:]:
            name = image.removesuffix('.png') + f'@{density}x.png'
            if Image.open(io.BytesIO(FILES[name])).size != (master.width*density, master.height*density):
                raise ValueError(f'Bad density companion {name}')
    ET.indent(WAL)
    FILES['skin.xml'] = ET.tostring(WAL, encoding='utf-8', xml_declaration=True)
    destination.parent.mkdir(exist_ok=True, parents=True)
    package.write(destination, FILES)
