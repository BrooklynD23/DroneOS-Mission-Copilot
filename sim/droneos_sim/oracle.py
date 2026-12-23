"""Independent replay oracle.

Re-checks observed telemetry against the scenario constraints. Built from
PLAN-01 §2–3 and ``schemas/*.schema.json`` only — it shares no code or logic
with the TS validator, so a disagreement between them surfaces a real bug
instead of a shared mistake.

Checks run per telemetry sample while the aircraft is in MISSION or RTL:
geofence, ceiling, no_fly, battery.

With a terrain model and AGL limits it also checks height above the ground
(terrain_clearance, agl_ceiling), using its own sampler in ``terrain.py``.
``alt_m`` is relative to the ground at home.
"""

import argparse
import json
import math
import sys
from pathlib import Path
from typing import Any

from . import contract, geo
from .terrain import Terrain

ALT_TOL_M = 2.0  # calibration knob: real autopilots overshoot altitude setpoints
FENCE_TOL_M = 1.0  # calibration knob: real autopilots graze fences before reacting
FLIGHT_MODES = frozenset({"MISSION", "RTL"})
ROUTE_STEP_M = 1.0  # spacing of the points checked along each planned leg
# Take-off / landing rule, shared with the engine (see check_route).
CLIMB_OUT_GRADIENT = 0.05  # least altitude above home per metre from home
CLIMB_OUT_RISE_M = 2.0  # ground higher than this above home ground is rising terrain


def _agl_violations(
    home: dict[str, float],
    samples: list[dict[str, Any]],
    terrain: dict[str, Any],
    agl: dict[str, float],
    tol_m: float,
) -> list[dict[str, Any]]:
    ground = Terrain.from_json(terrain)
    home_elev_m = ground.elevation(home["lat"], home["lon"])
    violations: list[dict[str, Any]] = []
    for sample in samples:
        t_s = sample["t_s"]
        height_m = home_elev_m + sample["alt_m"] - ground.elevation(sample["lat"], sample["lon"])
        for code, limit, breached in (
            ("terrain_clearance", agl["min_agl_m"], height_m < agl["min_agl_m"] - tol_m),
            ("agl_ceiling", agl["max_agl_m"], height_m > agl["max_agl_m"] + tol_m),
        ):
            if breached:
                violations.append(
                    {
                        "code": code,
                        "t_s": t_s,
                        "measured": round(height_m, 3),
                        "limit": limit,
                        "detail": f"t={t_s}s: {height_m:.1f} m above ground, limit {limit} m",
                    }
                )
    return violations


def _leg_fractions(a: dict, b: dict, length_m: float, ground: Terrain) -> list[float]:
    """Where to sample a leg, as fractions of it in (0, 1].

    Every ``ROUTE_STEP_M``, plus each DEM grid line the leg crosses and the
    midpoints between samples, so a narrow obstacle is not stepped over.
    """
    steps = max(1, math.ceil(length_m / ROUTE_STEP_M))
    fractions = {i / steps for i in range(steps + 1)}
    rows, cols = ground.heights.shape
    for key, origin, spacing, count in (
        ("lat", ground.lat0, ground.dlat, rows),
        ("lon", ground.lon0, ground.dlon, cols),
    ):
        delta = b[key] - a[key]
        if delta:
            crossings = ((origin + i * spacing - a[key]) / delta for i in range(count))
            fractions.update(f for f in crossings if 0 < f < 1)
    ordered = sorted(fractions)
    midpoints = [(lo + hi) / 2 for lo, hi in zip(ordered, ordered[1:], strict=False)]
    return sorted(ordered[1:] + midpoints)


def _takeoff_points(points: list[tuple[float, float, float]], min_agl_m: float) -> int:
    """How many points of a home leg, counted from home, are the take-off climb.

    ``points`` holds (height above ground, altitude above home, metres from home)
    and ends at a waypoint, which is never counted. A point counts while it is
    below the minimum, not underground, not sinking towards the ground, climbing
    at least ``CLIMB_OUT_GRADIENT`` from home, and over ground no more than
    ``CLIMB_OUT_RISE_M`` above home ground.
    """
    previous = 0.0
    for count, (height, alt, dist) in enumerate(points[:-1]):
        climbing = previous - 1e-9 <= height < min_agl_m and alt >= CLIMB_OUT_GRADIENT * dist
        if not (climbing and alt - height <= CLIMB_OUT_RISE_M):
            return count
        previous = height
    return len(points) - 1


