"""T10.4: the obstacle oracle, and its agreement with the engine."""

import json
import math
import os
import random
import subprocess
from pathlib import Path
from typing import Any

import pytest

from droneos_sim import obstacles

ENGINE = Path(__file__).parents[2] / "engine"
HOME = {"lat": 47.397742, "lon": 8.545594}
GROUND = 400.0
M_LAT = 111_320.0
M_LON = M_LAT * math.cos(math.radians(HOME["lat"]))
FLAT = {"kind": "flat", "elev_m": GROUND}


def _ll(east: float, north: float) -> dict[str, float]:
    return {"lat": HOME["lat"] + north / M_LAT, "lon": HOME["lon"] + east / M_LON}


def _building(ident: str, points: list, height: float) -> dict[str, Any]:
    footprint = [_ll(*p) for p in points]
    return {"id": ident, "footprint": footprint, "base_m": GROUND, "height_m": height}


def _rect(ident, e0, e1, n0, n1, height):
    return _building(ident, [(e0, n0), (e1, n0), (e1, n1), (e0, n1)], height)


def _surface(height) -> dict[str, Any]:
    """About 450 m square around home, 5 m cells."""
    sw, ne = _ll(-225, -225), _ll(225, 225)
    return {
        "kind": "grid",
        "lat0": sw["lat"],
        "lon0": sw["lon"],
        "dlat": (ne["lat"] - sw["lat"]) / 90,
        "dlon": (ne["lon"] - sw["lon"]) / 90,
        "rows": 91,
        "cols": 91,
        "heights_m": [
            GROUND + height(c * 5 - 225, r * 5 - 225) for r in range(91) for c in range(91)
        ],
    }


def _waypoints(points):
    return [{"id": f"wp{i + 1}", **_ll(e, n), "alt_m": alt} for i, (e, n, alt) in enumerate(points)]


def _check(points, buildings=(), surface=None, clearance=5.0):
    return obstacles.check(_waypoints(points), HOME, FLAT, list(buildings), surface, clearance)


def _beside(alt):
    found = _check([(33, 0, alt), (33, 100, alt)], [_rect("b1", 20, 30, 40, 60, 20)])
    return [v for v in found if v["leg"] == 1]  # the return leg is not under test


def test_leg_beside_a_building_is_flagged_with_its_id():
    [v] = _beside(10)
    assert (v["code"], v["leg"], v["building_id"]) == ("obstacle_clearance", 1, "b1")
    assert v["measured"] == pytest.approx(3.0, abs=0.02)


def test_same_leg_above_the_building_is_clear():
    assert _beside(25) == []


def test_thin_wall_is_not_stepped_over():
    wall = _rect("wall", 50.03, 50.08, -1, 1, 40)
    found = _check([(0, 0, 20), (100, 0, 20)], [wall])
    assert any(v["leg"] == 1 and v["measured"] == 0 for v in found)


def test_canopy_is_flagged_by_surface_clearance_only():
    canopy = _surface(lambda e, n: 35 if e > 40 else 0)
    found = _check(
        [(0, 0, 45), (60, 0, 30), (60, 50, 30), (0, 0, 45)],
        [_rect("b", 100, 110, 100, 110, 20)],
        canopy,
    )
    assert found and {v["code"] for v in found} == {"surface_clearance"}


def test_single_post_spike_is_not_stepped_over():
    spike = _surface(lambda e, n: 28 if (e, n) == (55, 0) else 0)
    found = _check([(20, 0, 30), (90, 0, 30)], surface=spike)
    [v] = [v for v in found if v["leg"] == 1]  # the leg back home passes it too
    assert v["measured"] == pytest.approx(2.0, abs=0.02)


def test_take_off_excuse_and_its_limits():
    open_ground = _surface(lambda e, n: 0)
    assert _check([(0, 0, 30), (80, 0, 30)], surface=open_ground) == []
    assert _check([(80, 0, 30)], surface=_surface(lambda e, n: 0.4)) == []
    skim = _check([(200, 0, 4), (200, 0, 30)], surface=open_ground)
    assert any(v["leg"] == 0 for v in skim)
    tree = _surface(lambda e, n: 12 if (e, n) == (10, 0) else 0)
    assert [v["leg"] for v in _check([(40, 0, 30)], surface=tree)] == [0, 1]
    assert len(_check([(0, 0, 30)], surface=_surface(lambda e, n: 10))) == 2
    assert len(_check([(0, 0, 3)], surface=open_ground)) == 2


