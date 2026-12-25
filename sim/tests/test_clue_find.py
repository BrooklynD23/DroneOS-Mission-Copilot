"""WAVE-23 T23.2: two finders that match colour only, and how they are scored.

The pictures here are tiny hand-made arrays. The picture sets are used at the wave gate.
"""

import json

import numpy as np
import pytest

from droneos_sim.clues import evaluate, find, scene

GRASS = (96, 116, 62)
TIME = "2026-01-01T08:00:00Z"
FINDERS = list(find.FINDERS)


def description(*items, **extra):
    return {
        "items": [{"item": i, "colour": c} for i, c in items],
        "last_known": {"lat": 34.2645, "lon": -117.629, "radius_m": 500, "time": TIME},
        "made_up": True,
        **extra,
    }


def picture(*patches, ground=GRASS):
    rgb = np.full((120, 160, 3), ground, np.uint8)
    for x0, y0, x1, y1, colour in patches:
        rgb[y0:y1, x0:x1] = scene.COLOUR_RGB[colour].astype(np.uint8)
    return rgb


def test_there_are_two_finders_and_no_more():
    assert FINDERS == ["baseline", "standout"]
    assert find.DEFAULT in find.FINDERS


@pytest.mark.parametrize("name", FINDERS)
@pytest.mark.parametrize(
    "colour", ["orange", "red", "blue", "yellow", "purple", "pink", "white", "black"]
)
def test_a_known_patch_is_found(name, colour):
    rgb = picture((30, 40, 40, 50, colour))
    (alert,) = find.FINDERS[name](rgb, description(("jacket", colour)))
    assert set(alert) == {"item", "colour", "confidence", "box"}
    assert (alert["item"], alert["colour"]) == ("jacket", colour)
    assert alert["box"] == [30, 40, 40, 50]
    assert 0 <= alert["confidence"] <= 1


@pytest.mark.parametrize("name", FINDERS)
def test_another_colour_is_not_matched(name):
    rgb = picture((30, 40, 40, 50, "orange"))
    assert find.FINDERS[name](rgb, description(("jacket", "blue"), ("hat", "purple"))) == []


@pytest.mark.parametrize("name", FINDERS)
def test_an_empty_picture_returns_nothing(name):
    wanted = description(("jacket", "orange"), ("pack", "blue"), ("hat", "red"))
    assert find.FINDERS[name](picture(), wanted) == []
    assert find.FINDERS[name](np.zeros((0, 0, 3), np.uint8), wanted) == []


@pytest.mark.parametrize("name", FINDERS)
def test_each_described_item_gets_its_own_match(name):
    rgb = picture((10, 10, 20, 20, "blue"), (100, 80, 110, 90, "red"))
    found = find.FINDERS[name](rgb, description(("tent", "red"), ("pack", "blue")))
    assert sorted((a["item"], a["colour"]) for a in found) == [("pack", "blue"), ("tent", "red")]


def test_a_patch_the_colour_of_its_surroundings_does_not_stand_out():
    rgb = picture((30, 40, 40, 50, "green"), ground=tuple(scene.COLOUR_RGB["green"].astype(int)))
    assert find.FINDERS["standout"](rgb, description(("jacket", "green"))) == []


@pytest.mark.parametrize(
    "bad",
    [
        description(("jacket", "red"), name="x"),
        description(("jacket", "red"), face="x"),
        {**description(("jacket", "red")), "made_up": False},
        description(("person", "red")),
        description(("jacket", "teal")),
        {
            **description(("jacket", "red")),
            "items": [{"item": "hat", "colour": "red", "age": 3}],
        },
        {
            **description(("jacket", "red")),
            "last_known": {"lat": 0, "lon": 0, "radius_m": 1, "time": "t", "name": "x"},
        },
    ],
)
def test_a_description_holds_items_colours_and_a_place_only(bad):
    with pytest.raises(ValueError):
        find.find(picture(), bad)


SENTENCE = "a sentence about somebody, not a value"


def known(**change):
    good = description(("jacket", "red"))
    return {**good, "last_known": {**good["last_known"], **change}}


@pytest.mark.parametrize("field", ["lat", "lon", "radius_m", "time"])
@pytest.mark.parametrize("value", [SENTENCE, {"name": "x"}, ["x"], True, None])
def test_no_field_of_the_place_takes_anything_but_its_value(field, value):
    with pytest.raises(ValueError):
        find.find(picture(), known(**{field: value}))


