"""WAVE-24: the search score, and a team against one drone over paired seeds.

SIMULATION ONLY. Pictures, items, reviewer and drones are all made up or simulated.

    python -m droneos_sim.score <dir of search-run files> --min-seeds 30 --out search.json
"""

import argparse
import hashlib
import json
import math
from collections.abc import Callable
from pathlib import Path

import numpy as np

from droneos_sim.geo import to_xy

LABEL = "SIMULATION ONLY. Made-up pictures and a simulated reviewer. Not a flight or search result."
# A confirmed alert this close to an item found it [assumption].
MATCH_M = 25.0
CELL_M = 10.0
# The simulated reviewer answers after this long [assumption].
REVIEW_S = 30.0
BOOTSTRAP = 10_000
ARMS = ("team", "one_drone")
ASSUMPTIONS = [
    "the reviewer is simulated: answers after 30 s, is always right and never queues (assumption)",
    "an alert within 25 m of an item is not a false alert (assumption)",
    "never found counts as the time limit",
    "pictures are drawn by code: each has its own made-up ground, flat and seen straight down",
    "overlapping pictures can raise the same false alert again; each one is counted",
]


def settings_sha256(settings: dict) -> str:
    """One stamp for one set of search settings."""
    return hashlib.sha256(json.dumps(settings, sort_keys=True).encode()).hexdigest()


def score_run(
    tracks: dict,
    items: list[dict],
    alerts: list[dict],
    cells: list[set],
    cells_total: int,
    floor_pct: float,
    limit_s: float,
    inside: Callable[[dict], bool],
) -> dict:
    """The score of one run. ``alerts`` carry their ``drone`` index, ``cells`` is one set
    per drone, ``inside`` says whether an alert's ground point is on the searched ground.

    False alerts are counted wherever they land. Per km2, only those on the searched ground
    count, so that they and the cells cover the same ground; with no ground seen there is no
    rate. ``false_alerts_per_km2_all_alerts`` is the earlier figure, with every alert."""

    def near(a: dict) -> bool:
        return any(math.hypot(*to_xy(a["lat"], a["lon"], i)) <= MATCH_M for i in items)

    def part(mine: list[dict], seen: set) -> dict:
        found = [a["reviewed_at_s"] for a in mine if a["correct"] and a["reviewed_at_s"] <= limit_s]
        false = [a for a in mine if not near(a)]
        outside = sum(not inside(a) for a in false)
        km2 = len(seen) * CELL_M**2 / 1e6
        return {
            "found": bool(found),
            "time_to_first_correct_clue_s": min(found, default=limit_s),
            "area_covered": len(seen) / cells_total,
            "false_alerts": len(false),
            "false_alerts_outside_area": outside,
            "false_alerts_per_km2": (len(false) - outside) / km2 if km2 else None,
            "false_alerts_per_km2_all_alerts": len(false) / km2 if km2 else None,
        }

    n = len(tracks["drones"])
    drones = [
        {"id": d["id"]}
        | part([a for a in alerts if a["drone"] == k], cells[k])
        | {
            # the tracks count breaches per run, so one breach marks every drone
            "returned_safely": tracks["end"][k] in ("home", "site")
            and tracks["breaches"] == 0
            and tracks["battery_pct_left"][k] >= floor_pct
        }
        for k, d in enumerate(tracks["drones"])
    ]
    return (
        {k: tracks[k] for k in ("scenario_id", "seed", "arm")}
        | {"n_drones": n, "time_limit_s": limit_s}
        | part(alerts, set().union(*cells))
        | {
            "near_wrong_alerts": sum(not a["correct"] and near(a) for a in alerts),
            "returned_safely": all(d["returned_safely"] for d in drones),
            "drones": drones,
        }
    )


def _bootstrap(values: np.ndarray) -> list[float]:
    """95% percentile interval of the mean, resampling runs."""
    rng = np.random.default_rng(24)
    means = values[rng.integers(len(values), size=(BOOTSTRAP, len(values)))].mean(axis=1)
    return [float(v) for v in np.percentile(means, [2.5, 97.5])]