def check_route(
    waypoints: list[dict[str, Any]],
    home: dict[str, float],
    terrain: dict[str, Any],
    agl: dict[str, float],
) -> list[dict[str, Any]]:
    """AGL checks on a planned route, including the ground between waypoints.

    The route starts and ends on the ground at ``home``, which the caller does not
    pass as a waypoint. Each leg is sampled by
    ``_leg_fractions`` with straight-line altitude. Only the take-off climb and
    the final let-down may be
    below ``min_agl_m``, and only on the legs from and to home, under the rule in
    ``_takeoff_points`` (mirrored for the let-down). No autopilot tolerance
    applies: this is the plan, not flown
    telemetry. In the result ``t_s`` is the index of the checked point, not a
    time.
    """
    if not waypoints:
        return []
    on_ground = {"lat": home["lat"], "lon": home["lon"], "alt_m": 0.0}
    stops = [on_ground, *waypoints, on_ground]
    ground = Terrain.from_json(terrain)
    points = [(home["lat"], home["lon"], 0.0)]
    along_m = [0.0]  # distance of each point from the start of its leg
    waypoint_at: list[int] = []
    leg_lengths: list[float] = []
    for a, b in zip(stops, stops[1:], strict=False):
        start = geo.point_xy(a["lat"], a["lon"], home)
        length_m = start.distance(geo.point_xy(b["lat"], b["lon"], home))
        for f in _leg_fractions(a, b, length_m, ground):
            points.append(tuple(a[k] + (b[k] - a[k]) * f for k in ("lat", "lon", "alt_m")))
            along_m.append(length_m * f)
        waypoint_at.append(len(points) - 1)
        leg_lengths.append(length_m)
    first, last = waypoint_at[0], waypoint_at[-2]  # the final stop is home

    home_elev_m = ground.elevation(home["lat"], home["lon"])
    heights = [home_elev_m + alt - ground.elevation(lat, lon) for lat, lon, alt in points]
    out = [(heights[i], points[i][2], along_m[i]) for i in range(first + 1)]
    back = [
        (heights[i], points[i][2], leg_lengths[-1] - along_m[i])
        for i in range(len(points) - 1, last, -1)
    ]
    back.append((heights[last], points[last][2], leg_lengths[-1]))
    takeoff = _takeoff_points(out, agl["min_agl_m"])
    landing = _takeoff_points(back, agl["min_agl_m"])
    excused = set(range(takeoff)) | set(range(len(points) - landing, len(points)))

    samples = [
        {"t_s": i, "lat": lat, "lon": lon, "alt_m": alt} for i, (lat, lon, alt) in enumerate(points)
    ]
    return [
        v
        for v in _agl_violations(home, samples, terrain, agl, tol_m=0.0)
        if not (v["code"] == "terrain_clearance" and v["t_s"] in excused)
    ]