@pytest.mark.parametrize(
    "change",
    [
        {"lat": float("nan")},
        {"lat": 91},
        {"lon": -181},
        {"lon": float("inf")},
        {"radius_m": 0},
        {"time": "made up"},
        {"time": "2026-13-01T08:00:00Z"},
        {"time": "2026-01-01T08:00:00Z and more words"},
    ],
)
def test_the_place_is_in_range_and_the_time_is_a_time(change):
    with pytest.raises(ValueError):
        find.find(picture(), known(**change))


@pytest.mark.parametrize(
    "change",
    [
        {"time": "2026-01-01T08:00:00.1234567Z"},
        {"time": "2026-01-01T08:00:00." + "1" * 5000 + "Z"},
        {"time": "\u0662026-01-01T08:00:00Z"},
        {"radius_m": 100_001},
    ],
)
def test_the_time_and_the_radius_are_capped(change):
    with pytest.raises(ValueError):
        find.find(picture(), known(**change))


def test_the_caps_allow_their_limit():
    find.find(picture(), known(radius_m=100_000, time="2026-01-01T08:00:00.123456Z"))


@pytest.mark.parametrize(
    "bad",
    [
        {**description(("jacket", "red")), "last_known": ["lat", "lon", "radius_m", "time"]},
        {**description(("jacket", "red")), "items": []},
        {**description(("jacket", "red")), "items": [["item", "colour"]]},
        {**description(("jacket", "red")), "items": {"item": "hat", "colour": "red"}},
        {**description(), "items": [{"item": "hat", "colour": "red"}] * 9},
        ["items", "last_known", "made_up"],
    ],
)
def test_a_description_of_another_shape_is_refused(bad):
    with pytest.raises(ValueError):
        find.find(picture(), bad)


# --- scoring -----------------------------------------------------------------

ITEM = {"item": "hat", "colour": "red", "box": [100, 100, 110, 110], "hidden_share": 0.0}


def alert(x0, y0, x1, y1, colour="red"):
    return {"item": "hat", "colour": colour, "confidence": 0.5, "box": [x0, y0, x1, y1]}


def test_an_alert_on_the_item_counts_once_and_the_rest_are_false():
    alerts = [
        alert(101, 101, 109, 109),
        alert(100, 100, 104, 104),  # a second piece of the same item
        alert(300, 300, 310, 310),  # nothing there
        alert(100, 100, 110, 110, colour="blue"),  # wrong colour
        alert(0, 0, 640, 480),  # far too big to point at anything
    ]
    assert evaluate.match(alerts, [ITEM]) == ([True], 3, 1)


def record(height=30, items=(), found=(), false=0):
    return {
        "height_m": height,
        "items": [{**ITEM, "hidden_share": h} for h in items],
        "baseline": {"found": list(found[0]) if found else [], "false": false, "duplicates": 0},
        "standout": {"found": list(found[1]) if found else [], "false": false, "duplicates": 0},
    }


def test_shares_and_false_alerts_are_reported_by_height_and_by_hiding():
    records = [
        record(30, (0.0, 0.5), ([True, False], [True, True]), false=1),
        record(90, (0.0,), ([False], [False])),
        record(90),
    ]
    out = evaluate.summarise(records, resamples=200)
    base = out["finders"]["baseline"]
    assert (base["visible_items"], base["found_items"]) == (3, 1)
    assert base["found_share"] == pytest.approx(1 / 3)
    assert base["false_alerts_per_100_pictures"] == pytest.approx(100 / 3)
    assert base["by_height_m"]["30"]["found_share"] == 0.5
    assert base["by_height_m"]["90"]["pictures"] == 2
    assert base["by_hidden_share"]["none"] == {"visible_items": 2, "found_share": 0.5}
    assert out["finders"]["standout"]["by_hidden_share"]["over_0.35"]["found_share"] == 1.0
    assert out["difference_in_found_share"]["value"] == pytest.approx(1 / 3)


def test_items_too_small_for_the_finders_are_counted():
    records = [record(30, (0.0, 0.0), ([True, False], [True, True]))]
    records[0]["pixels"] = [19, 20]
    assert evaluate.small_items(records, 20) == {
        "under_px": 20,
        "visible_items": 1,
        "found": {"baseline": 1, "standout": 1},
    }


