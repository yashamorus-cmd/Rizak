#!/usr/bin/env python3
"""Малює значок програми: сопло, промінь і шестерня, вирізана наполовину.

Запуск: python3 tools/make_icons.py (потрібен лише Pillow).
Сцену описано один раз у цьому файлі; з неї виходять і assets/rizak.svg, і всі
растрові значки. SVG руками не правити — наступний запуск його перезапише.
"""

import math
from dataclasses import dataclass
from pathlib import Path

from PIL import Image, ImageDraw

ASSETS = Path(__file__).resolve().parent.parent / "assets"

# Малюємо у великому розмірі й зменшуємо: так краї виходять гладкі.
VIEWBOX = 128
MASTER_SIZE = 4096
SCALE = MASTER_SIZE / VIEWBOX

# У таких розмірах зубці зливаються, тому там простіший малюнок.
SIMPLE_MAX_SIZE = 24

PNG_SIZE = 256
RGBA_SIZE = 128
ICO_SIZES = (16, 24, 32, 48, 64, 128, 256)
# Саме ці розміри Pillow записує у .icns.
ICNS_SIZES = (32, 64, 128, 256, 512, 1024)
# У Dock macOS плитка займає 824 із 1024 пікселів, решта — поля.
MACOS_PLATE_SHARE = 824 / 1024

BACKGROUND = "#20262a"
NOZZLE = "#f2f5f5"
CUT = "#42d9c8"
UNCUT = "#35807b"
BEAM = "#ff9a3c"

PLATE = (8, 8, 120, 120)
PLATE_RADIUS = 26

GEAR_CENTER = (64, 80)
GEAR_TEETH = 6
# Зуб: кут від його осі в градусах і радіус.
TOOTH = ((-19, 18), (-12, 26), (12, 26), (19, 18))
# Товщина контуру й променя однакова.
LINE_WIDTH = 7
SPOT_RADIUS = 7
# Контур прорізано від верхнього зуба за годинниковою стрілкою до нижнього.
CUT_START, CUT_END = 2, 15


def number(value):
    return f"{value:.2f}".rstrip("0").rstrip(".")


def rgba(color):
    return (*(int(color[i : i + 2], 16) for i in (1, 3, 5)), 255)


@dataclass(frozen=True)
class Disc:
    center: tuple
    radius: float

    def paint(self, draw, color):
        (x, y), r = self.center, self.radius
        # Pillow зафарбовує і крайній піксель, тому праву й нижню межу зсунуто на 1.
        box = ((x - r) * SCALE, (y - r) * SCALE, (x + r) * SCALE - 1, (y + r) * SCALE - 1)
        draw.ellipse(box, fill=color)

    def svg(self, color):
        (x, y), r = self.center, self.radius
        return f'<circle cx="{number(x)}" cy="{number(y)}" r="{number(r)}" fill="{color}"/>'


@dataclass(frozen=True)
class RoundRect:
    left: float
    top: float
    right: float
    bottom: float
    radius: float = 0

    def paint(self, draw, color):
        box = (self.left * SCALE, self.top * SCALE, self.right * SCALE - 1, self.bottom * SCALE - 1)
        draw.rounded_rectangle(box, self.radius * SCALE, fill=color)

    def svg(self, color):
        keys = ("x", "y", "width", "height", "rx")
        width, height = self.right - self.left, self.bottom - self.top
        values = (self.left, self.top, width, height, self.radius)
        attributes = " ".join(f'{k}="{number(v)}"' for k, v in zip(keys, values))
        return f'<rect {attributes} fill="{color}"/>'


@dataclass(frozen=True)
class Polygon:
    points: tuple

    def paint(self, draw, color):
        draw.polygon([(x * SCALE, y * SCALE) for x, y in self.points], fill=color)

    def svg(self, color):
        return f'<path d="{path_data(self.points)}z" fill="{color}"/>'


