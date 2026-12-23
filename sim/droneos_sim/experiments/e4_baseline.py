"""E4 baseline runs: CBBA-lite on the training and held-out fault schedules.

TIER A SIM. Simulation results, not measurements on any hardware. The set is
small on purpose (docs/EXP-04-swarm-dropout.md, a draft that is not
preregistered); the same command reproduces it byte for byte.

    python -m droneos_sim.experiments.e4_baseline --out public/experiments/e4/baseline

Every value below is an assumption chosen for the draft, not a source.
"""

import argparse
import hashlib
import json
from pathlib import Path
from typing import Any

import droneos_swarm

from droneos_sim.geo import M_PER_DEG_LAT

LABEL = "TIER A SIM"
HOME_LAT, HOME_LON = 47.397742, 8.545594
M_PER_DEG_LON = 75_270.0
REPLICATES = 3
# start layouts: (east_m, north_m) of each drone
LAYOUTS = {
    "line": [(-18, 0), (-6, 0), (6, 0), (18, 0)],
    "box": [(-10, -10), (10, -10), (-10, 10), (10, 10)],
}
# id, held out, [(t_s, group, kind, params)], all on drone d2
SCHEDULES = [
    ("motor_out", False, [(15, "actuator", "motor_out", {"motor": 0})]),
    ("sag_3x", False, [(10, "power", "faster_sag", {"power_scale": 3.0, "voltage_drop_v": 1.0})]),
    ("link_loss", False, [(20, "comms", "link_loss", {})]),
    ("camera", True, [(20, "sensor", "camera", {})]),
    ("spoof_ramp", True, [(30, "gnss", "spoofing", {"offset_e_m": 60.0, "ramp_s": 30.0})]),
    ("payload_shift", True, [(20, "actuator", "payload_shift", {"accel_e_mps2": 1.0})]),
    (
        "d2d_and_motor",
        True,
        [(5, "comms", "d2d_loss", {}), (25, "actuator", "motor_out", {"motor": 1})],
    ),
]


def _ll(east_m: float, north_m: float) -> dict[str, float]:
    return {
        "lat": round(HOME_LAT + north_m / M_PER_DEG_LAT, 8),
        "lon": round(HOME_LON + east_m / M_PER_DEG_LON, 8),
    }


def scenario(layout: str) -> dict[str, Any]:
    """One INTERFACE-01 §5 SwarmScenario: flat ground, four quads, a search square."""
    homes = [_ll(*p) for p in LAYOUTS[layout]]
    return {
        "id": "e4-square-n4",
        "version": "1",
        "synthetic": {"seed": 0, "size_m": 600, "relief_m": 0},
        "drones": [
            {"id": f"d{i + 1}", "airframe": "quad", "battery_wh": 77, "home": home}
            for i, home in enumerate(homes)
        ],
        "objective": {
            "pattern": "expanding_square",
            "spec": {
                "pattern": "expanding_square",
                "speed_mps": 8,
                "altitude": {"mode": "agl", "value_m": 40},
                "datum": _ll(0, 100),
                "track_spacing_m": 40,
                "legs": 12,
            },
        },
        "comms": {
            "model": "gilbert_elliott",
            "p_gb": 0.02,
            "p_bg": 0.3,
            "loss_good": 0.01,
            "loss_bad": 0.9,
            "latency_ms": 80,
            "range_m": 2000,
        },
        "envelope": {
            "hard_fence": [_ll(-300, -150), _ll(300, -150), _ll(300, 350), _ll(-300, 350)],
            "no_fly": [],
            "agl_band_m": [10, 120],
            "battery_floor": {"mode": "dynamic_rth", "margin_pct": 20},
            "t_link_max_s": 60,
            "sigma_max_m": 10,
            "landing_sites": homes,
            "allowed": [
                "continue",
                "continue_degraded",
                "skip_segment",
                "hold_for_link",
                "rth",
                "land_site",
                "land_now",
            ],
            "objective_priority": [],
        },
        "obs_spec": {
            "fields": list(droneos_swarm.OBS_FIELDS),
            "length": len(droneos_swarm.OBS_FIELDS),
        },
        "action_spec": {"kind": "waypoint_proposal", "length": droneos_swarm.ACTION_LENGTH},
        "budget": {"t_max_s": 600},
    }


