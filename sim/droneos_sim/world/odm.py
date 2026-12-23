"""Run OpenDroneMap (Docker, local only) on the frames of a recorded replay.

    python -m droneos_sim.world.odm --replay public/replays/<id> \
        --site public/sites/<id> --out <dir> [--image opendronemap/odm] [--dry-run]

Writes ``<dir>/project/{images/, geo.txt}`` with each frame's telemetry position,
then runs ODM. Only JPEG frames work: synthetic replays have SVG frames. See
HUMAN-07; never run by the app or CI.
"""

# ponytail: the Docker invocation is UNVERIFIED (never run); positions only, no
# camera orientation, so expect to adjust ODM options on the first real dataset.

import argparse
import json
import re
import shutil
import subprocess
from collections.abc import Callable
from pathlib import Path

from droneos_sim.world.mesh import load_site


def prepare(replay: Path, site: Path, out: Path) -> Path:
    """Copy the frames and write ``geo.txt`` (``image lon lat alt_amsl``)."""
    manifest = json.loads((replay / "manifest.json").read_text(encoding="utf-8"))
    if manifest.get("frame_ext") != "jpg":
        raise ValueError("ODM needs JPEG frames (a recorded SITL replay, HUMAN-05)")
    _, ground = load_site(site)
    frames = []
    for line in (replay / "telemetry.jsonl").read_text(encoding="utf-8").splitlines():
        row = json.loads(line)
        frame = row.get("frame_id")
        if frame is None:
            continue
        if not re.fullmatch(r"[0-9]{1,8}", str(frame)):
            raise ValueError("frame_id must be digits")
        lon, lat, alt = float(row["lon"]), float(row["lat"]), ground + float(row["alt_m"])
        frames.append((f"{frame}.jpg", f"{lon} {lat} {round(alt, 2)}"))
    if not frames:
        raise ValueError("replay has no frames")
    project = out / "project"
    (project / "images").mkdir(parents=True)  # refuses to mix with an old run
    for name, _ in frames:
        shutil.copyfile(replay / "frames" / name, project / "images" / name)
    lines = ["EPSG:4326", *(f"{name} {position}" for name, position in frames)]
    (project / "geo.txt").write_text("\n".join(lines) + "\n", encoding="utf-8")
    return project


def command(out: Path, image: str) -> list[str]:
    return [
        "docker", "run", "--rm", "-v", f"{out.resolve()}:/datasets", image,
        "--project-path", "/datasets", "project", "--geo", "/datasets/project/geo.txt",
    ]  # fmt: skip


def main(argv: list[str] | None = None, run: Callable = subprocess.run) -> None:
    parser = argparse.ArgumentParser(prog="python -m droneos_sim.world.odm")
    parser.add_argument("--replay", required=True, help="replay directory with JPEG frames")
    parser.add_argument("--site", required=True, help="site pack directory")
    parser.add_argument("--out", required=True, help="working directory for ODM")
    parser.add_argument("--image", default="opendronemap/odm")
    parser.add_argument("--dry-run", action="store_true", help="prepare and print, no Docker")
    args = parser.parse_args(argv)
    out = Path(args.out)
    try:
        if args.image.startswith("-"):
            raise ValueError("bad image name")
        prepare(Path(args.replay), Path(args.site), out)
        argv_docker = command(out, args.image)
        print(" ".join(argv_docker))
        if not args.dry_run:
            run(argv_docker, check=True)
    except (ValueError, KeyError, TypeError, OSError, subprocess.CalledProcessError) as err:
        parser.error(str(err))


if __name__ == "__main__":
    main()