def _wilson(values: np.ndarray) -> list[float]:
    """95% interval of a share of yes or no."""
    n, p, z = len(values), float(values.mean()), 1.959964
    mid = (p + z**2 / (2 * n)) / (1 + z**2 / n)
    half = z / (1 + z**2 / n) * math.sqrt(p * (1 - p) / n + z**2 / (4 * n**2))
    return [max(mid - half, 0.0), min(mid + half, 1.0)]


# name: (value of one run's score or None; +1 if more is better, -1 if less is, or the reason
# no verdict is given; interval of one side)
Metric = tuple[Callable[[dict], float | None], int | str, Callable[[np.ndarray], list[float]]]
_DIVIDED = "it is the team's total divided by its number of drones: arithmetic, not a finding"
_OWN_PART = (
    "each team drone searches only its part of the area, so its own share is not like for "
    "like with the lone drone's"
)


def _own(key: str) -> Callable[[dict], float | None]:
    """The mean over a run's drones of each drone's own value."""

    def value(s: dict) -> float | None:
        values = [float(d[key]) for d in s["drones"] if d[key] is not None]
        return float(np.mean(values)) if values else None

    return value


TOTAL: dict[str, Metric] = {
    "time_to_first_correct_clue_s": (
        lambda s: s["time_to_first_correct_clue_s"],
        -1,
        _bootstrap,
    ),
    "found_share": (lambda s: float(s["found"]), 1, _wilson),
    "area_covered": (lambda s: s["area_covered"], 1, _bootstrap),
    "false_alerts_per_km2": (lambda s: s["false_alerts_per_km2"], -1, _bootstrap),
    "returned_safely_share": (lambda s: float(s["returned_safely"]), 1, _wilson),
}
PER_DRONE: dict[str, Metric] = {
    "drone_seconds_to_first_correct_clue": (
        lambda s: s["time_to_first_correct_clue_s"] * s["n_drones"],
        -1,
        _bootstrap,
    ),
    "area_covered": (lambda s: s["area_covered"] / s["n_drones"], _DIVIDED, _bootstrap),
    "false_alerts": (lambda s: s["false_alerts"] / s["n_drones"], _DIVIDED, _bootstrap),
    "found_share": (_own("found"), _OWN_PART, _bootstrap),
    "false_alerts_per_km2": (_own("false_alerts_per_km2"), -1, _bootstrap),
    "returned_safely_share": (_own("returned_safely"), 1, _bootstrap),
}
GROUPS = {"total": TOTAL, "per_drone": PER_DRONE}

Pairs = list[tuple[dict, dict]]


def _against(pairs: Pairs, metric: Metric) -> dict:
    """Both arms over the same pairs: a pair with no value on one side is left out of both."""
    value, better, interval = metric
    values = [[value(run["score"]) for run in pair] for pair in pairs]
    used = [v for v in values if None not in v]
    left_out = [
        pair[0]["score"]["seed"] for pair, v in zip(pairs, values, strict=True) if None in v
    ]
    counted = {"pairs": len(used), "seeds_left_out": left_out}
    if not used:
        return counted | {"verdict": None, "no_verdict_because": "no pair has a value"}
    sides = {arm: np.array([v[k] for v in used], float) for k, arm in enumerate(ARMS)}
    diff = sides["team"] - sides["one_drone"]
    low, high = _bootstrap(diff)
    if isinstance(better, str):
        verdict = {"verdict": None, "no_verdict_because": better}
    elif not diff.any():
        verdict = {"verdict": "no difference in these runs"}
    elif low > 0 or high < 0:
        verdict = {"verdict": "team better" if (low > 0) == (better > 0) else "team worse"}
    else:
        verdict = {"verdict": "too uncertain to call"}
    return (
        {arm: {"mean": float(v.mean()), "interval_95": interval(v)} for arm, v in sides.items()}
        | {"difference": float(diff.mean()), "difference_95": [low, high]}
        | counted
        | verdict
    )


def _groups(pairs: Pairs, names: dict | None = None) -> dict:
    return {
        group: {
            name: _against(pairs, m)
            for name, m in metrics.items()
            if names is None or name in names[group]
        }
        for group, metrics in GROUPS.items()
    }


