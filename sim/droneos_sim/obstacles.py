"""Oracle for building and surface (canopy) clearance.

Written from the documented rule, sharing no code with the engine:

* Route: home, waypoints, home; every leg straight in lat/lon with linear
  altitude. Home is at altitude 0 above the bare-earth terrain at home. No
  waypoints means nothing is flown.
* ``obstacle_clearance``: a building is its footprint, solid from
  ``base_m + height_m`` downwards; one violation per (leg, building) whose
  minimum 3D distance is under ``min_clearance_m``. No take-off excuse.
* ``surface_clearance``: one violation per leg that is less than
  ``min_clearance_m`` above the surface grid.
* Take-off excuse (surface only) on the leg leaving home: the leg climbs at
  least ``CLIMB_OUT_GRADIENT`` (altitude above home per metre of leg), and from
  home the height above the surface never shrinks, over surface no more than
  ``CLIMB_OUT_RISE_M`` above home ground, until it reaches the minimum. The leg
  returning home is the mirror image.

Buildings are solved by branch and bound (distance to a solid changes by at
most the distance moved). The surface is sampled every ``SURFACE_STEP_M`` plus
every grid line and the midpoints between.
"""

import math
from typing import Any

import numpy as np
import shapely

from . import geo
from .terrain import Terrain

CLIMB_OUT_GRADIENT = 0.05
CLIMB_OUT_RISE_M = 2.0
SURFACE_STEP_M = 0.25
DISTANCE_TOL_M = 0.01


def _prism_distance(a: np.ndarray, b: np.ndarray, poly: shapely.Geometry, top: float) -> float:
    """Minimum distance from segment ``a``-``b`` (x, y, z) to the solid, within the tolerance."""
    length = float(np.linalg.norm(b - a))
    edges = np.linspace(0.0, 1.0, 9)
    lo, hi = edges[:-1], edges[1:]
    best = math.inf
    while lo.size:
        mid = (lo + hi) / 2
        points = a + np.outer(mid, b - a)
        flat = shapely.distance(poly, shapely.points(points[:, 0], points[:, 1]))
        values = np.hypot(flat, np.maximum(points[:, 2] - top, 0.0))
        best = min(best, float(values.min()))
        half = length * (hi - lo) / 2
        keep = (values - half < best - DISTANCE_TOL_M) & (half > DISTANCE_TOL_M / 2)
        lo, mid, hi = lo[keep], mid[keep], hi[keep]
        lo, hi = np.concatenate([lo, mid]), np.concatenate([mid, hi])
    return best


def _fractions(a: dict, b: dict, length_m: float, grid: Terrain) -> list[float]:
    steps = max(1, math.ceil(length_m / SURFACE_STEP_M))
    marks = {i / steps for i in range(steps + 1)}
    rows, cols = grid.heights.shape
    for key, origin, spacing, count in (
        ("lat", grid.lat0, grid.dlat, rows),
        ("lon", grid.lon0, grid.dlon, cols),
    ):
        delta = b[key] - a[key]
        if delta:
            crossings = ((origin + i * spacing - a[key]) / delta for i in range(count))
            marks.update(f for f in crossings if 0 < f < 1)
    ordered = sorted(marks)
    mids = [(x + y) / 2 for x, y in zip(ordered, ordered[1:], strict=False)]
    return sorted(ordered + mids)


def _surface_breach(
    a: dict, b: dict, length_m: float, grid: Terrain, minimum: float, take_off: tuple | None
) -> float | None:
    """Lowest height above the surface if it breaks the rule; ``a`` is home on a take-off."""
    gaps, surface = [], []
    for f in _fractions(a, b, length_m, grid):
        lat, lon, z = (a[k] + (b[k] - a[k]) * f for k in ("lat", "lon", "z"))
        surface.append(grid.elevation(lat, lon))
        gaps.append(z - surface[-1])
    start = 0
    if take_off is not None:
        home_ground, climbs = take_off
        previous = gaps[0]
        while gaps[start] < minimum:
            open_ground = surface[start] - home_ground <= CLIMB_OUT_RISE_M + 1e-6
            if not (climbs and open_ground and gaps[start] >= previous - 1e-9):
                return min(gaps[start:])
            if start == len(gaps) - 1:
                break
            previous = gaps[start]
            start += 1
    lowest = min(gaps[start:])
    return lowest if lowest < minimum else None


def check(
    waypoints: list[dict[str, Any]],
    home: dict[str, float],
    terrain: dict[str, Any],
    buildings: list[dict[str, Any]],
    surface: dict[str, Any] | None,
    min_clearance_m: float,
) -> list[dict[str, Any]]:
    """Return ``{code, leg, measured[, building_id]}`` dicts for a planned route."""
    if not (math.isfinite(min_clearance_m) and min_clearance_m > 0):
        raise ValueError("min_clearance_m must be positive")
    prisms = []
    for b in buildings:
        if len(b["footprint"]) < 3:
            raise ValueError(f"building {b['id']}: bad footprint")
        poly = shapely.make_valid(geo.ring_polygon(b["footprint"], home))
        shapely.prepare(poly)
        prisms.append((b["id"], poly, b["base_m"] + b["height_m"]))
    grid = None if surface is None else Terrain.from_json(surface)
    home_ground = Terrain.from_json(terrain).elevation(home["lat"], home["lon"])
    if not waypoints:
        return []

    on_ground = {"lat": home["lat"], "lon": home["lon"], "z": home_ground}
    flown = [{"lat": w["lat"], "lon": w["lon"], "z": home_ground + w["alt_m"]} for w in waypoints]
    stops = [on_ground, *flown, on_ground]
    last = len(stops) - 2
    found: list[dict[str, Any]] = []
    for leg, (a, b) in enumerate(zip(stops, stops[1:], strict=False)):
        pa, pb = (np.array([*geo.to_xy(p["lat"], p["lon"], home), p["z"]]) for p in (a, b))
        track = shapely.LineString([pa[:2], pb[:2]])
        for ident, poly, top in prisms:
            # the horizontal distance is a lower bound on the 3D distance
            if shapely.distance(track, poly) >= min_clearance_m:
                continue
            d = _prism_distance(pa, pb, poly, top)
            if d < min_clearance_m:
                found.append(
                    {
                        "code": "obstacle_clearance",
                        "leg": leg,
                        "building_id": ident,
                        "measured": 0.0 if d < DISTANCE_TOL_M else d,
                    }
                )
        if grid is None:
            continue
        near, far = (b, a) if leg == last else (a, b)
        length_m = math.hypot(*(pb[:2] - pa[:2]))
        take_off = None
        if leg in (0, last):
            climbs = far["z"] - home_ground >= CLIMB_OUT_GRADIENT * length_m
            take_off = (home_ground, climbs)
        low = _surface_breach(near, far, length_m, grid, min_clearance_m, take_off)
        if low is not None:
            found.append({"code": "surface_clearance", "leg": leg, "measured": low})
    return found
