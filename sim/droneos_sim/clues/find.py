"""Two finders for gear of a described colour. Neither is a trained model.

Both match **colour only**: they do not recognise what a thing is. The item word of an
alert is copied from the description.

* ``baseline``: fixed hue, saturation and brightness thresholds per colour.
* ``standout``: the pixel differs from its surroundings and is close to the colour.

The numbers in ``PARAMS`` were chosen on the ``tune`` pictures only.
"""

from __future__ import annotations

import math
import re
from datetime import datetime

import numpy as np

from droneos_sim.clues.scene import COLOUR_RGB, COLOURS, ITEMS

# Used by the app. Set by the rule in the WAVE-23 document from the held-back run.
DEFAULT = "standout"

# Hue in degrees (low, high; low > high wraps round), saturation and value from 0 to 1.
_HSV = {
    "red": ((345, 12), (0.6, 1), (0.25, 1)),
    "orange": ((12, 40), (0.65, 1), (0.5, 1)),
    "brown": ((10, 40), (0.35, 0.8), (0.18, 0.6)),
    "yellow": ((40, 68), (0.6, 1), (0.55, 1)),
    "green": ((90, 165), (0.45, 1), (0.25, 1)),
    "blue": ((195, 250), (0.45, 1), (0.25, 1)),
    "purple": ((250, 305), (0.3, 1), (0.2, 1)),
    "pink": ((305, 345), (0.3, 1), (0.5, 1)),
    "white": ((0, 360), (0, 0.12), (0.75, 1)),
    "grey": ((0, 360), (0, 0.12), (0.3, 0.65)),
    "black": ((0, 360), (0, 1), (0, 0.17)),
}

# Chosen on the tune pictures (seeds 0 to 199) and then frozen: the baseline near 300
# false alerts per 100 pictures, the second finder well under that. Both can be set far
# lower by raising the cuts, and then find far less (the baseline 7 of 165 items at 8.5
# false alerts per 100). How sensitive to be is the owner's choice.
PARAMS = {
    "baseline": {
        # Blob limits: pixels, the share of its box it fills, and its score.
        "min_px": 20,
        "max_px": 6000,
        "min_fill": 0.45,
        "min_confidence": 0.9,
    },
    "standout": {
        "min_px": 20,
        "max_px": 6000,
        "min_fill": 0.35,
        "min_confidence": 0.6,
        "radius_px": 60,  # the surroundings: a square this far each way
        "min_apart": 25.0,  # colour distance from the surroundings, at least
        "times_usual": 2.0,  # and this many times the usual distance there
        "max_to_colour": 16.0,  # colour distance to the described colour, at most
        "light_weight": 0.5,  # brightness counts less than hue: light changes
    },
}

_DESCRIPTION = {"items", "last_known", "made_up"}
_LAST_KNOWN = {"lat", "lon", "radius_m", "time"}
# The same limits as the app's schema.
_TIME = re.compile(r"\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d(\.\d{1,6})?Z", re.ASCII)
_MAX_RADIUS_M = 100_000


def _number(value: object, low: float, high: float) -> bool:
    """A finite number in range. ``True`` is not a number here."""
    if isinstance(value, bool) or not isinstance(value, int | float):
        return False
    return math.isfinite(value) and low <= value <= high


def _time(value: object) -> bool:
    """An ISO time in UTC, and nothing around it."""
    if not isinstance(value, str) or not _TIME.fullmatch(value):
        return False
    try:
        datetime.fromisoformat(value)
    except ValueError:
        return False
    return True


def _keys(value: object, keys: set[str]) -> bool:
    return isinstance(value, dict) and set(value) == keys