def schedules() -> list[dict[str, Any]]:
    return [
        {
            "id": name,
            "held_out": held_out,
            "events": [
                {
                    "t_s": t_s,
                    "drone_id": "d2",
                    "group": group,
                    "kind": kind,
                    "params": params,
                    "duration_s": None,
                }
                for t_s, group, kind, params in events
            ],
        }
        for name, held_out, events in SCHEDULES
    ]


def seed_of(scenario_id: str, schedule_id: str, layout_id: str, replicate: int) -> int:
    """INTERFACE-01 §5 seeds; 48 bits so that JSON and JavaScript keep them exact."""
    text = f"{scenario_id}|{schedule_id}|{layout_id}|{replicate}"
    return int.from_bytes(hashlib.sha256(text.encode()).digest()[:6], "big")


def _rounded(value: Any) -> Any:
    """Nine decimals, so that the last bits of another libm do not change the files."""
    if isinstance(value, float):
        return round(value, 9)
    if isinstance(value, dict):
        return {k: _rounded(v) for k, v in value.items()}
    if isinstance(value, list):
        return [_rounded(v) for v in value]
    return value


def _dump(value: Any, **kwargs: Any) -> str:
    return json.dumps(_rounded(value), sort_keys=True, allow_nan=False, **kwargs)


def run() -> tuple[list[dict[str, Any]], dict[str, Any]]:
    """RunRecords in a fixed order, and their summary."""
    records, episodes = [], []
    for schedule in schedules():
        for layout in LAYOUTS:
            s = scenario(layout)
            for replicate in range(REPLICATES):
                env = droneos_swarm.SwarmEnv(
                    s,
                    seed_of(s["id"], schedule["id"], layout, replicate),
                    faults=schedule,
                    recovery="cbba",
                    layout_id=layout,
                )
                env.reset()
                done, info = False, {}
                while not done:
                    _, _, done, info = env.step({})
                records.append(env.record())
                episodes.append(info)
    by_schedule = {}
    for schedule in schedules():
        of = [
            (r, e)
            for r, e in zip(records, episodes, strict=True)
            if r["schedule_id"] == schedule["id"]
        ]

        def mean(key: str, of: list = of) -> float:
            return sum(r[key] for r, _ in of) / len(of)

        by_schedule[schedule["id"]] = {
            "held_out": schedule["held_out"],
            "runs": len(of),
            "mean_P_pre": mean("P_pre"),
            "mean_P_dmg": mean("P_dmg"),
            "mean_P": mean("P"),
            "no_gain_over_floor": sum(r["P"] <= r["P_dmg"] for r, _ in of),
            "worse_than_floor": sum(r["P"] < r["P_dmg"] for r, _ in of),
            "records_with_breaches": sum(r["breaches"] > 0 for r, _ in of),
            "recovery_run_breaches": sum(e["breaches"] for _, e in of),
            "recovery_run_collisions": sum(e["collisions"] for _, e in of),
        }
    summary = {
        "label": LABEL,
        "note": "Simulation only; nothing here was measured on hardware.",
        "preregistered": False,
        "arm": "baseline",
        "engine_version": droneos_swarm.__version__,
        "interface_version": droneos_swarm.INTERFACE_VERSION,
        "runs": len(records),
        "records_with_breaches": sum(r["breaches"] > 0 for r in records),
        "schedules": by_schedule,
    }
    return records, summary


def main(argv: list[str] | None = None) -> None:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--out", type=Path, required=True)
    out = parser.parse_args(argv).out
    records, summary = run()
    out.mkdir(parents=True, exist_ok=True)
    layouts = [{"layout_id": name, "scenario": scenario(name)} for name in LAYOUTS]
    for name, text in (
        ("scenarios.json", _dump(layouts, indent=1) + "\n"),
        ("schedules.json", _dump(schedules(), indent=1) + "\n"),
        ("records.jsonl", "".join(_dump(r) + "\n" for r in records)),
        ("summary.json", _dump(summary, indent=1) + "\n"),
    ):
        (out / name).write_text(text, encoding="utf-8", newline="\n")
    print(_dump(summary, indent=1))


if __name__ == "__main__":
    main()
