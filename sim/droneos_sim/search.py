"""WAVE-24: items by seed, pictures along the tracks, the WAVE-23 finder, a simulated reviewer.

SIMULATION ONLY. The pictures are drawn by code, the items are made-up gear, and the
reviewer is an assumption: it answers after ``REVIEW_S`` and is always right.

    python -m droneos_sim.search --tracks <dir> --out <dir>

``--out`` must be empty or new. ``--tracks`` is a folder written by ``search-tracks``, with
its ``tracks-settings.json`` (wind and preflight refusals per run).

One rerun with another finder sensitivity: add ``--finder-params '{"min_confidence": 0.7}'``.
"""

import argparse
import hashlib
import json
import math
import os
from collections.abc import Callable
from concurrent.futures import ProcessPoolExecutor
from functools import partial
from pathlib import Path

import numpy as np

from droneos_sim.clues import find as finders
from droneos_sim.clues import scene
from droneos_sim.geo import M_PER_DEG_LAT, to_xy
from droneos_sim.score import CELL_M, MATCH_M, REVIEW_S, score_run, settings_sha256
from droneos_sim.terrain import Terrain

ROOT = Path(__file__).resolve().parents[2]
SCENARIO = ROOT / "sim" / "tests" / "fixtures" / "search" / "scenario.json"

# Fixed before the first full run [assumption]. Do not tune them on results.
# A picture every 3 s is 24 m at 8 m/s; a picture at 25 m reaches 26 m along the track.
PICTURE_EVERY_S = 3
ITEMS_PER_SEED = 3
ITEM_GAP_M = 30.0
_PLACE = 24
SIDECAR = "tracks-settings.json"
SIGHT_STEP_M = 2.0

Finder = Callable[[np.ndarray, dict], list[dict]]


def area_of(scenario: dict) -> tuple[dict, tuple[float, float]]:
    """South-west corner and size in metres of the search area.

    ponytail: the box around the area; a slanted or odd-shaped area needs a polygon test.
    """
    area = scenario["objective"]["spec"]["area"]
    origin = {"lat": min(p["lat"] for p in area), "lon": min(p["lon"] for p in area)}
    corners = [to_xy(p["lat"], p["lon"], origin) for p in area]
    return origin, (max(c[0] for c in corners), max(c[1] for c in corners))


def _ll(x_m: float, y_m: float, origin: dict) -> dict:
    east_m = M_PER_DEG_LAT * math.cos(math.radians(origin["lat"]))
    return {
        "lat": round(origin["lat"] + y_m / M_PER_DEG_LAT, 7),
        "lon": round(origin["lon"] + x_m / east_m, 7),
    }


def place_items(seed: int, size: tuple[float, float]) -> list[dict]:
    """The made-up gear of one seed, in metres from the area's south-west corner."""
    rng = np.random.default_rng([seed, _PLACE])
    colours = rng.choice(len(scene.COLOURS), ITEMS_PER_SEED, replace=False)
    items: list[dict] = []
    while len(items) < ITEMS_PER_SEED:
        x, y = (round(float(rng.uniform(0, s)), 2) for s in size)
        if any(math.dist((x, y), (i["x_m"], i["y_m"])) < ITEM_GAP_M for i in items):
            continue
        hidden = round(float(rng.uniform(0.2, 0.7)), 2) if rng.random() < 0.4 else 0.0
        items.append(
            {
                "item": scene.ITEMS[rng.integers(len(scene.ITEMS))],
                "colour": scene.COLOURS[colours[len(items)]],
                "x_m": x,
                "y_m": y,
                "hidden_share": hidden,
            }
        )
    return items


def _picture_seed(seed: int, x_m: float, y_m: float, height_m: float) -> int:
    """The same ground for both arms wherever they take the same picture."""
    text = f"{seed}:{round(x_m / 10)}:{round(y_m / 10)}:{round(height_m)}"
    return int.from_bytes(hashlib.sha256(text.encode()).digest()[:6])


