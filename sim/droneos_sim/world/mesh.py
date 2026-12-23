"""Convert a PLY or OBJ mesh into the engine's mesh JSON for a site pack.

    python -m droneos_sim.world.mesh model.obj --site public/sites/<id> --out mesh.json \
        [--coords odm_georeferencing/coords.txt | --utm-epsg N --utm-offset E N |
         --at LAT LON ALT_AMSL] [--z-offset M]

Output is ``{"vertices": [[e, n, u], ...], "triangles": [[i, j, k], ...]}`` in ENU
metres. The origin is the site pack's ``home`` (site.json lat/lon), projected as
the engine does it (``geo.rs``); ``u = 0`` is the pack terrain's
elevation at home, the zero of ``alt_rel_home_m``. Input meshes must be z-up.
Without a georeference flag, mesh (0, 0, 0) is that origin and axes are ENU.

Model files are untrusted: size, vertex and face counts are capped.
"""

# ponytail: own minimal PLY/OBJ readers instead of `trimesh` (no new dependency,
# no PLAN-01 row). No GLB; OpenDroneMap also writes OBJ and PLY, so use those.

import argparse
import json
import math
import struct
from pathlib import Path
from typing import Any

import numpy as np
from pyproj import Transformer
from pyproj.exceptions import ProjError

from droneos_sim.terrain import Terrain

# The engine reads this mesh, so project as geo.rs `Enu` does (mean-radius sphere),
# not with geo.to_xy's 111320 m/deg: that is 0.11% off, over 0.5 m at 500 m.
M_PER_DEG = 6_371_008.8 * math.pi / 180
MAX_FACES = 50_000  # output cap
MAX_FILE_BYTES = 128 * 1024 * 1024
MAX_INPUT_VERTICES = 2_000_000
MAX_INPUT_FACES = 2_000_000
MAX_EXTENT_M = 20_000.0  # farther from home means a wrong georeference
_MAX_LIST = 255
_PLY_TYPES = {
    "char": "b", "int8": "b", "uchar": "B", "uint8": "B",
    "short": "h", "int16": "h", "ushort": "H", "uint16": "H",
    "int": "i", "int32": "i", "uint": "I", "uint32": "I",
    "float": "f", "float32": "f", "double": "d", "float64": "d",
}  # fmt: skip
_PLY_FORMATS = {"ascii": "", "binary_little_endian": "<", "binary_big_endian": ">"}


def _add_polygon(faces: list, corners: list[int]) -> None:
    """Fan-triangulate one polygon onto ``faces``."""
    if len(corners) < 3:
        raise ValueError("a face needs at least 3 vertices")
    if len(faces) + len(corners) - 2 > MAX_INPUT_FACES:
        raise ValueError(f"more than {MAX_INPUT_FACES} faces")
    faces.extend((corners[0], b, c) for b, c in zip(corners[1:], corners[2:], strict=False))


def _obj(data: bytes) -> tuple[list, list]:
    vertices: list = []
    faces: list = []
    for line in data.splitlines():
        parts = line.split()
        if not parts:
            continue
        if parts[0] == b"v":
            if len(parts) < 4:
                raise ValueError("a vertex needs x y z")
            if len(vertices) >= MAX_INPUT_VERTICES:
                raise ValueError(f"more than {MAX_INPUT_VERTICES} vertices")
            vertices.append((float(parts[1]), float(parts[2]), float(parts[3])))
        elif parts[0] == b"f":
            raw = [int(p.split(b"/")[0]) for p in parts[1 : _MAX_LIST + 2]]
            if len(raw) > _MAX_LIST or 0 in raw:
                raise ValueError("bad face")
            # OBJ is 1-based; negative indices count back from the latest vertex
            _add_polygon(faces, [i - 1 if i > 0 else len(vertices) + i for i in raw])
    return vertices, faces


def _ply_header(data: bytes) -> tuple[str, list, int]:
    """``(byte order or "" for ascii, [(name, count, props)], body offset)``."""
    end = data.find(b"end_header")
    body = data.find(b"\n", end) + 1
    if not data.startswith(b"ply") or end < 0 or body == 0 or end > 65_536:
        raise ValueError("not a PLY file")
    order, elements = None, []
    for line in data[:end].decode("ascii").splitlines()[1:]:
        words = line.split()
        if not words or words[0] in ("comment", "obj_info"):
            continue
        if words[0] == "format":
            order = _PLY_FORMATS[words[1]]
        elif words[0] == "element":
            name, count = words[1], int(words[2])
            cap = MAX_INPUT_FACES if name == "face" else MAX_INPUT_VERTICES
            if not 0 <= count <= cap or len(elements) >= 8:
                raise ValueError(f"PLY element {name!r} count is out of range")
            elements.append((name, count, []))
        elif words[0] == "property" and len(elements[-1][2]) < 64:
            if words[1] == "list":
                prop = (words[4], _PLY_TYPES[words[2]], _PLY_TYPES[words[3]])
            else:
                prop = (words[2], None, _PLY_TYPES[words[1]])
            elements[-1][2].append(prop)
        else:
            raise ValueError("unsupported PLY header line")
    if order is None:
        raise ValueError("PLY has no format line")
    return order, elements, body


