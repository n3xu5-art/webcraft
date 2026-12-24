#!/usr/bin/env python3
"""Draws the zine's five pictures into art/, from rectangles, circles and curves. Where the rain falls and the stars and leaves are is chance
with a fixed seed, so a run gives the same files. Nothing here came from a photograph, a font or an image model.

    python3 samples/zine/draw.py
"""

import random
from pathlib import Path

INK, CREAM, SUN, SAND, BRICK, SKIN = "#23263a", "#f1ead9", "#f08a3c", "#f6d9a8", "#8c2f2f", "#e8c9a0"


def rect(x, y, w, h, fill, extra=""):
    return f'<rect x="{x}" y="{y}" width="{w}" height="{h}" fill="{fill}"{extra}/>'


def circle(x, y, r, fill):
    return f'<circle cx="{x}" cy="{y}" r="{r}" fill="{fill}"/>'


def shape(d, fill, extra=""):
    return f'<path d="{d}" fill="{fill}"{extra}/>'


def line(d, colour, width):
    return shape(d, "none", f' stroke="{colour}" stroke-width="{width}" stroke-linecap="round" stroke-linejoin="round"')


def umbrella(x, y, r, fill, hand):
    """Half a disc with three scallops cut from its lower edge, on a stick that ends in a hand at `hand`."""
    at = lambda k: f"{x + r * k:g}"
    lift = f"{y - r * 0.2:g}"
    top = f"M{x - r} {y} A{r} {r} 0 0 1 {x + r} {y} Q{at(0.67)} {lift} {at(0.33)} {y} Q{x} {lift} {at(-0.33)} {y} Q{at(-0.67)} {lift} {x - r} {y} Z"
    return shape(top, fill) + line(f"M{x} {y} V{hand}", CREAM, 5)


def cover():
    """A shelter, someone waiting in it, and a bus stop's sign, under a sun that is too big."""
    return [
        rect(0, 0, 480, 640, SAND), rect(0, 150, 480, 14, "#f3c98a"), rect(0, 190, 480, 8, "#f3c98a"), circle(300, 300, 170, SUN),
        rect(0, 400, 480, 240, INK), rect(0, 400, 480, 10, "#3a3f5c"),
        rect(70, 250, 170, 12, INK), rect(80, 262, 8, 150, INK), rect(222, 262, 8, 150, INK),
        rect(88, 262, 134, 96, "#fbe9c8", ' fill-opacity="0.55"'),
        rect(92, 372, 80, 8, INK), rect(100, 380, 6, 30, INK), rect(158, 380, 6, 30, INK),
        circle(190, 338, 10, INK), shape("M180 412 V366 Q180 352 190 352 Q200 352 200 366 V412 Z", INK),
        rect(330, 220, 8, 194, INK), circle(334, 214, 24, "#f4efe4"), circle(334, 214, 15, INK),
        line("M40 500 H110 M170 500 H240 M300 500 H370 M430 500 H480", "#f4efe4", 8),
        line("M0 580 Q120 556 240 580 T480 580", "#3a3f5c", 10),
    ]


def mist():
    """Bands of grey, and the one sign that shows through them."""
    bands = [(70, 40, "#cfd9db"), (150, 60, "#eef2f1"), (250, 34, "#c3d0d3"), (320, 120, "#b4c4c8")]
    return [
        rect(0, 0, 600, 440, "#dfe5e6"), *(rect(0, y, 600, h, c) for y, h, c in bands),
        rect(296, 120, 10, 240, INK), rect(262, 96, 78, 54, SUN), circle(288, 123, 13, INK), circle(314, 123, 13, INK),
        shape("M306 236 q20 -4 24 8 l4 22 q2 12 -8 12 q-8 0 -12 -10 l-8 -14 Z", BRICK),
        rect(0, 300, 600, 26, "#eef2f1", ' fill-opacity="0.8"'), rect(0, 356, 600, 84, "#9db0b5"),
    ]


