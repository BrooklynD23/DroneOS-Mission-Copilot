# WAVE-14 — Tier A simulator and onboard runtime (separate crates)
Depends on: WAVE-09 (runs after WAVE-13 in number order; see PLAN-13 for running it earlier)
Human prerequisites: none

Design: [PLAN-12 §2–6](PLAN-12-autonomy-sim-swarm.md). The workspace uses `members = ["crates/*"]` (WAVE-08), so each task creates only its own crate and no task edits `engine/Cargo.toml`. The two crates do not depend on each other: the onboard runtime reads sensors through its own `SensorFrame` type and emits `Command`s; WAVE-15 T15.1 closes the loop. Randomness enters only as an explicit seed (AGENT.md #3); the RNG (SplitMix64 + xoshiro256**) lives in `droneos-sim` with published test vectors, no crate.

## Tasks
### T14.1 — `droneos-sim`: dynamics, sensors, comms, faults
- Files: `engine/crates/droneos-sim/**`
- Do: fixed-step (50 Hz) multirotor model: position/velocity with first-order attitude and thrust response, max tilt, per-motor thrust share (quad/hex), drag; battery (energy + voltage sag curve); wind (mean + Dryden-like coloured noise); sensors: GNSS (σ, bias, outage, spoof offset/ramp), IMU (noise, bias drift), baro, mag, altimeter (vs terrain), camera-VIO proxy (drift ∝ distance), UWB ranges between drones; comms: Gilbert–Elliott loss, latency queue, bit corruption with CRC; fault schedule = `FaultEvent[]` (INTERFACE-01 §5 names, PLAN-12 §3 table). Terrain from `droneos_engine::terrain::Terrain` (plus optional surface grid). **Terrain shadowing** for the national-park site (D22): the ground-station↔drone link is forced to the bad state while the ray between them is blocked by terrain or surface; GNSS uses a horizon-mask profile per position (precomputed elevation angle by azimuth), so σ grows with the masked sky fraction and fixes stop below 4 visible satellites. Pure API: `step(&State, &Inputs, &mut Rng) -> State`, `sense(&State, &mut Rng) -> Measurements`.
- Tests: hover holds altitude with zero noise; energy integrates to the validator's battery model within 10% on a straight route; motor-out on a quad cannot hold altitude, on a hex can; GNSS outage → no fixes; spoof ramp moves reported fixes but not truth; RNG test vectors; same seed → identical trajectory; a drone behind a ridge loses the link and regains it in view; σ is larger at a canyon floor than on an open plateau.
- Acceptance: `(cd engine && cargo test -p droneos-sim)`

### T14.2 — `droneos-onboard`: estimator, health, executive, replanner, guard
- Files: `engine/crates/droneos-onboard/**`
- Do: types `SensorFrame` (optional GNSS fix + accuracy, IMU, baro, mag, altimeter, VIO delta, neighbour ranges, link heartbeat age) and `Command` (setpoint, hold, RTH, land). EKF (position/velocity) fusing healthy sources; health monitor (χ² innovation gating; GNSS vs VIO/terrain-match/neighbour consistency for spoof detection); terrain matching by altimeter-profile correlation against the DEM over a sliding window; executive state machine implementing the rung ladder (PLAN-12 §4); replanner re-compiles the remaining objective with `droneos-engine` and re-validates against the envelope; guard module checks every tick and can force RTH/land, depends only on `droneos_engine::geo` and the `Envelope` type.
- Tests: scripted `SensorFrame` sequences reach every rung; replanner never emits a route the validator rejects; guard forces RTH at `t_link_max_s`; spoof ramp detected within a bounded time on the hill DEM; terrain match converges on the hill and reports "low relief" on flat ground; proptest on random scripted inputs: the guard's commanded positions never leave the fence.
- Acceptance: `(cd engine && cargo test -p droneos-onboard)`

### T14.3 — Default envelope compiler (engine)
- Files: `engine/crates/droneos-engine/src/envelope_compile.rs`, `engine/crates/droneos-engine/tests/envelope.rs`
- Do: build the default `Envelope` for a `CompiledMission` + site: fence, no-fly, AGL band, dynamic battery floor (energy to reach home or the nearest landing site from any point, using the validator's model), `t_link_max_s` 60, `sigma_max_m` 10, landing sites from the site pack or home, `allowed` = all rungs, `objective_priority` = route order. Exposed through the JSON API (`compileMission` output gains `envelope`).
- Tests: floor rises with distance from home; envelope fence equals the site geofence; JSON round-trip parses in the zod `Envelope` (fixture written to `engine/fixtures/envelope/`).
- Acceptance: `(cd engine && cargo test --test envelope)`

### T14.4 — Experiment template and EXP-02/03 preregistrations
- Files: `docs/EXP-00-template.md`, `docs/EXP-02-onboard-vs-px4-default.md`, `docs/EXP-03-gnss-denied-fallbacks.md`
- Do: template (question, hypothesis, null, arms, metrics with formulas, held-out set, sample size and power note, seeds, analysis, stop rule, ethics checklist, compute estimate). Fill E2 and E3 from PLAN-12 §8. No results.
- Tests: none (docs); the reviewer checks every section is filled.
- Acceptance: `grep -q "Stop rule" docs/EXP-02-onboard-vs-px4-default.md && grep -q "Stop rule" docs/EXP-03-gnss-denied-fallbacks.md`

## Wave gate
- Commands: common gate core (PLAN-13) `&& bash scripts/build-engine.sh && git diff --exit-code src/lib/engine/pkg`
- Review focus: determinism; the guard is small and independent of the replanner; no learned policy yet; Tier A output labelled `TIER A SIM` wherever it surfaces.
