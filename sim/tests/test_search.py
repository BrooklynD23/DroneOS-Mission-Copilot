"""WAVE-24 T24.2: items, pictures, finder and reviewer joined to tracks. Simulation only."""

import hashlib
import json
import math
from pathlib import Path

import numpy as np
import pytest

from droneos_sim import score, search
from droneos_sim.clues import scene
from droneos_sim.geo import M_PER_DEG_LAT, to_xy
from droneos_sim.terrain import Terrain

FIXTURE = Path(__file__).parent / "fixtures" / "search" / "scenario.json"
HOME = {"lat": 47.0, "lon": 8.0}
FLAT = Terrain.from_json({"kind": "flat", "elev_m": 100.0})


def ll(e: float, n: float, home: dict = HOME) -> dict:
    """Metres east and north of ``home`` back to latitude and longitude."""
    east_m = M_PER_DEG_LAT * math.cos(math.radians(home["lat"]))
    return {"lat": home["lat"] + n / M_PER_DEG_LAT, "lon": home["lon"] + e / east_m}


def xy(p: dict) -> tuple[float, float]:
    return to_xy(p["lat"], p["lon"], HOME)


AREA = [ll(0, 0), ll(200, 0), ll(200, 200), ll(0, 200)]
SCENARIO = {
    "id": "hand",
    "objective": {"spec": {"area": AREA}},
    "envelope": {"agl_band_m": [5, 120], "battery_floor": {"margin_pct": 20}},
    "budget": {"t_max_s": 900},
}


def point(t: int, e: float, n: float, height: float = 25.0, flying: bool = True) -> dict:
    return {"t_s": float(t), **ll(e, n), "height_m": height, "flying": flying}


def tracks(*points: list, arm: str = "one_drone", seed: int = 4) -> dict:
    return {
        "scenario_id": "hand",
        "seed": seed,
        "arm": arm,
        "drones": [
            {"id": f"d{i + 1}", "home": ll(0, 0), "battery_wh": 77} for i in range(len(points))
        ],
        "tracks": list(points),
        "end": ["home"] * len(points),
        "breaches": 0,
        "battery_pct_left": [60.0] * len(points),
        "simulated": True,
    }


def sidecar(folder: Path, wind: list | None = None) -> None:
    """What ``search-tracks`` writes beside the runs."""
    runs = {
        p.name: {
            "sha256": hashlib.sha256(p.read_bytes()).hexdigest(),
            "wind": {"mean_mps": wind or [0, 0, 0], "gust_sigma_mps": 1, "gust_tau_s": 5},
            "refused": [],
        }
        for p in folder.glob("*.json")
    }
    (folder / "tracks-settings.json").write_text(json.dumps({"runs": runs}))


def nothing(rgb: np.ndarray, description: dict) -> list:
    return []


def test_items_come_from_the_seed_and_lie_apart_inside_the_area() -> None:
    _, size = search.area_of(SCENARIO)
    a = search.place_items(3, size)
    assert a == search.place_items(3, size)
    assert a != search.place_items(4, size)
    for seed in range(50):
        items = search.place_items(seed, size)
        assert len(items) == 3
        assert len({i["colour"] for i in items}) == 3
        for k, i in enumerate(items):
            assert 0 <= i["x_m"] <= 200 and 0 <= i["y_m"] <= 200
            assert i["item"] in scene.ITEMS
            for j in items[k + 1 :]:
                assert math.dist((i["x_m"], i["y_m"]), (j["x_m"], j["y_m"])) >= 30


def test_both_arms_of_a_seed_get_the_same_items() -> None:
    one = search.search_run(tracks([point(0, 0, 0)]), b"a", SCENARIO, FLAT, nothing)
    four = search.search_run(
        tracks(*[[point(0, 0, 0)]] * 4, arm="team"), b"b", SCENARIO, FLAT, nothing
    )
    assert one["items"] == four["items"]
    assert set(one["items"][0]) == {"item", "colour", "lat", "lon"}


def test_a_picture_every_3_s_only_flying_at_an_allowed_height() -> None:
    track = [point(t, 100, 100) for t in range(7)]  # pictures at 0, 3 and 6
    track[3]["flying"] = False
    track[6]["height_m"] = 3.0
    run = search.search_run(tracks(track), b"x", SCENARIO, FLAT, nothing)
    assert run["pictures"] == 1


