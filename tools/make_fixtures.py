#!/usr/bin/env python3
"""Створює тестові DXF і очікувані числа. Рахує незалежна бібліотека ezdxf, а не Rizak.
Потрібно: pip install ezdxf. Запуск: python3 tools/make_fixtures.py"""
import json, math, pathlib
import ezdxf

OUT = pathlib.Path(__file__).parent.parent / 'crates/formats/tests/dxf'
GOOD = {'LINE', 'CIRCLE', 'ARC', 'ELLIPSE', 'LWPOLYLINE', 'POLYLINE', 'SPLINE'}
expected = {}

def count(doc, layout):
    """(імпортуємо, пропускаємо), якщо розкрити всі блоки."""
    a = b = 0
    for e in layout:
        if e.dxftype() == 'INSERT':
            x, y = count(doc, doc.blocks[e.dxf.name])
            n = max(e.dxf.column_count, 1) * max(e.dxf.row_count, 1)
            a, b = a + x * n, b + y * n + len(e.attribs)
        elif e.dxftype() in GOOD: a += 1
        else: b += 1
    return a, b

def leaves(e, parent=None):
    layer = parent if parent and e.dxf.layer == '0' else e.dxf.layer
    if e.dxftype() == 'INSERT':
        for one in e.multi_insert() if e.mcount > 1 else [e]:
            for x in one.virtual_entities(): yield from leaves(x, layer)
    elif e.dxftype() in GOOD: yield layer, e

def pieces(e):
    """(точки, довжина). Дуги — за формулою, бо ezdxf.path наближає їх кривими Безьє."""
    t = e.dxftype()
    if t in ('LWPOLYLINE', 'POLYLINE'):
        for x in e.virtual_entities(): yield from pieces(x)
    elif t == 'LINE': yield [e.dxf.start, e.dxf.end], e.dxf.start.distance(e.dxf.end)
    elif t in ('CIRCLE', 'ARC'):
        turn = 360 if t == 'CIRCLE' else (e.dxf.end_angle - e.dxf.start_angle) % 360 or 360
        yield list(e.flattening(1e-5)), e.dxf.radius * math.radians(turn)
    else:
        if t == 'SPLINE':
            # лише справжній діапазон кривої: за його межами e.flattening() дає хибні точки в незакріплених сплайнів
            c = e.construction_tool(); k = c.knots(); lo, hi = k[c.order - 1], k[c.count]
            v = list(c.points([lo + (hi - lo) * i / 20000 for i in range(20001)]))
        else: v = list(e.flattening(1e-6))
        yield v, sum(p.distance(q) for p, q in zip(v, v[1:]))

def measure(doc):
    lengths, pts = {}, []
    known = {n.lower(): n for n in (ezdxf.lldxf.encoding.decode_dxf_unicode(l.dxf.name) for l in doc.layers)}
    for layer, e in (x for e in doc.modelspace() for x in leaves(e)):
        layer = ezdxf.lldxf.encoding.decode_dxf_unicode(layer)
        layer = known.get(layer.lower(), layer)  # DXF не розрізняє регістр у назвах шарів
        for v, length in pieces(e):
            pts += v; lengths[layer] = lengths.get(layer, 0) + length
    box = [min(p.x for p in pts), min(p.y for p in pts), max(p.x for p in pts), max(p.y for p in pts)] if pts else None
    return lengths, box

def case(name, fill, version='R2010', units=4):
    doc = ezdxf.new(version)
    doc.header['$INSUNITS'] = units
    for n, c in (('Різ', 1), ('Гравіювання', 5), ('Лише в блоці', 3)): doc.layers.add(n, color=c)
    fill(doc, doc.modelspace())
    doc.saveas(OUT / f'{name}.dxf')
    doc = ezdxf.readfile(OUT / f'{name}.dxf')
    lengths, box = measure(doc)
    good, bad = count(doc, doc.modelspace())
    expected[name] = {'imported': good, 'skipped': bad, 'bounds': box, 'length': lengths, 'units': units if version != 'R12' else 0}

def block(d):
    b = d.blocks.new('Деталь', base_point=(1, 1))
    b.add_line((0, 0), (10, 5)); b.add_arc((5, 0), 3, 10, 250, dxfattribs={'layer': 'Лише в блоці'})
    add = b.add_polyline2d if d.dxfversion == 'AC1009' else b.add_lwpolyline
    add([(0, 0, 0.5), (8, 0, 0), (8, 4, -1)], format='xyb', close=True)
    return b

