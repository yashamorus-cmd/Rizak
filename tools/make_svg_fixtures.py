#!/usr/bin/env python3
"""Тестові SVG і їхній габарит за Inkscape — незалежна перевірка читання (crates/formats/tests/svg).

Запуск: python3 tools/make_svg_fixtures.py  (потрібен Inkscape 1.x)
"""
import json, re, subprocess
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
OUT = ROOT / "crates/formats/tests/svg"
# Inkscape зі snap бачить лише теку користувача, тож тимчасові файли лежать у проєкті
TMP = ROOT / "target/svg-fixtures"

NS = 'xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" xmlns:inkscape="http://www.inkscape.org/namespaces/inkscape"'
PEN = 'fill="none" stroke="#ff0000" stroke-width="0.1"'


def svg(attrs, body):
    return f'<?xml version="1.0" encoding="UTF-8"?>\n<svg {NS} {attrs}>\n{body.strip()}\n</svg>\n'


# Без нахилених rect з rx: Inkscape малює їхні кути кривими Безьє з похибкою в кілька мікрометрів, а ми — точними дугами
FILES = {
    "shapes_mm": svg('width="200mm" height="100mm" viewBox="0 0 200 100"', f'''
<g {PEN}>
<line x1="12.5" y1="8.25" x2="40" y2="30"/>
<rect x="50" y="10" width="30" height="20"/>
<rect x="90" y="10" width="30" height="20" rx="4"/>
<rect x="130" y="10" width="30" height="20" rx="6" ry="3"/>
<circle cx="25" cy="60" r="17.3"/>
<ellipse cx="70" cy="60" rx="20" ry="9"/>
<polyline points="100,50 110,70 120,50 130,70"/>
<polygon points="150,50 193.7,60 160,91.4"/>
</g>'''),
    "path_commands": svg('width="120mm" height="120mm" viewBox="0 0 120 120"', f'''
<g {PEN}>
<path d="M10 10 L20 15 H35 V25 L10 25 Z m30 0 l10 5 h15 v10 l-25 0 z"/>
<path d="M10 40 C10 30 40 30 40 40 S70 50 70 40 c0 -10 15 -10 15 0 s15 15 25 3"/>
<path d="M10 70 Q20 50 30 70 T50 70 q10 25 20 0 t20 5"/>
<path d="M10 100a10 6 0 0 1 20 0a5 5 0 1 0 10 0l3 .5.5-3zM60 100A12 7 35 1 1 75 95"/>
</g>'''),
    "arcs": svg('width="100mm" height="80mm" viewBox="0 0 100 80"', f'''
<g {PEN}>
<path d="M20 20A10 10 0 0 0 30 30"/>
<path d="M50 20A10 10 0 1 0 60 30"/>
<path d="M20 50A10 10 0 0 1 30 60"/>
<path d="M50 50A10 10 0 1 1 60 60"/>
<path d="M75 20A8 3 30 1 0 80 25"/>
<path d="M75 50A1 2 20 0 1 90 58"/>
</g>'''),
    "transforms": svg('width="150mm" height="150mm" viewBox="0 0 150 150"', f'''
<g {PEN} transform="translate(20 30) rotate(25)">
<rect x="5" y="5" width="30" height="12" transform="skewX(20)"/>
<g transform="scale(-1 1) translate(-60 0)"><path d="M0 0h20a8 8 0 0 1 8 8v10z"/></g>
<circle cx="40" cy="50" r="9" transform="scale(1.5 .7) skewY(-12)"/>
<path transform="matrix(.5 .2 -.3 .9 50 10) rotate(40 10 10)" d="M0 0C20 0 30 30 10 40A20 9 15 0 0 40 50"/>
</g>'''),
    "inches_fit": svg('width="6in" height="4in" viewBox="-10 20 100 100" preserveAspectRatio="xMaxYMin meet"', f'''
<g {PEN}><rect x="0" y="25" width="50" height="60"/><path d="M60 30a15 15 0 1 1 5 30"/></g>'''),
    "stretched_pt": svg('width="360pt" height="20pc" viewBox="0 0 100 100" preserveAspectRatio="none"', f'''
<g {PEN}><circle cx="30" cy="40" r="20"/><rect x="60" y="20" width="25" height="60" ry="5"/></g>'''),
    "px_no_viewbox": svg('width="400px" height="300px"', f'''
<g {PEN}><rect x="1cm" y="10mm" width="1in" height="36pt"/><ellipse cx="50%" cy="50%" rx="100" ry="40"/></g>'''),
    "use_symbol": svg('width="100mm" height="100mm" viewBox="0 0 100 100"', f'''
<defs><g id="part"><path d="M0 0h10v5a5 5 0 0 1-10 0z"/></g>
<symbol id="sign" viewBox="0 0 20 10"><circle cx="10" cy="5" r="4"/><path d="M1 5h18"/></symbol></defs>
<g {PEN}>
<use xlink:href="#part" x="10" y="10"/>
<use href="#part" transform="rotate(30) scale(2 -2)" x="20" y="-20"/>
<use href="#sign" x="50" y="60" width="40" height="30"/>
</g>'''),
    # габарит усього аркуша з вкладеним svg Inkscape рахує без його viewBox (хоча малює правильно), тому міряємо саму фігуру
    "nested_svg": svg('width="100mm" height="100mm" viewBox="0 0 100 100"', f'''
<svg x="5" y="55" width="30" height="40" viewBox="0 0 60 60" {PEN}><path id="measure" d="M6 3h40v50a20 20 0 0 1 -40 0z"/></svg>'''),
    "layers": svg('width="80mm" height="60mm" viewBox="0 0 80 60"', '''
<style>.cut{fill:none;stroke:red;stroke-width:.1} path.engrave, #mark { fill:none; stroke:#0000FF; stroke-width:.1 }</style>
<g inkscape:groupmode="layer" inkscape:label="Різ" id="layer1"><rect class="cut" x="5.5" y="5" width="60" height="40"/></g>
<g inkscape:groupmode="layer" inkscape:label="Гравіювання" id="layer2" transform="translate(3 2)">
<path class="engrave" d="M10 10q20 45 40 3"/><circle id="mark" cx="66" cy="50" r="5"/></g>'''),
}


def main():
    OUT.mkdir(parents=True, exist_ok=True)
    TMP.mkdir(parents=True, exist_ok=True)
    expected = {}
    for name, text in FILES.items():
        (OUT / f"{name}.svg").write_text(text)
        # Inkscape додає до габариту товщину ліній, тому міряємо копію з нульовою
        thin = TMP / f"{name}.svg"
        thin.write_text(re.sub(r'(stroke-width(?:="|:))[\d.]+', r"\g<1>0", text))
        said = subprocess.run(["inkscape", "--query-all", str(thin)], capture_output=True, text=True, timeout=60, check=True).stdout
        lines = [line.split(",") for line in said.splitlines()]
        line = next((v for v in lines if v[0] == "measure"), lines[0])
        x, y, w, h = map(float, line[1:])
        expected[name] = [round(v * 25.4 / 96, 6) for v in (x, y, w, h)]
        print(name, expected[name])
    (OUT / "expected.json").write_text(json.dumps(expected, indent=1) + "\n")


if __name__ == "__main__":
    main()
