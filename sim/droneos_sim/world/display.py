"""Crop local GeoTIFFs to the site box as a JPEG the viewer can drape on the terrain.

    python -m droneos_sim.world.display --pack public/sites/<id> --id <layer> \\
        --kind orthoimagery|scanned_topo --source <text> --licence <text> <tif> [<tif> ...]

Writes ``display/<layer>.jpg`` (longer side at most 2048 px) and its entry in
``site.json`` with WGS84 bounds. Several GeoTIFFs (tiles, quads) are mosaicked.
Display only: planning never reads these files.
"""

import argparse
import math
import warnings
from pathlib import Path

import numpy as np
import rasterio
from pyproj import CRS
from rasterio.enums import ColorInterp
from rasterio.errors import NotGeoreferencedWarning, RasterioError
from rasterio.transform import Affine, from_bounds
from rasterio.warp import Resampling, reproject, transform_bounds
from rasterio.windows import Window

from droneos_sim.geo import M_PER_DEG_LAT
from droneos_sim.world import pack, regulatory
from droneos_sim.world.dem import MAX_SOURCE_PIXELS, Box, local_file

MAX_SIDE_PX = 2048
MIN_COVERAGE = 0.99
KINDS = ("orthoimagery", "scanned_topo")
QUAD_DEG = 0.125  # USGS 7.5-minute quadrangles


def _box_window(src: rasterio.DatasetReader, box: Box) -> Window:
    """The box in source pixel coordinates; it may reach past the raster."""
    if src.crs is None:
        raise ValueError(f"{src.name} has no coordinate reference system")
    south, west, north, east = box
    return src.window(*transform_bounds("EPSG:4326", src.crs, west, south, east, north))


def _read_rgb(src: rasterio.DatasetReader, box: Box) -> tuple[np.ndarray, Affine] | None:
    """The source pixels around ``box`` as float32 RGB with NaN voids, or None if apart."""
    if any(dtype != "uint8" for dtype in src.dtypes):
        raise ValueError(f"{src.name} is not an 8-bit image")
    window = _box_window(src, box)
    pad = 2 + 2 * math.ceil(max(window.width, window.height) / MAX_SIDE_PX)
    col0 = max(0, math.floor(window.col_off) - pad)
    row0 = max(0, math.floor(window.row_off) - pad)
    col1 = min(src.width, math.ceil(window.col_off + window.width) + pad)
    row1 = min(src.height, math.ceil(window.row_off + window.height) + pad)
    if col1 <= col0 or row1 <= row0:
        return None
    if (col1 - col0) * (row1 - row0) > MAX_SOURCE_PIXELS:
        raise ValueError(f"{src.name}: the box spans too many pixels; downsample it first")
    part = Window(col0, row0, col1 - col0, row1 - row0)
    if src.colorinterp[0] == ColorInterp.palette:  # scanned maps
        table = np.zeros((256, 3), np.uint8)
        for index, colour in src.colormap(1).items():
            table[index] = colour[:3]
        rgb = table[src.read(1, window=part)].transpose(2, 0, 1)
    else:
        rgb = src.read([1, 2, 3] if src.count >= 3 else [1, 1, 1], window=part)
    rgb = rgb.astype("float32")
    rgb[:, src.dataset_mask(window=part) == 0] = np.nan
    return rgb, src.window_transform(part)


def _outside_quad(
    src: rasterio.DatasetReader, target: Affine, shape: tuple[int, int]
) -> np.ndarray:
    """Target pixels outside the 7.5-minute cell at the centre of this scanned quad."""
    datum = CRS.from_user_input(src.crs).geodetic_crs
    west, south, east, north = transform_bounds(src.crs, datum, *src.bounds)
    lon0 = math.floor((west + east) / 2 / QUAD_DEG) * QUAD_DEG
    lat0 = math.floor((south + north) / 2 / QUAD_DEG) * QUAD_DEG
    left, bottom, right, top = transform_bounds(
        datum, "EPSG:4326", lon0, lat0, lon0 + QUAD_DEG, lat0 + QUAD_DEG
    )
    height, width = shape
    lons = target.c + (np.arange(width) + 0.5) * target.a
    lats = target.f + (np.arange(height) + 0.5) * target.e
    return ~np.outer((lats >= bottom) & (lats < top), (lons >= left) & (lons < right))


