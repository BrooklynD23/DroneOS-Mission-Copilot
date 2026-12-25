"""WAVE-24 T24.2: hand-worked scores and the paired comparison. Simulation only."""

import json
from pathlib import Path

import numpy as np
import pytest

from droneos_sim import score

ITEM = {"item": "pack", "colour": "red", "lat": 47.0, "lon": 8.0}
# about 11 m and 111 m north of the item
NEAR, FAR = {"lat": 47.0001, "lon": 8.0}, {"lat": 47.001, "lon": 8.0}


def alert(t_s: float, at: dict, correct: bool, drone: int = 0) -> dict:
    return {
        "t_s": t_s,
        "item": "pack",
        "colour": "red",
        **at,
        "correct": correct,
        "reviewed_at_s": t_s + 30,
        "drone": drone,
    }


def tracks(n: int = 2, **change) -> dict:
    home = {"lat": 47.0, "lon": 8.0}
    return {
        "scenario_id": "s",
        "seed": 1,
        "arm": "team",
        "drones": [{"id": f"d{i + 1}", "home": home, "battery_wh": 77} for i in range(n)],
        "tracks": [[] for _ in range(n)],
        "end": ["home"] * n,
        "breaches": 0,
        "battery_pct_left": [60.0] * n,
        "simulated": True,
    } | change


def scored(alerts: list, cells: list | None = None, **change) -> dict:
    cells = cells or [{1, 2, 3}, {3, 4}]

    def inside(a: dict) -> bool:
        return a["lat"] < 47.0005

    return score.score_run(tracks(**change), [ITEM], alerts, cells, 400, 20.0, 900.0, inside)


def test_a_hand_worked_run() -> None:
    s = scored(
        [
            alert(100, NEAR, correct=True, drone=1),
            alert(50, FAR, correct=False),
            alert(60, FAR, correct=False),
            alert(70, NEAR, correct=False),  # wrong, but near: not a false alert
        ]
    )
    assert s["found"] is True
    assert s["time_to_first_correct_clue_s"] == 130  # 100 and 30 s of review
    assert s["area_covered"] == 4 / 400  # cells 1 to 4, the shared one once
    assert s["false_alerts"] == 2
    assert s["near_wrong_alerts"] == 1
    # both false alerts lie outside the area here: counted, but not per km2
    assert s["false_alerts_outside_area"] == 2
    assert s["false_alerts_per_km2"] == 0
    assert s["false_alerts_per_km2_all_alerts"] == pytest.approx(2 / (4 * 100 / 1e6))
    assert s["returned_safely"] is True
    first, second = s["drones"]
    assert (first["found"], first["time_to_first_correct_clue_s"]) == (False, 900)
    assert (second["found"], second["time_to_first_correct_clue_s"]) == (True, 130)
    assert (first["area_covered"], second["area_covered"]) == (3 / 400, 2 / 400)
    assert (first["false_alerts"], second["false_alerts"]) == (2, 0)


def test_no_clue_found_counts_as_the_time_limit() -> None:
    # none correct, and one correct too late to be confirmed inside the limit
    for alerts in ([alert(50, FAR, correct=False)], [alert(880, NEAR, correct=True)], []):
        s = scored(alerts)
        assert s["found"] is False
        assert s["time_to_first_correct_clue_s"] == 900


@pytest.mark.parametrize(
    ("change", "safe"),
    [
        ({}, [True, True]),
        ({"end": ["home", "site"]}, [True, True]),
        ({"end": ["home", "elsewhere"]}, [True, False]),
        ({"end": ["airborne", "home"]}, [False, True]),
        # the tracks count breaches per run, so one breach marks every drone
        ({"breaches": 1}, [False, False]),
        ({"battery_pct_left": [20.0, 19.9]}, [True, False]),
    ],
)
def test_returned_safely_uses_the_real_end(change: dict, safe: list) -> None:
    s = scored([], **change)
    assert [d["returned_safely"] for d in s["drones"]] == safe
    assert s["returned_safely"] is all(safe)


