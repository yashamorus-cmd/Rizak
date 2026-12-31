#!/usr/bin/env python3
"""Перевіряє DXF, записані тестом dxf_save, незалежною бібліотекою ezdxf: audit, габарити, шари, довжини.
Запуск: cargo test -p rizak-formats, потім python3 tools/check_saved.py [тека із записаними файлами]"""
import json, math, pathlib, sys
import ezdxf

ROOT = pathlib.Path(__file__).parent.parent
saved = pathlib.Path(sys.argv[1]) if len(sys.argv) > 1 else ROOT / 'target/tmp/saved'
expected = json.loads((ROOT / 'crates/formats/tests/dxf/expected.json').read_text())
UNITS = {0: 1, 1: 25.4, 4: 1}  # файли без одиниць тест вважає міліметрами

def pieces(e):
    """(точки, довжина) — як у make_fixtures.py, але без блоків: у записаних файлах їх немає."""
    t = e.dxftype()
    if t == 'LWPOLYLINE':
        for x in e.virtual_entities(): yield from pieces(x)
    elif t == 'LINE': yield [e.dxf.start, e.dxf.end], e.dxf.start.distance(e.dxf.end)
    elif t in ('CIRCLE', 'ARC'):
        turn = 360 if t == 'CIRCLE' else (e.dxf.end_angle - e.dxf.start_angle) % 360 or 360
        yield list(e.flattening(1e-5)), e.dxf.radius * math.radians(turn)
    elif t in ('ELLIPSE', 'SPLINE'):
        if t == 'SPLINE':
            c = e.construction_tool(); k = c.knots(); lo, hi = k[c.order - 1], k[c.count]
            v = list(c.points([lo + (hi - lo) * i / 20000 for i in range(20001)]))
        else: v = list(e.flattening(1e-6))
        yield v, sum(p.distance(q) for p, q in zip(v, v[1:]))
    else: raise ValueError(f'зайвий об\'єкт {t}')

def measure(doc):
    lengths, pts = {}, []
    for e in doc.modelspace():
        for v, length in pieces(e):
            pts += v; lengths[e.dxf.layer] = lengths.get(e.dxf.layer, 0) + length
    return lengths, [min(p.x for p in pts), min(p.y for p in pts), max(p.x for p in pts), max(p.y for p in pts)]

bad = 0
missing = {n for n, w in expected.items() if w['imported']} - {f.stem for f in saved.glob('*.dxf')}
if missing: sys.exit(f'немає файлів {sorted(missing)} у {saved}: спершу запустіть cargo test -p rizak-formats')
for f in sorted(saved.glob('*.dxf')):
    doc = ezdxf.readfile(f)
    audit = doc.audit()
    errors = [f'audit: {e.message}' for e in audit.errors + audit.fixes]
    if (doc.dxfversion, doc.header['$INSUNITS'], doc.header['$MEASUREMENT']) != ('AC1024', 4, 1): errors.append('версія або одиниці')
    want = expected.get(f.stem)
    if want:
        k = UNITS[want['units']]
        lengths, box = measure(doc)
        if len(doc.modelspace()) < want['imported']: errors.append(f"об'єктів {len(doc.modelspace())} замість {want['imported']}")
        if any(abs(a - b * k) > 0.001 for a, b in zip(box, want['bounds'])): errors.append(f"габарит {box} замість {want['bounds']}")
        if lengths.keys() != want['length'].keys(): errors.append(f"шари {[*lengths]} замість {[*want['length']]}")
        errors += [f'довжина на «{l}» {lengths.get(l)} замість {w * k}' for l, w in want['length'].items() if abs(lengths.get(l, 0) - w * k) > 0.001]
    bad += bool(errors)
    print('ПОМИЛКА' if errors else 'гаразд ', f.name, *errors, sep='\n    ' if errors else ' ')
print(f'з помилками: {bad}')
sys.exit(bad > 0)
