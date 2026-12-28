#!/usr/bin/env python3
"""Draws pennino.svg as the squares the app and install.sh use: light, dark and gray.

The corners are left full, as the app rounds them. Needs Pillow."""
import math
import pathlib
from PIL import Image, ImageDraw

SIDE, SMOOTH = 1024, 4
K = SIDE * SMOOTH / 100


def stroke(draw, a, b, width, color):
    """A line with flat ends."""
    length = math.dist(a, b)
    nx, ny = (b[1] - a[1]) / length * width / 2, (a[0] - b[0]) / length * width / 2
    points = [(a[0] + nx, a[1] + ny), (b[0] + nx, b[1] + ny), (b[0] - nx, b[1] - ny), (a[0] - nx, a[1] - ny)]
    draw.polygon([(x * K, y * K) for x, y in points], fill=color)


def icon(ground, nib):
    image = Image.new("RGB", (SIDE * SMOOTH, SIDE * SMOOTH), ground)
    draw = ImageDraw.Draw(image)
    draw.polygon([(x * K, y * K) for x, y in [(17, 81), (27, 40), (62, 22), (78, 38), (60, 73)]], fill=nib)
    stroke(draw, (65, 16), (84, 35), 8, nib)
    draw.ellipse([40 * K, 44 * K, 54 * K, 58 * K], fill=ground)
    stroke(draw, (15, 83), (47, 51), 5, ground)
    return image.resize((SIDE, SIDE), Image.Resampling.LANCZOS)


here = pathlib.Path(__file__).parent
# The gray one is colored by the app, from the background (0.12) to the ink (0.74).
for name, ground, nib in [("light", "#07594f", "#fbe8b6"), ("dark", "#0d1f1d", "#f0dca8"), ("tinted", "#1f1f1f", "#bdbdbd")]:
    icon(ground, nib).save(here / f"pennino-{name}.png", optimize=True)