WIND = {"mean_mps": [0, 0, 0], "gust_sigma_mps": 1, "gust_tau_s": 5}
SETTINGS = {"finder": "standout"}


def drone(k: int, t_s: float, **change) -> dict:
    return {
        "id": f"d{k + 1}",
        "found": k == 0 and t_s < 900,
        "time_to_first_correct_clue_s": t_s if k == 0 else 900,
        "area_covered": 0.2,
        "false_alerts": 3,
        "false_alerts_per_km2": 100.0,
        "returned_safely": True,
        "first_flying_t_s": 1 + 10 * k,
        "last_flying_t_s": 200,
        "picture_height_m": 25 + 8 * k,
    } | change


def run(seed: int, arm: str, t_s: float, items: list | None = None, **change) -> dict:
    n = 4 if arm == "team" else 1
    shared = {
        "scenario_id": "s",
        "seed": seed,
        "arm": arm,
        "n_drones": n,
        "time_limit_s": 900,
        "found": t_s < 900,
        "time_to_first_correct_clue_s": t_s,
        "area_covered": 0.8,
        "false_alerts": 10,
        "false_alerts_outside_area": 2,
        "false_alerts_per_km2": 100.0,
        "false_alerts_per_km2_all_alerts": 125.0,
        "near_wrong_alerts": 0,
        "returned_safely": True,
        "settings_sha256": score.settings_sha256(SETTINGS),
        "wind": WIND,
        "preflight_refused": [],
        "drones": [drone(k, t_s) for k in range(n)],
    }
    return {
        "tracks_sha256": "0" * 64,
        "items": items or [ITEM],
        "pictures": 5,
        "alerts": [],
        "cells_seen": 320,
        "cells_total": 400,
        "score": shared | change,
    }


def pairs(n: int, team_s: float, one_s: float) -> list[dict]:
    return [
        r
        for seed in range(n)
        for r in (run(seed, "team", team_s + seed % 3), run(seed, "one_drone", one_s + seed % 5))
    ]


def test_a_team_that_loses_is_reported_as_losing() -> None:
    result = score.compare(pairs(30, 400, 200), min_seeds=30)
    time = result["total"]["time_to_first_correct_clue_s"]
    assert time["verdict"] == "team worse"
    low, high = time["difference_95"]
    assert 0 < low <= time["difference"] <= high
    assert time["team"]["mean"] == pytest.approx(401)
    assert time["one_drone"]["mean"] == pytest.approx(202)
    # per drone, four drones cost four times the drone-seconds
    per = result["per_drone"]["drone_seconds_to_first_correct_clue"]
    assert per["team"]["mean"] == pytest.approx(4 * 401)
    assert per["verdict"] == "team worse"
    # and per drone the same coverage is a quarter
    share = result["per_drone"]["area_covered"]
    assert (share["team"]["mean"], share["one_drone"]["mean"]) == pytest.approx((0.2, 0.8))
    for name in ("area_covered", "false_alerts", "found_share"):
        assert result["per_drone"][name]["verdict"] is None
        assert result["per_drone"][name]["no_verdict_because"]
    assert result["per_drone"]["found_share"]["team"]["mean"] == 0.25
    assert result["per_drone"]["false_alerts_per_km2"]["team"]["mean"] == 100
    assert result["total"]["area_covered"]["verdict"] == "no difference in these runs"


def test_a_difference_inside_the_noise_is_not_called() -> None:
    runs = [
        r
        for seed in range(30)
        for r in (run(seed, "team", 200 + 100 * (seed % 2)), run(seed, "one_drone", 250))
    ]
    result = score.compare(runs, min_seeds=30)
    assert result["total"]["time_to_first_correct_clue_s"]["verdict"] == "too uncertain to call"
    # 30 of 30 is not certainty: the interval of a share stays open
    low, high = result["total"]["found_share"]["team"]["interval_95"]
    assert 0.85 < low < 0.95 and high == 1.0


