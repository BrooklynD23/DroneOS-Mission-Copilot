"""World pipeline (T10.1): DEM crop, building heights, site-pack writer and CLI."""

import json
from pathlib import Path
from typing import Any

import droneos_engine
import numpy as np
import pytest
import rasterio
from rasterio.transform import from_origin

from droneos_sim.terrain import Terrain
from droneos_sim.world import buildings, dem, pack

FIXTURES = Path(__file__).parent / "fixtures" / "world"
DEM = FIXTURES / "dem.tif"
GEOJSON = FIXTURES / "buildings.geojson"
# south, west, north, east: two pixels inside the 10x10 fixture
BBOX = (47.0002, 8.5002, 47.0007, 8.5007)


def plane(lat: float, lon: float) -> float:
    """The fixture DEM is this plane, so bilinear resampling must reproduce it."""
    return 100 + 10 * (lat - 47.0) / 1e-4 + (lon - 8.5) / 1e-4


def nodes(grid: dict[str, Any]) -> list[tuple[float, float, float]]:
    return [
        (grid["lat0"] + r * grid["dlat"], grid["lon0"] + c * grid["dlon"], h)
        for r in range(grid["rows"])
        for c, h in enumerate(grid["heights_m"][r * grid["cols"] : (r + 1) * grid["cols"]])
    ]


def write_tif(
    path: Path, data: np.ndarray, crs: str, west: float, north: float, res: float
) -> Path:
    with rasterio.open(
        path,
        "w",
        driver="GTiff",
        width=data.shape[1],
        height=data.shape[0],
        count=1,
        dtype="float32",
        crs=crs,
        nodata=-9999.0,
        transform=from_origin(west, north, res, res),
    ) as dst:
        dst.write(data.astype("float32"), 1)
    return path


def cli(out: Path, *extra: str, name: str = "demo", dem_path: Path = DEM) -> list[str]:
    return [
        "--name", name,
        "--bbox", *map(str, BBOX),
        "--margin-m", "0",
        "--cell-m", "5",
        "--dem", str(dem_path),
        "--dem-source", "synthetic test raster",
        "--dem-licence", "CC0-1.0",
        "--out", str(out),
        *extra,
    ]  # fmt: skip


BUILDING_ARGS = (
    "--buildings", str(GEOJSON),
    "--buildings-source", "synthetic test footprints",
    "--buildings-licence", "ODbL-1.0",
)  # fmt: skip


def test_dem_grid_matches_fixture() -> None:
    grid = dem.load_grid(DEM, BBOX, margin_m=0, cell_m=5)
    assert grid["kind"] == "grid"
    assert (grid["lat0"], grid["lon0"]) == pytest.approx((47.0002, 8.5002))
    assert grid["lat0"] + (grid["rows"] - 1) * grid["dlat"] == pytest.approx(47.0007)
    assert grid["lon0"] + (grid["cols"] - 1) * grid["dlon"] == pytest.approx(8.5007)
    assert grid["dlat"] * 111_320 <= 5.0
    assert len(grid["heights_m"]) == grid["rows"] * grid["cols"]
    for lat, lon, h in nodes(grid):
        assert h == pytest.approx(plane(lat, lon), abs=0.05)


def test_margin_grows_the_grid() -> None:
    grid = dem.load_grid(DEM, BBOX, margin_m=10, cell_m=5)
    assert grid["lat0"] == pytest.approx(47.0002 - 10 / 111_320)


def test_projected_dem_and_voids_are_filled(tmp_path: Path) -> None:
    data = np.full((200, 200), 250.0)
    data[60:90, 60:90] = -9999.0
    data[10, 10] = np.nan
    # UTM 32N, about 2 km square around 47 N, 8.5 E
    tif = write_tif(tmp_path / "utm.tif", data, "EPSG:32632", 461_000, 5_206_600, 10)
    grid = dem.load_grid(tif, (46.998, 8.497, 47.002, 8.503), margin_m=50, cell_m=20)
    assert grid["heights_m"] == pytest.approx([250.0] * len(grid["heights_m"]))


@pytest.mark.parametrize(
    "bbox",
    [
        (47.0007, 8.5002, 47.0002, 8.5007),  # south above north
        (47.0002, 8.5007, 47.0007, 8.5002),  # west of east
        (float("nan"), 8.5002, 47.0007, 8.5007),
        (47.0, 8.0, 48.0, 9.0),  # far larger than a site
        (89.9, 8.0, 89.91, 8.01),
    ],
)
def test_bad_bbox_is_refused(bbox: tuple[float, ...]) -> None:
    with pytest.raises(ValueError, match="bbox"):
        dem.load_grid(DEM, bbox, margin_m=0, cell_m=5)


@pytest.mark.parametrize(("margin", "cell"), [(-1, 5), (0, 0), (0, float("inf")), (1e9, 5)])
def test_bad_sizes_are_refused(margin: float, cell: float) -> None:
    with pytest.raises(ValueError):
        dem.load_grid(DEM, BBOX, margin_m=margin, cell_m=cell)


