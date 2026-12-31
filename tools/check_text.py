#!/usr/bin/env python3
"""Незалежна звірка crates/text: контури й ширини проти справжніх HarfBuzz і FreeType (системні бібліотеки)
та Inkscape (текст → контури з командного рядка).

    cargo build -p rizak-text --examples
    python3 tools/check_text.py target/debug/examples/dump            # усі шрифти системи: HarfBuzz і FreeType
    python3 tools/check_text.py target/debug/examples/dump --inkscape # лише кілька шрифтів через Inkscape
"""
import ctypes as C
import json
import re
import subprocess
import sys
import tempfile
from pathlib import Path
from xml.etree import ElementTree

SIZE = 100.0  # кегль, мм
UK = ["Їжак", "Ґанок з'їв", "об’єднання", "АВТО То", "AVATo fi", "Щєї ґі ЙУТ,", "О о В б Д 8 & @"]
hb = C.CDLL("libharfbuzz.so.0")
P = C.c_void_p
for name in ["blob_create_from_file", "face_create", "font_create", "buffer_create", "buffer_get_glyph_infos", "buffer_get_glyph_positions", "draw_funcs_create", "set_create", "unicode_funcs_get_default"]:
    getattr(hb, "hb_" + name).restype = P
COMMON = [int.from_bytes(t, "big") for t in (b"Zyyy", b"Zinh", b"Zzzz")]


class Info(C.Structure):
    _fields_ = [("id", C.c_uint32), ("mask", C.c_uint32), ("cluster", C.c_uint32), ("a", C.c_uint32), ("b", C.c_uint32)]


class Pos(C.Structure):
    _fields_ = [("xa", C.c_int32), ("ya", C.c_int32), ("xo", C.c_int32), ("yo", C.c_int32), ("v", C.c_uint32)]


def bezier(a, p):
    """Той самий відрізок як кубічна крива."""
    mix = lambda u, v, k: (u[0] + (v[0] - u[0]) * k, u[1] + (v[1] - u[1]) * k)
    if len(p) == 1:
        return [a, mix(a, p[0], 1 / 3), mix(a, p[0], 2 / 3), p[0]]
    if len(p) == 2:
        return [a, mix(a, p[0], 2 / 3), mix(p[1], p[0], 2 / 3), p[1]]
    return [a, *p]


class Pen:
    """Контури як списки кубічних відрізків, без відрізків нульової довжини й контурів без площі."""

    def __init__(self, eps=0.0):
        self.out, self.at, self.start, self.eps = [], None, None, eps

    def move(self, x, y):
        self.close()
        self.out.append([])
        self.start = self.at = (x, y)

    def to(self, *p):
        if any(abs(q[i] - self.at[i]) > self.eps for q in p for i in (0, 1)):
            self.out[-1].append(bezier(self.at, p))
        self.at = p[-1]

    def close(self):
        if self.at != self.start:
            self.to(self.start)

    def done(self):
        self.close()
        cross = lambda s, p: (s[3][0] - s[0][0]) * (p[1] - s[0][1]) - (s[3][1] - s[0][1]) * (p[0] - s[0][0])
        flat = lambda c: all(abs(cross(s, p)) < 1e-6 for s in c for p in s[1:3])
        return [c for c in self.out if len(c) > 2 or (c and not flat(c))]


FUNC = {n: C.CFUNCTYPE(None, P, P, P, *[C.c_float] * n, P) for n in (2, 4, 6)}


