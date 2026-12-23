"""A hill survey whose home legs need transit altitude, checked end to end by the
engine validator and by the independent oracle."""

import json
import math

import droneos_engine
from shapely.geometry import LineString

from droneos_sim import geo, oracle

HOME = {"lat": 47.397742, "lon": 8.545594}
M_PER_DEG = 6_371_008.8 * math.pi / 180


def _at(east_m: float, north_m: float) -> dict[str, float]:
    m_per_deg_lon = M_PER_DEG * math.cos(math.radians(HOME["lat"]))
    return {"lat": HOME["lat"] + north_m / M_PER_DEG, "lon": HOME["lon"] + east_m / m_per_deg_lon}


def _hill() -> dict:
    """60 m high, 150 m north-east of home (the Rust tests' fixture hill)."""
    lat0, lon0, dlat, dlon = HOME["lat"] - 0.001, HOME["lon"] - 0.0015, 0.0001, 0.00015
    heights = []
    for r in range(81):
        for c in range(81):
            north = (lat0 + r * dlat - HOME["lat"]) * M_PER_DEG
            east = (lon0 + c * dlon - HOME["lon"]) * M_PER_DEG * math.cos(math.radians(HOME["lat"]))
            d2 = (east - 150) ** 2 + (north - 150) ** 2
            heights.append(400 + 60 * math.exp(-d2 / (2 * 80**2)))
    grid = {"kind": "grid", "lat0": lat0, "lon0": lon0, "dlat": dlat, "dlon": dlon}
    return grid | {"rows": 81, "cols": 81, "heights_m": heights}


def test_hill_survey_validates_clean_with_transit_and_fails_without() -> None:
    terrain = _hill()
    spec = {
        "pattern": "area_survey",
        "speed_mps": 10,
        "altitude": {"gsd_cm": 2.0},
        "camera": {
            "sensor_w_mm": 13.2,
            "sensor_h_mm": 8.8,
            "focal_mm": 8.8,
            "image_w_px": 5472,
            "image_h_px": 3648,
        },
        "area": [_at(20, 20), _at(280, 20), _at(280, 280), _at(20, 280)],
        "front_overlap": 0.75,
        "side_overlap": 0.65,
        "heading_deg": 90,
    }
    request = {"spec": spec, "home": HOME, "terrain": terrain}
    out = json.loads(droneos_engine.compile_mission(json.dumps(request)))
    assert out["meta"]["transit"] == 1.0

    agl = {"min_agl_m": 0.8 * out["meta"]["agl_m"], "max_agl_m": 120}
    fence = [_at(-60, -60), _at(360, -60), _at(360, 360), _at(-60, 360)]
    constraints = {
        "geofence": fence,
        "no_fly": [],
        "ceiling_m": 200,
        "min_alt_m": 0,
        "max_waypoints": 999,
        "max_leg_m": 1000,
        "battery_wh": 500,
        "cruise_power_w": 350,
        "reserve_pct": 25,
    }

    def check(waypoints: list[dict]) -> tuple[list, list]:
        route = [
            {"id": w["id"], "lat": w["lat"], "lon": w["lon"], "alt_m": w["alt_rel_home_m"]}
            for w in waypoints
        ]
        mission = {
            "mission_id": "hill",
            "speed_mps": 10,
            "waypoints": [w | {"action": "none", "hold_s": 0} for w in route],
        }
        engine = json.loads(
            droneos_engine.validate_mission(
                json.dumps(
                    {
                        "mission": mission,
                        "site": {"home": HOME, "constraints": constraints},
                        "terrain": terrain,
                        "agl": agl,
                    }
                )
            )
        )["violations"]
        return engine, oracle.check_route(route, HOME, terrain, agl)

    waypoints = out["waypoints"]
    assert check(waypoints) == ([], [])

    path = [geo.point_xy(p["lat"], p["lon"], HOME) for p in [HOME, *waypoints, HOME]]
    assert geo.ring_polygon(fence, HOME).covers(LineString([p.coords[0] for p in path]))

    first, last = int(out["meta"]["transit_out"]), int(out["meta"]["transit_back"])
    engine, independent = check(waypoints[first : len(waypoints) - last])
    assert {v["code"] for v in engine} == {"terrain_clearance"}
    assert {v["code"] for v in independent} == {"terrain_clearance"}
