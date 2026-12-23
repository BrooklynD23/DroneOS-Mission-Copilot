"""Numpy bilinear sampler for the ``Terrain`` JSON used by the mission engine.

Part of the oracle, so written from the documented JSON shape and not from the
Rust sampler: ``{"kind": "flat", "elev_m"}`` or ``{"kind": "grid", "lat0",
"lon0", "dlat", "dlon", "rows", "cols", "heights_m"}``, where ``heights_m`` is
row-major and node ``(row, col)`` sits at ``(lat0 + row*dlat, lon0 + col*dlon)``.
Positions outside the grid take the value at the nearest edge.
"""

from dataclasses import dataclass
from typing import Any

import numpy as np


@dataclass(frozen=True)
class Terrain:
    lat0: float
    lon0: float
    dlat: float
    dlon: float
    heights: np.ndarray  # (rows, cols), metres above mean sea level

    @classmethod
    def from_json(cls, data: dict[str, Any]) -> "Terrain":
        """Build a sampler; raises ValueError on anything that is not a usable terrain."""
        if data.get("kind") == "flat":
            # A flat site is a 2x2 grid that clamping extends everywhere.
            lat0, lon0, dlat, dlon = 0.0, 0.0, 1.0, 1.0
            heights = np.full((2, 2), data["elev_m"], dtype=float)
        elif data.get("kind") == "grid":
            lat0, lon0, dlat, dlon = (float(data[k]) for k in ("lat0", "lon0", "dlat", "dlon"))
            rows, cols = data["rows"], data["cols"]
            if rows < 2 or cols < 2 or len(data["heights_m"]) != rows * cols:
                raise ValueError("terrain grid needs rows, cols >= 2 and rows*cols heights")
            heights = np.asarray(data["heights_m"], dtype=float).reshape(rows, cols)
        else:
            raise ValueError(f"unknown terrain kind: {data.get('kind')!r}")
        if not (np.isfinite([lat0, lon0, dlat, dlon]).all() and np.isfinite(heights).all()):
            raise ValueError("terrain values must be finite")
        if dlat <= 0 or dlon <= 0:
            raise ValueError("terrain spacing must be positive")
        return cls(lat0, lon0, dlat, dlon, heights)

    def elevation(self, lat: float, lon: float) -> float:
        """Ground elevation (m AMSL) at ``(lat, lon)``, bilinear between grid nodes."""
        rows, cols = self.heights.shape
        r = float(np.clip((lat - self.lat0) / self.dlat, 0, rows - 1))
        c = float(np.clip((lon - self.lon0) / self.dlon, 0, cols - 1))
        r0, c0 = min(int(r), rows - 2), min(int(c), cols - 2)
        u, v = r - r0, c - c0
        cell = self.heights[r0 : r0 + 2, c0 : c0 + 2]
        return float(np.array([1 - u, u]) @ cell @ np.array([1 - v, v]))
