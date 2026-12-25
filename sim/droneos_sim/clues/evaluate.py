"""Both finders on a set of made-up pictures, and the demo pictures of the app.

    python -m droneos_sim.clues.evaluate --set held_back --out public/experiments/clues.json
    python -m droneos_sim.clues.evaluate --demo public/clues/demo

Every number is computed on pictures made by code. None says anything about real ones.
"""

from __future__ import annotations

import argparse
import json
import math
import struct
import sys
import zlib
from pathlib import Path

import numpy as np

from droneos_sim.clues import find, scene

SETS = {"tune": range(0, 200), "held_back": range(1000, 1200)}
MIN_PICTURES = 200
DESCRIBED_COLOURS = 3
RESAMPLES = 10_000
RULE = (
    "The second finder becomes the default only if, at the baseline's rate of false alerts "
    "or lower, it finds more items and the 95% interval of the difference excludes zero. If "
    "neither finds half of the unhidden items at 10 or fewer false alerts per 100 pictures, "
    "the screen says demonstration only."
)
STATEMENT = (
    "Results on made-up pictures made by code. They say nothing about real pictures. "
    "Both finders match colour only; the kind of item is not recognised."
)
_HIDDEN = {
    "none": lambda h: h == 0,
    "up_to_0.35": lambda h: 0 < h <= 0.35,
    "over_0.35": lambda h: h > 0.35,
}


def description_of(seed: int, placed: list[dict]) -> dict:
    """What a picture is searched for: its gear, made up to three colours with others."""
    rng = np.random.default_rng([seed, 4])
    items = [{"item": p["item"], "colour": p["colour"]} for p in placed]
    spare = [c for c in scene.COLOURS if c not in {p["colour"] for p in placed}]
    for colour in rng.choice(spare, DESCRIBED_COLOURS - len(items), replace=False):
        item = scene.ITEMS[rng.integers(len(scene.ITEMS))]
        items.append({"item": item, "colour": str(colour)})
    order = rng.permutation(len(items))
    return {
        "items": [items[i] for i in order],
        "last_known": {"lat": 0.0, "lon": 0.0, "radius_m": 500, "time": "2026-01-01T08:00:00Z"},
        "made_up": True,
    }


def _points_at(alert: dict, item: dict) -> bool:
    """The middle of the alert is on the item, and the alert is not far larger."""
    if alert["colour"] != item["colour"]:
        return False
    for low, high in ((0, 2), (1, 3)):
        size = item["box"][high] - item["box"][low]
        middle = (alert["box"][low] + alert["box"][high]) / 2
        if not item["box"][low] - 3 <= middle <= item["box"][high] + 3:
            return False
        if alert["box"][high] - alert["box"][low] > 3 * size + 6:
            return False
    return True


def match(alerts: list[dict], items: list[dict]) -> tuple[list[bool], int, int]:
    """Which items were found, how many alerts were false, how many were repeats."""
    found = [False] * len(items)
    false = duplicates = 0
    for alert in alerts:
        hit = next((i for i, item in enumerate(items) if _points_at(alert, item)), None)
        if hit is None:
            false += 1
        elif found[hit]:
            duplicates += 1
        else:
            found[hit] = True
    return found, false, duplicates


def picture_record(seed: int, finders: dict) -> dict:
    """Render one picture of a set and run every finder on it."""
    height = scene.height_of(seed)
    placed = scene.random_placed(seed)
    picture = scene.render(seed, height, placed)
    # Size of each listed item if nothing hid it, in the order of picture.items.
    pixels = [
        int(mask.sum())
        for index, p in enumerate(placed)
        if (mask := scene.item_mask(seed, height, p, index)).any()
    ]
    record = {"height_m": height, "items": picture.items, "pixels": pixels}
    for name, finder in finders.items():
        found, false, duplicates = match(
            finder(picture.rgb, description_of(seed, placed)), picture.items
        )
        record[name] = {"found": found, "false": false, "duplicates": duplicates}
    return record


