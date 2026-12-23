"""Mesh import (PLY/OBJ to engine mesh JSON) and the offline ODM wrapper."""

import json
import struct

import numpy as np
import pytest
from pyproj import Transformer

from droneos_sim.world import mesh, odm

HOME = {"lat": 47.397742, "lon": 8.545594}
CORNERS = [(x, y, z) for z in (0, 1) for y in (0, 1) for x in (0, 1)]
QUADS = [
    (1, 3, 4, 2),
    (5, 6, 8, 7),
    (1, 2, 6, 5),
    (3, 7, 8, 4),
    (1, 5, 7, 3),
    (2, 4, 8, 6),
]
TRIS = [t for a, b, c, d in QUADS for t in ([a - 1, b - 1, c - 1], [a - 1, c - 1, d - 1])]
OBJ = "# cube\n" + "".join(f"v {x} {y} {z}\n" for x, y, z in CORNERS)
OBJ += "".join(f"f {a}/1/1 {b}/1/1 {c}/1/1 {d}/1/1\n" for a, b, c, d in QUADS)


def put(tmp_path, name, data):
    path = tmp_path / name
    path.write_bytes(data.encode() if isinstance(data, str) else data)
    return path


def pack_dir(tmp_path, elev=488.0):
    site = tmp_path / "site"
    site.mkdir()
    (site / "site.json").write_text(json.dumps({"home": HOME}))
    (site / "terrain.json").write_text(json.dumps({"kind": "flat", "elev_m": elev}))
    return site


def ply(fmt):
    head = (
        f"ply\nformat {fmt} 1.0\ncomment cube\nelement vertex 8\nproperty float x\n"
        "property float y\nproperty float z\nproperty uchar red\nelement face 12\n"
        "property list uchar int vertex_indices\nend_header\n"
    ).encode()
    if fmt == "ascii":
        rows = [f"{x} {y} {z} 0" for x, y, z in CORNERS]
        rows += [f"3 {a} {b} {c}" for a, b, c in TRIS]
        return head + ("\n".join(rows) + "\n").encode()
    e = "<" if fmt == "binary_little_endian" else ">"
    body = b"".join(struct.pack(e + "fffB", *p, 0) for p in CORNERS)
    return head + body + b"".join(struct.pack(e + "B3i", 3, *t) for t in TRIS)


def test_obj_cube_to_json(tmp_path):
    out = tmp_path / "cube.json"
    mesh.main([str(put(tmp_path, "cube.obj", OBJ)), "--site", str(pack_dir(tmp_path)),
               "--out", str(out)])  # fmt: skip
    data = json.loads(out.read_text())
    assert data == {"vertices": [list(map(float, p)) for p in CORNERS], "triangles": TRIS}


def test_obj_negative_indices(tmp_path):
    _, faces = mesh.read(put(tmp_path, "t.obj", "v 0 0 0\nv 1 0 0\nv 0 1 0\nf -3 -2 -1\n"))
    assert faces.tolist() == [[0, 1, 2]]


@pytest.mark.parametrize("fmt", ["ascii", "binary_little_endian", "binary_big_endian"])
def test_ply_cube(tmp_path, fmt):
    vertices, faces = mesh.read(put(tmp_path, "cube.ply", ply(fmt)))
    assert vertices.tolist() == [list(map(float, p)) for p in CORNERS]
    assert faces.tolist() == TRIS


def test_local_origin_offset(tmp_path):
    ground = 488.0
    at = (HOME["lat"] + 10 / mesh.M_PER_DEG, HOME["lon"], ground + 5)
    out = mesh.to_enu(np.array([[1.0, 2.0, 3.0]]), HOME, ground, at=at)
    assert out[0] == pytest.approx([1, 12, 8], abs=1e-6)


def test_utm_offset(tmp_path):
    e, n = Transformer.from_crs(4326, 32632, always_xy=True).transform(HOME["lon"], HOME["lat"])
    coords = put(tmp_path, "coords.txt", f"WGS84 UTM 32N\n{int(e)} {int(n)}\n")
    epsg, offset = mesh.read_odm_coords(coords)
    assert (epsg, offset) == (32632, (int(e), int(n)))
    vertex = np.array([[e - int(e), n - int(n), 490.0]])
    out = mesh.to_enu(vertex, HOME, 488.0, epsg=epsg, offset=offset)
    assert out[0] == pytest.approx([0, 0, 2], abs=1e-3)
    put(tmp_path, "south.txt", "WGS84 UTM 19S\n1 2\n")
    assert mesh.read_odm_coords(tmp_path / "south.txt")[0] == 32719


