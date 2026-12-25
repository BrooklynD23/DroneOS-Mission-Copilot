"""WAVE-23 T23.1: made-up pictures of gear on made-up ground."""

import ast
import json
import math
from pathlib import Path

import numpy as np
import pytest

from droneos_sim.clues import scene

CLUES = Path(scene.__file__).parent

# The approved lists. Changing them is a scope decision, not a code change.
ITEMS = ["jacket", "trousers", "hat", "helmet", "boots", "pack", "tent", "blanket"]
COLOURS = [
    "black", "white", "red", "green", "yellow", "blue",
    "brown", "orange", "pink", "purple", "grey",
]  # fmt: skip
DISTRACTORS = ["rock", "shrub", "flowers", "litter"]
GROUNDS = ["soil", "grass", "scree", "snow"]


def placed(item="tent", colour="orange", x=0.0, y=0.0, hidden=0.0):
    return {"item": item, "colour": colour, "x_m": x, "y_m": y, "hidden_share": hidden}


def changed(seed, height, things):
    """Pixels that differ between a picture with and without the items."""
    with_items = scene.render(seed, height, things).rgb
    without = scene.render(seed, height, []).rgb
    return np.any(with_items != without, axis=2)


def test_the_camera_numbers_give_the_footprint():
    assert (scene.IMAGE_W, scene.IMAGE_H, scene.HFOV_DEG) == (1280, 960, 70.0)
    width = 2 * 60 * math.tan(math.radians(35))
    assert scene.gsd_m(60) == pytest.approx(width / 1280)
    assert scene.footprint_m(60) == pytest.approx((width, width * 960 / 1280))


def test_same_seed_same_picture():
    things = [placed(x=3, y=-2, hidden=0.3)]
    a, b = scene.render(7, 30, things), scene.render(7, 30, things)
    assert a.rgb.dtype == np.uint8 and a.rgb.shape == (960, 1280, 3)
    assert np.array_equal(a.rgb, b.rgb) and a.items == b.items
    assert not np.array_equal(a.rgb, scene.render(8, 30, things).rgb)


@pytest.mark.parametrize("height", [30, 60, 90])
def test_item_size_on_the_picture_follows_the_geometry(height):
    gsd = scene.gsd_m(height)
    # A hat is a disc, so its box does not depend on how it lies.
    (hat,) = scene.render(3, height, [placed("hat", "red")]).items
    x0, y0, x1, y1 = hat["box"]
    for side in (x1 - x0, y1 - y0):
        assert abs(side - scene.ITEM_SIZE_M["hat"][0] / gsd) <= 1.5
    length, width = scene.ITEM_SIZE_M["tent"]
    area = changed(3, height, [placed("tent", "red")]).sum()
    assert area == pytest.approx(length * width / gsd**2, rel=0.12)


def test_east_is_right_and_north_is_up():
    picture = scene.render(1, 30, [placed(x=10, y=5)])
    x0, y0, x1, y1 = picture.items[0]["box"]
    gsd = scene.gsd_m(30)
    assert (x0 + x1) / 2 == pytest.approx(640 + 10 / gsd, abs=2)
    assert (y0 + y1) / 2 == pytest.approx(480 - 5 / gsd, abs=2)


def test_items_are_listed_with_their_hidden_share():
    picture = scene.render(2, 30, [placed("blanket", "blue", hidden=0.5)])
    (item,) = picture.items
    assert set(item) == {"item", "colour", "box", "hidden_share"}
    assert (item["item"], item["colour"], item["hidden_share"]) == ("blanket", "blue", 0.5)


def test_hiding_really_covers_that_share_of_the_item():
    seed, height = 4, 30
    whole = scene.item_mask(seed, height, placed("blanket", "purple"), 0)
    hidden = scene.occluder_mask(seed, height, placed("blanket", "purple", hidden=0.5), 0)
    assert (whole & hidden).sum() / whole.sum() == pytest.approx(0.5, abs=0.03)


def test_an_item_out_of_view_is_not_listed():
    assert scene.render(1, 30, [placed(x=200)]).items == []


@pytest.mark.parametrize(
    "bad",
    [
        placed(item="person"),
        placed(colour="turquoise"),
        placed(hidden=1.0),
        placed(hidden=-0.1),
        {**placed(), "name": "x"},
    ],
)
def test_anything_off_the_lists_is_refused(bad):
    with pytest.raises(ValueError):
        scene.render(1, 30, [bad])


def test_items_never_lie_close_enough_to_look_like_a_body():
    assert scene.MIN_GAP_M >= 5
    with pytest.raises(ValueError, match="apart"):
        scene.render(1, 30, [placed("jacket"), placed("trousers", y=-0.8)])


def test_the_asset_list_is_the_approved_list():
    assets = CLUES / "assets"
    assert sorted(p.name for p in assets.iterdir()) == ["catalogue.json"]
    catalogue = json.loads((assets / "catalogue.json").read_text())
    assert list(catalogue) == ["items", "colours", "distractors", "grounds"]
    assert list(catalogue["items"]) == ITEMS == list(scene.ITEMS)
    assert list(catalogue["colours"]) == COLOURS == list(scene.COLOURS)
    assert catalogue["distractors"] == DISTRACTORS
    assert catalogue["grounds"] == GROUNDS
    # Flat shapes only: nothing with a head, an arm or a leg can be described.
    assert {i["shape"] for i in catalogue["items"].values()} <= {"rect", "ellipse", "pair"}


def test_the_item_sizes_are_the_agreed_ones():
    # Metres. A long narrow shape could read as a lying figure, so sizes are pinned.
    assert scene.ITEM_SIZE_M == {
        "jacket": (0.7, 0.55),
        "trousers": (0.6, 0.35),
        "hat": (0.32, 0.32),
        "helmet": (0.3, 0.24),
        "boots": (0.32, 0.3),
        "pack": (0.65, 0.38),
        "tent": (2.2, 1.6),
        "blanket": (2.0, 1.4),
    }


def test_no_model_file_and_no_model_library():
    allowed = {
        "__future__", "argparse", "colorsys", "dataclasses", "datetime", "json", "math",
        "numpy", "pathlib", "re", "struct", "sys", "zlib", "droneos_sim",
    }  # fmt: skip
    assert {p.suffix for p in CLUES.rglob("*") if p.is_file()} <= {".py", ".json", ".pyc"}
    for path in CLUES.glob("*.py"):
        for node in ast.walk(ast.parse(path.read_text())):
            names = []
            if isinstance(node, ast.Import):
                names = [a.name for a in node.names]
            elif isinstance(node, ast.ImportFrom):
                names = [node.module or ""]
            assert {n.split(".")[0] for n in names} <= allowed, path.name


@pytest.mark.parametrize("seeds", [range(0, 200), range(1000, 1200)])
def test_placed_items_are_in_view_apart_and_often_absent(seeds):
    empty = 0
    for seed in seeds:
        things = scene.random_placed(seed)
        assert things == scene.random_placed(seed)
        empty += not things
        width, height = scene.footprint_m(scene.height_of(seed))
        for i, a in enumerate(things):
            assert abs(a["x_m"]) < width / 2 and abs(a["y_m"]) < height / 2
            for b in things[i + 1 :]:
                assert math.dist((a["x_m"], a["y_m"]), (b["x_m"], b["y_m"])) >= scene.MIN_GAP_M
    assert empty >= len(seeds) / 2
    assert empty < len(seeds) * 0.75
    assert {scene.height_of(s) for s in seeds} == set(scene.HEIGHTS_M)
