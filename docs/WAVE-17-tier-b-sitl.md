# WAVE-17 — Tier B: PX4 SITL with link faults, failure injection, calibration, fault replays
Depends on: WAVE-16
Human prerequisites: HUMAN-04

Design: [PLAN-12 §2–3](PLAN-12-autonomy-sim-swarm.md). Unit tests run in CI without PX4; full SITL runs are local (Docker), like `sitl.py` today (omitted from coverage). Only T17.2 edits `engine/crates/droneos-onboard/Cargo.toml` (adds `mavlink 0.21.0` behind a `mavlink` feature) and `sim/compose.yaml`.

## Tasks
### T17.1 — MAVLink link proxy (Python)
- Files: `sim/droneos_sim/linkproxy.py`, `sim/tests/test_linkproxy.py`
- Do: asyncio UDP proxy between PX4 and the ground/companion endpoints; per-direction models identical in parameters to Tier A (Gilbert–Elliott loss, latency + jitter queue, byte corruption), scheduled by a `FaultSchedule` (INTERFACE-01 §5); logs every drop/delay/corruption with timestamps for the replay fault timeline. Time is injected (no `time.time()` in the model; AGENT.md #3).
- Tests: with a fake clock and fake sockets: loss ratio matches the model over 10⁵ packets within tolerance; latency ordering; corruption breaks CRC; schedule switches models on time.
- Acceptance: `uv run --project sim pytest -q sim/tests/test_linkproxy.py --no-cov`

### T17.2 — Onboard runtime over MAVLink + PX4 failure runner
- Files: `engine/crates/droneos-onboard/Cargo.toml`, `engine/crates/droneos-onboard/src/mavlink_io.rs`, `engine/crates/droneos-onboard-bin/**`, `sim/droneos_sim/faults.py`, `sim/tests/test_faults.py`, `sim/compose.yaml`
- Do: `droneos-onboard-bin` runs the onboard runtime as a companion process: reads PX4 telemetry (`mavlink` crate, feature `mavlink`), sends offboard setpoints or mission updates, honours the guard. `faults.py` drives PX4 failure injection (`SYS_FAILURE_EN=1`, `failure <component> <type>` through the MAVLink shell) and the proxy from one `FaultSchedule`. Compose file pins the PX4 image (bump to `v1.18.0` if its tag is confirmed, RESEARCH-04 open item 1).
- Tests: `faults.py` translates every PLAN-12 §3 Tier B row into the right command (unit test against a fake shell); `mavlink_io` encodes/decodes setpoints (round-trip tests, no PX4).
- Acceptance: `(cd engine && cargo test -p droneos-onboard --features mavlink)`, `uv run --project sim pytest -q sim/tests/test_faults.py --no-cov`

### T17.3 — Calibration and recorded fault replays (local)
- Files: `sim/droneos_sim/calibrate.py`, `sim/tests/test_calibrate.py`, `docs/HUMAN-05-record-sitl-replays.md` (new section), `src/lib/schema/replay.ts` (optional `faults` timeline field), `schemas/replay.schema.json`
- Do: fit Tier A parameters (GNSS-loss drift, motor-out climb, battery sag) to Tier B logs by least squares; write `engine/fixtures/calibration/<date>.json`. Replay manifest gains an optional `faults: [{t_s, label, group}]` and `rungs: [{t_s, rung}]` timeline. HUMAN-05 gets the recipe for recording one fault replay per group.
- Tests: calibration recovers known parameters from synthetic logs; replay schema accepts old and new manifests.
- Acceptance: `uv run --project sim pytest -q sim/tests/test_calibrate.py --no-cov`, `pnpm schema:export && git diff --exit-code schemas`

## Wave gate
- Commands: common gate core (PLAN-13); locally also `docker compose -f sim/compose.yaml up` + one scripted fault run per group (HUMAN-04).
- Review focus: proxy models match Tier A parameters; nothing in CI needs Docker; PX4 failsafes stay enabled underneath the onboard runtime (L5).
