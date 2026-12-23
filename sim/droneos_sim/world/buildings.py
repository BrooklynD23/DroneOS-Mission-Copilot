"""Building footprints with heights from an Overture or OSM GeoJSON export."""

import json
import math
from pathlib import Path
from typing import Any

import shapely

from droneos_sim.terrain import Terrain
from droneos_sim.world.dem import Box, local_file

DEFAULT_HEIGHT_M = 6.0
FLOOR_M = 3.0
MAX_HEIGHT_M = 1000.0
MAX_FILE_BYTES = 64 * 1024 * 1024
MAX_BUILDINGS = 20_000


def _positive(value: Any) -> float | None:
    """A usable number from a GeoJSON property (OSM stores strings like ``"12 m"``)."""
    if isinstance(value, bool):
        return None
    if isinstance(value, str):
        value = value.strip().removesuffix("m")
    try:
        number = float(value)
    except (TypeError, ValueError, OverflowError):
        return None
    return number if math.isfinite(number) and number > 0 else None


def height_m(props: dict[str, Any]) -> float:
    """``height``, else ``num_floors`` x 3, else ``building:levels`` x 3, else 6 m."""
    for key, scale in (("height", 1.0), ("num_floors", FLOOR_M), ("building:levels", FLOOR_M)):
        number = _positive(props.get(key))
        if number is not None and number * scale <= MAX_HEIGHT_M:
            return number * scale
    return DEFAULT_HEIGHT_M


def _ring(coords: Any) -> list[tuple[float, float]]:
    """An outer GeoJSON ring as open ``(lat, lon)`` vertices."""
    points = [(float(p[1]), float(p[0])) for p in coords]
    if not all(-90 <= lat <= 90 and -180 <= lon <= 180 for lat, lon in points):
        raise ValueError("coordinate out of range")
    if len(points) > 1 and points[0] == points[-1]:
        points.pop()
    if len(set(points)) < 3:
        raise ValueError("footprint needs 3 distinct vertices")
    if not shapely.Polygon(points).is_valid:
        raise ValueError("footprint outline crosses or repeats itself")
    return points


def _outer_rings(feature: dict[str, Any]) -> list[list[tuple[float, float]]]:
    # ponytail: holes (courtyards) are filled in, which only makes obstacles bigger.
    geometry = feature.get("geometry") or {}
    kind = geometry.get("type")
    if kind == "Polygon":
        return [_ring(geometry["coordinates"][0])]
    if kind == "MultiPolygon":
        return [_ring(part[0]) for part in geometry["coordinates"]]
    return []


def load(path: Path, box: Box, terrain: Terrain) -> list[dict[str, Any]]:
    """Footprints touching ``box`` as ``{id, footprint, base_m, height_m}``."""
    if local_file(path).stat().st_size > MAX_FILE_BYTES:
        raise ValueError("buildings file is over 64 MB; export a smaller area")
    try:
        data = json.loads(Path(path).read_text(encoding="utf-8"))
        features = data["features"]
        if data["type"] != "FeatureCollection" or not isinstance(features, list):
            raise ValueError
    except (ValueError, KeyError, TypeError, RecursionError) as err:
        raise ValueError("buildings file is not a GeoJSON FeatureCollection") from err

    south, west, north, east = box
    out: list[dict[str, Any]] = []
    seen: set[str] = set()
    for index, feature in enumerate(features):
        try:
            props = feature.get("properties") or {}
            rings = _outer_rings(feature)
            raw_id = feature.get("id") or props.get("id") or props.get("@id") or f"b{index}"
            height = height_m(props)
        except (ValueError, KeyError, TypeError, IndexError, AttributeError) as err:
            raise ValueError(f"buildings feature {index} is malformed: {err}") from err
        for points in rings:
            lats, lons = zip(*points, strict=True)
            if max(lats) < south or min(lats) > north or max(lons) < west or min(lons) > east:
                continue
            ident, n = str(raw_id), 1
            while ident in seen:
                ident, n = f"{raw_id}-{n}", n + 1
            seen.add(ident)
            out.append(
                {
                    "id": ident,
                    "footprint": [{"lat": lat, "lon": lon} for lat, lon in points],
                    # ponytail: lowest vertex, as OSM measures height; on steep
                    # ground the roof may sit a little higher than base + height.
                    "base_m": round(min(terrain.elevation(*p) for p in points), 2),
                    "height_m": round(height, 2),
                }
            )
            if len(out) > MAX_BUILDINGS:
                raise ValueError(f"more than {MAX_BUILDINGS} buildings; use a smaller box")
    return out
