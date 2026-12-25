# Hand-off: WAVE-16 (swarm research API), 2026-12-23

## Done
- `droneos_swarm` wheel (`SwarmEnv`, `SwarmEnvBatch`), policy arm and `swarm-eval`, EXP-04 draft (NOT preregistered), E4 baseline (42 records), `interface_version` on every RunRecord.
- Gate: 315 Rust tests, 439 pytest, 685 vitest, lint, build, WASM clean, `sweep --ci` 2,000 runs with 0 breaches. Simulation only.

*Note added 2026-12-25 (WAVE-21): "0 breaches" above means no fence, no-fly, ceiling or empty-battery breach, and no low flight outside a descent; a descent is allowed wherever it happens. Counted with the code of this date, 442 of 2,000 runs came down more than 10 m from home and every approved site, 35 of them faster than 2 m/s sideways. See [HANDOFF-21](HANDOFF-21-wave.md).*

## Review failed once; fixed
- A near-zero action scored above the no-recovery floor; duplicate drone ids accepted; Python could label a baseline run as learned; observations ignored peer links.

## Before preregistering E4 (see also EXP-04 "To fix")
- Almost no headroom: CBBA-lite reaches about P_pre on several schedules, gains nothing on `spoof_ramp`, and D̃_H is undefined on `sag_3x` and `payload_shift`.
- Held-out schedules and seeds have been seen; commit new ones and tune on training schedules only.
- With the auction off, some cells fit no first sortie (one 3-drone scenario reaches only 0.66 with no fault).
- The policy arm can only divert flying drones; CBBA-lite can launch follow-on sorties.

## Known limits
- Every drone knows which cells have no drone, even without a link.
- Proposals plus GNSS faults can still breach (builder probe: 2 of 200 runs with loss, 3 of 200 with spoof ramp; 0 without proposals).
- The Python `learned:` label is self-declared; only `swarm-eval` records count. `SwarmEnvBatch.record` has no `policy_sha256`.
- INTERFACE-01 stays 0.4.0-draft although observation and coverage behaviour changed after f8d9949.
- `pnpm e2e` not run for this wave.