def test_the_interval_resamples_whole_pictures():
    # One picture holds every item: a resample either has that picture or has nothing
    # to find, so the interval cannot be narrower than all or nothing.
    records = [record(30, (0.0,) * 10, ([False] * 10, [True] * 10))] + [record()] * 9
    low, high = evaluate.summarise(records, resamples=500)["difference_in_found_share"]["ci95"]
    assert (low, high) == (1.0, 1.0)
    records = [
        record(30, (0.0,) * 5, ([False] * 5, [True] * 5)),
        record(30, (0.0,) * 5, ([True] * 5, [True] * 5)),
    ]
    low, high = evaluate.summarise(records, resamples=500)["difference_in_found_share"]["ci95"]
    assert (low, high) == (0.0, 1.0)


@pytest.mark.parametrize(
    "fa_base, fa_new, low, high, chosen",
    [
        (10, 9, 0.02, 0.2, "standout"),
        (10, 10, 0.02, 0.2, "standout"),
        (10, 11, 0.02, 0.2, "baseline"),
        (10, 9, -0.01, 0.2, "baseline"),
        (10, 9, 0.0, 0.2, "baseline"),
        (10, 9, -0.2, -0.02, "baseline"),
    ],
)
def test_the_rule_for_the_default(fa_base, fa_new, low, high, chosen):
    assert evaluate.choose_default(fa_base, fa_new, [low, high]) == chosen


@pytest.mark.parametrize(
    "base, new, only_demo",
    [((0.6, 10), (0.1, 50), False), ((0.6, 11), (0.49, 1), True), ((0.1, 1), (0.5, 9), False)],
)
def test_the_rule_for_demonstration_only(base, new, only_demo):
    assert evaluate.demonstration_only([base, new]) is only_demo


def test_too_few_pictures_or_a_missing_finder_fails(tmp_path, monkeypatch):
    out = tmp_path / "clues.json"
    with pytest.raises(SystemExit, match="200 pictures"):
        evaluate.main(["--set", "tune", "--out", str(out), "--limit", "2"])
    monkeypatch.delitem(find.FINDERS, "standout")
    with pytest.raises(SystemExit, match="both finders"):
        evaluate.main(["--set", "tune", "--out", str(out)])
    assert not out.exists()


def test_a_run_writes_both_finders_and_says_the_pictures_are_made_up(tmp_path, monkeypatch):
    monkeypatch.setattr(evaluate, "MIN_PICTURES", 3)
    out = tmp_path / "deeper" / "clues.json"
    evaluate.main(["--set", "tune", "--out", str(out), "--limit", "3"])
    result = json.loads(out.read_text())
    assert result["made_up_pictures"] is True and "made-up" in result["statement"]
    assert (result["set"], result["pictures"], result["seeds"]) == ("tune", 3, [0, 2])
    assert set(result["finders"]) == {"baseline", "standout"}
    assert result["default_finder"] in result["finders"]
    assert isinstance(result["demonstration_only"], bool)
    assert result["small_items"]["under_px"] == 20
    assert set(result["small_items"]["found"]) == {"baseline", "standout"}
    assert "duplicate" in result["method"].lower()
    assert result["camera"]["horizontal_view_deg"] == 70


def test_the_two_sets_are_the_agreed_seeds():
    assert evaluate.SETS == {"tune": range(0, 200), "held_back": range(1000, 1200)}


def test_each_picture_is_searched_for_three_colours():
    for seed in range(50):
        wanted = evaluate.description_of(seed, scene.random_placed(seed))
        colours = [i["colour"] for i in wanted["items"]]
        assert len(colours) == 3 == len(set(colours))
        assert {p["colour"] for p in scene.random_placed(seed)} <= set(colours)


def test_the_demo_pictures_are_cut_from_made_up_ones(tmp_path):
    evaluate.main(["--demo", str(tmp_path)])
    demo = json.loads((tmp_path / "alerts.json").read_text())
    assert demo["made_up"] is True
    found, nothing = demo["searches"]
    assert found["alerts"] and nothing["alerts"] == []
    for a in found["alerts"]:
        assert set(a) == {
            "id", "item", "colour", "confidence", "picture", "place", "seen_at", "status",
        }  # fmt: skip
        assert a["status"] == "waiting"
        data = (tmp_path / a["picture"].rsplit("/", 1)[1]).read_bytes()
        assert data.startswith(b"\x89PNG")
        x0, y0, x1, y1 = found["boxes"][a["id"]]
        assert 0 <= x0 < x1 <= 160 and 0 <= y0 < y1 <= 120
    assert nothing["boxes"] == {}
