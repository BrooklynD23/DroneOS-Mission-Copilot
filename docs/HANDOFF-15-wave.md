# Hand-off: WAVE-15 (harness, swarm, metrics, policy), 2026-12-23

## Done
- `droneos-harness` (+ PyO3 `SimEnv`), `droneos-swarm`, `droneos-metrics` + `schemas/interface-01/`, `droneos-policy`.
- Gate: 303 Rust tests (`--workspace`), 401 pytest, 684 vitest, lint, build, WASM clean, `sweep --ci` 2,000 runs with 0 breaches. These are simulation results, not flight measurements.

*Note added 2026-12-25 (WAVE-21): "0 breaches" above means no fence, no-fly, ceiling or empty-battery breach, and no low flight outside a descent; a descent is allowed wherever it happens. Counted with the code of this date, 442 of 2,000 runs came down more than 10 m from home and every approved site, 35 of them faster than 2 m/s sideways. See [HANDOFF-21](HANDOFF-21-wave.md).*

## Fixed during the wave
- First harness gate: 107/2000 runs breached; fixed in `droneos-onboard` only.
- Review blocker: legal waypoint proposals breached with no faults. The guard now keeps braking and 3-sigma buffers (assumptions) along the leg.
- Swarm reassignment used true position; it now uses each drone's own belief.
- CI and plain `cargo test` covered only `droneos-engine`. CI now uses `--workspace`. Earlier wave records counted default-crate tests only.

## Known limits (not fixed)
- Faults plus proposals still breach fence/no-fly under GNSS loss or spoofing: 83 of 3,000 probe runs (146 before the fix); 0 without proposals.
- Stacked random faults in a swarm probe: 36 of 4,000 runs breach; 9 have collisions (closest seen 0.66 m).
- Mission setpoints and forced return-home have no buffer.
- The guard is more conservative: fewer proposals are accepted.
- Onboard fix cost: camera-only fault completions 49 -> 0 of 55 (all land home); combined-group mean coverage 0.30 -> 0.11.
- The gate covers the onboard arm only; runs start airborne; motor health is known perfectly; concave fences untested; the no-fly box is a narrow tripwire.
- Swarm: preflight check matters (without it, 2 breaches and 7 collisions in 500 runs); shared knowledge under partition is not modelled.
- Swarm recovery: 206 cells claimed but truly missed.
- Policy checksum covers weight bytes only; int8 is simulated in f32.

## Open for WAVE-16
- INTERFACE-01 version is expected on each RunRecord, but no such field exists.
- Metric ambiguities were resolved by choice (undefined G, layout averaging, per-drone shape); check before analysis.
