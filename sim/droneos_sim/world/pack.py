"""Build a site pack from local files.

    python -m droneos_sim.world.pack --name <id> --bbox S W N E --dem <tif> \\
        --dem-source <text> --dem-licence <text> [--buildings <geojson> \\
        --buildings-source <text> --buildings-licence <text>] --out public/sites/<id>

Writes ``site.json``, ``terrain.json``, ``buildings.json`` and ``ATTRIBUTION.md``.
"""

import argparse
import datetime
import json
import re
from pathlib import Path
from typing import Any

from rasterio.errors import RasterioError

from droneos_sim.terrain import Terrain
from droneos_sim.world import buildings, dem

MAX_TERRAIN_BYTES = 2 * 1024 * 1024
SITE_ID = re.compile(r"[a-z0-9][a-z0-9-]{0,63}")


def _dump(value: Any) -> str:
    return json.dumps(value, separators=(",", ":"), allow_nan=False) + "\n"


def write_pack(
    out: Path,
    site: dict[str, Any],
    terrain: dict[str, Any],
    footprints: list[dict[str, Any]],
    attribution: str,
) -> None:
    """Write the four pack files; nothing is written if the terrain is too big."""
    files = {
        "site.json": json.dumps(site, indent=2, allow_nan=False) + "\n",
        "terrain.json": _dump(terrain),
        "buildings.json": _dump(footprints),
        "ATTRIBUTION.md": attribution,
    }
    size = len(files["terrain.json"].encode())
    if size > MAX_TERRAIN_BYTES:
        raise ValueError(f"terrain.json would be {size} bytes, over 2 MB; use a larger cell")
    out.mkdir(parents=True, exist_ok=True)
    for name, text in files.items():
        (out / name).write_text(text, encoding="utf-8")


def _one_line(flag: str, text: str | None) -> str:
    line = " ".join((text or "").split())
    if not line:
        raise ValueError(f"{flag} is required and must not be blank")
    if len(line) > 500:  # the site loader's limit
        raise ValueError(f"{flag} must be at most 500 characters")
    return line


def _build(args: argparse.Namespace) -> None:
    out = Path(args.out)
    if not SITE_ID.fullmatch(args.name):
        raise ValueError("name must be lower-case letters, digits and hyphens (max 64)")
    if out.resolve().name != args.name:
        raise ValueError("the --out directory must be named after --name")
    bbox = tuple(args.bbox)
    box = dem.outer_box(bbox, args.margin_m)
    south, west, north, east = bbox
    lat, lon = args.home or (round((south + north) / 2, 7), round((west + east) / 2, 7))
    if not (south <= lat <= north and west <= lon <= east):
        raise ValueError("home must be inside the bbox")

    sources = [
        (
            "Terrain",
            args.dem,
            _one_line("--dem-source", args.dem_source),
            _one_line("--dem-licence", args.dem_licence),
        )
    ]
    if args.buildings:
        sources.append(
            (
                "Buildings",
                args.buildings,
                _one_line("--buildings-source", args.buildings_source),
                _one_line("--buildings-licence", args.buildings_licence),
            )
        )

    terrain = dem.load_grid(Path(args.dem), bbox, args.margin_m, args.cell_m)
    footprints = (
        buildings.load(Path(args.buildings), box, Terrain.from_json(terrain))
        if args.buildings
        else []
    )
    corners = [(south, west), (south, east), (north, east), (north, west)]
    site = {
        "id": args.name,
        "title": _one_line("--title", args.title or args.name),
        "home": {"lat": lat, "lon": lon},
        "geofence": [{"lat": a, "lon": b} for a, b in corners],
        "no_fly": [],
        "ceiling_m": 120,
        "agl_band_m": [5, 120],
        "attribution": [f"{kind}: {source} ({licence})" for kind, _, source, licence in sources],
    }
    lines = [f"# Attribution: {args.name}", ""]
    for kind, path, source, licence in sources:
        lines += [
            f"## {kind}",
            "",
            f"- Source: {source}",
            f"- Licence: {licence}",
            f"- Input file: {Path(path).name}",
            "",
        ]
    lines += [
        f"- Source data downloaded: {args.downloaded or 'not recorded'}",
        f"- Pack built: {datetime.date.today().isoformat()}",
        "",
    ]
    write_pack(out, site, terrain, footprints, "\n".join(lines))


def main(argv: list[str] | None = None) -> None:
    parser = argparse.ArgumentParser(prog="python -m droneos_sim.world.pack")
    parser.add_argument("--name", required=True, help="site id")
    parser.add_argument(
        "--bbox", required=True, nargs=4, type=float, metavar=("SOUTH", "WEST", "NORTH", "EAST")
    )
    parser.add_argument("--dem", required=True, help="local GeoTIFF")
    parser.add_argument("--dem-source")
    parser.add_argument("--dem-licence")
    parser.add_argument("--buildings", help="local GeoJSON (Overture or OSM)")
    parser.add_argument("--buildings-source")
    parser.add_argument("--buildings-licence")
    parser.add_argument("--out", required=True, help="pack directory, named after --name")
    parser.add_argument("--title")
    parser.add_argument("--home", nargs=2, type=float, metavar=("LAT", "LON"))
    parser.add_argument("--margin-m", type=float, default=100.0)
    parser.add_argument("--cell-m", type=float, default=10.0)
    parser.add_argument("--downloaded", type=datetime.date.fromisoformat, metavar="YYYY-MM-DD")
    args = parser.parse_args(argv)
    try:
        _build(args)
    except (ValueError, OSError, RasterioError) as err:
        parser.error(str(err))


if __name__ == "__main__":
    main()