def _median(values: list[float]) -> float | None:
    return float(np.median(values)) if values else None


def _median_interval(values: np.ndarray) -> list[float]:
    rng = np.random.default_rng(24)
    medians = np.median(values[rng.integers(len(values), size=(BOOTSTRAP, len(values)))], axis=1)
    return [float(v) for v in np.percentile(medians, [2.5, 97.5])]


def _waiting(alerts: list[dict]) -> int:
    """Most alerts raised within one review delay of each other: waiting at once."""
    times = np.sort([a["t_s"] for a in alerts])
    if not len(times):
        return 0
    first = np.searchsorted(times, times - REVIEW_S, "right")
    return int((np.arange(len(times)) - first + 1).max())


def _caveats(pairs: Pairs) -> dict:
    """What a reader must know before the figures, computed from the runs."""
    runs = {arm: [pair[k] for pair in pairs] for k, arm in enumerate(ARMS)}
    ids = {arm: [d["id"] for d in of[0]["score"]["drones"]] for arm, of in runs.items()}

    def height(arm: str, k: int) -> float | None:
        values = [r["score"]["drones"][k]["picture_height_m"] for r in runs[arm]]
        return _median([v for v in values if v is not None])

    first: dict[str, int] = {}
    before_launch = 0
    for run in runs["team"]:
        s = run["score"]
        if not s["found"]:
            continue
        t = s["time_to_first_correct_clue_s"]
        who = "+".join(
            d["id"] for d in s["drones"] if d["found"] and d["time_to_first_correct_clue_s"] == t
        )
        first[who] = first.get(who, 0) + 1
        before_launch += any(
            d["first_flying_t_s"] is None or d["first_flying_t_s"] > t for d in s["drones"]
        )

    grounded, load = {}, {}
    for arm, of in runs.items():
        refused = {
            str(r["score"]["seed"]): r["score"]["preflight_refused"]
            for r in of
            if r["score"]["preflight_refused"]
        }
        grounded[arm] = {
            "by_seed": refused,
            "launches_refused": sum(len(v) for v in refused.values()),
            "drones_times_runs": len(of) * len(ids[arm]),
        }
        count = [len(r["alerts"]) for r in of]
        per_minute = []
        for r in of:
            end = max(d["last_flying_t_s"] or 0 for d in r["score"]["drones"])
            if end:
                per_minute.append(len(r["alerts"]) / end * 60)
        load[arm] = {
            "alerts_per_run_mean": float(np.mean(count)),
            "alerts_per_run_max": max(count),
            "alerts_per_flight_minute_mean": float(np.mean(per_minute)) if per_minute else None,
            "most_waiting_at_once": max(_waiting(r["alerts"]) for r in of),
        }
    return {
        "heights": {
            "note": "team drones search at different heights from the lone drone, so team size "
            "and height are mixed: no figure here separates them",
            "team_m": {d: height("team", k) for k, d in enumerate(ids["team"])},
            "one_drone_m": {d: height("one_drone", k) for k, d in enumerate(ids["one_drone"])},
        },
        "first_clue_by_drone": {
            "note": "which team drone gave the first confirmed clue, in runs with a clue",
            "runs": dict(sorted(first.items())),
        },
        "grounded_by_preflight": grounded
        | {
            "note": "the simulator's preflight check kept these drones on the ground; a "
            "grounded drone counts as returned safely"
        },
        "reviewer_load": load
        | {
            "note": f"the simulated reviewer answers each alert after {REVIEW_S:g} s however "
            "many are waiting (assumption)"
        },
        "drone_seconds": {
            "note": "drone-seconds are the number of drones times the time to the first clue, "
            "drones grounded or not yet launched included",
            "team_runs_with_a_drone_not_launched_at_the_first_clue": before_launch,
        },
        "median_time_to_first_correct_clue_s": {
            arm: _median([r["score"]["time_to_first_correct_clue_s"] for r in of])
            for arm, of in runs.items()
        },
        "wind": pairs[0][0]["score"]["wind"],
        "position": "alerts are placed from the drone's true position: there is no GNSS or "
        "attitude error",
        "finder": "the finder looks at colour only; it does not know what a thing is",
        "clue_rule": "a clue counts only if the alert is on the item itself; the "
        f"{MATCH_M:g} m radius only decides what is not counted as a false alert",
    }


