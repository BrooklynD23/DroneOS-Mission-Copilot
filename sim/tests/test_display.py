"""Display rasters (T10.5): crop to the site box, cap the size, record bounds and credit."""

import json
from pathlib import Path

import numpy as np
import pytest
import rasterio
from rasterio.transform import from_bounds

from droneos_sim.world import display, pack, regulatory

# south, west, north, east
BOX = (37.74, -119.56, 37.75, -119.55)
SOURCE = ("--source", "synthetic image", "--licence", "public domain")


def make_pack(tmp_path: Path) -> Path:
    out = tmp_path / "demo"
    south, west, north, east = BOX
    corners = [(south, west), (south, east), (north, east), (north, west)]
    site = {
        "id": "demo",
        "geofence": [{"lat": a, "lon": b} for a, b in corners],
        "attribution": [],
    }
    pack.write_pack(out, site, {"kind": "flat", "elev_m": 0}, [], "# Attribution: demo\n")
    return out


def tif(path: Path, data: np.ndarray, bounds=BOX, colormap=None) -> Path:
    south, west, north, east = bounds
    bands, height, width = data.shape
    with rasterio.open(
        path,
        "w",
        driver="GTiff",
        width=width,
        height=height,
        count=bands,
        dtype=data.dtype,
        crs="EPSG:4326",
        transform=from_bounds(west, south, east, north, width, height),
    ) as dst:
        dst.write(data)
        if colormap:
            dst.write_colormap(1, colormap)
    return path


def rgb(size: int, colour: tuple[int, ...]) -> np.ndarray:
    return np.tile(np.array(colour, np.uint8)[:, None, None], (1, size, size))


def read_jpg(path: Path) -> np.ndarray:
    with rasterio.open(path) as src:
        return src.read()


def run(out: Path, *tifs: Path, extra: tuple[str, ...] = ()) -> None:
    display.main(
        ["--pack", str(out), "--id", "ortho", "--kind", "orthoimagery", *map(str, tifs)]
        + [*SOURCE, *extra]
    )


def test_crop_bounds_and_size_cap(tmp_path: Path) -> None:
    out = make_pack(tmp_path)
    # four times the box in each direction and finer than the cap: red inside, blue outside
    wide = (37.735, -119.565, 37.755, -119.545)
    data = rgb(6000, (0, 0, 255))
    data[:, 1500:4500, 1500:4500] = np.array([255, 0, 0], np.uint8)[:, None, None]
    run(out, tif(tmp_path / "a.tif", data, wide))

    site = json.loads((out / "site.json").read_text())
    (entry,) = site["display"]
    assert entry == {
        "id": "ortho",
        "kind": "orthoimagery",
        "file": "display/ortho.jpg",
        "bounds": {"south": 37.74, "west": -119.56, "north": 37.75, "east": -119.55},
        "attribution": "synthetic image (public domain)",
    }
    image = read_jpg(out / entry["file"])
    bands, height, width = image.shape
    assert bands == 3
    assert max(height, width) == 2048
    # the box is taller than wide on the ground
    assert width / height == pytest.approx(0.7908, abs=0.01)
    assert image[:, 10:-10, 10:-10].mean(axis=(1, 2)) == pytest.approx([255, 0, 0], abs=3)


def test_small_source_is_not_upsampled(tmp_path: Path) -> None:
    out = make_pack(tmp_path)
    run(out, tif(tmp_path / "a.tif", rgb(100, (9, 99, 199))))
    assert max(read_jpg(out / "display" / "ortho.jpg").shape[1:]) == 100


def test_quads_are_mosaicked_and_palettes_expanded(tmp_path: Path) -> None:
    south, west, north, east = BOX
    mid = (south + north) / 2
    index = np.ones((1, 100, 100), np.uint8)
    palette = {1: (0, 200, 0, 255)}
    a = tif(tmp_path / "s.tif", index, (south, west, mid, east), palette)
    b = tif(tmp_path / "n.tif", rgb(100, (0, 200, 0)), (mid, west, north, east))
    out = make_pack(tmp_path)
    run(out, a, b)
    image = read_jpg(out / "display" / "ortho.jpg")
    assert image.mean(axis=(1, 2)) == pytest.approx([0, 200, 0], abs=4)