def _ply(data: bytes) -> tuple[list, list]:
    order, elements, pos = _ply_header(data)
    lines = iter(data[pos:].splitlines()) if not order else None
    vertices: list = []
    faces: list = []

    def take(code: str, n: int, tokens) -> tuple:
        nonlocal pos
        if tokens is not None:
            cast = float if code in "fd" else int
            return tuple(cast(next(tokens)) for _ in range(n))
        values = struct.unpack_from(f"{order}{n}{code}", data, pos)
        pos += n * struct.calcsize(order + code)
        return values

    for name, count, props in elements:
        for _ in range(count):
            tokens = None if order else iter(next(lines).split())
            record: dict[str, Any] = {}
            for prop, size_code, code in props:
                if size_code is None:
                    record[prop] = take(code, 1, tokens)[0]
                    continue
                n = take(size_code, 1, tokens)[0]
                if not (isinstance(n, int) and 0 <= n <= _MAX_LIST):
                    raise ValueError("PLY list length is out of range")
                record[prop] = take(code, n, tokens)
            if name == "vertex":
                vertices.append((record["x"], record["y"], record["z"]))
            elif name == "face":
                corners = record.get("vertex_indices", record.get("vertex_index"))
                _add_polygon(faces, [int(i) for i in corners])
    return vertices, faces


def read(path: Path) -> tuple[np.ndarray, np.ndarray]:
    """``(vertices (N, 3), triangles (M, 3))`` from a local ``.obj`` or ``.ply``."""
    path = Path(path)
    parse = {".obj": _obj, ".ply": _ply}.get(path.suffix.lower())
    if parse is None:
        raise ValueError("mesh must be a .obj or .ply file")
    if not path.is_file():
        raise ValueError(f"not a file: {path}")
    with path.open("rb") as handle:
        data = handle.read(MAX_FILE_BYTES + 1)
    if len(data) > MAX_FILE_BYTES:
        raise ValueError(f"mesh file is over {MAX_FILE_BYTES} bytes")
    try:
        vertices, faces = parse(data)
        if not vertices or not faces:
            raise ValueError("mesh has no vertices or no faces")
        points = np.array(vertices, dtype=float)
        triangles = np.array(faces, dtype=np.int64)
    except (
        KeyError, IndexError, TypeError, StopIteration, OverflowError, struct.error,
    ) as err:  # fmt: skip
        raise ValueError(f"mesh file is malformed: {err!r}") from err
    if not np.isfinite(points).all():
        raise ValueError("mesh coordinates must be finite")
    if triangles.min() < 0 or triangles.max() >= len(points):
        raise ValueError("face index out of range")
    return points, triangles


def decimate(
    vertices: np.ndarray, faces: np.ndarray, max_faces: int = MAX_FACES
) -> tuple[np.ndarray, np.ndarray]:
    """Vertex clustering on a coarsening grid until at most ``max_faces`` remain."""
    # ponytail: moves surfaces by up to about one cell and can close thin gaps;
    # use quadric decimation if coverage or clearance needs sharper geometry.
    if len(faces) <= max_faces:
        return vertices, faces
    a, b, c = (vertices[faces[:, i]] for i in range(3))
    area = float(np.linalg.norm(np.cross(b - a, c - a), axis=1).sum()) / 2
    if not 0 < area < math.inf:
        raise ValueError("mesh has no usable surface area")
    cell = math.sqrt(area / max_faces)
    low = vertices.min(axis=0)
    while True:
        keys = np.floor((vertices - low) / cell)
        _, cluster = np.unique(keys, axis=0, return_inverse=True)
        cluster = cluster.reshape(-1)
        tris = cluster[faces]
        t0, t1, t2 = tris.T
        tris = tris[(t0 != t1) & (t1 != t2) & (t2 != t0)]
        # drop repeats; rotating (not sorting) keeps each face's winding
        shift = (tris.argmin(axis=1)[:, None] + np.arange(3)) % 3
        tris = np.unique(np.take_along_axis(tris, shift, axis=1), axis=0)
        if len(tris) <= max_faces:
            break
        cell *= 1.25
    if not len(tris):
        raise ValueError("decimation collapsed the whole mesh")
    size = np.bincount(cluster)
    means = np.stack([np.bincount(cluster, vertices[:, i]) / size for i in range(3)], axis=1)
    used, tris = np.unique(tris, return_inverse=True)
    return means[used], tris.reshape(-1, 3)


