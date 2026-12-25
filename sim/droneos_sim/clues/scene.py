"""Made-up pictures of the ground seen straight down, with gear lying on it.

Everything here is made by code: no photograph, nothing downloaded, and no human figure.

Camera, all assumptions: a pinhole camera looking straight down at flat ground, no lens
distortion, square pixels, 1280 x 960 pixels, 70 degrees across. One pixel covers
``2 * height * tan(35 deg) / 1280`` metres: 3.3 cm at 30 m, 9.8 cm at 90 m.
``x_m`` is east of the picture's centre (right), ``y_m`` north of it (up).
"""

from __future__ import annotations

import json
import math
from dataclasses import dataclass
from pathlib import Path

import numpy as np

IMAGE_W, IMAGE_H = 1280, 960
HFOV_DEG = 70.0
# Heights of the picture sets, above the ground [assumption].
HEIGHTS_M = (30, 60, 90)
# Items lie at least this far apart, so no group of them can read as a body.
MIN_GAP_M = 5.0

_CATALOGUE = json.loads((Path(__file__).parent / "assets" / "catalogue.json").read_text())
ITEMS: tuple[str, ...] = tuple(_CATALOGUE["items"])
COLOURS: tuple[str, ...] = tuple(_CATALOGUE["colours"])
COLOUR_RGB = {k: np.array(v, float) for k, v in _CATALOGUE["colours"].items()}
ITEM_SIZE_M = {k: (v["length_m"], v["width_m"]) for k, v in _CATALOGUE["items"].items()}
_SHAPE = {k: v["shape"] for k, v in _CATALOGUE["items"].items()}
_PLACED_KEYS = {"item", "colour", "x_m", "y_m", "hidden_share"}

# Separate random streams, so the ground does not change with the items on it.
_GROUND, _ITEM, _PLACE = 1, 2, 3


@dataclass(frozen=True)
class Picture:
    rgb: np.ndarray
    items: list[dict]


def gsd_m(height_m: float) -> float:
    """Metres of ground covered by one pixel."""
    return 2 * height_m * math.tan(math.radians(HFOV_DEG / 2)) / IMAGE_W


def footprint_m(height_m: float) -> tuple[float, float]:
    """Width and height of the ground in one picture."""
    return IMAGE_W * gsd_m(height_m), IMAGE_H * gsd_m(height_m)


def height_of(seed: int) -> int:
    return HEIGHTS_M[seed % len(HEIGHTS_M)]


def _check(placed: list[dict]) -> None:
    for p in placed:
        if set(p) != _PLACED_KEYS:
            raise ValueError(f"a placed item has exactly {sorted(_PLACED_KEYS)}")
        if p["item"] not in ITEMS or p["colour"] not in COLOURS:
            raise ValueError(f"not on the lists: {p['colour']} {p['item']}")
        if not 0 <= p["hidden_share"] < 1:
            raise ValueError("hidden_share is at least 0 and under 1")
    for i, a in enumerate(placed):
        for b in placed[i + 1 :]:
            if math.dist((a["x_m"], a["y_m"]), (b["x_m"], b["y_m"])) < MIN_GAP_M:
                raise ValueError(f"items lie at least {MIN_GAP_M} m apart")


def _noise(rng: np.random.Generator, height_m: float, cell_m: float) -> np.ndarray:
    """Smooth noise in -1..1 over the picture, with features ``cell_m`` across."""
    cell = max(cell_m / gsd_m(height_m), 1.0)
    rows, cols = int(IMAGE_H / cell) + 2, int(IMAGE_W / cell) + 2
    grid = rng.uniform(-1, 1, (rows, cols)).astype(np.float32)
    y = np.arange(IMAGE_H, dtype=np.float32) / cell
    x = np.arange(IMAGE_W, dtype=np.float32) / cell
    r, c = y.astype(int), x.astype(int)
    fy, fx = (y - r)[:, None], (x - c)[None, :]
    top = grid[r][:, c] * (1 - fx) + grid[r][:, c + 1] * fx
    bottom = grid[r + 1][:, c] * (1 - fx) + grid[r + 1][:, c + 1] * fx
    return top * (1 - fy) + bottom * fy


def _window(cx: float, cy: float, radius: float):
    """Pixel rows and columns around a point, or None when it is out of view."""
    r0, r1 = max(int(cy - radius), 0), min(int(cy + radius) + 2, IMAGE_H)
    c0, c1 = max(int(cx - radius), 0), min(int(cx + radius) + 2, IMAGE_W)
    if r0 >= r1 or c0 >= c1:
        return None
    return slice(r0, r1), slice(c0, c1)


def _paint(img: np.ndarray, window, mask: np.ndarray, colour: np.ndarray, grain) -> None:
    patch = img[window]
    shade = 1 + grain.uniform(-0.09, 0.09, mask.sum())
    patch[mask] = colour * shade[:, None]


