"""Synthetic worlds (T10.2): seeded terrain and buildings in the site-pack format."""

import dataclasses
from itertools import combinations
from pathlib import Path

import pytest
from shapely.geometry import Polygon

from droneos_sim.terrain import Terrain
from droneos_sim.world import synthetic

SITES = Path(__file__).parents[2] / "public" / "sites"
NAMES = ["synthetic-hill", "synthetic-campus"]
FILES = ["ATTRIBUTION.md", "buildings.json", "site.json", "terrain.json"]


def read(out: Path) -> dict[str, bytes]:
    return {p.name: p.read_bytes() for p in sorted(out.iterdir())}


def test_the_two_presets_exist() -> None:
    assert sorted(synthetic.PRESETS) == sorted(NAMES)


@pytest.mark.parametrize("name", NAMES)
def test_same_seed_gives_identical_files(tmp_path: Path, name: str) -> None:
    for run in ("a", "b"):
        synthetic.main(["--preset", name, "--seed", "7", "--out", str(tmp_path / run / name)])
    got = read(tmp_path / "a" / name)
    assert list(got) == FILES
    assert got == read(tmp_path / "b" / name)


def test_another_seed_gives_another_world() -> None:
    preset = synthetic.PRESETS["synthetic-hill"]
    assert synthetic.generate(preset, 1)[1] != synthetic.generate(preset, 2)[1]


@pytest.mark.parametrize("name", NAMES)
@pytest.mark.parametrize("seed", range(5))
def test_buildings_never_overlap_and_stay_clear_of_home(name: str, seed: int) -> None:
    preset = synthetic.PRESETS[name]
    site, terrain, footprints, _ = synthetic.generate(preset, seed)
    assert len(footprints) == preset.buildings
    polygons = [Polygon([(p["lon"], p["lat"]) for p in b["footprint"]]) for b in footprints]
    for a, b in combinations(polygons, 2):
        assert not a.intersects(b)
    ground = Terrain.from_json(terrain)
    home = Polygon(
        [(site["home"]["lon"] + x, site["home"]["lat"] + y) for x in (-1e-4, 1e-4)
         for y in (-1e-4, 1e-4)]
    ).convex_hull  # fmt: skip
    for polygon, building in zip(polygons, footprints, strict=True):
        assert not polygon.intersects(home)
        low, high = preset.height_m
        assert low <= building["height_m"] <= high
        lowest = min(ground.elevation(p["lat"], p["lon"]) for p in building["footprint"])
        assert building["base_m"] == pytest.approx(lowest, abs=0.01)


@pytest.mark.parametrize("bounds", [(3.0, 6.0), (50.0, 50.0), (90.0, 120.0)])
@pytest.mark.parametrize("seed", range(5))
def test_relief_is_within_the_requested_bounds(bounds: tuple[float, float], seed: int) -> None:
    preset = dataclasses.replace(synthetic.PRESETS["synthetic-hill"], relief_m=bounds)
    site, terrain, _, _ = synthetic.generate(preset, seed)
    heights = terrain["heights_m"]
    assert bounds[0] - 0.01 <= max(heights) - min(heights) <= bounds[1] + 0.01
    home = Terrain.from_json(terrain).elevation(**site["home"])
    assert home == pytest.approx(synthetic.HOME_ELEV_M, abs=0.02)


def test_site_is_centred_on_the_sitl_home() -> None:
    site, terrain, _, attribution = synthetic.generate(synthetic.PRESETS["synthetic-campus"], 1)
    assert site["home"] == {"lat": 47.397742, "lon": 8.545594}
    assert (site["ceiling_m"], site["agl_band_m"], site["no_fly"]) == (120, [5, 120], [])
    assert len(site["geofence"]) == 4
    assert terrain["rows"] * terrain["cols"] == len(terrain["heights_m"])
    assert "--preset synthetic-campus --seed 1 " in attribution


@pytest.mark.parametrize("name", NAMES)
def test_committed_pack_matches_the_generator(tmp_path: Path, name: str) -> None:
    synthetic.main(["--preset", name, "--out", str(tmp_path / name)])
    assert read(tmp_path / name) == read(SITES / name)


def test_impossible_building_count_is_refused() -> None:
    preset = dataclasses.replace(synthetic.PRESETS["synthetic-hill"], side_m=(600, 700))
    with pytest.raises(ValueError, match="buildings"):
        synthetic.generate(preset, 1)


@pytest.mark.parametrize(
    "argv",
    [
        ["--preset", "nope", "--out", "nope"],
        ["--preset", "synthetic-hill", "--out", "elsewhere"],
        ["--preset", "synthetic-hill", "--seed", "-1", "--out", "synthetic-hill"],
    ],
)
def test_cli_refuses_bad_input(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch, argv: list[str]
) -> None:
    monkeypatch.chdir(tmp_path)
    with pytest.raises(SystemExit) as exit_info:
        synthetic.main(argv)
    assert exit_info.value.code == 2
    assert not list(tmp_path.iterdir())