def everything(d, m):
    L = {'layer': 'Різ'}
    m.add_line((0, 0), (100, 0.123456789), dxfattribs=L); m.add_circle((50, 50), 12.5, dxfattribs=L); m.add_arc((20, 20), 7.25, 350, 200, dxfattribs=L)
    pts = [(0, 0, 0), (40, 0, 0.4142135623730951), (50, 10, -1), (50, 30, 0.2), (0, 30, 0)]
    if d.dxfversion == 'AC1009': m.add_polyline2d(pts, format='xyb', close=True, dxfattribs=L)
    else:
        m.add_lwpolyline(pts, format='xyb', close=True, dxfattribs=L)
        m.add_spline_control_frame([(0, 0), (10, 20), (30, 5), (45, 30), (60, 0)], dxfattribs={'layer': 'Гравіювання'})
        m.add_ellipse((80, 20), (15, 5), 0.4, 0.3, 5.1, dxfattribs=L)
        m.add_hatch(color=2, dxfattribs=L).paths.add_polyline_path([(0, 0), (10, 0), (10, 10)], is_closed=True); m.add_mtext('Кирилиця їєґ', dxfattribs=L)
    m.add_text('Напис Її', height=5, dxfattribs=L)
    block(d)
    b = d.blocks.new('Вузол'); b.add_blockref('Деталь', (10, 10), dxfattribs={'xscale': -2, 'yscale': 2, 'rotation': 30, **L}); b.add_circle((0, 0), 4)
    m.add_blockref('Вузол', (200, 100), dxfattribs={'rotation': 45, 'layer': 'Гравіювання'})

FLIP = {'extrusion': (0, 0, -1)}
for v in ('R12', 'R2000', 'R2007', 'R2018'): case(f'all_{v}', everything, v)
case('arc_flipped', lambda d, m: m.add_arc((20, 20), 5, 0, 100, dxfattribs=FLIP))
case('circle_flipped', lambda d, m: m.add_circle((20, 20), 5, dxfattribs=FLIP))
case('polyline_flipped', lambda d, m: m.add_lwpolyline([(10, 0, 0.3), (30, 0, 0), (30, 10, 0)], format='xyb', dxfattribs=FLIP))
case('ellipse_flipped', lambda d, m: m.add_ellipse((20, 20), (15, 5), 0.4, 0.3, 2.1, dxfattribs=FLIP))
case('insert_flipped', lambda d, m: (block(d), m.add_blockref('Деталь', (100, 7), dxfattribs={'rotation': 20, **FLIP})))
case('insert_array', lambda d, m: (block(d), m.add_blockref('Деталь', (100, 0), dxfattribs={'column_count': 3, 'row_count': 2, 'column_spacing': 20, 'row_spacing': 15, 'rotation': 30, 'xscale': 2, 'yscale': 2, 'layer': 'Різ'})))
case('insert_uneven', lambda d, m: (block(d), m.add_blockref('Деталь', (100, 0), dxfattribs={'xscale': 3, 'yscale': 1, 'rotation': 15})))
case('insert_mirrored', lambda d, m: (block(d), m.add_blockref('Деталь', (100, 0), dxfattribs={'yscale': -1})))
case('polyline_heavy', lambda d, m: (m.add_polyline2d([(0, 0, 1), (10, 0, 0), (10, 10, 0)], format='xyb', close=True), m.add_polyline3d([(0, 0, 0), (5, 5, 0), (9, 1, 0)])))
case('spline_weights', lambda d, m: m.add_rational_spline([(1, 0), (1, 1), (0, 1), (-1, 1), (-1, 0)], [1, 0.7, 1, 0.7, 1], degree=2))
case('spline_closed', lambda d, m: m.add_spline().set_closed([(0, 0, 0), (20, 0, 0), (20, 20, 0), (0, 20, 0)]))
case('unitless', lambda d, m: m.add_line((0, 0), (30, 40)), units=0)
case('inches', lambda d, m: m.add_circle((1, 1), 1), units=1)
case('unsupported', lambda d, m: (m.add_line((0, 0), (10, 10)), m.add_point((5, 5)), m.add_solid([(0, 0), (10, 0), (0, 10), (10, 10)]), m.add_mline([(0, 0), (50, 0), (50, 30)]), m.add_xline((0, 0), (1, 1))))

case('layer_case', lambda d, m: (d.layers.add('Cut', color=1), m.add_line((0, 0), (10, 0), dxfattribs={'layer': 'cut'}), m.add_line((0, 5), (10, 5), dxfattribs={'layer': 'CUT'}), m.add_line((0, 9), (7, 9), dxfattribs={'layer': 'Різ'}), m.add_line((0, 12), (3, 12), dxfattribs={'layer': 'РІЗ'})))

def cp1251(d, m): d.encoding = 'cp1251'; d.header['$DWGCODEPAGE'] = 'ANSI_1251'; m.add_line((0, 0), (10, 0), dxfattribs={'layer': 'Різ'})
case('cp1251', cp1251, 'R2000')

(OUT / 'expected.json').write_text(json.dumps(expected, ensure_ascii=False, indent=1) + '\n')
print(len(expected), 'файлів')
