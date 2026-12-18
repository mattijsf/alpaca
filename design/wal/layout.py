# SPDX-License-Identifier: GPL-3.0-or-later
"""Relative layout flags and reusable XML groups."""
import xml.etree.ElementTree as ET

from make import WAL, widget

ACROSS = dict(relatw='1')
DOWN = dict(relath='1')
BOTTOM = dict(relaty='1')
RIGHT = dict(relatx='1')
FILL = {**ACROSS, **DOWN}


def group(name):
    return ET.SubElement(WAL, 'groupdef', id=name)


def layer(p, name, x, y, w, h, image=None, **attrs):
    return widget(p, 'layer', name, x, y, w, h, image=image or name, ghost='1', **attrs)