def _false_alert_counts(pairs: Pairs) -> dict:
    counts, earlier = {}, {}
    for k, arm in enumerate(ARMS):
        scores = [pair[k]["score"] for pair in pairs]
        total = sum(s["false_alerts"] for s in scores)
        outside = sum(s["false_alerts_outside_area"] for s in scores)
        counts[arm] = {"all": total, "outside_area": outside, "inside_area": total - outside}
        # as first published: a run that saw no ground counted as 0
        earlier[arm] = float(np.mean([s["false_alerts_per_km2_all_alerts"] or 0 for s in scores]))
    return counts | {
        "note": "over all runs; the per km2 figures count only the alerts inside the searched area",
        "superseded_false_alerts_per_km2_all_alerts": earlier
        | {
            "why": "replaced after the results were seen. It was the first figure made: every "
            "false alert over the ground seen inside the searched area only, so "
            "numerator and denominator differed"
        },
    }


def _sensitivity(pairs: Pairs) -> dict:
    """Other ways to read the same runs, chosen after the results were seen."""
    times = np.array(
        [[r["score"]["time_to_first_correct_clue_s"] for r in pair] for pair in pairs], float
    )
    diff = times[:, 0] - times[:, 1]

    # a miss scored at the end of the lone drone's flight in that seed
    at_end, never_flew = [], []
    for pair in pairs:
        end = pair[1]["score"]["drones"][0]["last_flying_t_s"]
        if all(r["score"]["found"] for r in pair):
            at_end.append(pair)
        elif end is None:
            never_flew.append(pair[0]["score"]["seed"])
        else:
            at_end.append(
                tuple(
                    r
                    if r["score"]["found"]
                    else r | {"score": r["score"] | {"time_to_first_correct_clue_s": end}}
                    for r in pair
                )
            )
    timed = {
        "total": ("time_to_first_correct_clue_s",),
        "per_drone": ("drone_seconds_to_first_correct_clue",),
    }
    launched = [p for p in pairs if not any(r["score"]["preflight_refused"] for r in p)]
    kept = {p[0]["score"]["seed"] for p in launched}
    return {
        "made": "after the results were seen. Among the main figures, two things also changed "
        "after the results were seen: the false alerts per km2 rule (only alerts inside the "
        "search area count, and a pair with no ground seen is left out) and the per-drone "
        "readings (no verdict for a total divided by the number of drones, nor for the found "
        "share per drone). The other main figures keep the rules fixed before the first run",
        "medians": {
            "pairs": len(pairs),
            "rule": "median time to the first clue per arm, and the median of the paired "
            "differences (team minus one drone)",
            "team": float(np.median(times[:, 0])),
            "one_drone": float(np.median(times[:, 1])),
            "difference": float(np.median(diff)),
            "difference_95": _median_interval(diff),
        },
        "misses_at_lone_flight_end": {
            "rule": "a run with no clue is scored at the time the lone drone's flight ended in "
            "that seed, not at the time limit; a seed with a miss where the lone drone never "
            "flew is left out",
            "pairs": len(at_end),
            "seeds_left_out": never_flew,
        }
        | (_groups(at_end, timed) if at_end else {}),
        "without_grounded_launches": {
            "rule": "only pairs in which no drone was kept on the ground by preflight",
            "pairs": len(launched),
            "seeds_left_out": [
                p[0]["score"]["seed"] for p in pairs if p[0]["score"]["seed"] not in kept
            ],
        }
        | (_groups(launched) if launched else {}),
    }