class HarfBuzz:
    def __init__(self, path, index, freetype=False):
        self.face = P(hb.hb_face_create(P(hb.hb_blob_create_from_file(str(path).encode())), index))
        self.font = P(hb.hb_font_create(self.face))
        self.em = hb.hb_face_get_upem(self.face)
        if freetype:  # контури й ширини літер дає FreeType, без підгонки під пікселі; він рахує в 1/64
            self.em *= 64
            hb.hb_font_set_scale(self.font, self.em, self.em)
            hb.hb_ft_font_set_funcs(self.font)
            hb.hb_ft_font_set_load_flags(self.font, 2)
        self.pen, self.x, self.y = Pen(), 0, 0
        shift = lambda a: [(a[i] + self.x, a[i + 1] + self.y) for i in range(0, len(a), 2)]
        self.funcs = P(hb.hb_draw_funcs_create())
        line = lambda f, d, s, *a: self.pen.to(*shift(a[:-1]))
        self.keep = [FUNC[2](lambda f, d, s, *a: self.pen.move(*shift(a[:-1])[0])), FUNC[2](line), FUNC[4](line), FUNC[6](line)]
        for name, f in zip(["move_to", "line_to", "quadratic_to", "cubic_to"], self.keep):
            getattr(hb, f"hb_draw_funcs_set_{name}_func")(self.funcs, f, None, None)

    def text(self, s):
        """Контури рядка й ширина в одиницях шрифту."""
        self.pen, x = Pen(), 0
        b, raw, n = P(hb.hb_buffer_create()), s.encode(), C.c_uint()
        hb.hb_buffer_add_utf8(b, raw, len(raw), 0, len(raw))
        hb.hb_buffer_guess_segment_properties(b)
        hb.hb_shape(self.font, b, None, 0)
        info = C.cast(hb.hb_buffer_get_glyph_infos(b, C.byref(n)), C.POINTER(Info))
        pos = C.cast(hb.hb_buffer_get_glyph_positions(b, C.byref(n)), C.POINTER(Pos))
        for i in range(n.value):
            if info[i].id:  # символів, яких немає, Rizak не малює
                self.x, self.y = x + pos[i].xo, pos[i].yo
                hb.hb_font_draw_glyph(self.font, info[i].id, self.funcs, None)
                x += pos[i].xa
        return self.pen.done(), x

    def letters(self):
        """Кілька перших літер шрифту одного письма — для шрифтів без кирилиці."""
        s, out, c, script = P(hb.hb_set_create()), "", C.c_uint32(0x9F), None
        hb.hb_face_collect_unicodes(self.face, s)
        while len(out) < 12 and hb.hb_set_next(s, C.byref(c)):
            own = hb.hb_unicode_script(P(hb.hb_unicode_funcs_get_default()), c.value)
            if chr(c.value).isalpha() and own not in COMMON and script in (None, own):
                out, script = out + chr(c.value), own
        return out


def rizak(dump, path, index, text):
    r = subprocess.run([dump, str(path), str(index), str(SIZE), text], capture_output=True, text=True)
    if r.returncode:
        raise RuntimeError(r.stderr.strip())
    d, pen = json.loads(r.stdout), Pen()
    for degree, p in d["shapes"]:
        pen.move(*p[0])
        for i in range(1, len(p), degree):
            pen.to(*map(tuple, p[i : i + degree]))
    return d, pen.done()


def worst(a, b, k):
    """Найбільша різниця координат відповідних керівних точок; None — різна будова. Контур може починатися з іншої точки."""
    if [len(c) for c in a] != [len(c) for c in b]:
        return None
    gap = lambda c, d: max(abs(p[i] - q[i] * k) for s, t in zip(c, d) for p, q in zip(s, t) for i in (0, 1))
    return max((min(gap(c, d[n:] + d[:n]) for n in range(len(d))) for c, d in zip(a, b)), default=0.0)


def everything(dump, fonts):
    for name, freetype in [("HarfBuzz", False), ("FreeType", True)]:
        top, wide, seen, bad, texts = 0.0, 0.0, 0, [], 0
        for family, style, _, _, uk, index, path in fonts:
            if "OldHungarian" in path:
                continue  # письмо справа наліво за Unicode, а HarfBuzz сам напрямку не вгадує
            h = HarfBuzz(path, int(index), freetype)
            for text in UK if uk == "true" else ["AVATo fi", h.letters()]:
                d, got = rizak(dump, path, index, text)
                want, width = h.text(text)
                k = SIZE / h.em
                diff, w = worst(got, want, k), abs(d["lines"][0] - width * k)
                texts += 1
                if diff is None or diff > 1e-3 or w > 1e-3:
                    bad.append(f"{path}#{index} «{text}»: точки {diff}, ширина {w:.4f}, контурів {len(got)} / {len(want)}")
                else:
                    top, wide = max(top, diff), max(wide, w)
            seen += 1
        print(f"{name}: накреслень {seen}, рядків {texts}, кегль {SIZE:g} мм; найбільша різниця: точки {top:.7f} мм, ширина {wide:.7f} мм; не збіглося {len(bad)}")
        print(*[f"  {b}" for b in bad], sep="\n", end="")


