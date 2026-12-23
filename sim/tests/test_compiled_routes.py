"""WAVE-09 P6: the independent oracle agrees with every compiled route.

The routes come from ``engine/fixtures/compiled`` (written by
``scripts/export-compiled-fixtures.ts``). Every limit here is derived from the
spec fixture that was drawn, never from the compiled route being judged.
"""

import json
import math
from pathlib import Path
from typing import Any

import droneos_engine
import pytest

from droneos_sim import geo, oracle

FIXTURES = Path(__file__).parents[2] / "engine" / "fixtures"
SPECS = {p.stem: json.loads(p.read_text()) for p in sorted((FIXTURES / "specs").glob("*.json"))}
# The LLM's own route: nothing to compile.
UNIMPLEMENTED = {"waypoints"}
PATTERNS = sorted(set(SPECS) - UNIMPLEMENTED)
MESH = json.loads((FIXTURES / "meshes" / "box.json").read_text())
SITES = {
    name: json.loads((FIXTURES / "compiled" / "sites" / f"{name}.json").read_text())
    for name in ("flat", "hill")
}
CASES = [(p, s) for p in PATTERNS for s in SITES]

FENCE_MARGIN_M = 50.0  # as P5
MAX_AGL_M = 120.0  # also the ceiling above home
MIN_AGL_FRACTION = 0.8  # of the height the spec asks for
STEP_M = 1.0


def _file(pattern: str, site: str) -> Path:
    suffix = "" if site == "flat" else f".{site}"
    return FIXTURES / "compiled" / f"{pattern}{suffix}.json"


def _height_m(spec: dict[str, Any]) -> float:
    if spec["pattern"] == "structure_scan":
        return spec["layer_step_m"]  # the lowest loop
    if spec["pattern"] == "facade_scan":  # the lowest row: half an image above the base
        cam = spec["camera"]
        return spec["base_m"] + spec["standoff_m"] * cam["sensor_h_mm"] / cam["focal_mm"] / 2
    if spec["pattern"] == "viewpoint_3d":
        return 2.0  # the lowest viewpoint the compiler allows
    if "height_above_line_m" in spec:
        return spec["height_above_line_m"]
    altitude = spec["altitude"]
    if "gsd_cm" in altitude:
        cam = spec["camera"]
        return altitude["gsd_cm"] / 100 * cam["focal_mm"] * cam["image_w_px"] / cam["sensor_w_mm"]
    assert altitude["mode"] == "agl"
    return altitude["value_m"]


def _drawn_points(spec: dict[str, Any], home: dict) -> list[tuple[float, float]]:
    """Extent of what the operator drew, grown by the pattern's own reach (metres)."""
    drawn: list[dict[str, float]] = []
    for key in ("area", "boundary", "field", "route", "line", "pois", "footprint", "face"):
        drawn += spec.get(key, [])
    drawn += [spec[k] for k in ("center", "point", "datum") if k in spec]
    reach = max(
        spec.get("radius_m", 0.0),
        spec.get("width_m", 0.0) / 2,
        abs(spec.get("offset_m", 0.0)),
        math.ceil(spec.get("legs", 0) / 2) * spec.get("track_spacing_m", 0.0),
        max((p.get("standoff_m", 0.0) for p in spec.get("pois", [])), default=0.0),
        spec.get("standoff_m", 0.0),
    )
    points = [(0.0, 0.0)]  # home: the home legs are part of the route
    if spec["pattern"] == "viewpoint_3d":
        for e, n, _ in MESH["vertices"]:  # climb-overs go around the whole mesh
            around = 2 * spec["standoff_m"]
            points += [(e - around, n - around), (e + around, n + around)]
    for p in drawn:
        x, y = geo.to_xy(p["lat"], p["lon"], home)
        points += [(x - reach, y - reach), (x + reach, y + reach)]
    return points


def _fence(spec: dict[str, Any], home: dict) -> list[dict[str, float]]:
    points = _drawn_points(spec, home)
    xs, ys = [p[0] for p in points], [p[1] for p in points]
    lo_x, hi_x = min(xs) - FENCE_MARGIN_M, max(xs) + FENCE_MARGIN_M
    lo_y, hi_y = min(ys) - FENCE_MARGIN_M, max(ys) + FENCE_MARGIN_M
    m_lat = geo.M_PER_DEG_LAT
    m_lon = m_lat * math.cos(math.radians(home["lat"]))
    return [
        {"lat": home["lat"] + y / m_lat, "lon": home["lon"] + x / m_lon}
        for x, y in ((lo_x, lo_y), (hi_x, lo_y), (hi_x, hi_y), (lo_x, hi_y))
    ]


def _flights(compiled: dict[str, Any]) -> list[list[dict[str, Any]]]:
    waypoints = [
        {"lat": w["lat"], "lon": w["lon"], "alt_m": w["alt_rel_home_m"]}
        for w in compiled["waypoints"]
    ]
    flights = compiled.get("flights") or [{"first": 0, "count": len(waypoints)}]
    return [waypoints[f["first"] : f["first"] + f["count"]] for f in flights]