def compare(runs: list[dict], min_seeds: int) -> dict:
    """Pair the runs by seed and compare the two arms."""
    stamps = {r["score"].get("settings_sha256") for r in runs}
    if runs and (None in stamps or len(stamps) != 1):
        raise ValueError("runs of different search settings, or without their stamp")
    by_seed: dict[int, dict[str, dict]] = {}
    for run in runs:
        arms = by_seed.setdefault(run["score"]["seed"], {})
        if run["score"]["arm"] in arms:
            raise ValueError(f"seed {run['score']['seed']}: one arm is there twice")
        arms[run["score"]["arm"]] = run
    pairs = []
    for seed, arms in sorted(by_seed.items()):
        if set(arms) != set(ARMS):
            raise ValueError(f"seed {seed}: a run has no partner")
        team, one = arms["team"], arms["one_drone"]
        if team["items"] != one["items"]:
            raise ValueError(f"seed {seed}: the pair has different items")
        for key in ("scenario_id", "time_limit_s", "wind"):
            if team["score"].get(key) != one["score"].get(key):
                raise ValueError(f"seed {seed}: the pair differs in {key}")
        pairs.append((team, one))
    winds = [pair[0]["score"].get("wind") for pair in pairs]
    if any(w is None or w != winds[0] for w in winds):
        raise ValueError("runs without their wind, or flown in different wind")
    result = {"label": LABEL, "pairs": len(pairs), "min_seeds": min_seeds}
    if len(pairs) < min_seeds or not pairs:
        return result | {"verdict": "too few runs"}
    return (
        result
        | {
            "scenario_id": pairs[0][0]["score"]["scenario_id"],
            "seeds": sorted(by_seed),
            "drones": {arm: pairs[0][k]["score"]["n_drones"] for k, arm in enumerate(ARMS)},
            "time_limit_s": pairs[0][0]["score"]["time_limit_s"],
            "intervals": "95%: percentile bootstrap over seeds, paired for the difference "
            f"(team minus one drone), {BOOTSTRAP} resamples; Wilson for a side's share",
            "caveats": _caveats(pairs),
            "assumptions": ASSUMPTIONS,
        }
        | _groups(pairs)
        | {
            "false_alert_counts": _false_alert_counts(pairs),
            "sensitivity": _sensitivity(pairs),
            "runs": [
                {k: v for k, v in run["score"].items() if k != "scenario_id"}
                | {"pictures": run["pictures"], "tracks_sha256": run["tracks_sha256"]}
                for pair in pairs
                for run in pair
            ],
        }
    )


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("dir", type=Path)
    parser.add_argument("--min-seeds", type=int, default=30)
    parser.add_argument("--out", type=Path, required=True)
    args = parser.parse_args(argv)
    stamped = args.dir / "settings.json"
    runs = [json.loads(p.read_text()) for p in sorted(args.dir.glob("*.json")) if p != stamped]
    result = compare(runs, args.min_seeds)
    if "total" not in result:
        # an earlier result is worth more than a note that there was none: write nothing
        print(f"{result['pairs']} pairs, {args.min_seeds} needed: too few runs; nothing written")
        return 1
    if not stamped.exists():
        raise ValueError("the runs' settings.json is missing")
    settings = json.loads(stamped.read_text())
    if settings_sha256(settings) != runs[0]["score"]["settings_sha256"]:
        raise ValueError("settings.json is not the settings the runs were made with")
    result["settings"] = settings
    args.out.parent.mkdir(parents=True, exist_ok=True)
    args.out.write_text(json.dumps(result, indent=1, sort_keys=True, allow_nan=False) + "\n")
    for group in GROUPS:
        for name, m in result[group].items():
            if "team" not in m:
                print(f"{group} {name}: {m['no_verdict_because']}")
                continue
            print(
                f"{group} {name}: team {m['team']['mean']:.4g} {_span(m['team']['interval_95'])}, "
                f"one drone {m['one_drone']['mean']:.4g} {_span(m['one_drone']['interval_95'])}, "
                f"difference {m['difference']:.4g} {_span(m['difference_95'])}, "
                f"{m['pairs']} pairs: {m['verdict'] or 'no verdict'}"
            )
    print(f"{result['pairs']} pairs. {LABEL}")
    return 0


def _span(interval: list[float]) -> str:
    return f"({interval[0]:.4g} to {interval[1]:.4g})"


if __name__ == "__main__":
    raise SystemExit(main())