def path_data(d, pen):
    """Атрибут d у межах того, що пише Inkscape."""
    t = re.findall(r"[A-Za-z]|-?\d*\.?\d+(?:e-?\d+)?", d)
    i, cmd, at, start = 0, "", (0.0, 0.0), (0.0, 0.0)
    count = {"m": 2, "l": 2, "h": 1, "v": 1, "q": 4, "c": 6}
    while i < len(t):
        if t[i].isalpha():
            cmd, i = t[i], i + 1
            if cmd in "zZ":
                pen.close()
                at = start
                continue
        n, rel = count[cmd.lower()], cmd.islower()
        v, i = [float(x) for x in t[i : i + n]], i + n
        if cmd in "hH":
            v = [v[0] + at[0] * rel, at[1]]
        elif cmd in "vV":
            v = [at[0], v[0] + at[1] * rel]
        else:
            v = [x + at[j % 2] * rel for j, x in enumerate(v)]
        p = [(v[j], v[j + 1]) for j in range(0, len(v), 2)]
        if cmd in "mM":
            pen.move(*p[0])
            start, cmd = p[0], "l" if rel else "L"
        else:
            pen.to(*p)
        at = p[-1]


def inkscape(dump, fonts):
    wanted = [("DejaVu Sans", "Book"), ("DejaVu Serif", "Bold Italic"), ("Liberation Sans", "Regular"), ("Nimbus Roman", "Regular"), ("Lato", "Regular"), ("Noto Sans", "Regular")]
    ns, top = "http://www.w3.org/2000/svg", 0.0
    for family, style, bold, italic, _, index, path in fonts:
        if (family, style) not in wanted:
            continue
        look = f"font-family:'{family}';font-size:{SIZE:g}px;font-weight:{'bold' if bold == 'true' else 'normal'};font-style:{'italic' if italic == 'true' else 'normal'}"
        for text in UK:
            with tempfile.TemporaryDirectory(dir=Path(dump).parent) as t:
                src, out = Path(t, "a.svg"), Path(t, "b.svg")
                src.write_text(f'<svg xmlns="{ns}" width="1000mm" height="300mm" viewBox="0 0 1000 300"><text x="0" y="0" style="{look}">{text.replace("&", "&amp;")}</text></svg>', encoding="utf8")
                r = subprocess.run(["/snap/bin/inkscape", str(src), "--export-text-to-path", "--export-plain-svg", f"--export-filename={out}"], capture_output=True, text=True)
                if not out.exists():
                    raise SystemExit(r.stderr)
                pen = Pen(2e-3)  # відносні координати з округленням: контур змикається не точно
                for p in ElementTree.parse(out).iter(f"{{{ns}}}path"):
                    path_data(p.get("d"), pen)
            (_, got), want = rizak(dump, path, index, text), [[[(x, -y) for x, y in s] for s in c] for c in pen.done()]
            diff = worst(got, want, 1.0)
            print(f"Inkscape, {family} {style} «{text}»: контурів {len(got)} / {len(want)}, точки {diff}")
            top = max(top, diff or 0.0)
    print(f"Inkscape: найбільша різниця точок {top:.6f} мм")


if __name__ == "__main__":
    dump = sys.argv[1]
    fonts = [l.split("\t") for l in subprocess.run([dump, "-"], capture_output=True, text=True, check=True).stdout.splitlines()]
    (inkscape if "--inkscape" in sys.argv else everything)(dump, fonts)