def test_one_picture_over_flat_ground_sees_the_cells_under_it() -> None:
    # 35.0 x 26.3 m at 25 m: cell centres within 17.5 m east and 13.1 m north
    run = search.search_run(tracks([point(0, 100, 100)]), b"x", SCENARIO, FLAT, nothing)
    assert run["cells_total"] == 400
    assert run["cells_seen"] == 8
    assert run["score"]["area_covered"] == 8 / 400


def test_a_ridge_between_drone_and_cell_hides_it() -> None:
    # a narrow 60 m wall along 108 m east, between a drone at 100 m and cells at 115 m
    east = [0.0, 106.0, 108.0, 110.0, 200.0]

    class Wall:
        def elevation(self, lat: float, lon: float) -> float:
            e = xy({"lat": lat, "lon": lon})[0]
            return float(np.interp(e, east, [100, 100, 160, 100, 100]))

    run = search.search_run(tracks([point(0, 100, 100)]), b"x", SCENARIO, Wall(), nothing)
    assert run["cells_seen"] == 6  # the two cells at 115 m are behind the wall


def test_an_alert_lands_on_the_ground_and_is_checked_against_the_item() -> None:
    _, size = search.area_of(SCENARIO)
    item = search.place_items(4, size)[0]
    # the drone 10 m west of the item: the item is 10 m right of the picture's centre
    e, n = item["x_m"] - 10, item["y_m"]
    px = scene.IMAGE_W / 2 + 10 / scene.gsd_m(25)

    def fake(rgb: np.ndarray, description: dict) -> list:
        assert rgb.shape == (scene.IMAGE_H, scene.IMAGE_W, 3)
        assert {(d["item"], d["colour"]) for d in description["items"]} >= {
            (item["item"], item["colour"])
        }
        at = [int(px) - 2, scene.IMAGE_H // 2 - 2, int(px) + 2, scene.IMAGE_H // 2 + 2]
        away = [0, 0, 4, 4]
        return [
            {"item": item["item"], "colour": item["colour"], "confidence": 1, "box": b}
            for b in (at, away)
        ]

    run = search.search_run(tracks([point(0, e, n)]), b"x", SCENARIO, FLAT, fake)
    right, wrong = run["alerts"]
    assert right["correct"] is True and wrong["correct"] is False
    assert set(right) == {"t_s", "item", "colour", "lat", "lon", "correct", "reviewed_at_s"}
    assert right["reviewed_at_s"] == 30
    assert math.dist(xy(right), (item["x_m"], item["y_m"])) < 0.2
    west, north = xy(wrong)
    assert west - e < -17 and north - n > 13  # top left of the picture
    assert run["score"]["time_to_first_correct_clue_s"] == 30
    assert run["score"]["false_alerts"] == 1


def test_the_command_runs_the_real_finder_on_the_hill_scenario(tmp_path: Path) -> None:
    scenario = json.loads(FIXTURE.read_text())
    origin, size = search.area_of(scenario)
    item = search.place_items(0, size)[0]
    at = ll(item["x_m"], item["y_m"], origin)
    run = {
        "scenario_id": scenario["id"],
        "seed": 0,
        "arm": "one_drone",
        "drones": [{k: scenario["drones"][0][k] for k in ("id", "home", "battery_wh")}],
        "tracks": [[{"t_s": 0.0, **at, "height_m": 25.0, "flying": True}]],
        "end": ["home"],
        "breaches": 0,
        "battery_pct_left": [60.0],
        "simulated": True,
    }
    (tmp_path / "tracks").mkdir()
    (tmp_path / "tracks" / "a.json").write_text(json.dumps(run))
    args = ["--tracks", str(tmp_path / "tracks"), "--out", str(tmp_path / "out")]
    with pytest.raises(SystemExit):  # no record of the wind
        search.main([*args, "--jobs", "1"])
    sidecar(tmp_path / "tracks", wind=[6, 0, 0])
    search.main([*args, "--jobs", "1"])
    out = json.loads((tmp_path / "out" / "a.json").read_text())
    assert set(out) == {
        "tracks_sha256", "items", "pictures", "alerts", "cells_seen", "cells_total", "score"
    }  # fmt: skip
    assert out["pictures"] == 1
    assert len(out["tracks_sha256"]) == 64
    settings = json.loads((tmp_path / "out" / "settings.json").read_text())
    assert settings["finder"] == "standout"
    assert settings["finder_params"]["min_px"] == 20
    assert settings["review_delay_s"] == 30
    assert str(tmp_path) not in json.dumps(settings)
    assert out["score"]["settings_sha256"] == score.settings_sha256(settings)
    assert out["score"]["wind"]["mean_mps"] == [6, 0, 0]
    assert out["score"]["preflight_refused"] == []
    # a used folder is refused and left as it was
    before = (tmp_path / "out" / "settings.json").read_bytes()
    with pytest.raises(SystemExit):
        search.main([*args, "--jobs", "1", "--finder-params", '{"min_confidence": 0.99}'])
    assert (tmp_path / "out" / "settings.json").read_bytes() == before
    # another finder setting is one flag, and it is what the record then says
    new = ["--tracks", str(tmp_path / "tracks"), "--out", str(tmp_path / "strict")]
    search.main([*new, "--jobs", "1", "--finder-params", '{"min_confidence": 0.99}'])
    strict = json.loads((tmp_path / "strict" / "settings.json").read_text())
    assert strict["finder_params"]["min_confidence"] == 0.99
    assert score.settings_sha256(strict) != score.settings_sha256(settings)
    with pytest.raises(SystemExit):
        search.main([*new[:2], "--out", str(tmp_path / "n"), "--finder-params", '{"nonsense": 1}'])
    # a tracks file that is not the one the wind was recorded for
    (tmp_path / "tracks" / "a.json").write_text(json.dumps(run) + " ")
    with pytest.raises(SystemExit):
        search.main([*new[:2], "--out", str(tmp_path / "m"), "--jobs", "1"])


def test_tracks_of_another_scenario_are_refused() -> None:
    with pytest.raises(ValueError, match="scenario"):
        search.search_run(
            tracks([point(0, 0, 0)]) | {"scenario_id": "x"}, b"", SCENARIO, FLAT, nothing
        )


def test_the_run_seed_changes_the_ground_and_the_arm_does_not() -> None:
    def pictures(seed: int, arm: str = "one_drone") -> np.ndarray:
        seen: list = []

        def keep(rgb: np.ndarray, description: dict) -> list:
            seen.append(rgb)
            return []

        # far outside the area: no item is in view, only ground
        t = tracks([point(0, -500, -500)], seed=seed, arm=arm)
        search.search_run(t, b"", SCENARIO, FLAT, keep)
        return seen[0]

    assert not np.array_equal(pictures(1), pictures(2))
    assert np.array_equal(pictures(1), pictures(1, "team"))


def test_no_picture_is_taken_after_the_time_limit() -> None:
    track = [point(0, 100, 100), point(903, 100, 100)]
    assert search.search_run(tracks(track), b"", SCENARIO, FLAT, nothing)["pictures"] == 1


def test_false_alerts_per_km2_count_the_same_ground_as_the_cells() -> None:
    def corner(rgb: np.ndarray, description: dict) -> list:
        red = {"item": "pack", "colour": "red", "confidence": 1}
        return [red | {"box": [0, 0, 4, 4]}, red | {"box": [1270, 950, 1280, 960]}]

    # at the west edge: the top left alert lies outside the area, the other inside
    seed = next(
        s
        for s in range(100)
        if all(i["x_m"] > 60 for i in search.place_items(s, search.area_of(SCENARIO)[1]))
    )
    s = search.search_run(tracks([point(0, 5, 100)], seed=seed), b"", SCENARIO, FLAT, corner)[
        "score"
    ]
    assert (s["false_alerts"], s["false_alerts_outside_area"]) == (2, 1)
    km2 = s["area_covered"] * 400 * 100 / 1e6
    assert s["false_alerts_per_km2"] == pytest.approx(1 / km2)
    assert s["false_alerts_per_km2_all_alerts"] == pytest.approx(2 / km2)


def test_each_drone_records_when_it_flew_and_how_high() -> None:
    late = [point(0, 100, 100, flying=False), point(3, 100, 100, 33.0), point(6, 100, 100, 33.0)]
    grounded = [point(0, 0, 0, 0.0, flying=False)]
    run = search.search_run(tracks(late, grounded, arm="team"), b"", SCENARIO, FLAT, nothing)
    a, b = run["score"]["drones"]
    assert (a["first_flying_t_s"], a["last_flying_t_s"], a["picture_height_m"]) == (3, 6, 33)
    assert (b["first_flying_t_s"], b["last_flying_t_s"], b["picture_height_m"]) == (None,) * 3
    # no ground seen: no rate, not a rate of nothing
    assert b["false_alerts_per_km2"] is None
