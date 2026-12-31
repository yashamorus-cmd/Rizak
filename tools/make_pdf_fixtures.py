#!/usr/bin/env python3
"""Тестові PDF для перевірки читання (crates/formats/tests/pdf). Їх роблять чужі програми, а не Rizak:

  ink_*    — тестові SVG через Inkscape; очікуваний габарит той самий, що в tests/svg/expected.json
  gs_*     — ті самі креслення, переписані Ghostscript (інша будова файла, шифрування)
  cairo_*  — сторінки, намальовані cairo
  raw_*    — складені тут побайтно: те, чого згадані програми не пишуть; очікувані числа пораховано вручну
  *.svg    — кожен PDF очима poppler (pdftocairo -svg): друга незалежна звірка

Запуск: python3 tools/make_pdf_fixtures.py  (потрібні Inkscape 1.x, gs, poppler-utils, python3-cairo)
"""
import json, os, re, shutil, subprocess, zlib
from pathlib import Path

os.environ.update(SOURCE_DATE_EPOCH="0", TZ="UTC")
import cairo

ROOT = Path(__file__).resolve().parent.parent
SVG = ROOT / "crates/formats/tests/svg"
OUT = ROOT / "crates/formats/tests/pdf"
# Inkscape зі snap бачить лише теку користувача, тож тимчасові файли лежать у проєкті
TMP = ROOT / "target/pdf-fixtures"
MM = 72 / 25.4
RED = "1 0 0 RG 0.1 w"


def run(*args):
    subprocess.run([str(a) for a in args], check=True, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)


# ---------------------------------------------------------------- побайтовий PDF

def stream(data, extra="", filters=None):
    data = data if isinstance(data, bytes) else data.encode("latin-1")
    if filters is None:
        data, filters = zlib.compress(data), "/FlateDecode"
    filters = f"/Filter {filters}" if filters else ""
    return f"<< /Length {len(data)} {filters} {extra} >>\nstream\n".encode("latin-1") + data + b"\nendstream"


def raw(name, objects, root=1):
    """objects: {номер: текст або байти}; звичайна таблиця xref."""
    out, at = bytearray(b"%PDF-1.7\n%\xe2\xe3\xcf\xd3\n"), {}
    for n, body in objects.items():
        at[n] = len(out)
        out += f"{n} 0 obj\n".encode() + (body if isinstance(body, bytes) else body.encode("latin-1")) + b"\nendobj\n"
    start, size = len(out), max(objects) + 1
    out += f"xref\n0 {size}\n0000000000 65535 f \n".encode()
    for n in range(1, size):
        out += (f"{at[n]:010} 00000 n \n" if n in at else "0000000000 00000 f \n").encode()
    out += f"trailer\n<< /Size {size} /Root {root} 0 R >>\nstartxref\n{start}\n%%EOF\n".encode()
    (OUT / f"{name}.pdf").write_bytes(out)


def packed(name, objects, streams):
    """Те саме, але словники — в потоці об'єктів, а таблиця — потік із передбаченням PNG."""
    out, rows = bytearray(b"%PDF-1.5\n%\xe2\xe3\xcf\xd3\n"), {0: (0, 0, 65535)}
    pack, table = max([*objects, *streams]) + 1, max([*objects, *streams]) + 2
    head, body = "", ""
    for i, (n, text) in enumerate(objects.items()):
        head += f"{n} {len(body)} "
        body += text + " "
        rows[n] = (2, pack, i)
    streams = {**streams, pack: stream(head + body, f"/Type /ObjStm /N {len(objects)} /First {len(head)}")}
    for n, data in streams.items():
        rows[n] = (1, len(out), 0)
        out += f"{n} 0 obj\n".encode() + data + b"\nendobj\n"
    start = len(out)
    rows[table] = (1, start, 0)
    old, data = bytes(7), b""
    for n in range(table + 1):
        a, b, c = rows.get(n, (0, 0, 0))
        new = bytes([a]) + b.to_bytes(4, "big") + c.to_bytes(2, "big")
        data += b"\x02" + bytes((x - y) & 255 for x, y in zip(new, old))
        old = new
    out += f"{table} 0 obj\n".encode()
    out += stream(data, f"/Type /XRef /W [1 4 2] /Index [0 {table + 1}] /Size {table + 1} /Root 1 0 R /DecodeParms << /Predictor 12 /Columns 7 >>")
    out += f"\nendobj\nstartxref\n{start}\n%%EOF\n".encode()
    (OUT / f"{name}.pdf").write_bytes(out)


