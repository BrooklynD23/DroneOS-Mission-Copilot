"""Python (PyO3) smoke + parity + benchmark.

Run from the repo root:
  maturin build --release -m engine/crates/droneos-engine-py/Cargo.toml -o <dir>
  uv run --no-project --python 3.12 --with <dir>/droneos_engine-*.whl python engine/spike/smoke.py
"""

import json
import statistics
import time
from pathlib import Path

import droneos_engine as eng

cases = json.loads(Path("engine/fixtures/validator-cases.json").read_text())
bad = 0
for c in cases:
    inp = {"mission": c["mission"], "site": {"home": c["scenario"]["home"], "constraints": c["scenario"]["constraints"]}}
    out = json.loads(eng.validate_mission(json.dumps(inp)))
    if [v["detail"] for v in out["violations"]] != [v["detail"] for v in c["expected"]["violations"]]:
        bad += 1
print(f"engine {eng.__version__}: Python vs TS parity {len(cases) - bad}/{len(cases)}")

try:
    eng.compile_mission('{"spec": {"pattern": "orbit"}}')
except ValueError as e:
    print(f"bad spec -> ValueError: {str(e)[:70]}")

area = [{"lat": 47.0, "lon": 8.0}, {"lat": 47.009, "lon": 8.0}, {"lat": 47.009, "lon": 8.013}, {"lat": 47.0, "lon": 8.013}]
spec = {
    "pattern": "area_survey", "area": area, "altitude": {"gsd_cm": 2.5}, "front_overlap": 0.75, "side_overlap": 0.65, "speed_mps": 12,
    "camera": {"sensor_w_mm": 13.2, "sensor_h_mm": 8.8, "focal_mm": 8.8, "image_w_px": 5472, "image_h_px": 3648},
}
s = json.dumps({"spec": spec, "home": area[0], "terrain": {"kind": "flat", "elev_m": 400}})
ts = []
for _ in range(200):
    t = time.perf_counter()
    out = eng.compile_mission(s)
    ts.append((time.perf_counter() - t) * 1000)
m = json.loads(out)
print(f"compile 1 km² flat survey: {len(m['waypoints'])} wps in {statistics.median(ts):.3f} ms median")
raise SystemExit(1 if bad else 0)