def test_fewer_than_30_pairs_is_too_few() -> None:
    result = score.compare(pairs(29, 100, 200), min_seeds=30)
    assert result["verdict"] == "too few runs"
    assert result["pairs"] == 29
    assert "total" not in result


def test_pairs_that_do_not_match_are_refused() -> None:
    other = [ITEM | {"colour": "blue"}]
    with pytest.raises(ValueError, match="different items"):
        score.compare([run(0, "team", 1), run(0, "one_drone", 1, other)], min_seeds=1)
    with pytest.raises(ValueError, match="no partner"):
        score.compare([run(0, "team", 1)], min_seeds=1)
    with pytest.raises(ValueError, match="twice"):
        score.compare([run(0, "team", 1)] * 2, min_seeds=1)
    with pytest.raises(ValueError, match="time_limit_s"):
        score.compare([run(0, "team", 1), run(0, "one_drone", 1, time_limit_s=600)], min_seeds=1)


def test_pairs_are_made_by_seed_whatever_the_order() -> None:
    runs = []
    for seed in range(30):
        items = [ITEM | {"lat": 47 + seed / 1e4}]
        base = 100 + 20 * seed
        runs += [run(seed, "team", base - 10, items), run(seed, "one_drone", base, items)]
    order = np.random.default_rng(1).permutation(len(runs))
    time = score.compare([runs[i] for i in order], min_seeds=30)["total"][
        "time_to_first_correct_clue_s"
    ]
    assert time["difference"] == -10
    assert time["difference_95"] == [-10, -10]


def test_one_unsafe_drone_counts_as_one_in_four_per_drone() -> None:
    runs = []
    for seed in range(30):
        team = run(seed, "team", 100, returned_safely=False)
        team["score"]["drones"][2]["returned_safely"] = False
        runs += [team, run(seed, "one_drone", 200)]
    result = score.compare(runs, min_seeds=30)
    assert result["per_drone"]["returned_safely_share"]["team"]["mean"] == 0.75
    assert result["total"]["returned_safely_share"]["team"]["mean"] == 0


def test_runs_of_other_settings_or_other_wind_are_refused() -> None:
    good = [run(0, "team", 1), run(0, "one_drone", 1)]
    windy = WIND | {"mean_mps": [6, 0, 0]}
    for change, why in (
        ({"settings_sha256": "1" * 64}, "settings"),
        ({"settings_sha256": None}, "settings"),
        ({"wind": windy}, "wind"),
        ({"wind": None}, "wind"),
    ):
        with pytest.raises(ValueError, match=why):
            score.compare([good[0], run(0, "one_drone", 1, **change)], min_seeds=1)
    # calm pairs and windy pairs are not one experiment either
    other = [run(1, "team", 1, wind=windy), run(1, "one_drone", 1, wind=windy)]
    with pytest.raises(ValueError, match="wind"):
        score.compare(good + other, min_seeds=1)


def test_a_pair_without_seen_ground_is_left_out_of_the_rate() -> None:
    runs = pairs(31, 100, 200)
    runs[1]["score"]["false_alerts_per_km2"] = None  # seed 0, one drone
    runs[1]["score"]["false_alerts_per_km2_all_alerts"] = None
    result = score.compare(runs, min_seeds=30)
    rate = result["total"]["false_alerts_per_km2"]
    assert (rate["pairs"], rate["seeds_left_out"]) == (30, [0])
    # the earlier figure is kept as it was first worked out: no ground counted as 0
    earlier = result["false_alert_counts"]["superseded_false_alerts_per_km2_all_alerts"]
    assert earlier["one_drone"] == pytest.approx(125 * 30 / 31)


