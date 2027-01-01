#!/usr/bin/env python3
"""Збирає THIRD-PARTY.txt: бібліотеки, з яких складено Rizak, та їхні ліцензії.

Список — усе, що може потрапити у програму на Linux, Windows і macOS (cargo tree),
тексти ліцензій — із самих пакунків у реєстрі cargo. Нічого не встановлює й не завантажує понад те,
що cargo вже взяв для збирання.

    python3 tools/make_licenses.py          # переписати THIRD-PARTY.txt
    python3 tools/make_licenses.py --check  # перевірити, що файл не застарів
"""
import hashlib
import json
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
OUT = ROOT / "THIRD-PARTY.txt"
OURS = "rizak"
# Назви файлів, у яких пакунки тримають ліцензії й повідомлення про авторів.
LICENSE_FILE = re.compile(r"^(licen[sc]e|copying|notice|unlicen[sc]e|copyright|third[_-]party)", re.I)
# Шрифти egui лежать із ліцензіями в підтеці.
EXTRA_DIRS = {"epaint_default_fonts": "fonts"}
TEXT_ENDINGS = ("", ".txt", ".md", ".mit", ".apache", ".apache2", ".zlib", ".bsd")
RULE = "=" * 78


def cargo(*args):
    return subprocess.run(["cargo", *args], cwd=ROOT, check=True, capture_output=True, encoding="utf-8").stdout  # без цього Windows читає вивід у своєму кодуванні


def used():
    """Назва й версія кожного пакунка, який збирається у програму на будь-якій системі."""
    tree = cargo("tree", "-p", OURS, "-e", "normal,build", "--target", "all", "--prefix", "none", "--format", "{p}", "--locked")
    found = set()
    for line in tree.splitlines():
        words = line.split()
        if len(words) >= 2 and words[1].startswith("v"):
            found.add((words[0], words[1][1:]))
    return found


def texts(package):
    """Файли ліцензій пакунка: (назва, текст)."""
    folder = Path(package["manifest_path"]).parent
    folders = [folder] + ([folder / EXTRA_DIRS[package["name"]]] if package["name"] in EXTRA_DIRS else [])
    out = []
    for f in sorted(p for d in folders for p in d.iterdir() if p.is_file()):
        licence = LICENSE_FILE.match(f.name) or (f.parent != folder and f.suffix == ".txt")
        if licence and f.suffix.lower() in TEXT_ENDINGS:
            out.append((f.name, f.read_text(encoding="utf-8", errors="replace").replace("\r\n", "\n").strip()))
    return out


def build():
    packages = {(p["name"], p["version"]): p for p in json.loads(cargo("metadata", "--format-version", "1", "--locked"))["packages"]}
    ours = {key for key, p in packages.items() if p["source"] is None}
    third = sorted(used() - ours, key=lambda k: (k[0].lower(), k[1]))
    missing = [k for k in third if k not in packages]
    if missing:
        sys.exit(f"cargo metadata не знає пакунків: {missing}")

    head = [
        "Rizak: бібліотеки інших авторів та їхні ліцензії",
        "",
        "Сам Rizak поширюється за ліцензією GPL-3.0-or-later (файл LICENSE).",
        "Нижче — усе, що входить у програму на Linux, Windows і macOS: назва, версія, ліцензія, адреса коду.",
        "Далі — тексти ліцензій із самих пакунків. Де пакунок свого файла ліцензії не має, діє звичайний текст",
        "названої ліцензії (MIT, Apache-2.0 тощо — вони є нижче); авторські права належать авторам пакунка,",
        "названим у його рядку (як їх записано в самому пакунку) і за адресою коду.",
        "Цей файл створює tools/make_licenses.py.",
        "",
    ]
    listing, bodies, where = [], {}, {}
    for key in third:
        p = packages[key]
        licence = p.get("license") or f"див. файл {p.get('license_file')}"
        found = texts(p)
        # без файла ліцензії рядок про авторські права взяти більше нізвідки
        authors = [a for a in (re.sub(r"\s*<[^>]*>", "", a).strip() for a in p.get("authors") or []) if a] if not found else []
        listing.append(
            f"{p['name']} {p['version']} — {licence}"
            + (f" — {p['repository']}" if p.get("repository") else "")
            + (f" — © {', '.join(authors)}" if authors else "")
        )
        for name, text in found:
            digest = hashlib.sha256(re.sub(r"\s+", " ", text).encode()).hexdigest()
            bodies.setdefault(digest, text)
            where.setdefault(digest, []).append(f"{p['name']} {p['version']} ({name})")
    lines = head + listing + [""]
    for digest in sorted(bodies, key=lambda d: where[d][0].lower()):
        lines += [RULE, "Стосується: " + ", ".join(where[digest]), RULE, "", bodies[digest], ""]
    return "\n".join(lines) + "\n"


def main():
    text = build()
    if "--check" in sys.argv:
        if not OUT.exists() or OUT.read_text(encoding="utf-8") != text:
            sys.exit("THIRD-PARTY.txt застарів: запустіть python3 tools/make_licenses.py")
        return
    OUT.write_text(text, encoding="utf-8")
    print(f"{OUT.name}: {text.count(chr(10))} рядків")


if __name__ == "__main__":
    main()