def _blob(img, rng, cx, cy, radius, colour, ragged=0.35) -> None:
    """An irregular round patch: rock, shrub, snow."""
    window = _window(cx, cy, radius * (1 + ragged))
    if window is None:
        return
    yy, xx = np.ogrid[window]
    angle = np.arctan2(yy - cy, xx - cx)
    wobble = sum(
        rng.uniform(-ragged, ragged) / k * np.sin(k * angle + rng.uniform(0, 7)) for k in (2, 3, 5)
    )
    mask = np.hypot(yy - cy, xx - cx) <= radius * (1 + wobble)
    # Lit from one side, so a rock or a shrub is not one flat colour.
    light = 1 + 0.18 * np.cos(angle - 2.3)[mask] * np.ones(mask.sum())
    patch = img[window]
    patch[mask] = colour * (light + rng.uniform(-0.12, 0.12, mask.sum()))[:, None]


_GROUND_RGB = {
    "soil": ([136, 108, 80], [105, 84, 62], [164, 138, 108]),
    "grass": ([96, 116, 62], [70, 92, 46], [142, 134, 82]),
    "scree": ([142, 136, 128], [108, 100, 94], [170, 150, 128]),
    "snow": ([222, 226, 232], [196, 204, 218], [128, 116, 100]),
}
_ROCK_RGB = ([128, 124, 120], [168, 146, 118], [172, 98, 64], [88, 82, 78], [196, 190, 182],
             [138, 84, 62])  # fmt: skip
_SHRUB_RGB = ([52, 82, 40], [78, 104, 48], [44, 66, 44], [150, 120, 40], [142, 62, 34])
_FLOWER_RGB = ([235, 205, 40], [128, 70, 165], [236, 236, 230], [214, 60, 70], [232, 128, 170],
               [240, 130, 30])  # fmt: skip


def _ground(seed: int, height_m: float) -> np.ndarray:
    """The picture without gear: ground, rock, shrub, snow, flowers and litter."""
    rng = np.random.default_rng([seed, _GROUND])
    kind = _CATALOGUE["grounds"][rng.integers(len(_CATALOGUE["grounds"]))]
    base, dark, light = (np.array(c, np.float32) for c in _GROUND_RGB[kind])
    broad = _noise(rng, height_m, 6.0)[..., None]
    img = base + np.clip(broad, 0, 1) * (light - base) + np.clip(-broad, 0, 1) * (dark - base)
    for cell, strength in ((1.2, 14.0), (0.3, 16.0), (0.08, 10.0)):
        img += _noise(rng, height_m, cell)[..., None] * strength

    gsd = gsd_m(height_m)
    width, depth = footprint_m(height_m)
    area = width * depth

    def spots(per_m2: float):
        for _ in range(rng.poisson(per_m2 * area)):
            yield rng.uniform(0, IMAGE_W), rng.uniform(0, IMAGE_H)

    for cx, cy in spots(0.02):
        colour = np.array(_ROCK_RGB[rng.integers(len(_ROCK_RGB))], float)
        _blob(img, rng, cx, cy, rng.uniform(0.15, 1.0) ** 2 / gsd, colour)
    for cx, cy in spots(0.012):
        colour = np.array(_SHRUB_RGB[rng.integers(len(_SHRUB_RGB))], float)
        _blob(img, rng, cx, cy, rng.uniform(0.25, 1.2) / gsd, colour, ragged=0.6)
    for cx, cy in spots(0.012 if kind == "snow" else 0.002):
        _blob(img, rng, cx, cy, rng.uniform(0.3, 2.0) / gsd, np.array([234.0, 237, 242]))
    for cx, cy in spots(0.004):
        colour = np.array(_FLOWER_RGB[rng.integers(len(_FLOWER_RGB))], float)
        for _ in range(rng.integers(5, 25)):
            x, y = cx + rng.normal(0, 0.3 / gsd), cy + rng.normal(0, 0.3 / gsd)
            _blob(img, rng, x, y, 0.05 / gsd, colour, ragged=0.2)
    for cx, cy in spots(0.0015):
        colour = COLOUR_RGB[COLOURS[rng.integers(len(COLOURS))]]
        _blob(img, rng, cx, cy, rng.uniform(0.05, 0.18) / gsd, colour, ragged=0.5)
    return img


def _rng(seed: int, index: int) -> np.random.Generator:
    return np.random.default_rng([seed, _ITEM, index])


def _shape(seed: int, height_m: float, p: dict, index: int):
    """Window, mask and the coordinates along and across the item."""
    gsd = gsd_m(height_m)
    cx, cy = IMAGE_W / 2 + p["x_m"] / gsd, IMAGE_H / 2 - p["y_m"] / gsd
    length, width = (v / gsd for v in ITEM_SIZE_M[p["item"]])
    window = _window(cx, cy, math.hypot(length, width) / 2 + 1)
    if window is None:
        return None
    theta = _rng(seed, index).uniform(0, math.pi)
    yy, xx = np.ogrid[window]
    dx, dy = xx + 0.5 - cx, yy + 0.5 - cy
    u = (dx * math.cos(theta) + dy * math.sin(theta)) / (length / 2)
    v = (-dx * math.sin(theta) + dy * math.cos(theta)) / (width / 2)
    kind = _SHAPE[p["item"]]
    if kind == "rect":
        mask = (np.abs(u) <= 1) & (np.abs(v) <= 1)
    elif kind == "ellipse":
        mask = u**2 + v**2 <= 1
    else:  # two boots side by side
        mask = (u**2 + ((np.abs(v) - 0.55) / 0.45) ** 2) <= 1
    return window, mask, u, v