def _share(found: int, of: int) -> float | None:
    return found / of if of else None


def _interval(values: np.ndarray) -> list[float] | None:
    values = values[~np.isnan(values)]
    if values.size == 0:
        return None
    return [round(float(v), 4) for v in np.percentile(values, [2.5, 97.5])]


def _group(records: list[dict], name: str) -> dict:
    visible = sum(len(r["items"]) for r in records)
    found = sum(sum(r[name]["found"]) for r in records)
    false = sum(r[name]["false"] for r in records)
    return {
        "pictures": len(records),
        "visible_items": visible,
        "found_items": found,
        "found_share": _share(found, visible),
        "false_alerts": false,
        "false_alerts_per_100_pictures": 100 * false / len(records) if records else None,
        "duplicate_alerts": sum(r[name]["duplicates"] for r in records),
    }


def _by_hidden(records: list[dict], name: str) -> dict:
    out = {}
    for label, inside in _HIDDEN.items():
        hits = [
            hit
            for r in records
            for item, hit in zip(r["items"], r[name]["found"], strict=True)
            if inside(item["hidden_share"])
        ]
        out[label] = {"visible_items": len(hits), "found_share": _share(sum(hits), len(hits))}
    return out


def summarise(records: list[dict], resamples: int = RESAMPLES) -> dict:
    """Totals, and 95% intervals by resampling whole pictures.

    Items in one picture share its ground, light and height, so they are not independent:
    a resample draws pictures with replacement and takes all their items. Both finders
    saw the same pictures, so their difference is taken inside each resample.
    """
    n = len(records)
    draws = np.random.default_rng(23).integers(0, n, (resamples, n))
    items = np.array([len(r["items"]) for r in records])[draws].sum(axis=1)
    items = np.where(items == 0, np.nan, items)
    finders, shares = {}, {}
    for name in find.PARAMS:
        found = np.array([sum(r[name]["found"]) for r in records])[draws].sum(axis=1)
        false = np.array([r[name]["false"] for r in records])[draws].sum(axis=1)
        shares[name] = found / items
        total = _group(records, name)
        total["found_share_ci95"] = _interval(shares[name])
        total["false_alerts_per_100_ci95"] = _interval(100 * false / n)
        total["by_height_m"] = {
            str(h): _group([r for r in records if r["height_m"] == h], name)
            for h in sorted({r["height_m"] for r in records})
        }
        total["by_hidden_share"] = _by_hidden(records, name)
        finders[name] = total
    base, new = (finders[name]["found_share"] for name in ("baseline", "standout"))
    return {
        "finders": finders,
        "difference_in_found_share": {
            "of": "standout minus baseline",
            "value": None if base is None else new - base,
            "ci95": _interval(shares["standout"] - shares["baseline"]),
        },
    }


def small_items(records: list[dict], under_px: int) -> dict:
    """Items smaller than the smallest blob a finder keeps, even with nothing over them."""
    found = dict.fromkeys(find.PARAMS, 0)
    visible = 0
    for r in records:
        for index, pixels in enumerate(r["pixels"]):
            if pixels < under_px:
                visible += 1
                for name in found:
                    found[name] += r[name]["found"][index]
    return {"under_px": under_px, "visible_items": visible, "found": found}


def choose_default(fa_baseline: float, fa_second: float, ci95: list[float] | None) -> str:
    if ci95 is not None and fa_second <= fa_baseline and ci95[0] > 0:
        return "standout"
    return "baseline"


def demonstration_only(results: list[tuple[float, float]]) -> bool:
    """``results``: (share of unhidden items found, false alerts per 100) per finder."""
    return not any(share >= 0.5 and false <= 10 for share, false in results)