def test_dem_that_does_not_cover_the_box_is_refused() -> None:
    with pytest.raises(ValueError, match="cover"):
        dem.load_grid(DEM, BBOX, margin_m=500, cell_m=5)


def test_all_void_dem_is_refused(tmp_path: Path) -> None:
    tif = write_tif(
        tmp_path / "void.tif", np.full((10, 10), -9999.0), "EPSG:4326", 8.49995, 47.00095, 1e-4
    )
    with pytest.raises(ValueError, match="no valid"):
        dem.load_grid(tif, BBOX, margin_m=0, cell_m=5)


@pytest.mark.parametrize("path", ["/vsicurl/https://example.invalid/a.tif", "no-such.tif"])
def test_only_local_files_are_opened(path: str) -> None:
    with pytest.raises(ValueError, match="not a file"):
        dem.load_grid(Path(path), BBOX, margin_m=0, cell_m=5)


@pytest.mark.parametrize(
    ("props", "want"),
    [
        ({"height": 12.5, "num_floors": 9, "building:levels": "7"}, 12.5),
        ({"height": "14 m", "num_floors": 9}, 14.0),
        ({"num_floors": 4, "building:levels": "7"}, 12.0),
        ({"building:levels": "2"}, 6.0),
        ({"building:levels": "3"}, 9.0),
        ({}, 6.0),
        ({"height": None, "num_floors": 0}, 6.0),
        ({"height": "tall", "building:levels": "5"}, 15.0),
        ({"height": float("inf"), "num_floors": -2}, 6.0),
        ({"height": True}, 6.0),
    ],
)
def test_height_precedence(props: dict[str, Any], want: float) -> None:
    assert buildings.height_m(props) == want


def test_buildings_footprints_and_base() -> None:
    terrain = Terrain.from_json(dem.load_grid(DEM, BBOX, margin_m=0, cell_m=5))
    got = buildings.load(GEOJSON, BBOX, terrain)
    assert [(b["id"], b["height_m"]) for b in got] == [
        ("tall", 12.5),
        ("floors", 12.0),
        ("levels", 6.0),
        ("bare", 6.0),
    ]
    first = got[0]
    assert len(first["footprint"]) == 4  # closing vertex dropped
    assert first["footprint"][0] == {"lat": 47.0003, "lon": 8.5003}
    # lowest ground under the footprint: its south-west corner
    assert first["base_m"] == pytest.approx(plane(47.0003, 8.5003), abs=0.1)


def test_multipolygon_and_duplicate_ids(tmp_path: Path) -> None:
    ring = [[8.5003, 47.0003], [8.5004, 47.0003], [8.5004, 47.0004], [8.5003, 47.0003]]
    features = [
        {"type": "Feature", "id": "a", "geometry": {"type": "Point", "coordinates": [8.5, 47]}},
        {"type": "Feature", "geometry": {"type": "MultiPolygon", "coordinates": [[ring], [ring]]}},
        {"type": "Feature", "id": "x", "geometry": {"type": "Polygon", "coordinates": [ring]}},
        {"type": "Feature", "id": "x", "geometry": {"type": "Polygon", "coordinates": [ring]}},
    ]
    path = tmp_path / "b.geojson"
    path.write_text(json.dumps({"type": "FeatureCollection", "features": features}))
    terrain = Terrain.from_json({"kind": "flat", "elev_m": 0})
    ids = [b["id"] for b in buildings.load(path, BBOX, terrain)]
    assert len(ids) == len(set(ids)) == 4


@pytest.mark.parametrize(
    "text",
    [
        "not json",
        "[]",
        '{"type": "FeatureCollection", "features": [1]}',
        '{"type": "FeatureCollection", "features": [{"geometry": {"type": "Polygon"}}]}',
        '{"type": "FeatureCollection", "features": [{"geometry": '
        '{"type": "Polygon", "coordinates": [[[8.5, 47], [999, 47], [8.5, 48]]]}}]}',
        '{"type": "FeatureCollection", "features": [{"geometry": '
        '{"type": "Polygon", "coordinates": [[[8.5, 47], [8.5, 47], [8.5, 47]]]}}]}',
    ],
)
def test_malformed_geojson_is_refused(tmp_path: Path, text: str) -> None:
    path = tmp_path / "bad.geojson"
    path.write_text(text)
    with pytest.raises(ValueError):
        buildings.load(path, BBOX, Terrain.from_json({"kind": "flat", "elev_m": 0}))