def page(content, box, extra="", resources="<< >>", more=None, catalog=""):
    return {
        1: f"<< /Type /Catalog /Pages 2 0 R {catalog} >>",
        2: f"<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [{box}] >>",
        3: f"<< /Type /Page /Parent 2 0 R /Contents 4 0 R /Resources {resources} {extra} >>",
        4: stream(content),
        **(more or {}),
    }


def ascii85(data):
    out = ""
    for i in range(0, len(data), 4):
        part = data[i:i + 4]
        v = int.from_bytes(part.ljust(4, b"\0"), "big")
        s = "".join(chr(33 + v // 85 ** k % 85) for k in (4, 3, 2, 1, 0))
        out += "z" if s == "!!!!!" and len(part) == 4 else s[:len(part) + 1]
    return (out + "~>").encode()


def lzw(data):
    """Справжній LZW зі словником; ширина коду зростає на крок раніше (EarlyChange 1)."""
    table, width, cur, following = {bytes([i]): i for i in range(256)}, 9, b"", 258
    bits = f"{256:09b}"
    for b in data:
        if cur + bytes([b]) in table:
            cur += bytes([b])
            continue
        bits += f"{table[cur]:0{width}b}"
        table[cur + bytes([b])] = following
        following += 1
        if following + 1 > 1 << width:
            width += 1
        cur = bytes([b])
    bits += f"{table[cur]:0{width}b}"
    if following + 2 > 1 << width:
        width += 1
    bits += f"{257:0{width}b}"
    bits += "0" * (-len(bits) % 8)
    return int(bits, 2).to_bytes(len(bits) // 8, "big")


def utf16(s):
    return "<FEFF" + s.encode("utf-16-be").hex().upper() + ">"


# Кути 10…40 × 5…20 мм і крива, що виходить за них до 50 × 45 мм; усе в міліметрах через cm
CORNER = f"q {MM} 0 0 {MM} 0 0 cm {RED} 10 5 m 40 5 l 40 20 l h S 10 30 m 10 50 50 50 50 30 c S Q"
W, H = 100 * MM, 60 * MM


def make_raw():
    box = f"0 0 {W} {H}"
    for turn in (90, 180, 270):
        raw(f"raw_rotate{turn}", page(CORNER, box, f"/Rotate {turn}"))
    raw("raw_crop", page(CORNER, f"-50 -20 {W + 50} {H + 20}", f"/CropBox [{5 * MM} {2 * MM} {90 * MM} {55 * MM}] /Rotate -90"))
    raw("raw_userunit", page(CORNER, box, "/UserUnit 10"))
    # форма у формі: кожна зі своєю матрицею, внутрішня бере ресурси зовнішньої
    raw("raw_forms", page(f"{RED} /Outer Do q 0 1 -1 0 200 0 cm /Outer Do Q 5 5 10 10 re S", box, resources="<< /XObject << /Outer 5 0 R >> >>", more={
        5: stream("0 0 20 10 re S q 1 0 0 1 50 0 cm /Inner Do Q /Loop Do", "/Type /XObject /Subtype /Form /BBox [0 0 500 500] /Matrix [2 0 0 2 10 20] /Resources << /XObject << /Inner 6 0 R /Loop 5 0 R >> >>"),
        6: stream("0 0 m 10 0 l 10 10 l s /Inner Do", "/Type /XObject /Subtype /Form /BBox [0 0 500 500] /Matrix [0.5 0 0 1 0 3]"),
    }))
    line = lambda y: f"10 {y} m 100 {y} l S"
    raw("raw_layers", page(
        f"{RED} /OC /Cut BDC {line(10)} {line(20)} EMC 0 0 1 RG /OC /Eng BDC {line(30)} /Span BMC {line(35)} EMC /OC /Hid BDC {line(40)} EMC {line(45)} EMC "
        f"/OC /Set BDC {line(50)} EMC /OC /Twin BDC {line(60)} EMC /Artifact <</Type /Page>> BDC 0 1 0 RG {line(70)} EMC /F Do {line(90)}", box,
        resources="<< /Properties << /Cut 10 0 R /Eng 11 0 R /Hid 12 0 R /Set 13 0 R /Twin 14 0 R >> /XObject << /F 5 0 R >> >>",
        catalog="/OCProperties << /OCGs [10 0 R 11 0 R 12 0 R 14 0 R] /D << /Order [10 0 R 11 0 R 12 0 R 14 0 R] /OFF [12 0 R] >> >>",
        more={
            5: stream(line(80), "/Type /XObject /Subtype /Form /BBox [0 0 500 500] /OC 11 0 R"),
            10: f"<< /Type /OCG /Name {utf16('Різання — ґанок')} >>",
            11: r"<< /Type /OCG /Name (Engrave \205 \(0,5\)) >>",
            12: f"<< /Type /OCG /Name {utf16('Прихований')} >>",
            13: "<< /Type /OCMD /OCGs [10 0 R 11 0 R] >>",
            14: f"<< /Type /OCG /Name {utf16('Різання — ґанок')} >>",
        }))
    parts = [f"{RED} 10 10 m 60 10 l S ", "10 20 40 30 re S ", "100 50 m 100 90 150 90 150 50 c S ", "10 80 m 40 95 l S " + "% a long, long comment " * 40]
    data = [p.encode("latin-1") for p in parts]
    raw("raw_filters", {
        **page("", box), 3: "<< /Type /Page /Parent 2 0 R /Contents [4 0 R 5 0 R 6 0 R 7 0 R] >>",
        4: stream(ascii85(zlib.compress(data[0])), filters="[/ASCII85Decode /FlateDecode]"),
        5: stream(data[1].hex().encode() + b">", filters="/ASCIIHexDecode"),
        6: stream(bytes([len(data[2]) - 1]) + data[2] + b"\xe1\x20\x80", filters="/RunLengthDecode"),
        7: stream(lzw(data[3]), filters="/LZWDecode"),
    })
    objects = page("", box)
    del objects[4]
    packed("raw_packed", objects, {4: stream(CORNER)})
    # усе, що не переноситься; у двійкових даних картинки є «EI» між пробілами
    tricky = b"\x00 EI \x01\xff\x80 EI\n\x07\x10"
    content = f"""{RED} 0 0 {W} {H} re W n
BT /F1 12 Tf 10 100 Td (Raw \\(text\\)) Tj ET BT /F1 12 Tf 10 120 Td [(A) -20 (B)] TJ ET BT ET
q 50 0 0 50 10 10 cm /Pic Do Q
q 20 0 0 20 100 10 cm BI /W {len(tricky)} /H 1 /BPC 8 /CS /G ID """.encode() + tricky + """ EI Q
q 200 50 30 30 re W* n /Sh sh Q
/Pattern cs /Pat scn 120 50 40 40 re f
[4 2] 0 d 10 150 m 60 150 l S [] 0 d
0 1 1 0 k 20 80 30 30 re B 5 5 m 9 9 l n 70 80 30 30 re
f 100 90 m 120 90 l 120 110 l f
/Zero gs 150 90 10 10 re S /One gs 7 oops
10 60 m 40 60 l S""".encode()
    raw("raw_lost", page(content, box, "/Annots [<< /Type /Annot /Subtype /Square /Rect [1 1 9 9] >> << /Type /Annot /Subtype /Link /Rect [1 1 9 9] >>]", more={
        5: "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>",
        6: stream(bytes(range(48)), "/Type /XObject /Subtype /Image /Width 4 /Height 4 /ColorSpace /DeviceRGB /BitsPerComponent 8"),
        7: "<< /ShadingType 2 /ColorSpace /DeviceRGB /Coords [200 50 230 50] /Function << /FunctionType 2 /Domain [0 1] /C0 [1 0 0] /C1 [0 0 1] /N 1 >> >>",
        8: "<< /Type /Pattern /PatternType 2 /Shading 7 0 R >>",
    }, resources="<< /Font << /F1 5 0 R >> /XObject << /Pic 6 0 R >> /Shading << /Sh 7 0 R >> /Pattern << /Pat 8 0 R >> /ExtGState << /Zero << /CA 0 >> /One << /CA 1 >> >> >>"))
    # справжнього файла Illustrator тут немає: лише його заголовок і PieceInfo
    (OUT / "old_postscript.ai").write_bytes(b"%!PS-Adobe-3.0 \r%%Creator: Adobe Illustrator(R) 8.0\r%%BoundingBox: 0 0 100 100\r%%EndComments\r0 0 m 100 100 L S\r%%EOF\r")
    raw("raw_illustrator", page(CORNER, box, "/PieceInfo << /Illustrator << /LastModified (D:20200101) /Private 5 0 R >> >>",
                                more={5: "<< /AIMetaData 6 0 R /AIPrivateData1 6 0 R >>", 6: stream(b"%!PS-Adobe-3.0 \x00\x01 0 0 m 1 1 L S")}))


# ---------------------------------------------------------------- cairo

def make_cairo():
    surface = cairo.PDFSurface(str(OUT / "cairo_pages.pdf"), 100 * MM, 50 * MM)
    c = cairo.Context(surface)
    for i in range(3):
        c.save()
        c.scale(MM, MM)
        c.set_line_width(0.1)
        c.set_source_rgb(1, 0, 0)
        # діаметр 10 мм, центр (20 + 10·i; 15) від верхнього лівого кута
        c.new_path()
        c.arc(20 + 10 * i, 15, 5, 0, 2 * 3.141592653589793)
        c.close_path()
        c.stroke()
        c.restore()
        c.show_page()
    surface.finish()

    surface = cairo.PDFSurface(str(OUT / "cairo_mixed.pdf"), 100 * MM, 100 * MM)
    c = cairo.Context(surface)
    c.scale(MM, MM)
    c.set_line_width(0.2)
    c.set_source_rgb(0, 0.5, 0)
    c.rectangle(10, 10, 30, 20)
    c.stroke()
    c.select_font_face("sans")
    c.set_font_size(6)
    c.move_to(10, 50)
    c.show_text("Rizak")
    image = cairo.ImageSurface(cairo.FORMAT_RGB24, 8, 8)
    c.set_source_surface(image, 60, 60)
    c.paint()
    fade = cairo.LinearGradient(50, 0, 80, 0)
    fade.add_color_stop_rgb(0, 1, 0, 0)
    fade.add_color_stop_rgb(1, 0, 0, 1)
    c.set_source(fade)
    c.rectangle(50, 10, 30, 20)
    c.fill()
    # напівпрозора група стає вкладеною формою
    c.push_group()
    c.set_source_rgb(0, 0, 1)
    c.move_to(10, 70)
    c.curve_to(10, 90, 40, 90, 40, 70)
    c.close_path()
    c.fill()
    c.pop_group_to_source()
    c.paint_with_alpha(0.5)
    surface.finish()


# ---------------------------------------------------------------- решта

def make_ink():
    for f in sorted(SVG.glob("*.svg")):
        run("/snap/bin/inkscape", f, "--export-type=pdf", f"--export-filename={TMP / f.stem}.pdf")
        shutil.copy(TMP / f"{f.stem}.pdf", OUT / f"ink_{f.stem}.pdf")


def make_gs():
    gs = ["gs", "-q", "-dBATCH", "-dNOPAUSE", "-sDEVICE=pdfwrite"]
    source = OUT / "ink_transforms.pdf"
    run(*gs, "-dCompatibilityLevel=1.4", "-o", OUT / "gs_14.pdf", source)
    run(*gs, "-dCompatibilityLevel=1.7", "-o", OUT / "gs_17.pdf", source)
    run(*gs, "-sOwnerPassword=owner", "-sUserPassword=user", "-dEncryptionR=3", "-dKeyLength=128", "-dCompatibilityLevel=1.4", "-o", OUT / "gs_locked.pdf", source)


def unpacked(b):
    for m in re.finditer(rb"stream\r?\n", b):
        try:
            yield zlib.decompressobj().decompress(b[m.end():])
        except zlib.error:
            pass


def main():
    shutil.rmtree(OUT, ignore_errors=True)
    OUT.mkdir(parents=True)
    TMP.mkdir(parents=True, exist_ok=True)
    make_ink()
    make_raw()
    make_cairo()
    make_gs()
    # [x0, y0, x1, y1] у мм від нижнього лівого кута сторінки, вісь Y угору
    expected = {}
    for name, (x, y, w, h) in json.loads((SVG / "expected.json").read_text()).items():
        box = re.search(rb"/MediaBox \[ 0 0 [\d.]+ ([\d.]+)", (OUT / f"ink_{name}.pdf").read_bytes())
        high = float(box[1]) / MM
        expected[f"ink_{name}"] = [round(v, 6) for v in (x, high - y - h, x + w, high - y)]
    expected["gs_14"] = expected["gs_17"] = expected["ink_transforms"]
    x0, y0, x1, y1 = corner = [10, 5, 50, 45]
    expected.update({
        "raw_rotate90": [y0, 100 - x1, y1, 100 - x0],
        "raw_rotate180": [100 - x1, 60 - y1, 100 - x0, 60 - y0],
        "raw_rotate270": [60 - y1, x0, 60 - y0, x1],
        "raw_crop": [55 - y1, x0 - 5, 55 - y0, x1 - 5],
        "raw_userunit": [10 * v for v in corner],
        "raw_forms": [round(v / MM, 6) for v in (5, 5, 180, 120)],
        "raw_packed": corner,
        "raw_illustrator": corner,
        "cairo_pages": [15, 30, 25, 40],
    })
    (OUT / "expected.json").write_text(json.dumps(expected, indent=1) + "\n")
    for f in sorted(OUT.glob("*.pdf")):
        if f.stem != "gs_locked":
            run("pdftocairo", "-svg", "-f", 1, "-l", 1, "-noshrink", "-nocenter", f, OUT / f"{f.stem}.svg")
    # шлях до теки користувача не має потрапити в репозиторій
    for f in OUT.iterdir():
        for data in [f.read_bytes(), *unpacked(f.read_bytes())]:
            assert str(Path.home()).encode() not in data and Path.home().name.encode() not in data, f


main()