def rain():
    """Ninety drops, and two people of different sizes under umbrellas of different sizes."""
    drops = " ".join(f"M{random.randrange(10, 600)} {random.randrange(-10, 360)} l-10 30" for _ in range(90))
    return [
        rect(0, 0, 600, 440, "#4a5f7a"), line(drops, "#a9bfd4", 3), rect(0, 380, 600, 60, "#2c3a4e"),
        shape("M232 392 V270 Q232 236 262 236 Q292 236 292 270 V392 Z", INK), circle(262, 218, 18, SKIN), umbrella(262, 190, 96, SUN, 230),
        shape("M372 392 V326 Q372 304 390 304 Q408 304 408 326 V392 Z", BRICK), circle(390, 290, 13, SKIN), umbrella(390, 266, 54, SAND, 290),
        line("M200 408 H330 M356 412 H430", "#a9bfd4", 5),
    ]


def wind():
    """Three gusts, a tree that leans, twenty-six leaves and an empty bench."""
    colours = ["#c4512d", SUN, BRICK]
    leaves = [(random.randrange(20, 560), random.randrange(60, 340), random.choice(colours)) for _ in range(26)]
    gusts = "M20 90 H260 q40 0 40 -26 q0 -20 -20 -20 M120 150 H430 q46 0 46 -30 q0 -22 -22 -22 M300 210 H560"
    return [
        rect(0, 0, 600, 440, "#e9dcae"), line(gusts, "#fbf3d9", 10), shape("M0 360 Q160 330 320 356 T600 344 V440 H0 Z", "#6d7f45"),
        line("M470 360 Q474 280 432 214", "#4b3524", 16), line("M446 236 Q500 226 520 196 M440 226 Q420 190 380 186", "#4b3524", 8),
        "".join(shape(f"M{x} {y} q14 -12 28 0 q-14 10 -28 0 Z", c) for x, y, c in leaves),
        rect(110, 300, 150, 10, INK), rect(110, 276, 150, 10, INK), rect(122, 276, 8, 84, INK), rect(240, 276, 8, 84, INK),
    ]


def night():
    """Forty stars, a moon, two hills, and a bus going down the nearer one with its lights on."""
    stars = [(random.randrange(10, 590), random.randrange(10, 220), random.choice([1.5, 2, 2.5])) for _ in range(40)]
    windows = [rect(x, 12, 24, 22, "#fbe9c8", ' rx="2"') for x in (12, 42, 72, 102, 132)]
    return [
        rect(0, 0, 600, 440, "#1b1e2b"), "".join(circle(x, y, r, CREAM) for x, y, r in stars),
        shape("M480 60 a44 44 0 1 0 30 74 a36 36 0 1 1 -30 -74 Z", SAND),
        shape("M0 330 Q180 210 360 280 T600 260 V440 H0 Z", "#2f3750"), shape("M0 400 Q200 330 420 372 T600 360 V440 H0 Z", "#10121b"),
        '<g transform="translate(196 222) rotate(4)">', shape("M0 12 q0 -12 12 -12 H156 q14 0 16 14 l4 44 H0 Z", SUN), *windows,
        circle(38, 60, 11, "#10121b"), circle(136, 60, 11, "#10121b"), "</g>",
        shape("M378 292 L470 300 L470 336 Z", "#fbe9c8", ' fill-opacity="0.35"'),
    ]


def main():
    random.seed(9)
    art = Path(__file__).parent / "art"
    for draw, width, height in [(cover, 480, 640), (mist, 600, 440), (rain, 600, 440), (wind, 600, 440), (night, 600, 440)]:
        body = "\n".join(draw())
        size = f'viewBox="0 0 {width} {height}" width="{width}" height="{height}"'
        (art / f"{draw.__name__}.svg").write_text(f'<svg xmlns="http://www.w3.org/2000/svg" {size}>\n{body}\n</svg>\n')


if __name__ == "__main__":
    main()