@dataclass(frozen=True)
class Line:
    """Ламана із заокругленими кінцями й з'єднаннями."""

    points: tuple
    width: float

    def paint(self, draw, color):
        half = self.width / 2
        for (x0, y0), (x1, y1) in zip(self.points, self.points[1:]):
            length = math.hypot(x1 - x0, y1 - y0)
            nx, ny = (y0 - y1) / length * half, (x1 - x0) / length * half
            side = ((x0 + nx, y0 + ny), (x1 + nx, y1 + ny), (x1 - nx, y1 - ny), (x0 - nx, y0 - ny))
            Polygon(side).paint(draw, color)
        for point in self.points:
            Disc(point, half).paint(draw, color)

    def svg(self, color):
        return (
            f'<path d="{path_data(self.points)}" fill="none" stroke="{color}" '
            f'stroke-width="{number(self.width)}" stroke-linecap="round" stroke-linejoin="round"/>'
        )


def path_data(points):
    return "M" + "L".join(f"{number(x)} {number(y)}" for x, y in points)


def render(scene):
    image = Image.new("RGBA", (MASTER_SIZE, MASTER_SIZE), (0, 0, 0, 0))
    draw = ImageDraw.Draw(image)
    for figure, color in scene:
        figure.paint(draw, rgba(color))
    return image


def to_svg(scene):
    body = "\n".join(f"  {figure.svg(color)}" for figure, color in scene)
    return (
        f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {VIEWBOX} {VIEWBOX}">\n'
        f"{body}\n</svg>\n"
    )


def gear_point(degrees, radius):
    """Точка навколо центра шестерні; 0° — праворуч, далі за годинниковою стрілкою."""
    angle = math.radians(degrees)
    return (
        GEAR_CENTER[0] + radius * math.cos(angle),
        GEAR_CENTER[1] + radius * math.sin(angle),
    )


def gear_points():
    step = 360 / GEAR_TEETH
    return tuple(
        gear_point(-90 + tooth * step + turn, radius)
        for tooth in range(GEAR_TEETH)
        for turn, radius in TOOTH
    )


def plate():
    return RoundRect(*PLATE, PLATE_RADIUS), BACKGROUND


def full_scene():
    gear = gear_points()
    x = GEAR_CENTER[0]
    # Промінь падає на середину верхнього зуба.
    spot = (x, gear[1][1])
    half = LINE_WIDTH / 2
    nozzle = ((50, 14), (78, 14), (78, 25), (70, 36), (58, 36), (50, 25))
    return [
        plate(),
        (Line((*gear, gear[0]), LINE_WIDTH), UNCUT),
        (Line((spot, *gear[CUT_START:CUT_END]), LINE_WIDTH), CUT),
        (RoundRect(x - half, 34, x + half, spot[1]), BEAM),
        (Disc(spot, SPOT_RADIUS), BEAM),
        (Polygon(nozzle), NOZZLE),
    ]


def simple_scene():
    """Те саме для малих розмірів: кільце замість шестерні, усе товще."""

    def arc(start, end):
        points = tuple(gear_point(degrees, 23) for degrees in range(start, end + 1, 2))
        return Line(points, 13)

    nozzle = ((44, 16), (84, 16), (84, 26), (74, 40), (54, 40), (44, 26))
    return [
        plate(),
        (arc(90, 270), UNCUT),
        (arc(-90, 90), CUT),
        (RoundRect(56, 32, 72, 64), BEAM),
        (Polygon(nozzle), NOZZLE),
    ]


def with_macos_margins(master):
    """Той самий малюнок, зменшений до звичних для macOS полів."""
    plate_share = (PLATE[2] - PLATE[0]) / VIEWBOX
    side = round(MASTER_SIZE * MACOS_PLATE_SHARE / plate_share)
    canvas = Image.new("RGBA", master.size, (0, 0, 0, 0))
    offset = (MASTER_SIZE - side) // 2
    canvas.paste(master.resize((side, side), Image.Resampling.LANCZOS), (offset, offset))
    return canvas


def resize_icons(full, simple, sizes):
    return {
        size: (simple if size <= SIMPLE_MAX_SIZE else full).resize(
            (size, size), Image.Resampling.LANCZOS
        )
        for size in sizes
    }


def main():
    (ASSETS / "rizak.svg").write_text(to_svg(full_scene()), encoding="utf-8")

    full, simple = render(full_scene()), render(simple_scene())
    icons = resize_icons(full, simple, {PNG_SIZE, RGBA_SIZE, *ICO_SIZES})
    mac_icons = resize_icons(with_macos_margins(full), with_macos_margins(simple), ICNS_SIZES)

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