def check(
    scenario: dict[str, Any],
    samples: list[dict[str, Any]],
    *,
    terrain: dict[str, Any] | None = None,
    agl: dict[str, float] | None = None,
) -> list[dict[str, Any]]:
    """Return violation dicts for telemetry taken during MISSION/RTL.

    ``terrain`` (engine ``Terrain`` JSON) and ``agl`` (``min_agl_m``, ``max_agl_m``)
    switch on the height-above-ground checks and must be given together.
    """
    if (terrain is None) != (agl is None):
        raise ValueError("terrain and agl must be given together")
    home = scenario["home"]
    constraints = scenario["constraints"]
    ceiling_m = constraints["ceiling_m"]
    reserve_pct = constraints["reserve_pct"]
    fence = geo.ring_polygon(constraints["geofence"], home)
    zones = [(z["id"], geo.ring_polygon(z["ring"], home)) for z in constraints["no_fly"]]

    violations: list[dict[str, Any]] = []
    for sample in samples:
        if sample["mode"] not in FLIGHT_MODES:
            continue
        t_s = sample["t_s"]
        point = geo.point_xy(sample["lat"], sample["lon"], home)

        outside_m = fence.distance(point)
        if outside_m > FENCE_TOL_M:
            violations.append(
                {
                    "code": "geofence",
                    "t_s": t_s,
                    "measured": round(outside_m, 3),
                    "detail": f"t={t_s}s: {outside_m:.1f} m outside the geofence",
                }
            )

        alt_m = sample["alt_m"]
        if alt_m > ceiling_m + ALT_TOL_M:
            violations.append(
                {
                    "code": "ceiling",
                    "t_s": t_s,
                    "measured": alt_m,
                    "limit": ceiling_m,
                    "detail": (
                        f"t={t_s}s: alt {alt_m} m exceeds ceiling {ceiling_m} m "
                        f"by {alt_m - ceiling_m:.1f} m"
                    ),
                }
            )

        for zone_id, zone in zones:
            # Boundary grazes up to FENCE_TOL_M deep are tolerance, not violations.
            if zone.covers(point):
                depth_m = zone.exterior.distance(point)
                if depth_m > FENCE_TOL_M:
                    violations.append(
                        {
                            "code": "no_fly",
                            "zone_id": zone_id,
                            "t_s": t_s,
                            "measured": round(depth_m, 3),
                            "detail": f"t={t_s}s: {depth_m:.1f} m inside no-fly zone '{zone_id}'",
                        }
                    )

        battery_pct = sample["battery_pct"]
        if battery_pct < reserve_pct:
            violations.append(
                {
                    "code": "battery",
                    "t_s": t_s,
                    "measured": battery_pct,
                    "limit": reserve_pct,
                    "detail": (
                        f"t={t_s}s: battery {battery_pct}% below "
                        f"reserve {reserve_pct}% while airborne"
                    ),
                }
            )

    if terrain is not None:
        flown = [s for s in samples if s["mode"] in FLIGHT_MODES]
        violations += _agl_violations(home, flown, terrain, agl, tol_m=ALT_TOL_M)

    return violations


def _read_replay(
    replay_dir: Path,
) -> tuple[dict[str, Any], dict[str, Any], list[dict[str, Any]]]:
    """Read and schema-validate manifest.json, mission.json and telemetry.jsonl."""
    manifest = json.loads((replay_dir / "manifest.json").read_text(encoding="utf-8"))
    contract.validate("replay-manifest", manifest)
    mission = json.loads((replay_dir / "mission.json").read_text(encoding="utf-8"))
    contract.validate("mission", mission)

    samples: list[dict[str, Any]] = []
    telemetry_path = replay_dir / "telemetry.jsonl"
    for line_no, line in enumerate(telemetry_path.read_text(encoding="utf-8").splitlines(), 1):
        if not line.strip():
            continue
        try:
            sample = json.loads(line)
            contract.validate("telemetry-sample", sample)
        except ValueError as e:
            raise ValueError(f"{telemetry_path.name} line {line_no}: {e}") from e
        samples.append(sample)
    return manifest, mission, samples


def main(argv: list[str] | None = None) -> int:
    """CLI entry point: validate a replay folder against a scenario and the schemas."""
    parser = argparse.ArgumentParser(
        prog="droneos_sim.oracle",
        description="Validate a replay folder (manifest, mission, telemetry) and "
        "re-check every MISSION/RTL sample against the scenario constraints.",
    )
    parser.add_argument(
        "replay_dir", type=Path, help="folder with manifest/mission/telemetry.jsonl"
    )
    parser.add_argument("scenario", type=Path, help="path to the scenario JSON file")
    args = parser.parse_args(argv)

    try:
        scenario = json.loads(args.scenario.read_text(encoding="utf-8"))
        contract.validate("scenario", scenario)
        _, _, samples = _read_replay(args.replay_dir)
    except (OSError, ValueError) as e:
        # Fail closed: unreadable files, bad JSON and schema errors are all exit 1.
        print(json.dumps({"ok": False, "violations": [], "error": str(e)}))
        return 1

    violations = check(scenario, samples)
    print(json.dumps({"ok": not violations, "violations": violations}))
    return 0 if not violations else 1


if __name__ == "__main__":
    sys.exit(main())