def evaluate(set_name: str, seeds: range) -> dict:
    records = [picture_record(seed, find.FINDERS) for seed in seeds]
    out = summarise(records)
    base, new = (out["finders"][name] for name in ("baseline", "standout"))
    unhidden = [
        (
            f["by_hidden_share"]["none"]["found_share"] or 0.0,
            f["false_alerts_per_100_pictures"],
        )
        for f in (base, new)
    ]
    return {
        "made_up_pictures": True,
        "statement": STATEMENT,
        "set": set_name,
        "seeds": [seeds[0], seeds[-1]],
        "pictures": len(records),
        "pictures_without_an_item": sum(not r["items"] for r in records),
        "camera": {
            "assumption": "pinhole, straight down, flat ground, no lens distortion",
            "pixels": [scene.IMAGE_W, scene.IMAGE_H],
            "horizontal_view_deg": scene.HFOV_DEG,
            "heights_above_ground_m": list(scene.HEIGHTS_M),
            "cm_per_pixel": {str(h): round(100 * scene.gsd_m(h), 1) for h in scene.HEIGHTS_M},
        },
        "method": (
            f"95% intervals: percentile bootstrap over whole pictures, {RESAMPLES} resamples, "
            "paired for the difference. Found: the middle of an alert of the item's colour is "
            "on the item. Visible items: all items in view. A duplicate (another alert on an "
            "item already found) is counted apart, not as a false alert."
        ),
        "rule": RULE,
        "small_items": small_items(records, find.PARAMS["standout"]["min_px"]),
        "default_finder": choose_default(
            base["false_alerts_per_100_pictures"],
            new["false_alerts_per_100_pictures"],
            out["difference_in_found_share"]["ci95"],
        ),
        "demonstration_only": demonstration_only(unhidden),
        **out,
    }


# --- demo pictures -----------------------------------------------------------

_HOME = (34.2645, -117.629)
_DEMO_HEIGHT_M = 30
_CROP_W, _CROP_H = 160, 120
# Picture centres near home, metres (east, north), with what lies on each.
_DEMO_SCENES = [
    (5001, (-35.0, 40.0), [("tent", "orange", 6.0, 3.0, 0.0), ("hat", "red", -8.0, -4.0, 0.0)]),
    (5005, (-70.0, 80.0), [("pack", "blue", -5.0, 2.0, 0.3)]),
    (5008, (-100.0, 115.0), []),
]
_DEMO_SEARCHES = [
    ("a", [("tent", "orange"), ("pack", "blue"), ("hat", "red"), ("jacket", "purple")]),
    ("b", [("tent", "green"), ("boots", "white"), ("jacket", "grey")]),
]


def _png(path: Path, rgb: np.ndarray) -> None:
    rows, cols, _ = rgb.shape
    raw = b"".join(b"\0" + rgb[r].tobytes() for r in range(rows))

    def chunk(kind: bytes, data: bytes) -> bytes:
        crc = zlib.crc32(kind + data)
        return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", crc)

    header = struct.pack(">IIBBBBB", cols, rows, 8, 2, 0, 0, 0)
    path.write_bytes(
        b"\x89PNG\r\n\x1a\n"
        + chunk(b"IHDR", header)
        + chunk(b"IDAT", zlib.compress(raw, 9))
        + chunk(b"IEND", b"")
    )


