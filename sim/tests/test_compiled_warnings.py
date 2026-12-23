"""WAVE-09 review: what the independent oracle flags, the engine must warn about."""

import json
import math
from collections.abc import Callable
from typing import Any

import droneos_engine
import pytest

from droneos_sim import oracle

HOME = {"lat": 47.397742, "lon": 8.545594}
M_PER_DEG = 6_371_008.8 * math.pi / 180
M_PER_DEG_LON = M_PER_DEG * math.cos(math.radians(HOME["lat"]))
CAMERA = {
    "sensor_w_mm": 13.2,
    "sensor_h_mm": 8.8,
    "focal_mm": 8.8,
    "image_w_px": 5472,
    "image_h_px": 3648,
}


def _at(east_m: float, north_m: float) -> dict[str, float]:
    return {"lat": HOME["lat"] + north_m / M_PER_DEG, "lon": HOME["lon"] + east_m / M_PER_DEG_LON}


def _grid(step_m: float, span_m: float, height: Callable[[float, float], float]) -> dict:
    lo, hi = _at(-100, -100), _at(step_m - 100, step_m - 100)
    dlat, dlon = hi["lat"] - lo["lat"], hi["lon"] - lo["lon"]
    n = math.ceil((span_m + 100) / step_m) + 1
    heights = [height(c * step_m - 100, r * step_m - 100) for r in range(n) for c in range(n)]
    grid = {"kind": "grid", "lat0": lo["lat"], "lon0": lo["lon"], "dlat": dlat, "dlon": dlon}
    return grid | {"rows": n, "cols": n, "heights_m": heights}


def _ridge(_east: float, north: float) -> float:
    return 428.0 if abs(north - 103) <= 3 else 400.0


def _valley(east: float, _north: float) -> float:
    return 400.0 - min(150.0, max(0.0, 200.0 - 3 * abs(east - 100)))


def _survey(pattern: str) -> dict[str, Any]:
    return {
        "pattern": pattern,
        "speed_mps": 10,
        "altitude": {"mode": "agl", "value_m": 30},
        "camera": CAMERA,
        "area": [_at(60, 60), _at(200, 60), _at(200, 200), _at(60, 200)],
        "front_overlap": 0.7,
        "side_overlap": 0.6,
    }


LINE = {
    "pattern": "line_follow",
    "speed_mps": 10,
    "altitude": {"mode": "agl", "value_m": 16},
    "line": [_at(200, 0), _at(200, 90)],
    "offset_m": 0,
    "height_above_line_m": 16,
}
CREEP = {
    "pattern": "creeping_line",
    "speed_mps": 10,
    "altitude": {"mode": "agl", "value_m": 16},
    "area": [_at(180, 0), _at(240, 0), _at(240, 90), _at(180, 90)],
    "track_spacing_m": 30,
    "along_major_axis": True,
}


@pytest.mark.parametrize(
    ("spec", "terrain", "code"),
    [
        (_survey("area_survey"), _grid(2, 240, _ridge), "terrain_clearance"),
        (_survey("double_grid"), _grid(2, 240, _ridge), "terrain_clearance"),
        (LINE, _grid(10, 300, _valley), "agl_ceiling"),
        (CREEP, _grid(10, 300, _valley), "agl_ceiling"),
    ],
    ids=["area_survey-ridge", "double_grid-ridge", "line_follow-valley", "creeping_line-valley"],
)
def test_oracle_violation_comes_with_a_warning(spec: dict, terrain: dict, code: str) -> None:
    request = {"spec": spec, "home": HOME, "terrain": terrain}
    out = json.loads(droneos_engine.compile_mission(json.dumps(request)))
    route = [
        {"lat": w["lat"], "lon": w["lon"], "alt_m": w["alt_rel_home_m"]} for w in out["waypoints"]
    ]
    height = spec.get("height_above_line_m", spec["altitude"]["value_m"])
    agl = {"min_agl_m": 0.8 * height, "max_agl_m": 120}
    found = {v["code"] for v in oracle.check_route(route, HOME, terrain, agl)}
    assert code in found
    assert any(code in w for w in out["warnings"]), out["warnings"]
