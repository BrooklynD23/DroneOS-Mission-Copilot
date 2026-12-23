"""Terrain sampler and the oracle's optional terrain checks."""

import json
import math
from pathlib import Path
from typing import Any

import pytest

from droneos_sim import oracle
from droneos_sim.terrain import Terrain

# 2 rows x 3 cols; heights_m is row-major: row = latitude, col = longitude.
GRID = {
    "kind": "grid",
    "lat0": 47.0,
    "lon0": 8.0,
    "dlat": 0.001,
    "dlon": 0.002,
    "rows": 2,
    "cols": 3,
    "heights_m": [10, 20, 30, 50, 70, 90],
}
HOME = {"lat": 47.0, "lon": 8.0}
M_PER_DEG = 111_200.0


@pytest.mark.parametrize(
    ("lat", "lon", "want"),
    [
        (47.0, 8.0, 10),
        (47.0, 8.004, 30),
        (47.001, 8.0, 50),
        (47.001, 8.004, 90),
        (47.0, 8.001, 15),  # midpoint along a row
        (47.0005, 8.0, 30),  # midpoint along a column
        (47.0005, 8.001, 37.5),  # cell centre
        (46.0, 7.0, 10),  # clamped to the south-west corner
        (48.0, 9.0, 90),  # clamped to the north-east corner
        (47.0005, 9.0, 60),  # clamped east, still interpolated north-south
    ],
)
def test_grid_bilinear(lat: float, lon: float, want: float) -> None:
    assert Terrain.from_json(GRID).elevation(lat, lon) == pytest.approx(want, abs=1e-6)


def test_flat() -> None:
    assert Terrain.from_json({"kind": "flat", "elev_m": 400}).elevation(1.0, 2.0) == 400


@pytest.mark.parametrize(
    "bad",
    [
        {"kind": "mesh"},
        GRID | {"rows": 3},
        GRID | {"rows": 1, "cols": 6},
        GRID | {"dlat": 0},
        GRID | {"heights_m": [10, 20, 30, 50, 70, float("nan")]},
        {"kind": "flat", "elev_m": float("inf")},
    ],
)
def test_bad_terrain_rejected(bad: dict[str, Any]) -> None:
    with pytest.raises(ValueError):
        Terrain.from_json(bad)


def _sample(alt_m: float, lat: float = 47.0, mode: str = "MISSION") -> dict[str, Any]:
    return {"t_s": 1.0, "lat": lat, "lon": 8.0, "alt_m": alt_m, "battery_pct": 90, "mode": mode}


def _scenario() -> dict[str, Any]:
    scenario = json.loads((Path(__file__).parent / "fixtures" / "scenario.json").read_text())
    scenario["home"] = HOME
    scenario["constraints"] |= {
        "geofence": [
            {"lat": 46.99, "lon": 7.99},
            {"lat": 46.99, "lon": 8.01},
            {"lat": 47.01, "lon": 8.01},
            {"lat": 47.01, "lon": 7.99},
        ],
        "no_fly": [],
        "ceiling_m": 200,
    }
    return scenario


def test_terrain_checks_use_height_above_the_ground_below() -> None:
    agl = {"min_agl_m": 20, "max_agl_m": 120}
    # Home is at 10 m, the ground at lat 47.001 is at 50 m (40 m above home).
    low = oracle.check(_scenario(), [_sample(50, lat=47.001)], terrain=GRID, agl=agl)
    assert [v["code"] for v in low] == ["terrain_clearance"]
    assert low[0]["measured"] == pytest.approx(10)
    assert low[0]["limit"] == 20
    high = oracle.check(_scenario(), [_sample(130)], terrain=GRID, agl=agl)
    assert [v["code"] for v in high] == ["agl_ceiling"]
    assert high[0]["measured"] == pytest.approx(130)


def test_terrain_checks_tolerance_and_flight_modes() -> None:
    agl = {"min_agl_m": 20, "max_agl_m": 120}
    near = [_sample(18.5), _sample(121.5), _sample(0, mode="LAND")]
    assert oracle.check(_scenario(), near, terrain=GRID, agl=agl) == []


def test_terrain_without_limits_is_rejected() -> None:
    with pytest.raises(ValueError):
        oracle.check(_scenario(), [], terrain=GRID)