def item_mask(seed: int, height_m: float, p: dict, index: int) -> np.ndarray:
    """The pixels the item would cover if nothing hid it."""
    full = np.zeros((IMAGE_H, IMAGE_W), bool)
    shape = _shape(seed, height_m, p, index)
    if shape:
        full[shape[0]] = shape[1]
    return full


def occluder_mask(seed: int, height_m: float, p: dict, index: int) -> np.ndarray:
    """What lies over the item: exactly the asked share of it, and a little around."""
    full = np.zeros((IMAGE_H, IMAGE_W), bool)
    shape = _shape(seed, height_m, p, index)
    if not shape or p["hidden_share"] <= 0 or not shape[1].any():
        return full
    window, mask, u, v = shape
    rng = np.random.default_rng([seed, _ITEM, index, 1])
    side = rng.uniform(0, 2 * math.pi)
    score = u * math.cos(side) + v * math.sin(side)
    score = score + rng.uniform(-0.25, 0.25, mask.shape) + 0.2 * np.sin(5 * (u - v))
    cut = np.quantile(score[mask], 1 - p["hidden_share"])
    full[window] = (score > cut) & (np.abs(u) < 1.6) & (np.abs(v) < 1.6)
    return full


def _draw_item(img: np.ndarray, seed: int, height_m: float, p: dict, index: int) -> None:
    window, mask, u, v = _shape(seed, height_m, p, index)
    rng = np.random.default_rng([seed, _ITEM, index, 2])
    colour = COLOUR_RGB[p["colour"]] * rng.uniform(0.82, 1.12) + rng.uniform(-10, 10, 3)
    # Folds and seams: darker bands, so an item is not one flat patch.
    shade = 1 + 0.12 * np.sin(rng.uniform(2, 5) * u + rng.uniform(0, 7)) - 0.1 * (np.abs(v) < 0.12)
    shade = (shade * np.ones(mask.shape))[mask] + rng.uniform(-0.07, 0.07, mask.sum())
    patch = img[window]
    patch[mask] = colour * shade[:, None]
    hidden = occluder_mask(seed, height_m, p, index)
    if not hidden.any():
        return
    covers = (_SHRUB_RGB[0], _SHRUB_RGB[1], _ROCK_RGB[0], _ROCK_RGB[1])
    cover = np.array(covers[rng.integers(len(covers))], float)
    _paint(img, window, hidden[window], cover, rng)


def render(seed: int, height_m: float, placed: list[dict]) -> Picture:
    """One picture from ``height_m`` above the ground, with ``placed`` lying on it."""
    _check(placed)
    img = _ground(seed, height_m)
    shown = []
    for index, p in enumerate(placed):
        shape = _shape(seed, height_m, p, index)
        if not shape or not shape[1].any():
            continue
        _draw_item(img, seed, height_m, p, index)
        rows, cols = np.nonzero(shape[1])
        x0, y0 = shape[0][1].start, shape[0][0].start
        box = [
            int(x0 + cols.min()),
            int(y0 + rows.min()),
            int(x0 + cols.max() + 1),
            int(y0 + rows.max() + 1),
        ]
        shown.append(
            {
                "item": p["item"],
                "colour": p["colour"],
                "box": box,
                "hidden_share": p["hidden_share"],
            }
        )
    # One light for the whole picture: brighter or duller, warmer or colder.
    rng = np.random.default_rng([seed, _GROUND, 1])
    img *= np.float32(rng.uniform(0.8, 1.1)) * rng.uniform(0.95, 1.05, 3).astype(np.float32)
    return Picture(np.clip(img + 0.5, 0, 255).astype(np.uint8), shown)


def random_placed(seed: int) -> list[dict]:
    """The gear of one picture of the sets: none in most, else one to three items."""
    rng = np.random.default_rng([seed, _PLACE])
    if rng.random() < 0.6:
        return []
    width, depth = footprint_m(height_of(seed))
    wanted = int(rng.integers(1, 4))
    colours = rng.choice(len(COLOURS), wanted, replace=False)
    things: list[dict] = []
    while len(things) < wanted:
        x, y = rng.uniform(-0.45, 0.45) * width, rng.uniform(-0.45, 0.45) * depth
        if any(math.dist((x, y), (t["x_m"], t["y_m"])) < MIN_GAP_M for t in things):
            continue
        things.append(
            {
                "item": ITEMS[rng.integers(len(ITEMS))],
                "colour": COLOURS[colours[len(things)]],
                "x_m": round(float(x), 2),
                "y_m": round(float(y), 2),
                "hidden_share": round(float(rng.uniform(0.2, 0.7)), 2)
                if rng.random() < 0.4
                else 0.0,
            }
        )
    return things