def _samples(home: dict, flight: list[dict[str, Any]]) -> list[dict[str, Any]]:
    """The planned flight, home and back, as telemetry every ``STEP_M``."""
    ground = {"lat": home["lat"], "lon": home["lon"], "alt_m": 0.0}
    stops = [ground, *flight, ground]
    samples = []
    for a, b in zip(stops, stops[1:], strict=False):
        length = math.dist(geo.to_xy(a["lat"], a["lon"], home), geo.to_xy(b["lat"], b["lon"], home))
        steps = max(1, math.ceil(length / STEP_M))
        for i in range(steps + 1):
            point = {k: a[k] + (b[k] - a[k]) * i / steps for k in ("lat", "lon", "alt_m")}
            samples.append(point | {"t_s": len(samples), "mode": "MISSION", "battery_pct": 100})
    return samples


def _violations(spec: dict, site: dict, compiled: dict) -> list[dict[str, Any]]:
    home = site["home"]
    scenario = {
        "home": home,
        "constraints": {
            "geofence": _fence(spec, home),
            "no_fly": [],
            "ceiling_m": MAX_AGL_M,
            "reserve_pct": 0,
        },
    }
    agl = {"min_agl_m": MIN_AGL_FRACTION * _height_m(spec), "max_agl_m": MAX_AGL_M}
    found = []
    for flight in _flights(compiled):
        # fence and ceiling along the legs; then height above ground, both ends
        found += oracle.check(scenario, _samples(home, flight))
        found += oracle.check_route(flight, home, site["terrain"], agl)
    return found


def test_every_implemented_pattern_is_exported() -> None:
    assert len(PATTERNS) == 18
    exported = {p.name for p in (FIXTURES / "compiled").glob("*.json")}
    assert exported == {_file(p, s).name for p, s in CASES}


@pytest.mark.parametrize(("pattern", "site"), CASES, ids=[f"{p}-{s}" for p, s in CASES])
def test_oracle_accepts_compiled_route(pattern: str, site: str) -> None:
    compiled = json.loads(_file(pattern, site).read_text())
    assert compiled["pattern"] == pattern
    found = _violations(SPECS[pattern], SITES[site], compiled)
    assert found == [], f"{len(found)} violations, first: {found[:3]}"


@pytest.mark.parametrize(
    ("change", "code"),
    [
        ({"lat": 47.41}, "geofence"),
        ({"alt_rel_home_m": 200.0}, "ceiling"),
        ({"alt_rel_home_m": 3.0}, "terrain_clearance"),
    ],
)
def test_the_check_can_fail(change: dict[str, float], code: str) -> None:
    compiled = json.loads(_file("orbit", "hill").read_text())
    compiled["waypoints"][len(compiled["waypoints"]) // 2].update(change)
    found = _violations(SPECS["orbit"], SITES["hill"], compiled)
    assert code in {v["code"] for v in found}


def _narrow_hill(home: dict, east: float, north: float, high: float, sigma: float) -> dict:
    m = math.radians(6_371_008.8)
    lat0, lon0, dlat, dlon = home["lat"] - 0.002, home["lon"] - 0.003, 0.0001, 0.00015
    heights = []
    for r in range(101):
        for c in range(101):
            n = (lat0 + r * dlat - home["lat"]) * m
            e = (lon0 + c * dlon - home["lon"]) * m * math.cos(math.radians(home["lat"]))
            d2 = (e - east) ** 2 + (n - north) ** 2
            heights.append(round(400 + high * math.exp(-d2 / (2 * sigma**2)), 3))
    grid = {"kind": "grid", "lat0": lat0, "lon0": lon0, "dlat": dlat, "dlon": dlon}
    return grid | {"rows": 101, "cols": 101, "heights_m": heights}


# Hills where a home leg is below the minimum for only a few metres, just after
# the ground has risen past the take-off excuse (engine regression).
@pytest.mark.parametrize(
    ("pattern", "hill"),
    [
        ("line_follow", (-60, 60, 20, 25)),
        ("creeping_line", (150, 150, 50, 60)),
        ("poi_inspection", (0, 110, 20, 25)),
        ("spray_swath", (-60, 150, 50, 60)),
    ],
)
def test_oracle_accepts_route_past_a_short_low_stretch(pattern: str, hill: tuple) -> None:
    home = SITES["flat"]["home"]
    site = {"home": home, "terrain": _narrow_hill(home, *hill)}
    request = {"spec": SPECS[pattern], **site}
    compiled = json.loads(droneos_engine.compile_mission(json.dumps(request)))
    found = _violations(SPECS[pattern], site, compiled)
    assert found == [], f"{len(found)} violations, first: {found[:3]}"
