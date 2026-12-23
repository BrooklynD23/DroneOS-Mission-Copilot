"""Regenerate ``points.laz``: synthetic first returns, noise and a second return.

    python3 -m uv run --project sim python sim/tests/fixtures/world/canopy/make.py

Each row is (node_row, node_col, z_m, class, return_number) on the test grid below.
"""

from pathlib import Path

import laspy
import numpy as np
from pyproj import CRS, Transformer

LAT0, LON0, STEP, ROWS, COLS = 37.74, -119.56, 5e-5, 4, 4
TERRAIN_M = 1200.0
EPSG = 32611  # UTM 11N, metres
POINTS = [
    # every node has bare ground (class 2), then the extras
    *[(r, c, TERRAIN_M, 2, 1) for r in range(ROWS) for c in range(COLS)],
    (1, 1, 1220.0, 5, 1),  # tree top
    (1, 1, 1212.0, 5, 1),  # lower in the same cell
    (1, 2, 1210.0, 5, 1),
    (1, 2, 1900.0, 7, 1),  # low noise class, dropped
    (2, 2, 1800.0, 18, 1),  # high noise class, dropped
    (2, 1, 1250.0, 5, 2),  # not a first return
    (3, 3, 1150.0, 2, 1),  # below terrain: clamped
]


def write(path: Path, points=POINTS, epsg=EPSG) -> None:
    rows, cols, z, klass, ret = map(np.array, zip(*points, strict=True))
    to_crs = Transformer.from_crs(4326, CRS.from_user_input(epsg).to_2d(), always_xy=True)
    x, y = to_crs.transform(LON0 + cols * STEP, LAT0 + rows * STEP)
    header = laspy.LasHeader(point_format=6, version="1.4")
    header.offsets = [np.floor(x.min()), np.floor(y.min()), 0]
    header.scales = [0.001, 0.001, 0.001]
    header.add_crs(CRS.from_user_input(epsg))
    las = laspy.LasData(header)
    las.x, las.y, las.z = x, y, z
    las.classification = klass.astype(np.uint8)
    las.return_number = ret.astype(np.uint8)
    las.number_of_returns = np.full(len(z), 2, np.uint8)
    las.write(path)


if __name__ == "__main__":
    write(Path(__file__).with_name("points.laz"))