def test_cli_writes_a_pack(tmp_path: Path) -> None:
    out = tmp_path / "demo"
    pack.main(cli(out, *BUILDING_ARGS, "--downloaded", "2026-12-01"))
    assert sorted(p.name for p in out.iterdir()) == [
        "ATTRIBUTION.md",
        "buildings.json",
        "site.json",
        "terrain.json",
    ]
    site = json.loads((out / "site.json").read_text())
    assert site["id"] == "demo"
    assert site["home"] == pytest.approx({"lat": 47.00045, "lon": 8.50045})
    assert len(site["geofence"]) == 4
    assert site["no_fly"] == []
    assert len(json.loads((out / "buildings.json").read_text())) == 4
    text = (out / "ATTRIBUTION.md").read_text()
    for part in (
        "synthetic test raster",
        "CC0-1.0",
        "synthetic test footprints",
        "ODbL-1.0",
        "2026-12-01",
    ):
        assert part in text


def test_cli_without_buildings_still_attributes(tmp_path: Path) -> None:
    out = tmp_path / "demo"
    pack.main(cli(out, "--home", "47.0003", "8.5004"))
    assert json.loads((out / "buildings.json").read_text()) == []
    assert "CC0-1.0" in (out / "ATTRIBUTION.md").read_text()
    assert json.loads((out / "site.json").read_text())["home"] == {"lat": 47.0003, "lon": 8.5004}


@pytest.mark.parametrize(
    ("name", "extra"),
    [
        ("../evil", ()),
        ("Demo Site", ()),
        ("other", ()),  # does not match the output directory
        ("demo", ("--home", "10", "10")),
        ("demo", ("--buildings", str(GEOJSON))),  # no source or licence
        ("demo", ("--dem-source", " ")),
    ],
)
def test_cli_refuses_bad_input(tmp_path: Path, name: str, extra: tuple[str, ...]) -> None:
    out = tmp_path / "demo"
    with pytest.raises(SystemExit) as exit_info:
        pack.main(cli(out, *extra, name=name))
    assert exit_info.value.code == 2
    assert not out.exists()


def test_cli_refuses_a_non_geotiff(tmp_path: Path) -> None:
    with pytest.raises(SystemExit):
        pack.main(cli(tmp_path / "demo", dem_path=GEOJSON))


def test_pack_refuses_oversized_terrain(tmp_path: Path) -> None:
    terrain = {
        "kind": "grid",
        "lat0": 47.0,
        "lon0": 8.0,
        "dlat": 1e-5,
        "dlon": 1e-5,
        "rows": 600,
        "cols": 600,
        "heights_m": [1234.56] * 360_000,
    }
    out = tmp_path / "big"
    with pytest.raises(ValueError, match="2 MB"):
        pack.write_pack(out, {"id": "big"}, terrain, [], "attribution")
    assert not out.exists()


def test_engine_reads_the_written_terrain(tmp_path: Path) -> None:
    """Load terrain.json through the Rust wheel: a zero-length leg under an impossible
    minimum makes the engine report the AGL it sampled there."""
    out = tmp_path / "demo"
    pack.main(cli(out))
    lat, lon = 47.00043, 8.50046
    home = {"lat": 47.0003, "lon": 8.5003}
    waypoint = {"lat": lat, "lon": lon, "alt_m": 80.0, "action": "none", "hold_s": 0.0}
    far = 0.01
    constraints = {
        "geofence": [
            {"lat": 47 - far, "lon": 8.5 - far},
            {"lat": 47 - far, "lon": 8.5 + far},
            {"lat": 47 + far, "lon": 8.5 + far},
            {"lat": 47 + far, "lon": 8.5 - far},
        ],
        "no_fly": [],
        "ceiling_m": 200.0,
        "min_alt_m": 0.0,
        "max_waypoints": 10,
        "max_leg_m": 1000.0,
        "battery_wh": 500.0,
        "cruise_power_w": 350.0,
        "reserve_pct": 25.0,
    }
    payload = {
        "mission": {
            "mission_id": "m",
            "speed_mps": 5.0,
            "waypoints": [waypoint | {"id": i} for i in ("a", "b")],
            "notes": [],
        },
        "site": {"home": home, "constraints": constraints},
        "terrain": json.loads((out / "terrain.json").read_text()),
        "agl": {"min_agl_m": 1000.0, "max_agl_m": 2000.0},
    }
    violations = json.loads(droneos_engine.validate_mission(json.dumps(payload)))["violations"]
    leg = [v for v in violations if v["code"] == "terrain_clearance" and v["leg"] == 1]
    # alt_m is relative to the ground at home
    want = 80 + plane(home["lat"], home["lon"]) - plane(lat, lon)
    assert leg[0]["measured"] == pytest.approx(want, abs=0.11)


def test_a_self_overlapping_footprint_is_refused() -> None:
    from droneos_sim.world import buildings

    square = [[8.0, 47.0], [8.001, 47.0], [8.001, 47.001], [8.0, 47.001]]
    with pytest.raises(ValueError, match="crosses or repeats"):
        buildings._ring(square + square + square[:1])
    assert len(buildings._ring(square + square[:1])) == 4


def test_an_over_long_title_is_refused() -> None:
    from droneos_sim.world import pack

    with pytest.raises(ValueError, match="500"):
        pack._one_line("--title", "x" * 501)