def described(description: dict) -> dict[str, str]:
    """Colour to item word. Refuses anything but items, colours, a place and a time."""
    if not _keys(description, _DESCRIPTION) or description["made_up"] is not True:
        raise ValueError("a description holds items, last_known and made_up: true, nothing else")
    last = description["last_known"]
    if not _keys(last, _LAST_KNOWN):
        raise ValueError("last_known holds lat, lon, radius_m and time, nothing else")
    if not (
        _number(last["lat"], -90, 90)
        and _number(last["lon"], -180, 180)
        and _number(last["radius_m"], 0, _MAX_RADIUS_M)
        and last["radius_m"] > 0
        and _time(last["time"])
    ):
        raise ValueError("last_known holds a latitude, a longitude, a radius and a UTC time")
    items = description["items"]
    if not isinstance(items, list) or not 1 <= len(items) <= 8:
        raise ValueError("a description names one to eight items")
    wanted: dict[str, str] = {}
    for entry in items:
        if not _keys(entry, {"item", "colour"}):
            raise ValueError("a described item holds an item and a colour, nothing else")
        if entry["item"] not in ITEMS or entry["colour"] not in COLOURS:
            raise ValueError(f"not on the lists: {entry['colour']} {entry['item']}")
        # ponytail: two items of one colour share one alert word; telling them apart
        # needs shape and height above ground, which find() is not given.
        wanted.setdefault(entry["colour"], entry["item"])
    return wanted


def hsv(rgb: np.ndarray) -> tuple[np.ndarray, np.ndarray, np.ndarray]:
    x = rgb.astype(np.float32) / 255
    r, g, b = x[..., 0], x[..., 1], x[..., 2]
    value = x.max(axis=-1)
    spread = value - x.min(axis=-1)
    step = np.where(spread == 0, 1, spread)
    hue = np.where(
        value == r, (g - b) / step, np.where(value == g, (b - r) / step + 2, (r - g) / step + 4)
    )
    return (hue * 60) % 360, spread / np.where(value == 0, 1, value), value


def lab(rgb: np.ndarray) -> np.ndarray:
    """sRGB bytes to CIELAB (D65): distances there are closer to how colours differ."""
    x = rgb.astype(np.float32) / 255
    x = np.where(x > 0.04045, ((x + 0.055) / 1.055) ** 2.4, x / 12.92)
    matrix = np.array(
        [[0.4124, 0.3576, 0.1805], [0.2126, 0.7152, 0.0722], [0.0193, 0.1192, 0.9505]], np.float32
    )
    xyz = x @ matrix.T / np.array([0.9505, 1.0, 1.089], np.float32)
    f = np.where(xyz > 0.008856, np.cbrt(xyz), 7.787 * xyz + 16 / 116)
    return np.stack(
        [116 * f[..., 1] - 16, 500 * (f[..., 0] - f[..., 1]), 200 * (f[..., 1] - f[..., 2])],
        axis=-1,
    )


def local_mean(a: np.ndarray, radius: int) -> np.ndarray:
    """Mean over a square around each pixel, cut off at the edges."""
    rows, cols = a.shape[:2]
    total = np.zeros((rows + 1, cols + 1) + a.shape[2:])
    total[1:, 1:] = a.cumsum(0, dtype=np.float64).cumsum(1)
    r0 = np.clip(np.arange(rows) - radius, 0, rows)
    r1 = np.clip(np.arange(rows) + radius + 1, 0, rows)
    c0 = np.clip(np.arange(cols) - radius, 0, cols)
    c1 = np.clip(np.arange(cols) + radius + 1, 0, cols)
    band = total[r1] - total[r0]
    window = band[:, c1] - band[:, c0]
    count = np.outer(r1 - r0, c1 - c0).reshape((rows, cols) + (1,) * (a.ndim - 2))
    return (window / count).astype(np.float32)


def blobs(
    mask: np.ndarray, min_px: int, max_px: int
) -> list[tuple[int, list[int], np.ndarray, np.ndarray]]:
    """Touching pixels of a mask: (size, box, rows, columns) for each group in that range."""
    edges = np.diff(np.pad(mask.astype(np.int8), ((0, 0), (1, 1))), axis=1)
    rows, starts = np.nonzero(edges == 1)
    _, ends = np.nonzero(edges == -1)
    parent = list(range(len(rows)))

    def root(i: int) -> int:
        while parent[i] != i:
            parent[i] = parent[parent[i]]
            i = parent[i]
        return i

    runs = list(zip(rows.tolist(), starts.tolist(), ends.tolist(), strict=True))
    above = 0
    for i, (row, start, end) in enumerate(runs):
        while above < i and (
            runs[above][0] < row - 1 or (runs[above][0] == row - 1 and runs[above][2] < start)
        ):
            above += 1
        j = above
        while j < i and runs[j][0] == row - 1 and runs[j][1] <= end:
            parent[root(i)] = root(j)
            j += 1
    groups: dict[int, list] = {}
    for i, run in enumerate(runs):
        groups.setdefault(root(i), []).append(run)
    out = []
    for group in groups.values():
        if not min_px <= sum(e - s for _, s, e in group) <= max_px:
            continue
        r = np.concatenate([np.full(e - s, row) for row, s, e in group])
        c = np.concatenate([np.arange(s, e) for _, s, e in group])
        box = [int(c.min()), int(r.min()), int(c.max()) + 1, int(r.max()) + 1]
        out.append((len(r), box, r, c))
    return out


