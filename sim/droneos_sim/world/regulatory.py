"""The ``regulatory`` block of national-park packs, and the shared pack-record step (T10.5).

``canopy`` and ``display`` finish every pack through :func:`record`, which marks it as a
national-park pack unless the owner passes ``--not-national-park``.
"""

import argparse
import datetime
import json
import re
from pathlib import Path
from typing import Any

from droneos_sim.world.dem import Box

NATIONAL_PARK = {
    "flight_prohibited": True,
    "authority": "NPS RM-60 ch. 12; 36 CFR 1.5",
    "note": (
        "Simulation only. Launching, landing or operating a drone in this national park is "
        "prohibited without the superintendent's written approval."
    ),
}


def add_arguments(parser: argparse.ArgumentParser) -> None:
    """The options every step that adds a source to a pack shares."""
    parser.add_argument("--pack", required=True, type=Path, help="directory written by world.pack")
    parser.add_argument("--source", required=True)
    parser.add_argument("--licence", required=True)
    parser.add_argument("--downloaded", type=datetime.date.fromisoformat, metavar="YYYY-MM-DD")
    parser.add_argument(
        "--not-national-park",
        dest="national_park",
        action="store_false",
        help="leave out the flight-prohibited block that is added by default",
    )


def credit(source: str, licence: str) -> str:
    """``source (licence)`` on one line; both are required."""
    parts = [" ".join(text.split()) for text in (source, licence)]
    if not all(parts):
        raise ValueError("--source and --licence must not be blank")
    return f"{parts[0]} ({parts[1]})"


def read_site(pack_dir: Path) -> dict[str, Any]:
    return json.loads((pack_dir / "site.json").read_text(encoding="utf-8"))


def geofence_box(site: dict[str, Any]) -> Box:
    """``(south, west, north, east)`` of the pack's geofence, which is the site box."""
    lats = [p["lat"] for p in site["geofence"]]
    lons = [p["lon"] for p in site["geofence"]]
    return min(lats), min(lons), max(lats), max(lons)


def record(
    args: argparse.Namespace,
    site: dict[str, Any],
    title: str,
    inputs: list[Path],
) -> None:
    """Attribute a new source in ``site.json`` and ``ATTRIBUTION.md``; re-runs replace it."""
    line = f"{title}: {credit(args.source, args.licence)}"
    others = [a for a in site.get("attribution", []) if not a.startswith(f"{title}: ")]
    site = site | {"attribution": [*others, line]}
    if args.national_park:
        site["regulatory"] = dict(NATIONAL_PARK)

    path = args.pack / "ATTRIBUTION.md"
    text = path.read_text(encoding="utf-8")
    text = re.sub(rf"(?ms)^## {re.escape(title)}\n.*?(?=^## |\Z)", "", text).rstrip("\n")
    section = [
        f"## {title}",
        "",
        f"- Source: {' '.join(args.source.split())}",
        f"- Licence: {' '.join(args.licence.split())}",
        f"- Input files: {', '.join(p.name for p in inputs)}",
        f"- Source data downloaded: {args.downloaded or 'not recorded'}",
        f"- Added: {datetime.date.today().isoformat()}",
    ]
    path.write_text(text + "\n\n" + "\n".join(section) + "\n", encoding="utf-8")
    (args.pack / "site.json").write_text(
        json.dumps(site, indent=2, allow_nan=False) + "\n", encoding="utf-8"
    )