def _seen(
    drone: tuple[float, float], height_m: float, size: tuple[float, float], ground: Callable
) -> set[tuple[int, int]]:
    """10 m cells whose centre is in the picture and in clear sight over the terrain."""
    half = [v / 2 for v in scene.footprint_m(height_m)]
    ranges = [
        range(
            max(math.ceil((drone[k] - half[k]) / CELL_M - 0.5), 0),
            min(math.floor((drone[k] + half[k]) / CELL_M - 0.5) + 1, round(size[k] / CELL_M)),
        )
        for k in (0, 1)
    ]
    top = ground(*drone) + height_m
    seen = set()
    for i in ranges[0]:
        for j in ranges[1]:
            cell = ((i + 0.5) * CELL_M, (j + 0.5) * CELL_M)
            low = ground(*cell)
            steps = int(math.dist(drone, cell) / SIGHT_STEP_M) + 1
            if all(
                ground(*(c + (d - c) * f for c, d in zip(cell, drone, strict=True)))
                <= low + (top - low) * f
                for f in (k / steps for k in range(1, steps))
            ):
                seen.add((i, j))
    return seen


def search_run(
    tracks: dict,
    tracks_bytes: bytes,
    scenario: dict,
    terrain: Terrain,
    find: Finder,
    about: dict | None = None,
) -> dict:
    """``search-run/0.1`` of one ``tracks/0.1`` run. ``about`` is added to its score."""
    if tracks["scenario_id"] != scenario["id"]:
        raise ValueError(f"tracks of scenario {tracks['scenario_id']!r}, not {scenario['id']!r}")
    seed = tracks["seed"]
    origin, size = area_of(scenario)
    placed = place_items(seed, size)
    items = [
        {"item": p["item"], "colour": p["colour"], **_ll(p["x_m"], p["y_m"], origin)}
        for p in placed
    ]
    lo, hi = scenario["envelope"]["agl_band_m"]
    limit_s = scenario["budget"]["t_max_s"]
    description = {
        "items": [{"item": p["item"], "colour": p["colour"]} for p in placed],
        # the whole area: the finder does not read it
        "last_known": {**origin, "radius_m": max(size), "time": "2026-01-01T00:00:00Z"},
        "made_up": True,
    }

    def ground(x_m: float, y_m: float) -> float:
        p = _ll(x_m, y_m, origin)
        return terrain.elevation(p["lat"], p["lon"])

    pictures, alerts, cells = 0, [], [set() for _ in tracks["tracks"]]
    heights: list[list[float]] = [[] for _ in tracks["tracks"]]
    for drone, track in enumerate(tracks["tracks"]):
        for point in track:
            t, height = point["t_s"], point["height_m"]
            if not (point["flying"] and t % PICTURE_EVERY_S == 0 and lo <= height <= hi):
                continue
            if t > limit_s:
                continue
            at = to_xy(point["lat"], point["lon"], origin)
            in_view = [{**p, "x_m": p["x_m"] - at[0], "y_m": p["y_m"] - at[1]} for p in placed]
            picture = scene.render(_picture_seed(seed, *at, height), height, in_view)
            pictures += 1
            heights[drone].append(height)
            cells[drone] |= _seen(at, height, size, ground)
            gsd = scene.gsd_m(height)
            for alert in find(picture.rgb, description):
                u, v = (
                    (alert["box"][0] + alert["box"][2]) / 2,
                    (alert["box"][1] + alert["box"][3]) / 2,
                )
                alerts.append(
                    {
                        "t_s": t,
                        "item": alert["item"],
                        "colour": alert["colour"],
                        **_ll(
                            at[0] + (u - scene.IMAGE_W / 2) * gsd,
                            at[1] - (v - scene.IMAGE_H / 2) * gsd,
                            origin,
                        ),
                        "correct": any(_same(alert, shown) for shown in picture.items),
                        "reviewed_at_s": t + REVIEW_S,
                        "drone": drone,
                    }
                )
    alerts.sort(key=lambda a: (a["t_s"], a["drone"]))
    grid = [round(s / CELL_M) for s in size]
    cells_total = grid[0] * grid[1]
    floor = scenario["envelope"]["battery_floor"]["margin_pct"]

    def inside(alert: dict) -> bool:
        """On the ground the cells cover."""
        at = to_xy(alert["lat"], alert["lon"], origin)
        return all(0 <= v <= n * CELL_M for v, n in zip(at, grid, strict=True))

    score = score_run(tracks, items, alerts, cells, cells_total, floor, limit_s, inside)
    for own, seen, track, mine in zip(
        score["drones"], cells, tracks["tracks"], heights, strict=True
    ):
        flying = [p["t_s"] for p in track if p["flying"]]
        own["cells_seen"] = len(seen)
        own["first_flying_t_s"] = min(flying, default=None)
        own["last_flying_t_s"] = max(flying, default=None)
        own["picture_height_m"] = round(float(np.median(mine)), 1) if mine else None
    score |= about or {}
    return {
        "tracks_sha256": hashlib.sha256(tracks_bytes).hexdigest(),
        "items": items,
        "pictures": pictures,
        "alerts": [{k: v for k, v in a.items() if k != "drone"} for a in alerts],
        "cells_seen": len(set().union(*cells)),
        "cells_total": cells_total,
        "score": score,
    }


