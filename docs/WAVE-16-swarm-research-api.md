# WAVE-16 — Swarm research API
Depends on: WAVE-15
Human prerequisites: none

Design: [PLAN-12 §7–8](PLAN-12-autonomy-sim-swarm.md), [INTERFACE-01 §3–6](INTERFACE-01-neurogenesis.md). After this wave any trainer can drive the DroneOS environment through Python without touching engine internals. Training lives in a separate swarm training project (PLAN-10 D25), which drives this API and hands back a `PolicyFile`; NeuroGenesis is a separate application and is not a consumer (PLAN-10 §6).

## Tasks
### T16.1 — Python `SwarmEnv` and `SwarmEnvBatch`
- Files: `engine/crates/droneos-swarm-py/**`, `sim/pyproject.toml`, `sim/uv.lock`, `sim/tests/test_swarm_env.py`
- Do: second PyO3 wheel `droneos_swarm` (keeps the engine wheel small): `SwarmEnv(scenario, seed)`, `SwarmEnvBatch(scenarios, seeds)` stepping environments in Rust threads, observations as numpy float32 arrays (via the buffer protocol, no numpy crate if avoidable; else add `numpy` crate with a PLAN-01 row), actions = waypoint proposals; `record()` returns a RunRecord dict.
- Tests: obs/action shapes match `obs_spec`/`action_spec`; batch of 64 envs steps deterministically; invalid actions are clipped by validator/guard and counted, never crash.
- Acceptance: `uv run --project sim pytest -q sim/tests/test_swarm_env.py --no-cov`

### T16.2 — E4 preregistration and baseline runs
- Files: `docs/EXP-04-swarm-dropout.md`, `sim/droneos_sim/experiments/e4_baseline.py`, `sim/tests/test_e4_baseline.py`, `public/experiments/e4/baseline/**`
- Do: draft E4 with the template (held-out failure types listed; matched seeds and start layouts; D̃_H and G by `metrics_version`; stop rule: no held-out benefit → publish the negative). The draft is marked **not preregistered** until the D̃_H/G definitions are frozen (D21). Run the CBBA-lite baseline on the training and held-out schedules (small committed set; full sweep on the workstation, HUMAN-07) and commit RunRecords with the engine version.
- Tests: the script reproduces the committed small set byte-for-byte.
- Acceptance: `uv run --project sim pytest -q sim/tests/test_e4_baseline.py --no-cov`

### T16.3 — Policy-in-the-loop evaluation CLI
- Files: `engine/crates/droneos-harness/src/policy_arm.rs`, `engine/crates/droneos-harness/tests/policy_arm.rs`
- Do: arm `learned:<path>` loads a `PolicyFile` from the swarm training project and runs it through the same harness, guard and validator; output RunRecords comparable with the baseline, with the policy's sha256 in `arm`.
- Tests: a trivial policy (always "continue current waypoint") reproduces the no-recovery floor `P_dmg`; checksum mismatch or held-out schedules in provenance abort the run with a clear error.
- Acceptance: `(cd engine && cargo test -p droneos-harness --test policy_arm)`

## Wave gate
- Commands: common gate core (PLAN-13) `&& (cd engine && cargo run --release -p droneos-harness -- sweep --ci)`
- Review focus: INTERFACE-01 version recorded in every RunRecord; no training code in this repo; ethics gate text present in EXP-04.