def test_empty_route_and_bad_input():
    assert _check([], [_rect("b", -1, 1, -1, 1, 10)]) == []
    with pytest.raises(ValueError):
        _check([(0, 0, 30)], clearance=0)
    with pytest.raises(ValueError):
        _check([(0, 0, 30)], [_building("b", [(0, 0), (1, 1)], 10)])


def _random_case(rng: random.Random) -> dict[str, Any]:
    buildings = []
    for i in range(rng.randint(1, 8)):
        e, n = rng.uniform(-120, 120), rng.uniform(-120, 120)
        w, d, angle = rng.uniform(1, 30), rng.uniform(1, 30), rng.uniform(0, math.pi)
        shape = [(0, 0), (w, 0), (w, d), (0, d)]
        if rng.random() < 0.3:  # concave L
            shape = [(0, 0), (w, 0), (w, d / 2), (w / 2, d / 2), (w / 2, d), (0, d)]
        c, s = math.cos(angle), math.sin(angle)
        points = [(e + x * c - y * s, n + x * s + y * c) for x, y in shape]
        buildings.append(_building(f"b{i}", points, rng.uniform(3, 40)))
    surface = None
    if rng.random() < 0.7:
        trees = [
            (
                rng.uniform(-120, 120),
                rng.uniform(-120, 120),
                rng.uniform(10, 40),
                rng.uniform(4, 30),
            )
            for _ in range(12)
        ]
        surface = _surface(
            lambda e, n: max(
                [h for x, y, r, h in trees if math.hypot(e - x, n - y) < r], default=0.0
            )
        )
    waypoints = _waypoints(
        [
            (rng.uniform(-150, 150), rng.uniform(-150, 150), rng.uniform(5, 60))
            for _ in range(rng.randint(1, 4))
        ]
    )
    for w in waypoints:
        w |= {"action": "photo", "hold_s": 0}
    return {
        "mission": {"mission_id": "m", "speed_mps": 5, "waypoints": waypoints},
        "home": HOME,
        "terrain": FLAT,
        "buildings": buildings,
        "surface": surface,
        "min_clearance_m": rng.choice([3.0, 5.0, 10.0]),
    }


def test_engine_and_oracle_agree_on_50_seeded_cases(tmp_path):
    rng = random.Random(1004)
    cases = [_random_case(rng) for _ in range(50)]
    (tmp_path / "cases.json").write_text(json.dumps(cases))
    env = os.environ | {
        "OBSTACLE_CASES": str(tmp_path / "cases.json"),
        "OBSTACLE_OUT": str(tmp_path / "out.json"),
    }
    subprocess.run(
        ["cargo", "test", "-q", "-p", "droneos-engine", "--test", "obstacles"]
        + ["--", "--exact", "dump_cases_for_the_oracle"],
        cwd=ENGINE,
        env=env,
        check=True,
    )
    engine = json.loads((tmp_path / "out.json").read_text())

    def keyed(found):
        return {(v["code"], v["leg"], v.get("building_id")): v["measured"] for v in found}

    seen: dict[str, int] = {}
    clean = 0
    for i, (case, got) in enumerate(zip(cases, engine, strict=True)):
        want = obstacles.check(
            case["mission"]["waypoints"],
            case["home"],
            case["terrain"],
            case["buildings"],
            case["surface"],
            case["min_clearance_m"],
        )
        assert keyed(got).keys() == keyed(want).keys(), f"case {i}"
        for key, measured in keyed(want).items():
            assert keyed(got)[key] == pytest.approx(measured, abs=0.2), f"case {i} {key}"
            seen[key[0]] = seen.get(key[0], 0) + 1
        clean += not want
    # the cases must exercise both verdicts
    assert seen["obstacle_clearance"] >= 10 and seen["surface_clearance"] >= 10 and clean >= 3