def test_the_caveats_are_computed_from_the_runs() -> None:
    runs = pairs(30, 100, 200)
    team, one = runs[0]["score"], runs[1]["score"]
    team["preflight_refused"] = ["d2"]
    team["drones"][1] |= {"first_flying_t_s": None, "last_flying_t_s": None}
    one["preflight_refused"] = ["d1"]
    # in seed 1 the first clue is the third drone's
    third = runs[2]["score"]["drones"]
    third[0] |= {"found": False, "time_to_first_correct_clue_s": 900}
    third[2] |= {
        "found": True,
        "time_to_first_correct_clue_s": runs[2]["score"]["time_to_first_correct_clue_s"],
    }
    runs[0]["alerts"] = [{"t_s": t} for t in (0, 3, 6, 60)]
    c = score.compare(runs, min_seeds=30)["caveats"]
    assert c["first_clue_by_drone"]["runs"] == {"d1": 29, "d3": 1}
    assert c["grounded_by_preflight"]["team"]["by_seed"] == {"0": ["d2"]}
    assert c["grounded_by_preflight"]["one_drone"]["launches_refused"] == 1
    assert c["heights"]["team_m"] == {"d1": 25, "d2": 33, "d3": 41, "d4": 49}
    assert c["heights"]["one_drone_m"] == {"d1": 25}
    assert c["reviewer_load"]["team"]["most_waiting_at_once"] == 3
    assert c["median_time_to_first_correct_clue_s"]["one_drone"] == pytest.approx(202)
    assert c["wind"] == WIND
    text = json.dumps(c)
    for word in ("GNSS", "colour only", "25 m", "drone-seconds"):
        assert word in text


def test_the_sensitivity_block_says_it_was_made_afterwards() -> None:
    runs = pairs(30, 100, 200)
    miss = runs[1]["score"]  # seed 0, one drone: no clue, flight over at 200 s
    miss |= {"found": False, "time_to_first_correct_clue_s": 900}
    runs[3]["score"]["preflight_refused"] = ["d1"]  # seed 1
    result = score.compare(runs, min_seeds=30)
    s = result["sensitivity"]
    assert "after" in s["made"]
    at_end = s["misses_at_lone_flight_end"]
    assert (
        at_end["total"]["time_to_first_correct_clue_s"]["one_drone"]["mean"]
        < (result["total"]["time_to_first_correct_clue_s"]["one_drone"]["mean"])
    )
    assert s["without_grounded_launches"]["pairs"] == 29
    assert s["without_grounded_launches"]["seeds_left_out"] == [1]
    assert s["medians"]["difference_95"][0] < 0


def write(folder: Path, runs: list, settings: dict | None = SETTINGS) -> None:
    for r in runs:
        name = f"s-{r['score']['seed']}-{r['score']['arm']}.json"
        (folder / name).write_text(json.dumps(r))
    if settings is not None:
        (folder / "settings.json").write_text(json.dumps(settings))


def test_the_command_writes_the_result_with_its_label(tmp_path: Path) -> None:
    write(tmp_path, pairs(30, 100, 200))
    out = tmp_path / "out" / "search.json"
    assert score.main([str(tmp_path), "--min-seeds", "30", "--out", str(out)]) == 0
    result = json.loads(out.read_text())
    assert result["label"].startswith("SIMULATION ONLY")
    assert result["settings"] == SETTINGS
    assert any("reviewer" in a and "assum" in a for a in result["assumptions"])


def test_too_few_runs_leave_the_old_result_alone(tmp_path: Path, capsys) -> None:
    write(tmp_path, pairs(29, 100, 200))
    out = tmp_path / "search.out"
    out.write_text("the published result")
    assert score.main([str(tmp_path), "--out", str(out)]) == 1
    assert out.read_text() == "the published result"
    assert "too few runs" in capsys.readouterr().out
    empty = tmp_path / "empty"
    empty.mkdir()
    write(empty, [])
    assert score.main([str(empty), "--out", str(out)]) == 1
    assert out.read_text() == "the published result"


def test_a_folder_without_its_settings_is_refused(tmp_path: Path) -> None:
    write(tmp_path, pairs(30, 100, 200), settings=None)
    out = tmp_path / "out.json"
    with pytest.raises(ValueError, match="settings"):
        score.main([str(tmp_path), "--out", str(out)])
    write(tmp_path, [], settings={"finder": "another"})
    with pytest.raises(ValueError, match="settings"):
        score.main([str(tmp_path), "--out", str(out)])
    assert not out.exists()