def render(tifs: list[Path], box: Box, trim_collar: bool = False) -> np.ndarray:
    """``(3, height, width)`` uint8 in plain lat/lon, so ``box`` is its exact bounds."""
    south, west, north, east = box
    tall = (north - south) * M_PER_DEG_LAT
    wide = (east - west) * M_PER_DEG_LAT * math.cos(math.radians((south + north) / 2))

    finest = 0.0  # source pixels along the longer side of the box: never upsample
    for path in tifs:
        with rasterio.open(local_file(path), driver="GTiff") as src:
            window = _box_window(src, box)
            finest = max(finest, window.width, window.height)
    side = max(1, min(MAX_SIDE_PX, math.ceil(finest - 1e-6)))
    width = max(1, round(side * min(1.0, wide / tall)))
    height = max(1, round(side * min(1.0, tall / wide)))

    canvas = np.full((3, height, width), np.nan, dtype="float32")
    target = from_bounds(west, south, east, north, width, height)
    for path in tifs:
        with rasterio.open(local_file(path), driver="GTiff") as src:
            read = _read_rgb(src, box)
            if read is None:
                continue
            warped = np.full_like(canvas, np.nan)
            reproject(
                source=read[0],
                destination=warped,
                src_transform=read[1],
                src_crs=src.crs,
                src_nodata=np.nan,
                dst_transform=target,
                dst_crs="EPSG:4326",
                dst_nodata=np.nan,
                resampling=Resampling.bilinear,
            )
            if trim_collar:
                warped[:, _outside_quad(src, target, (height, width))] = np.nan
        canvas = np.where(np.isfinite(warped), warped, canvas)

    coverage = float(np.isfinite(canvas[0]).mean())
    if coverage < MIN_COVERAGE:
        raise ValueError(f"the GeoTIFFs cover {coverage:.0%} of the box; add the missing ones")
    return np.clip(np.rint(np.nan_to_num(canvas)), 0, 255).astype("uint8")


def _write_jpeg(path: Path, image: np.ndarray) -> None:
    _, height, width = image.shape
    with warnings.catch_warnings():
        # a JPEG carries no georeference; its bounds live in site.json
        warnings.simplefilter("ignore", NotGeoreferencedWarning)
        with rasterio.open(
            path, "w", driver="JPEG", width=width, height=height, count=3, dtype="uint8", quality=85
        ) as dst:
            dst.write(image)


def main(argv: list[str] | None = None) -> None:
    parser = argparse.ArgumentParser(prog="python -m droneos_sim.world.display")
    regulatory.add_arguments(parser)
    parser.add_argument("tifs", nargs="+", type=Path, help="local GeoTIFF files")
    parser.add_argument("--id", required=True, help="layer id")
    parser.add_argument("--kind", required=True, choices=KINDS)
    parser.add_argument(
        "--trim-collar",
        action="store_true",
        help="7.5-minute quads: drop each map's printed margin before mosaicking",
    )
    args = parser.parse_args(argv)
    try:
        if not pack.SITE_ID.fullmatch(args.id):
            raise ValueError("id must be lower-case letters, digits and hyphens (max 64)")
        attribution = regulatory.credit(args.source, args.licence)
        site = regulatory.read_site(args.pack)
        box = regulatory.geofence_box(site)
        image = render(args.tifs, box, args.trim_collar)
        entry = {
            "id": args.id,
            "kind": args.kind,
            "file": f"display/{args.id}.jpg",
            "bounds": dict(zip(("south", "west", "north", "east"), box, strict=True)),
            "attribution": attribution,
        }
        layers = [d for d in site.get("display", []) if d["id"] != args.id]
        (args.pack / "display").mkdir(exist_ok=True)
        _write_jpeg(args.pack / entry["file"], image)
        regulatory.record(
            args, site | {"display": [*layers, entry]}, f"Display {args.id}", args.tifs
        )
    except (ValueError, KeyError, OSError, RasterioError) as err:
        parser.error(str(err))


if __name__ == "__main__":
    main()