def _same(alert: dict, shown: dict) -> bool:
    """The reviewer is always right: the alert is this item, not something beside it."""

    def holds(outer: list, inner: list) -> bool:
        u, v = (inner[0] + inner[2]) / 2, (inner[1] + inner[3]) / 2
        return outer[0] <= u <= outer[2] and outer[1] <= v <= outer[3]

    return alert["colour"] == shown["colour"] and (
        holds(shown["box"], alert["box"]) or holds(alert["box"], shown["box"])
    )


def _one(job: tuple[Path, dict], out: Path, scenario: dict, terrain: Terrain, params: dict) -> str:
    path, about = job
    data = path.read_bytes()
    finder = partial(finders.FINDERS[finders.DEFAULT], params=params)
    run = search_run(json.loads(data), data, scenario, terrain, finder, about)
    (out / path.name).write_text(json.dumps(run, sort_keys=True, allow_nan=False) + "\n")
    return path.name


def _sha(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def main(argv: list[str] | None = None) -> None:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--tracks", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--scenario", type=Path, default=SCENARIO)
    parser.add_argument("--terrain", type=Path, help="default: the scenario's site pack")
    parser.add_argument("--finder-params", type=json.loads, default={}, help="JSON over PARAMS")
    parser.add_argument("--jobs", type=int, default=min(3, os.cpu_count() or 1))
    args = parser.parse_args(argv)
    params = dict(finders.PARAMS[finders.DEFAULT])
    if unknown := set(args.finder_params) - set(params):
        parser.error(f"not a finder setting: {', '.join(sorted(unknown))}")
    params |= args.finder_params
    scenario = json.loads(args.scenario.read_text())
    terrain_path = args.terrain or (
        ROOT / "public" / "sites" / scenario["site_pack_id"] / "terrain.json"
    )
    terrain = Terrain.from_json(json.loads(terrain_path.read_text()))
    paths = sorted(p for p in args.tracks.glob("*.json") if p.name != SIDECAR)
    if not paths:
        parser.error("no tracks")
    if not (args.tracks / SIDECAR).exists():
        parser.error(f"the tracks have no {SIDECAR}: their wind is not known")
    flown = json.loads((args.tracks / SIDECAR).read_text())["runs"]
    for p in paths:
        if flown.get(p.name, {}).get("sha256") != _sha(p):
            parser.error(f"{p.name} is not the run that {SIDECAR} records")
    if args.out.exists() and any(args.out.iterdir()):
        parser.error("--out is not empty; old runs would mix with new ones")
    settings = {
        "finder": finders.DEFAULT,
        "finder_params": params,
        "picture_every_s": PICTURE_EVERY_S,
        "review_delay_s": REVIEW_S,
        "match_radius_m": MATCH_M,
        "cell_m": CELL_M,
        "items_per_seed": ITEMS_PER_SEED,
        "item_gap_m": ITEM_GAP_M,
        "scenario_sha256": _sha(args.scenario),
        "terrain_sha256": _sha(terrain_path),
        "find_py_sha256": _sha(Path(finders.__file__)),
        "scene_py_sha256": _sha(Path(scene.__file__)),
        "search_py_sha256": _sha(Path(__file__)),
    }
    stamp = settings_sha256(settings)
    jobs = [
        (
            p,
            {
                "settings_sha256": stamp,
                "wind": flown[p.name]["wind"],
                "preflight_refused": flown[p.name]["refused"],
            },
        )
        for p in paths
    ]
    args.out.mkdir(parents=True, exist_ok=True)
    one = partial(_one, out=args.out, scenario=scenario, terrain=terrain, params=params)
    if args.jobs == 1:
        done = [one(j) for j in jobs]
    else:
        with ProcessPoolExecutor(args.jobs) as pool:
            done = list(pool.map(one, jobs))
    (args.out / "settings.json").write_text(json.dumps(settings, indent=1, sort_keys=True) + "\n")
    print(f"{len(done)} search runs written")


if __name__ == "__main__":
    main()
