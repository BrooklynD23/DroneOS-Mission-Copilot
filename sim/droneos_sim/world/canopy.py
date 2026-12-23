"""Top surface (terrain plus canopy) from lidar tiles, on the grid of ``terrain.json``.

    python -m droneos_sim.world.canopy --pack public/sites/<id> --source <text> \\
        --licence <text> <tile.laz> [<tile.laz> ...]

Writes ``surface.json``: the highest first return nearest each grid node, noise classes
dropped, never below the terrain. The vertical datum must match the DEM's.
"""

import argparse
import json
from pathlib import Path
from typing import Any

import laspy
import numpy as np
from pyproj import CRS, Transformer
from pyproj.exceptions import ProjError

from droneos_sim.world import pack, regulatory
from droneos_sim.world.dem import Box, local_file

NOISE_CLASSES = (7, 18)
CHUNK_POINTS = 1_000_000
MIN_COVERAGE = 0.9
# median height above the terrain outside this range means wrong units or datum
MEDIAN_RANGE_M = (-5.0, 100.0)


def _horizontal_and_z_factor(header: laspy.LasHeader, path: Path) -> tuple[CRS, float]:
    """The tile's horizontal CRS and the factor that turns its z values into metres."""
    crs = header.parse_crs()
    if crs is None:
        raise ValueError(f"{path.name} has no coordinate reference system")
    if crs.is_compound:
        horizontal, vertical = crs.sub_crs_list[:2]
        return horizontal, vertical.axis_info[0].unit_conversion_factor
    if len(crs.axis_info) == 3:
        return crs.to_2d(), crs.axis_info[2].unit_conversion_factor
    if not crs.is_projected:
        raise ValueError(f"{path.name} does not say what unit its heights are in")
    # ponytail: no vertical CRS means z shares the horizontal unit, as USGS tiles do;
    # the median check below catches a wrong guess.
    return crs, crs.axis_info[0].unit_conversion_factor


def load_surface(
    tiles: list[Path], terrain: dict[str, Any], box: Box, min_coverage: float = MIN_COVERAGE
) -> dict[str, Any]:
    """``terrain`` raised to the highest usable first return around each node."""
    if terrain.get("kind") != "grid":
        raise ValueError("terrain.json must be a grid")
    rows, cols = terrain["rows"], terrain["cols"]
    lat0, lon0, dlat, dlon = (terrain[k] for k in ("lat0", "lon0", "dlat", "dlon"))
    ground = np.asarray(terrain["heights_m"], dtype="float64")
    # ponytail: no further outlier filtering; upgrade = a PDAL pipeline.
    top = np.full(rows * cols, -np.inf)
    for path in tiles:
        with laspy.open(local_file(path)) as reader:
            crs, z_factor = _horizontal_and_z_factor(reader.header, path)
            to_wgs84 = Transformer.from_crs(crs, "EPSG:4326", always_xy=True)
            for points in reader.chunk_iterator(CHUNK_POINTS):
                keep = np.asarray(points.return_number) == 1
                keep &= ~np.isin(np.asarray(points.classification), NOISE_CLASSES)
                keep &= ~np.asarray(points.withheld, dtype=bool)
                lon, lat = to_wgs84.transform(
                    np.asarray(points.x)[keep], np.asarray(points.y)[keep]
                )
                row = np.rint((lat - lat0) / dlat)
                col = np.rint((lon - lon0) / dlon)
                inside = (row >= 0) & (row < rows) & (col >= 0) & (col < cols)
                node = row[inside].astype(int) * cols + col[inside].astype(int)
                np.maximum.at(top, node, np.asarray(points.z)[keep][inside] * z_factor)

    south, west, north, east = box
    lats = lat0 + np.arange(rows) * dlat
    lons = lon0 + np.arange(cols) * dlon
    in_box = np.outer(
        (lats >= south - 1e-9) & (lats <= north + 1e-9),
        (lons >= west - 1e-9) & (lons <= east + 1e-9),
    ).ravel()
    seen = np.isfinite(top)
    coverage = float(seen[in_box].mean()) if in_box.any() else 0.0
    if coverage < min_coverage or not seen[in_box].any():
        raise ValueError(
            f"points cover {coverage:.0%} of the box, under {min_coverage:.0%}; "
            "add the missing tiles"
        )
    median = float(np.median((top - ground)[seen & in_box]))
    if not MEDIAN_RANGE_M[0] <= median <= MEDIAN_RANGE_M[1]:
        raise ValueError(
            f"median first return is {median:.0f} m above the terrain; check units and datum"
        )
    surface = np.maximum(top, ground)
    return terrain | {"heights_m": [round(float(h), 2) for h in surface]}


def main(argv: list[str] | None = None) -> None:
    parser = argparse.ArgumentParser(prog="python -m droneos_sim.world.canopy")
    regulatory.add_arguments(parser)
    parser.add_argument("tiles", nargs="+", type=Path, help="local LAZ or LAS files")
    parser.add_argument("--min-coverage", type=float, default=MIN_COVERAGE)
    args = parser.parse_args(argv)
    try:
        regulatory.credit(args.source, args.licence)
        site = regulatory.read_site(args.pack)
        terrain = json.loads((args.pack / "terrain.json").read_text(encoding="utf-8"))
        surface = load_surface(
            args.tiles, terrain, regulatory.geofence_box(site), args.min_coverage
        )
        text = pack._dump(surface)
        if len(text.encode()) > pack.MAX_TERRAIN_BYTES:
            raise ValueError("surface.json would be over 2 MB; rebuild with a larger cell")
        regulatory.record(args, site, "Canopy surface", args.tiles)
        (args.pack / "surface.json").write_text(text, encoding="utf-8")
    except (ValueError, KeyError, OSError, ProjError, laspy.errors.LaspyException) as err:
        parser.error(str(err))


if __name__ == "__main__":
    main()