def read_odm_coords(path: Path) -> tuple[int, tuple[float, float]]:
    """``(EPSG, (east, north) offset)`` from ODM's ``coords.txt`` header."""
    with Path(path).open(encoding="utf-8") as handle:
        first, second = handle.readline(200).split(), handle.readline(200).split()
    if len(first) != 3 or first[:2] != ["WGS84", "UTM"] or len(second) != 2:
        raise ValueError("coords.txt must start with 'WGS84 UTM <zone><N|S>' and 'east north'")
    zone, half = int(first[2][:-1]), first[2][-1]
    if not 1 <= zone <= 60 or half not in "NS":
        raise ValueError(f"bad UTM zone: {first[2]}")
    return (32600 if half == "N" else 32700) + zone, (float(second[0]), float(second[1]))


def _to_xy(lat: Any, lon: Any, home: dict[str, float]) -> tuple[Any, Any]:
    east = (lon - home["lon"]) * M_PER_DEG * math.cos(math.radians(home["lat"]))
    return east, (lat - home["lat"]) * M_PER_DEG


def load_site(site: Path) -> tuple[dict[str, float], float]:
    """``(home, ground elevation at home)`` of a site pack directory."""
    try:
        home = json.loads((Path(site) / "site.json").read_text(encoding="utf-8"))["home"]
        terrain = json.loads((Path(site) / "terrain.json").read_text(encoding="utf-8"))
        return home, Terrain.from_json(terrain).elevation(home["lat"], home["lon"])
    except (KeyError, TypeError) as err:
        raise ValueError(f"not a site pack: {site}") from err


def to_enu(
    vertices: np.ndarray,
    home: dict[str, float],
    ground_m: float,
    *,
    epsg: int | None = None,
    offset: tuple[float, float] = (0.0, 0.0),
    at: tuple[float, float, float] | None = None,
    z_offset_m: float = 0.0,
) -> np.ndarray:
    """Move z-up mesh coordinates into the site's ENU frame (see the module doc).

    With ``epsg``, x/y plus ``offset`` are projected coordinates and z is metres
    AMSL. Otherwise the mesh is metric ENU about ``at`` = (lat, lon, alt AMSL),
    by default home at ground level.
    """
    x, y, z = vertices.T
    if epsg is not None:
        to_wgs84 = Transformer.from_crs(epsg, 4326, always_xy=True)
        lon, lat = to_wgs84.transform(x + offset[0], y + offset[1])
        east, north = _to_xy(np.asarray(lat), np.asarray(lon), home)
    else:
        lat, lon, alt = at or (home["lat"], home["lon"], ground_m)
        de, dn = _to_xy(lat, lon, home)
        east, north, z = x + de, y + dn, z + alt
    return np.stack([east, north, z + z_offset_m - ground_m], axis=1)


def main(argv: list[str] | None = None) -> None:
    parser = argparse.ArgumentParser(prog="python -m droneos_sim.world.mesh")
    parser.add_argument("mesh", help="local .obj or .ply")
    parser.add_argument("--site", required=True, help="site pack directory")
    parser.add_argument("--out", required=True, help="mesh JSON to write")
    where = parser.add_mutually_exclusive_group()
    where.add_argument("--coords", help="ODM odm_georeferencing/coords.txt")
    where.add_argument("--utm-epsg", type=int)
    where.add_argument("--at", nargs=3, type=float, metavar=("LAT", "LON", "ALT_AMSL"))
    parser.add_argument("--utm-offset", nargs=2, type=float, default=(0.0, 0.0))
    parser.add_argument("--z-offset", type=float, default=0.0, help="added to heights, metres")
    args = parser.parse_args(argv)
    try:
        home, ground = load_site(Path(args.site))
        epsg, offset = args.utm_epsg, tuple(args.utm_offset)
        if args.coords:
            epsg, offset = read_odm_coords(Path(args.coords))
        vertices, faces = read(Path(args.mesh))
        enu = to_enu(
            vertices, home, ground,
            epsg=epsg, offset=offset, at=args.at, z_offset_m=args.z_offset,
        )  # fmt: skip
        if not (np.abs(enu) <= MAX_EXTENT_M).all():
            raise ValueError("mesh lands over 20 km from home; check the georeference flags")
        enu, faces = decimate(enu, faces)
        data = {"vertices": np.round(enu, 3).tolist(), "triangles": faces.tolist()}
        text = json.dumps(data, separators=(",", ":"), allow_nan=False)
        Path(args.out).write_text(text + "\n", encoding="utf-8")
    except (ValueError, OSError, ProjError) as err:
        parser.error(str(err))


if __name__ == "__main__":
    main()