def demo(out: Path) -> None:
    """Run the app's finder on a few made-up pictures and save the part around each match."""
    out.mkdir(parents=True, exist_ok=True)
    gsd = scene.gsd_m(_DEMO_HEIGHT_M)
    pictures = [
        (
            centre,
            scene.render(
                seed,
                _DEMO_HEIGHT_M,
                [
                    dict(zip(("item", "colour", "x_m", "y_m", "hidden_share"), t, strict=True))
                    for t in things
                ],
            ).rgb,
        )
        for seed, centre, things in _DEMO_SCENES
    ]
    searches = []
    for search, items in _DEMO_SEARCHES:
        description = {
            "items": [{"item": i, "colour": c} for i, c in items],
            "last_known": {
                "lat": _HOME[0],
                "lon": _HOME[1],
                "radius_m": 300,
                "time": "2026-01-01T08:00:00Z",
            },
            "made_up": True,
        }
        alerts, boxes = [], {}
        for number, ((east, north), rgb) in enumerate(pictures):
            for a in find.find(rgb, description):
                x = (a["box"][0] + a["box"][2]) // 2
                y = (a["box"][1] + a["box"][3]) // 2
                left = min(max(x - _CROP_W // 2, 0), scene.IMAGE_W - _CROP_W)
                top = min(max(y - _CROP_H // 2, 0), scene.IMAGE_H - _CROP_H)
                name = f"{search}{len(alerts) + 1}.png"
                _png(
                    out / name,
                    np.ascontiguousarray(rgb[top : top + _CROP_H, left : left + _CROP_W]),
                )
                m_east = east + (x - scene.IMAGE_W / 2) * gsd
                m_north = north - (y - scene.IMAGE_H / 2) * gsd
                lon_m = 111_320 * math.cos(math.radians(_HOME[0]))
                # The finder's box in the cut-out picture, kept beside the alert.
                boxes[f"{search}{len(alerts) + 1}"] = [
                    max(a["box"][0] - left, 0),
                    max(a["box"][1] - top, 0),
                    min(a["box"][2] - left, _CROP_W),
                    min(a["box"][3] - top, _CROP_H),
                ]
                alerts.append(
                    {
                        "id": f"{search}{len(alerts) + 1}",
                        "item": a["item"],
                        "colour": a["colour"],
                        "confidence": a["confidence"],
                        "picture": f"/clues/demo/{name}",
                        "place": {
                            "lat": round(_HOME[0] + m_north / 111_320, 6),
                            "lon": round(_HOME[1] + m_east / lon_m, 6),
                        },
                        "seen_at": f"2026-01-01T09:{10 + number:02d}:00Z",
                        "status": "waiting",
                    }
                )
        searches.append(
            {"id": search, "description": description, "alerts": alerts, "boxes": boxes}
        )
    manifest = {
        "made_up": True,
        "finder": find.DEFAULT,
        "height_m": _DEMO_HEIGHT_M,
        "picture_px": [_CROP_W, _CROP_H],
        "searches": searches,
    }
    (out / "alerts.json").write_text(json.dumps(manifest, indent=2) + "\n")


def main(argv: list[str] | None = None) -> None:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--set", choices=SETS, dest="set_name")
    parser.add_argument("--out", type=Path)
    parser.add_argument("--limit", type=int, help="fewer pictures, to try the program")
    parser.add_argument("--demo", type=Path, help="write the app's demo pictures here")
    args = parser.parse_args(argv)
    if args.demo:
        demo(args.demo)
        return
    if not args.set_name or not args.out:
        parser.error("--set and --out are required")
    if set(find.FINDERS) != {"baseline", "standout"}:
        sys.exit("the report needs both finders")
    seeds = SETS[args.set_name][: args.limit]
    if len(seeds) < MIN_PICTURES:
        sys.exit(f"the report needs at least {MIN_PICTURES} pictures")
    result = evaluate(args.set_name, seeds)
    args.out.parent.mkdir(parents=True, exist_ok=True)
    args.out.write_text(json.dumps(result, indent=2) + "\n")
    print(STATEMENT)
    for name, f in result["finders"].items():
        print(
            f"{name}: found {f['found_items']} of {f['visible_items']} "
            f"({f['found_share']}, 95% {f['found_share_ci95']}); false alerts per 100 pictures "
            f"{f['false_alerts_per_100_pictures']} (95% {f['false_alerts_per_100_ci95']})"
        )
    print(f"difference: {result['difference_in_found_share']}")
    print(f"default: {result['default_finder']}")
    print(f"demonstration only: {result['demonstration_only']}")


if __name__ == "__main__":
    main()