def test_grey_and_extra_bands(tmp_path: Path) -> None:
    out = make_pack(tmp_path)
    run(out, tif(tmp_path / "g.tif", np.full((1, 50, 50), 128, np.uint8)))
    assert read_jpg(out / "display" / "ortho.jpg").mean(axis=(1, 2)) == pytest.approx(
        [128] * 3, abs=2
    )
    rgbn = np.concatenate([rgb(50, (10, 20, 30)), np.full((1, 50, 50), 250, np.uint8)])
    run(out, tif(tmp_path / "n.tif", rgbn))
    assert read_jpg(out / "display" / "ortho.jpg").mean(axis=(1, 2)) == pytest.approx(
        [10, 20, 30], abs=3
    )


def test_attribution_lines_and_regulatory(tmp_path: Path) -> None:
    out = make_pack(tmp_path)
    source = tif(tmp_path / "a.tif", rgb(50, (1, 2, 3)))
    for _ in range(2):
        run(out, source)
    display.main(
        ["--pack", str(out), "--id", "topo", "--kind", "scanned_topo", str(source), *SOURCE]
    )
    site = json.loads((out / "site.json").read_text())
    assert [d["id"] for d in site["display"]] == ["ortho", "topo"]
    assert site["regulatory"] == regulatory.NATIONAL_PARK
    assert site["attribution"] == [
        "Display ortho: synthetic image (public domain)",
        "Display topo: synthetic image (public domain)",
    ]
    text = (out / "ATTRIBUTION.md").read_text()
    assert text.count("## Display ortho") == 1
    assert "## Display topo" in text and "a.tif" in text


@pytest.mark.parametrize(
    ("data", "bounds", "extra"),
    [
        (rgb(50, (1, 2, 3)), (37.74, -119.56, 37.745, -119.55), ()),  # half covered
        (np.ones((3, 50, 50), np.uint16), BOX, ()),  # not 8-bit
        (rgb(50, (1, 2, 3)), BOX, ("--licence", " ")),
        (rgb(50, (1, 2, 3)), BOX, ("--id", "../evil")),
    ],
)
def test_bad_input_is_refused(tmp_path: Path, data, bounds, extra) -> None:
    out = make_pack(tmp_path)
    before = (out / "site.json").read_text()
    with pytest.raises(SystemExit) as exit_info:
        run(out, tif(tmp_path / "a.tif", data, bounds), extra=extra)
    assert exit_info.value.code == 2
    assert (out / "site.json").read_text() == before
    assert not (out / "display").exists()


def test_missing_file_is_refused(tmp_path: Path) -> None:
    with pytest.raises(SystemExit):
        run(make_pack(tmp_path), tmp_path / "none.tif")


def test_quad_collars_are_trimmed(tmp_path: Path) -> None:
    """The box crosses 37.75 N, where one 7.5-minute quad ends and the next begins."""
    south, west, north, east = 37.745, -119.56, 37.755, -119.55
    quads = []
    for name, lo, hi in (("s", 37.625, 37.75), ("n", 37.75, 37.875)):
        # a green map with a white printed margin 0.01 degree wide around it
        bounds = (lo - 0.01, -119.635, hi + 0.01, -119.49)
        height, width = 1450, 1450
        data = rgb(width, (255, 255, 255))
        edge_y = round(height * 0.01 / (bounds[2] - bounds[0]))
        edge_x = round(width * 0.01 / (bounds[3] - bounds[1]))
        data[:, edge_y:-edge_y, edge_x:-edge_x] = np.array([0, 200, 0], np.uint8)[:, None, None]
        quads.append(tif(tmp_path / f"{name}.tif", data, bounds))
    corners = [(south, west), (south, east), (north, east), (north, west)]
    out = make_pack(tmp_path)
    site = json.loads((out / "site.json").read_text())
    site["geofence"] = [{"lat": a, "lon": b} for a, b in corners]
    (out / "site.json").write_text(json.dumps(site))

    run(out, *quads, extra=("--trim-collar",))
    image = read_jpg(out / "display" / "ortho.jpg").astype(int)
    assert image[0].max() < 60  # no white margin left anywhere
    assert image[1].min() > 150
