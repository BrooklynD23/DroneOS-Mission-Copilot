# WAVE-15 — Closed-loop harness, swarm core, shared metrics, policy loader
Depends on: WAVE-14
Human prerequisites: none

Design: [PLAN-12 §2, §7–8](PLAN-12-autonomy-sim-swarm.md), [INTERFACE-01](INTERFACE-01-neurogenesis.md). `droneos-sim` and `droneos-onboard` exist (WAVE-14). Each task creates its own crate under `engine/crates/`; only T15.1 edits `engine/crates/droneos-engine-py/src/lib.rs`.

## Tasks
### T15.1 — Closed-loop harness, Monte Carlo CLI, single-drone Python env
- Files: `engine/crates/droneos-harness/**`, `engine/crates/droneos-engine-py/src/lib.rs`, `sim/tests/test_sim_env.py`
- Do: `droneos-harness` wires sim ↔ onboard (sim `Measurements` → onboard `SensorFrame`, onboard `Command` → sim `Inputs`, comms model between ground and drone). Arms: `onboard` and `px4_default` (mimics `NAV_DLL_ACT`=RTH after `COM_DL_LOSS_T`, position loss → descend; E2 baseline). CLI `droneos-harness sweep --scenario <json> --schedules <json> --seeds 0..N --arm <arm> --out runs.jsonl` with `rayon 1.12.0` (pinned in this crate); `--ci` preset = 2,000 runs over every fault group. PyO3: `SimEnv(scenario, seed)` with `reset/step/record` (INTERFACE-01 §3, single drone).
- Tests: deterministic output for fixed seeds; **0 envelope breaches** on the CI preset (hard); `onboard` completes ≥ `px4_default` coverage on the link-loss schedule (smoke, not the experiment); Python env round-trip.
- Acceptance: `(cd engine && cargo test -p droneos-harness && cargo run --release -p droneos-harness -- sweep --ci)`, `uv run --project sim pytest -q sim/tests/test_sim_env.py --no-cov`

### T15.2 — Swarm environment, `partition` modifier, CBBA-lite baseline
- Files: `engine/crates/droneos-swarm/**`
- Do: N drones (1–16) sharing one objective; inter-drone comms graph (range + Gilbert–Elliott per pair); `partition` splits any coverage pattern's cells by remaining energy (strips for surveys, Voronoi-like for search); CBBA-lite auction reassigns orphaned cells after a dropout, bidding only over reachable links; deconfliction by altitude layers + time windows; every reassigned route re-validated; per-drone guard. Uses `droneos-harness` for single-drone loops.
- Tests: no cell is assigned twice; after a dropout all reachable cells are reassigned within K rounds; partitioned coverage with no faults equals the single-drone coverage; zero breaches over 500 seeded swarm runs.
- Acceptance: `(cd engine && cargo test -p droneos-swarm)`

### T15.3 — INTERFACE-01 schemas and metrics
- Files: `engine/crates/droneos-metrics/**`, `src/lib/schema/interface01.ts`, `src/lib/schema/interface01.test.ts`, `schemas/interface-01/*.json`, `scripts/export-schema.ts`
- Do: zod + JSON Schema for `SwarmScenario`, `FaultEvent`, `FaultSchedule`, `RunRecord`; the swarm env records raw data only (`P`, `P(t)` curves for pre/dmg/recovery, `P_pre`, `P_dmg`, signed `P_{−i}`, `layout_id`). Rust `droneos-metrics` derives D̃_H and Gini G from stored RunRecords as versioned functions (`metrics_version = "provisional-0"`, INTERFACE-01 §4) with the undefined-denominator rule and G averaged over layouts; a new version must reproduce from the same records without rerunning (owner decision D21: final definitions wait for NeuroGenesis).
- Tests: hand-computed fixtures for D̃_H and G (even impact → G = 0, one unit carries all → G = (n−1)/n); recomputing from stored records matches; RunRecord schema has no `D_H`/`G` fields; schema drift.
- Acceptance: `(cd engine && cargo test -p droneos-metrics)`, `pnpm vitest run src/lib/schema/interface01.test.ts`

### T15.4 — Policy loader for the learned arm
- Files: `engine/crates/droneos-policy/**`
- Do: load a `PolicyFile` (INTERFACE-01 §5: small MLP or message-passing GNN, float32 weights, SHA-256 checksum, training provenance) produced by the separate swarm training project; inference only; output = waypoint proposal; optional int8 quantisation and a bit-flip fault injector (E5).
- Tests: known small network → known outputs; checksum mismatch refused; provenance listing a held-out schedule refused; quantised output within tolerance; bit-flip injector deterministic for a seed.
- Acceptance: `(cd engine && cargo test -p droneos-policy)`

## Wave gate
- Commands: common gate core (PLAN-13) `&& (cd engine && cargo run --release -p droneos-harness -- sweep --ci)`
- Review focus: zero breaches is a hard gate; metrics match INTERFACE-01 text exactly and are recomputable from records; policy outputs are proposals only (validator + guard always applied).