def _alerts(mask, strength, item, colour, p) -> list[dict]:
    """One alert for each group of the mask that has a plausible size and shape."""
    if mask.sum() < p["min_px"]:
        return []
    found = []
    for size, box, rows, cols in blobs(mask, p["min_px"], p["max_px"]):
        area = (box[2] - box[0]) * (box[3] - box[1])
        if size / area < p["min_fill"]:
            continue
        confidence = round(float(np.clip(strength(rows, cols).mean(), 0, 1)), 2)
        if confidence < p.get("min_confidence", 0):
            continue
        found.append({"item": item, "colour": colour, "confidence": confidence, "box": box})
    return found


def find_baseline(rgb: np.ndarray, description: dict, params: dict | None = None) -> list[dict]:
    """Fixed colour thresholds."""
    wanted = described(description)
    if rgb.size == 0:
        return []
    p = params or PARAMS["baseline"]
    hue, sat, val = hsv(rgb)
    colours = lab(rgb)
    found = []
    for colour, item in wanted.items():
        (low, high), (s0, s1), (v0, v1) = _HSV[colour]
        in_hue = (hue >= low) & (hue < high) if low <= high else ((hue >= low) | (hue < high))
        mask = in_hue & (sat >= s0) & (sat <= s1) & (val >= v0) & (val <= v1)
        reference = lab(COLOUR_RGB[colour])

        def strength(rows, cols, reference=reference):
            return 1 - np.linalg.norm(colours[rows, cols] - reference, axis=1) / 80

        found += _alerts(mask, strength, item, colour, p)
    return sorted(found, key=lambda a: -a["confidence"])


def surroundings(rgb: np.ndarray, p: dict) -> tuple[np.ndarray, np.ndarray, np.ndarray]:
    """Each pixel's colour, its distance from the colours around it, and the usual one."""
    colours = lab(rgb)
    weight = np.array([p["light_weight"], 1, 1], np.float32)
    apart = np.linalg.norm((colours - local_mean(colours, p["radius_px"])) * weight, axis=-1)
    return colours, apart, local_mean(apart, p["radius_px"])


def find_standout(rgb: np.ndarray, description: dict, params: dict | None = None) -> list[dict]:
    """Stands out from its surroundings and is close to the described colour."""
    wanted = described(description)
    if rgb.size == 0:
        return []
    p = params or PARAMS["standout"]
    colours, apart, usual = surroundings(rgb, p)
    stands_out = (apart > p["min_apart"]) & (apart > p["times_usual"] * usual)
    weight = np.array([p["light_weight"], 1, 1], np.float32)
    found = []
    for colour, item in wanted.items():
        reference = lab(COLOUR_RGB[colour])
        to_colour = np.linalg.norm((colours - reference) * weight, axis=-1)
        mask = stands_out & (to_colour < p["max_to_colour"])

        def strength(rows, cols, to_colour=to_colour):
            close = 1 - to_colour[rows, cols] / p["max_to_colour"]
            out = np.minimum(apart[rows, cols] / (2 * p["min_apart"]), 1)
            return (close + out) / 2

        found += _alerts(mask, strength, item, colour, p)
    return sorted(found, key=lambda a: -a["confidence"])


FINDERS = {"baseline": find_baseline, "standout": find_standout}


def find(rgb: np.ndarray, description: dict) -> list[dict]:
    """The finder the app uses."""
    return FINDERS[DEFAULT](rgb, description)