def test_check_route_sees_the_ground_between_waypoints() -> None:
    ridge = GRID | {"rows": 3, "cols": 2, "heights_m": [0, 0, 100, 100, 0, 0]}
    waypoints = [{"lat": 47.0, "lon": 8.0}, {"lat": 47.002, "lon": 8.0}]
    violations = oracle.check_route(
        [w | {"alt_m": 50} for w in waypoints],
        HOME,
        ridge,
        {"min_agl_m": 10, "max_agl_m": 120},
    )
    assert {v["code"] for v in violations} == {"terrain_clearance"}


# Flat at 0 m except a 40 m wall across lat 47.001, between home and the waypoints.
WALL = GRID | {
    "dlat": 0.0005,
    "rows": 5,
    "cols": 2,
    "heights_m": [0, 0, 0, 0, 40, 40, 0, 0, 0, 0],
}
LIMITS = {"min_agl_m": 10, "max_agl_m": 120}


@pytest.mark.parametrize("count", [1, 2])
def test_check_route_covers_the_legs_to_and_from_home(count: int) -> None:
    beyond = [{"lat": 47.002, "lon": 8.0 + i * 1e-5, "alt_m": 30} for i in range(count)]
    violations = oracle.check_route(beyond, HOME, WALL, LIMITS)
    assert {v["code"] for v in violations} == {"terrain_clearance"}
    assert min(v["measured"] for v in violations) < 0


def test_check_route_excuses_only_take_off_and_landing() -> None:
    flat = {"kind": "flat", "elev_m": 5}
    far = {"lat": 47.002, "lon": 8.0, "alt_m": 30}
    assert oracle.check_route([far], HOME, flat, LIMITS) == []
    assert oracle.check_route([], HOME, flat, LIMITS) == []
    low = oracle.check_route([far | {"alt_m": 5}], HOME, flat, LIMITS)
    assert {v["code"] for v in low} == {"terrain_clearance"}


def _north(node_m: float, heights: list[float]) -> dict[str, Any]:
    """North-running profile (m above home) with nodes every ``node_m``."""
    return {
        "kind": "grid",
        "lat0": HOME["lat"],
        "lon0": HOME["lon"] - 0.001,
        "dlat": node_m / M_PER_DEG,
        "dlon": 0.002,
        "rows": len(heights),
        "cols": 2,
        "heights_m": [h for h in heights for _ in range(2)],
    }


def _north_route(metres: float, alt_m: float, terrain: dict[str, Any]) -> list[dict[str, Any]]:
    waypoint = {"lat": HOME["lat"] + metres / M_PER_DEG, "lon": HOME["lon"], "alt_m": alt_m}
    return oracle.check_route([waypoint], HOME, terrain, {"min_agl_m": 20, "max_agl_m": 500})


def test_check_route_does_not_excuse_rising_ground_under_the_climb_out() -> None:
    heights = [9.9 * i if i < 20 else 0 for i in range(40)]
    violations = _north_route(2000, 200, _north(100, heights))
    assert {v["code"] for v in violations} == {"terrain_clearance"}
    # found on both home legs, near home, not only at the far end
    assert min(v["t_s"] for v in violations) < 100


def test_check_route_does_not_excuse_a_long_shallow_climb() -> None:
    flat = {"kind": "flat", "elev_m": 400}
    assert _north_route(2000, 20, flat)
    assert _north_route(610, 30, flat)  # just under the 5 % climb gradient
    assert _north_route(590, 30, flat) == []


def test_check_route_does_not_step_over_a_narrow_post() -> None:
    # A 61 m post on a 1 m grid, clipped diagonally between two 1 m samples.
    size = 101
    m_per_deg_lon = M_PER_DEG * math.cos(math.radians(HOME["lat"]))
    heights = [0.0] * (size * size)
    heights[50 * size + 50] = 61.0
    terrain = {
        "kind": "grid",
        "lat0": HOME["lat"],
        "lon0": HOME["lon"],
        "dlat": 1 / M_PER_DEG,
        "dlon": 1 / m_per_deg_lon,
        "rows": size,
        "cols": size,
        "heights_m": heights,
    }
    route = [
        {"lat": HOME["lat"] + n / M_PER_DEG, "lon": HOME["lon"] + 50 / m_per_deg_lon, "alt_m": 60}
        for n in (10, 90)
    ]
    violations = oracle.check_route(route, HOME, terrain, {"min_agl_m": 20, "max_agl_m": 500})
    assert min(v["measured"] for v in violations) < 0
