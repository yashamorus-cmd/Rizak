#!/usr/bin/env python3
"""Створює растрові значки програми за малюнком assets/rizak.svg.

Запуск: python3 tools/make_icons.py (потрібен лише Pillow).
Геометрію повторено тут вручну: зміниш SVG — онови й константи нижче.
"""

import math
from pathlib import Path

from PIL import Image, ImageDraw

ASSETS = Path(__file__).resolve().parent.parent / "assets"

# Малюємо у великому розмірі й зменшуємо: так краї виходять гладкі.
VIEWBOX = 128
MASTER_SIZE = 4096
SCALE = MASTER_SIZE / VIEWBOX

# Кольори й геометрія з rizak.svg, в одиницях viewBox.
# Прямі краї кратні 8 (пікселю в розмірі 16), тому малі значки чіткі.
BACKGROUND = "#20262a"
SHEET = "#f2f5f5"
PART = "#42d9c8"

PLATE_BOX = (8, 8, 120, 120)
PLATE_RADIUS = 26

# Квадратний лист, розрізаний плавною лінією надвоє: біла й кольорова частини.
SHEET_LEFT, SHEET_TOP, SHEET_RIGHT, SHEET_BOTTOM = 24, 24, 104, 104
SHEET_RADIUS = 12
# Розріз: згори вниз, дуга ліворуч, дуга знову вниз; це його середня лінія.
CUT_TOP_CENTER = (64, 44)
CUT_BOTTOM_CENTER = (64, 84)
CUT_RADIUS = 20
CUT_WIDTH = 8

ARC_STEP_DEG = 1

PNG_SIZE = 256
RGBA_SIZE = 128
ICO_SIZES = (16, 24, 32, 48, 64, 128, 256)
# Саме ці розміри Pillow записує у .icns.
ICNS_SIZES = (32, 64, 128, 256, 512, 1024)
# У Dock macOS плитка займає 824 із 1024 пікселів, решта — поля.
MACOS_PLATE_SHARE = 824 / 1024


def arc_points(center, radius, start_deg, end_deg):
    """Точки дуги; кути за годинниковою стрілкою, 0° — праворуч."""
    return [
        (
            center[0] + radius * math.cos(math.radians(angle)),
            center[1] + radius * math.sin(math.radians(angle)),
        )
        for angle in range(start_deg, end_deg + 1, ARC_STEP_DEG)
    ]


def fill_shape(draw, points, color):
    draw.polygon([(x * SCALE, y * SCALE) for x, y in points], fill=color)


def sheet_corner(x, y, start_deg):
    """Заокруглений кут листа; x, y — центр заокруглення."""
    return arc_points((x, y), SHEET_RADIUS, start_deg, start_deg + 90)


def cut_edge(offset):
    """Край розрізу згори вниз; offset — зсув від середньої лінії праворуч."""
    top = arc_points(CUT_TOP_CENTER, CUT_RADIUS + offset, 0, 90)
    bottom = arc_points(CUT_BOTTOM_CENTER, CUT_RADIUS - offset, 180, 270)
    return [(top[0][0], SHEET_TOP), *top, *reversed(bottom), (bottom[0][0], SHEET_BOTTOM)]


def draw_master():
    image = Image.new("RGBA", (MASTER_SIZE, MASTER_SIZE), (0, 0, 0, 0))
    draw = ImageDraw.Draw(image)

    left, top, right, bottom = (value * SCALE for value in PLATE_BOX)
    # Pillow зафарбовує і крайній піксель, тому праву й нижню межу зсунуто на 1.
    draw.rounded_rectangle(
        (left, top, right - 1, bottom - 1), PLATE_RADIUS * SCALE, fill=BACKGROUND
    )

    near_x, far_x = SHEET_LEFT + SHEET_RADIUS, SHEET_RIGHT - SHEET_RADIUS
    near_y, far_y = SHEET_TOP + SHEET_RADIUS, SHEET_BOTTOM - SHEET_RADIUS
    sheet = [
        *cut_edge(-CUT_WIDTH / 2),
        *sheet_corner(near_x, far_y, 90),
        *sheet_corner(near_x, near_y, 180),
    ]
    part = [
        *cut_edge(CUT_WIDTH / 2),
        *reversed(sheet_corner(far_x, far_y, 0)),
        *reversed(sheet_corner(far_x, near_y, 270)),
    ]
    fill_shape(draw, sheet, SHEET)
    fill_shape(draw, part, PART)
    return image


def with_macos_margins(master):
    """Той самий малюнок, зменшений до звичних для macOS полів."""
    plate_share = (PLATE_BOX[2] - PLATE_BOX[0]) / VIEWBOX
    side = round(MASTER_SIZE * MACOS_PLATE_SHARE / plate_share)
    canvas = Image.new("RGBA", master.size, (0, 0, 0, 0))
    offset = (MASTER_SIZE - side) // 2
    canvas.paste(master.resize((side, side), Image.Resampling.LANCZOS), (offset, offset))
    return canvas


def render_icons(master, sizes):
    return {size: master.resize((size, size), Image.Resampling.LANCZOS) for size in sizes}


def main():
    master = draw_master()
    icons = render_icons(master, {PNG_SIZE, RGBA_SIZE, *ICO_SIZES})
    mac_icons = render_icons(with_macos_margins(master), ICNS_SIZES)

    icons[PNG_SIZE].save(ASSETS / "rizak-256.png", optimize=True)
    icons[max(ICO_SIZES)].save(
        ASSETS / "rizak.ico",
        sizes=[(size, size) for size in ICO_SIZES],
        append_images=[icons[size] for size in ICO_SIZES],
    )
    mac_icons[max(ICNS_SIZES)].save(
        ASSETS / "rizak.icns", append_images=[mac_icons[size] for size in ICNS_SIZES]
    )
    (ASSETS / "rizak-128.rgba").write_bytes(icons[RGBA_SIZE].tobytes())


if __name__ == "__main__":
    main()