def test_decimate_caps_faces():
    n = 60
    grid = np.array([[x, y, 0.0] for y in range(n) for x in range(n)])
    faces = []
    for y in range(n - 1):
        for x in range(n - 1):
            a = y * n + x
            faces += [[a, a + 1, a + n + 1], [a, a + n + 1, a + n]]
    vertices, out = mesh.decimate(grid, np.array(faces), 500)
    assert 0 < len(out) <= 500
    assert out.max() < len(vertices)
    # winding survives: every face still points up
    a, b, c = (vertices[out[:, i]] for i in range(3))
    assert (np.cross(b - a, c - a)[:, 2] > 0).all()
    again = mesh.decimate(grid, np.array(faces), 500)
    assert np.array_equal(again[1], out)


def test_default_face_cap():
    assert mesh.MAX_FACES == 50_000


@pytest.mark.parametrize(
    "name,data",
    [
        ("a.stl", "solid"),
        ("a.obj", "v 0 0\n"),
        ("a.obj", "v 0 0 nan\nv 1 0 0\nv 0 1 0\nf 1 2 3\n"),
        ("a.obj", "v 0 0 0\nf 1 2 3\n"),
        ("a.obj", "v 0 0 0\n"),
        ("a.ply", "not a ply"),
        ("a.ply", ply("ascii")[:-40]),
        ("a.ply", ply("binary_little_endian")[:-4]),
        ("a.ply", ply("ascii").replace(b"element face 12", b"element face 999999999")),
        ("a.ply", ply("ascii").replace(b"element vertex 8", b"element vertex -1")),
        ("a.ply", ply("ascii").replace(b"3 0 2 3", b"999 0 2 3")),
    ],
)
def test_bad_input_rejected(tmp_path, name, data):
    with pytest.raises(ValueError):
        mesh.read(put(tmp_path, name, data))


@pytest.mark.parametrize("cap", ["MAX_FILE_BYTES", "MAX_INPUT_FACES", "MAX_INPUT_VERTICES"])
def test_input_caps(tmp_path, monkeypatch, cap):
    monkeypatch.setattr(mesh, cap, 4)
    for name, data in (("c.obj", OBJ), ("c.ply", ply("ascii"))):
        with pytest.raises(ValueError):
            mesh.read(put(tmp_path, name, data))


def test_cli_rejects_far_mesh(tmp_path):
    far = put(tmp_path, "far.obj", "v 500000 0 0\nv 500001 0 0\nv 500000 1 0\nf 1 2 3\n")
    with pytest.raises(SystemExit):
        mesh.main([str(far), "--site", str(pack_dir(tmp_path)), "--out", str(tmp_path / "o")])
    assert not (tmp_path / "o").exists()


def replay_dir(tmp_path, ext="jpg"):
    replay = tmp_path / "replay"
    (replay / "frames").mkdir(parents=True)
    (replay / "manifest.json").write_text(json.dumps({"frame_ext": ext}))
    rows = [
        {"lat": 47.1, "lon": 8.1, "alt_m": 30, "frame_id": "000001"},
        {"lat": 47.2, "lon": 8.2, "alt_m": 31},
    ]
    (replay / "telemetry.jsonl").write_text("".join(json.dumps(r) + "\n" for r in rows))
    (replay / "frames" / "000001.jpg").write_bytes(b"jpg")
    return replay


def test_odm_project_and_command(tmp_path):
    calls = []
    out = tmp_path / "odm"
    odm.main(["--replay", str(replay_dir(tmp_path)), "--site", str(pack_dir(tmp_path)),
              "--out", str(out)], run=lambda argv, check: calls.append(argv))  # fmt: skip
    project = out / "project"
    assert (project / "images" / "000001.jpg").read_bytes() == b"jpg"
    assert (project / "geo.txt").read_text() == "EPSG:4326\n000001.jpg 8.1 47.1 518.0\n"
    assert calls[0][:3] == ["docker", "run", "--rm"]
    assert f"{out.resolve()}:/datasets" in calls[0]


@pytest.mark.parametrize("ext,frame", [("svg", "000001"), ("jpg", "../../x")])
def test_odm_rejects(tmp_path, ext, frame):
    replay = replay_dir(tmp_path, ext)
    text = (replay / "telemetry.jsonl").read_text().replace("000001", frame)
    (replay / "telemetry.jsonl").write_text(text)
    calls = []
    with pytest.raises(SystemExit):
        odm.main(["--replay", str(replay), "--site", str(pack_dir(tmp_path)),
                  "--out", str(tmp_path / "odm")], run=lambda *a, **k: calls.append(a))  # fmt: skip
    assert not calls


def test_projection_matches_the_engine_frame():
    """The engine (geo.rs) reads this mesh: a degree of latitude is R*pi/180 there."""
    north = mesh.to_enu(np.zeros((1, 3)), HOME, 0.0, at=(HOME["lat"] + 0.01, HOME["lon"], 0.0))
    assert north[0, 1] == pytest.approx(1111.9508, abs=0.001)
