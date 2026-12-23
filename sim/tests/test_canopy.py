"""Canopy surface (T10.5): first-return DSM from LAZ, never below the terrain."""

import importlib.util
import json
from pathlib import Path

import pytest

from droneos_sim.world import canopy, pack, regulatory

FIXTURES = Path(__file__).parent / "fixtures" / "world" / "canopy"
LAZ = FIXTURES / "points.laz"

spec = importlib.util.spec_from_file_location("canopy_make", FIXTURES / "make.py")
make = importlib.util.module_from_spec(spec)
spec.loader.exec_module(make)

SOURCE = ("--source", "synthetic points", "--licence", "CC0-1.0")


def make_pack(tmp_path: Path, name: str = "demo") -> Path:
    out = tmp_path / name
    end = (make.LAT0 + 3 * make.STEP, make.LON0 + 3 * make.STEP)
    corners = [(make.LAT0, make.LON0), (make.LAT0, end[1]), end, (end[0], make.LON0)]
    site = {
        "id": name,
        "geofence": [{"lat": a, "lon": b} for a, b in corners],
        "attribution": ["Terrain: synthetic (CC0-1.0)"],
    }
    terrain = {
        "kind": "grid",
        "lat0": make.LAT0,
        "lon0": make.LON0,
        "dlat": make.STEP,
        "dlon": make.STEP,
        "rows": make.ROWS,
        "cols": make.COLS,
        "heights_m": [make.TERRAIN_M] * (make.ROWS * make.COLS),
    }
    pack.write_pack(out, site, terrain, [], "# Attribution: demo\n")
    return out


def surface(out: Path) -> dict:
    return json.loads((out / "surface.json").read_text())


EXPECTED = [1200.0] * 16
EXPECTED[1 * 4 + 1] = 1220.0
EXPECTED[1 * 4 + 2] = 1210.0


def test_dsm_drops_noise_and_never_goes_below_terrain(tmp_path: Path) -> None:
    out = make_pack(tmp_path)
    canopy.main(["--pack", str(out), str(LAZ), *SOURCE])
    got = surface(out)
    terrain = json.loads((out / "terrain.json").read_text())
    assert {k: v for k, v in got.items() if k != "heights_m"} == {
        k: v for k, v in terrain.items() if k != "heights_m"
    }
    assert got["heights_m"] == pytest.approx(EXPECTED, abs=0.01)


def test_tiles_are_combined_in_chunks(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.setattr(canopy, "CHUNK_POINTS", 3)
    extra = tmp_path / "extra.laz"
    make.write(extra, [(3, 0, 1233.0, 5, 1)])
    out = make_pack(tmp_path)
    canopy.main(["--pack", str(out), str(LAZ), str(extra), *SOURCE])
    want = list(EXPECTED)
    want[3 * 4] = 1233.0
    assert surface(out)["heights_m"] == pytest.approx(want, abs=0.01)


def test_feet_are_converted(tmp_path: Path) -> None:
    """EPSG:2227+6360 is California zone 3 with NAVD88 heights, both in US feet."""
    feet = 3937 / 1200
    tile = tmp_path / "feet.laz"
    make.write(tile, [(r, c, z * feet, k, n) for r, c, z, k, n in make.POINTS], "EPSG:2227+6360")
    out = make_pack(tmp_path)
    canopy.main(["--pack", str(out), str(tile), *SOURCE])
    assert surface(out)["heights_m"] == pytest.approx(EXPECTED, abs=0.01)


def test_national_park_pack_is_marked_and_attributed_once(tmp_path: Path) -> None:
    out = make_pack(tmp_path)
    for _ in range(2):
        canopy.main(["--pack", str(out), str(LAZ), *SOURCE, "--downloaded", "2026-12-01"])
    site = json.loads((out / "site.json").read_text())
    assert site["regulatory"] == regulatory.NATIONAL_PARK
    assert site["regulatory"]["flight_prohibited"] is True
    assert site["regulatory"]["authority"] == "NPS RM-60 ch. 12; 36 CFR 1.5"
    assert site["attribution"] == [
        "Terrain: synthetic (CC0-1.0)",
        "Canopy surface: synthetic points (CC0-1.0)",
    ]
    text = (out / "ATTRIBUTION.md").read_text()
    assert text.count("## Canopy surface") == 1
    for part in ("synthetic points", "CC0-1.0", "points.laz", "2026-12-01", "# Attribution: demo"):
        assert part in text


def test_outside_a_park_has_to_be_said(tmp_path: Path) -> None:
    out = make_pack(tmp_path)
    canopy.main(["--pack", str(out), str(LAZ), *SOURCE, "--not-national-park"])
    assert "regulatory" not in json.loads((out / "site.json").read_text())


@pytest.mark.parametrize(
    ("points", "epsg", "match"),
    [
        ([(0, 0, 1200.0, 2, 1)], 32611, "cover"),  # a missing tile
        ([(r, c, 4000.0, 2, 1) for r in range(4) for c in range(4)], 32611, "datum"),
        ([(500, 500, 1200.0, 2, 1)], 32611, "cover"),  # nowhere near
    ],
)
def test_bad_point_clouds_are_refused(tmp_path: Path, points, epsg: int, match: str) -> None:
    tile = tmp_path / "bad.laz"
    make.write(tile, points, epsg)
    out = make_pack(tmp_path)
    with pytest.raises(ValueError, match=match):
        canopy.load_surface([tile], json.loads((out / "terrain.json").read_text()), box(out))


def box(out: Path):
    return regulatory.geofence_box(json.loads((out / "site.json").read_text()))


def test_cli_errors_leave_the_pack_alone(tmp_path: Path) -> None:
    out = make_pack(tmp_path)
    before = (out / "site.json").read_text()
    for argv in (
        ["--pack", str(out), str(tmp_path / "none.laz"), *SOURCE],
        ["--pack", str(out), str(FIXTURES / "make.py"), *SOURCE],
        ["--pack", str(tmp_path / "nowhere"), str(LAZ), *SOURCE],
        ["--pack", str(out), str(LAZ), "--source", " ", "--licence", "x"],
    ):
        with pytest.raises(SystemExit) as exit_info:
            canopy.main(argv)
        assert exit_info.value.code == 2
    assert not (out / "surface.json").exists()
    assert (out / "site.json").read_text() == before
