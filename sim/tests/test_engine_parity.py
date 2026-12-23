"""Cross-language parity: the Rust engine wheel against TS fixtures and the oracle."""

import json
import math
from pathlib import Path
from typing import Any

import droneos_engine
import pytest

from droneos_sim import oracle

CASES = json.loads(
    (Path(__file__).parents[2] / "engine" / "fixtures" / "validator-cases.json").read_text()
)


def _validate(payload: dict[str, Any]) -> dict[str, Any]:
    return json.loads(droneos_engine.validate_mission(json.dumps(payload)))


def test_fixture_count() -> None:
    assert len(CASES) == 100


@pytest.mark.parametrize("case", CASES, ids=[c["name"] for c in CASES])
def test_engine_matches_ts_fixture(case: dict[str, Any]) -> None:
    site = {k: case["scenario"][k] for k in ("home", "constraints")}
    got = _validate({"mission": case["mission"], "site": site})["violations"]
    want = case["expected"]["violations"]
    assert len(got) == len(want)
    for g, w in zip(got, want, strict=True):
        assert g.keys() == w.keys()
        for key, value in w.items():
            if key in ("measured", "limit"):
                assert g[key] == pytest.approx(value, rel=1e-6, abs=1e-6)
            else:
                assert g[key] == value


# The hill fixtures, re-created from the parameters in droneos-engine/tests/survey.rs.
HOME = {"lat": 47.397742, "lon": 8.545594}
CAMERA = {
    "sensor_w_mm": 13.2,
    "sensor_h_mm": 8.8,
    "focal_mm": 8.8,
    "image_w_px": 5472,
    "image_h_px": 3648,
}
# Local tangent plane for building the fixtures (spherical metres per degree).
M_LAT = 111_320.0
M_LON = M_LAT * math.cos(math.radians(HOME["lat"]))
AREA = [(20, 20), (280, 20), (280, 280), (20, 280)]
FENCE = [(-60, -60), (360, -60), (360, 360), (-60, 360)]


def _ring(points: list[tuple[float, float]]) -> list[dict[str, float]]:
    return [{"lat": HOME["lat"] + y / M_LAT, "lon": HOME["lon"] + x / M_LON} for x, y in points]


def _hill() -> dict[str, Any]:
    """60 m hill on a 400 m plain, centred 150 m north-east of home, 81 x 81 cells."""
    rows = cols = 81
    dlat, dlon = 0.0001, 0.00015
    lat0, lon0 = HOME["lat"] - 0.001, HOME["lon"] - 0.0015
    heights = []
    for r in range(rows):
        for c in range(cols):
            x = (lon0 + c * dlon - HOME["lon"]) * M_LON
            y = (lat0 + r * dlat - HOME["lat"]) * M_LAT
            d2 = (x - 150) ** 2 + (y - 150) ** 2
            heights.append(400 + 60 * math.exp(-d2 / (2 * 80**2)))
    return {
        "kind": "grid",
        "lat0": lat0,
        "lon0": lon0,
        "dlat": dlat,
        "dlon": dlon,
        "rows": rows,
        "cols": cols,
        "heights_m": heights,
    }


HILL = _hill()
CONSTRAINTS = {
    "geofence": _ring(FENCE),
    "no_fly": [],
    "ceiling_m": 200.0,
    "min_alt_m": 0.0,
    "max_waypoints": 999,
    "max_leg_m": 1000.0,
    "battery_wh": 500.0,
    "cruise_power_w": 350.0,
    "reserve_pct": 25.0,
}


def _survey(follow: bool) -> dict[str, Any]:
    spec = {
        "pattern": "area_survey",
        "area": _ring(AREA),
        "camera": CAMERA,
        "altitude": {"gsd_cm": 2.0},
        "front_overlap": 0.75,
        "side_overlap": 0.65,
        "heading_deg": 90.0,
        "speed_mps": 10.0,
        "terrain_follow": follow,
        "terrain_step_m": 25.0,
        "turnaround_m": 0.0,
    }
    payload = {"spec": spec, "home": HOME, "terrain": HILL, "max_waypoints": 999}
    return json.loads(droneos_engine.compile_mission(json.dumps(payload)))


def _waypoints(compiled: dict[str, Any]) -> list[dict[str, Any]]:
    """The compiler's own route, without the transit waypoints that now keep the home
    legs clear (test_compiled_hill.py covers those)."""
    own = compiled["waypoints"]
    out, back = (int(compiled["meta"].get(k, 0)) for k in ("transit_out", "transit_back"))
    return [
        {
            "id": w["id"],
            "lat": w["lat"],
            "lon": w["lon"],
            "alt_m": w["alt_rel_home_m"],
            "action": "none",
            "hold_s": 0.0,
        }
        for w in own[out : len(own) - back]
    ]


def _engine(waypoints: list[dict[str, Any]], agl: dict[str, float]) -> list[dict[str, Any]]:
    mission = {"mission_id": "survey", "speed_mps": 10.0, "waypoints": waypoints, "notes": []}
    site = {"home": HOME, "constraints": CONSTRAINTS}
    return _validate({"mission": mission, "site": site, "terrain": HILL, "agl": agl})["violations"]


def _oracle(waypoints: list[dict[str, Any]], agl: dict[str, float]) -> list[dict[str, Any]]:
    return oracle.check_route(waypoints, HOME, HILL, agl)


@pytest.mark.parametrize(
    ("follow", "min_frac", "max_agl", "codes"),
    [
        # the passes are clean; the straight return to home goes through the summit
        (True, 0.8, 120.0, {"terrain_clearance"}),
        (False, 0.8, 120.0, {"terrain_clearance"}),
        (True, 0.8, 50.0, {"agl_ceiling", "terrain_clearance"}),
        (False, 0.0, 50.0, {"agl_ceiling", "terrain_clearance"}),
    ],
)
def test_oracle_agrees_with_engine_on_hill(
    follow: bool, min_frac: float, max_agl: float, codes: set[str]
) -> None:
    compiled = _survey(follow)
    agl = {"min_agl_m": min_frac * compiled["meta"]["agl_m"], "max_agl_m": max_agl}
    waypoints = _waypoints(compiled)
    assert {v["code"] for v in _engine(waypoints, agl)} == codes
    assert {v["code"] for v in _oracle(waypoints, agl)} == codes


@pytest.mark.parametrize("east", [-200, -37, 0, 73, 150, 211, 333, 2000])
@pytest.mark.parametrize("north", [-200, 11, 150, 287, 2000])
def test_sampler_matches_engine_at_a_point(east: float, north: float) -> None:
    """A zero-length leg under an impossible minimum makes the engine report the AGL it
    sampled there (rounded to 0.1 m), both inside the grid and beyond its edges."""
    point = _ring([(east, north)])[0]
    waypoints = [
        point | {"id": i, "alt_m": 80.0, "action": "none", "hold_s": 0.0} for i in ("a", "b")
    ]
    agl = {"min_agl_m": 1000.0, "max_agl_m": 2000.0}
    engine = [v for v in _engine(waypoints, agl) if v["code"] == "terrain_clearance"]
    mine = oracle.check_route(waypoints, HOME, HILL, agl)
    # every leg is below that minimum: there, back, and the hop between the two
    assert [v["leg"] for v in engine] == [0, 1, 2]
    assert engine[1]["measured"] in [pytest.approx(v["measured"], abs=0.051) for v in mine]
