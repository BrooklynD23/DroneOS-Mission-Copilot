"""Crop a local GeoTIFF DEM to a box and resample it into ``Terrain::Grid`` JSON.

Boxes are ``(south, west, north, east)`` in WGS84 degrees. Heights are taken to be
metres in the DEM's own vertical datum (EGM2008 for GLO-30, NAVD88 for 3DEP).
"""

import math
from pathlib import Path
from typing import Any

import numpy as np
import rasterio
from rasterio.fill import fillnodata
from rasterio.transform import Affine
from rasterio.warp import Resampling, reproject, transform_bounds
from rasterio.windows import Window

from droneos_sim.geo import M_PER_DEG_LAT

Box = tuple[float, float, float, float]

MAX_SPAN_M = 20_000.0
MAX_MARGIN_M = 2_000.0
MAX_NODES = 1_000_000  # already past the 2 MB terrain cap at 2 bytes a height
MAX_SOURCE_PIXELS = 64_000_000


def outer_box(bbox: Box, margin_m: float) -> Box:
    """Validate ``bbox`` and grow it by ``margin_m`` on every side."""
    south, west, north, east = bbox
    if not (all(map(math.isfinite, bbox)) and -85 <= south < north <= 85):
        raise ValueError("bbox needs finite -85 <= south < north <= 85")
    if not -180 <= west < east <= 180:
        raise ValueError("bbox needs -180 <= west < east <= 180")
    if not 0 <= margin_m <= MAX_MARGIN_M:
        raise ValueError(f"margin must be 0 to {MAX_MARGIN_M:g} m")
    m_per_deg_lon = M_PER_DEG_LAT * math.cos(math.radians((south + north) / 2))
    if max((north - south) * M_PER_DEG_LAT, (east - west) * m_per_deg_lon) > MAX_SPAN_M:
        raise ValueError(f"bbox is wider than a site ({MAX_SPAN_M:g} m)")
    dlat, dlon = margin_m / M_PER_DEG_LAT, margin_m / m_per_deg_lon
    return south - dlat, west - dlon, north + dlat, east + dlon


def local_file(path: Path) -> Path:
    """Refuse anything but an existing local file (GDAL would also open URLs)."""
    if not Path(path).is_file():
        raise ValueError(f"not a file: {path}")
    return Path(path)


def load_grid(path: Path, bbox: Box, margin_m: float, cell_m: float) -> dict[str, Any]:
    """Resample the GeoTIFF at ``path`` to a lat/lon grid with spacing <= ``cell_m``."""
    south, west, north, east = outer_box(bbox, margin_m)
    if not (math.isfinite(cell_m) and cell_m >= 0.5):
        raise ValueError("cell size must be at least 0.5 m")
    m_per_deg_lon = M_PER_DEG_LAT * math.cos(math.radians((south + north) / 2))
    rows = max(2, math.ceil((north - south) * M_PER_DEG_LAT / cell_m - 1e-6) + 1)
    cols = max(2, math.ceil((east - west) * m_per_deg_lon / cell_m - 1e-6) + 1)
    if rows * cols > MAX_NODES:
        raise ValueError(f"{rows}x{cols} grid cannot fit 2 MB; use a larger cell or smaller box")
    dlat, dlon = (north - south) / (rows - 1), (east - west) / (cols - 1)

    with rasterio.open(local_file(path), driver="GTiff") as src:
        if src.crs is None:
            raise ValueError("DEM has no coordinate reference system")
        left, bottom, right, top = transform_bounds(src.crs, "EPSG:4326", *src.bounds)
        eps = 1e-9
        if south < bottom - eps or west < left - eps or north > top + eps or east > right + eps:
            raise ValueError("DEM does not cover the bbox plus margin")
        source, transform = _read_window(src, (south, west, north, east), rows, cols)
        crs = src.crs

    # GDAL wants north-up pixels centred on our nodes; the result is flipped below.
    out = np.full((rows, cols), np.nan, dtype="float32")
    reproject(
        source=source,
        destination=out,
        src_transform=transform,
        src_crs=crs,
        src_nodata=np.nan,
        dst_transform=Affine(dlon, 0, west - dlon / 2, 0, -dlat, north + dlat / 2),
        dst_crs="EPSG:4326",
        dst_nodata=np.nan,
        resampling=Resampling.bilinear,
    )
    valid = np.isfinite(out)
    if not valid.any():
        raise ValueError("DEM has no valid heights in the box")
    if not valid.all():
        out = fillnodata(out, mask=valid, max_search_distance=float(rows + cols))
        if not np.isfinite(out).all():
            raise ValueError("DEM voids could not be filled")
    return {
        "kind": "grid",
        "lat0": south,
        "lon0": west,
        "dlat": dlat,
        "dlon": dlon,
        "rows": rows,
        "cols": cols,
        "heights_m": [round(float(h), 2) for h in out[::-1].ravel()],
    }


def _read_window(
    src: rasterio.DatasetReader, box: Box, rows: int, cols: int
) -> tuple[np.ndarray, Affine]:
    """Read just the source pixels around ``box`` as float32, with NaN for voids."""
    south, west, north, east = box
    bounds = transform_bounds("EPSG:4326", src.crs, west, south, east, north)
    window = src.window(*bounds)
    # room for the resampling kernel, which widens when downsampling
    pad = 2 + 2 * math.ceil(max(window.width / cols, window.height / rows))
    col0 = max(0, math.floor(window.col_off) - pad)
    row0 = max(0, math.floor(window.row_off) - pad)
    col1 = min(src.width, math.ceil(window.col_off + window.width) + pad)
    row1 = min(src.height, math.ceil(window.row_off + window.height) + pad)
    if (col1 - col0) * (row1 - row0) > MAX_SOURCE_PIXELS:
        raise ValueError("DEM window is too large; use a smaller box or a coarser DEM")
    window = Window(col0, row0, col1 - col0, row1 - row0)
    data = src.read(1, window=window, masked=True).astype("float32").filled(np.nan)
    # an untagged sentinel such as -32767 is a void too, not a height
    data[~((data > -500) & (data < 9000))] = np.nan
    return data, src.window_transform(window)
