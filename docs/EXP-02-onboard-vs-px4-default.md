# EXP-02 — Onboard contingency vs PX4 default failsafes (E2)

Status: written 2026-12-23, before any run. No results exist. Source: [PLAN-12 §8](PLAN-12-autonomy-sim-swarm.md); template [EXP-00](EXP-00-template.md). All numbers below are design choices (**ASSUMPTION**) or computed from them, unless a source is given.

## Question
In Tier A simulation, does the onboard contingency runtime complete more of the approved objective than PX4-default failsafe behaviour under injected faults, with 0 envelope breaches?

## Hypothesis
On held-out faults, mean objective coverage is higher with the onboard runtime, and it has 0 breaches.

## Null
No difference in mean objective coverage (onboard minus baseline is at most 0). Baseline: PX4 default failsafes, `NAV_DLL_ACT` RTH and `COM_POS_FS_ACT` (PLAN-12 §8).

## Arms
| Arm | Behaviour |
|---|---|
| Onboard | `droneos-onboard`: estimator, health monitor, executive, replanner and guard, using the default envelope |
| PX4 default | A Tier A model of the two failsafes above. **ASSUMPTION**: parameter values and triggers are taken from the PX4 version pinned for WAVE-17 and written here as an amendment before the first run. It is an emulation, not PX4 |

Held equal: mission, site, envelope, airframe (**ASSUMPTION**: hexacopter except condition K9), wind, sensor models, fault schedule, seed. Output is labelled `TIER A SIM`.

Factors (**ASSUMPTION**):
- Sites: `synthetic-hill`, `synthetic-campus`.
- Missions: `area_survey`, `corridor_scan`, `orbit`.
- Known fault conditions (9): K1 none, K2 full link loss, K3 burst link loss, K4 GNSS degraded, K5 GNSS loss, K6 GNSS spoof ramp, K7 faster battery sag, K8 motor out (hex), K9 motor out (quad).
- Held-out fault conditions (4): see "Held-out set".

Fault onset times and magnitudes are not fixed yet. They are committed as an amendment, with the fault schedule files, before the first run.

## Metrics
A segment is one entry of `envelope.objective_priority` (the objective waypoint that ends it). N is their number.

| Metric | Formula | Role |
|---|---|---|
| Objective coverage C | (segments whose waypoint the true position passed within r of) / N, r = 5 m horizontal and vertical (**ASSUMPTION**) | Primary |
| Breaches B | Count of runs with any breach | Must be 0 |
| Safe end rate | runs ending landed at home or an approved landing site with no breach / runs | Secondary |
| Energy margin | battery energy left at landing / capacity | Secondary |
| Time to detect | first health-monitor flag time − fault onset (onboard arm only) | Secondary |

Breach, judged on simulator truth, not on the estimate: position outside `hard_fence` or inside `no_fly`; height above ground outside `agl_band_m` other than during take-off and commanded landing; battery empty while airborne. **ASSUMPTION**: a land-now touchdown away from an approved site (rung 6) is not a breach; it counts against the safe end rate.

## Held-out set
H1 payload shift, H2 barometer drift, H3 partial thrust loss, H4 link loss together with a GNSS spoof ramp. None of these conditions may be used to design or tune thresholds; their schedule files are first run in the evaluation. If `droneos-sim` cannot model one, replace it by amendment before the first run.

Limit: the same project writes the faults, the runtime and the simulator, so "held out" means unused in tuning, not unknown to the authors.

## Sample size and power
30 seeds per cell (**ASSUMPTION**). Per arm: 13 conditions x 2 sites x 3 missions x 30 = 2340 runs; both arms 4680. The primary comparison uses the held-out conditions: 4 x 2 x 3 x 30 = 720 pairs.

Power note: C is in [0, 1], so a paired difference is in [−1, 1] and its standard deviation is at most 1. The 95% half-width is then at most about 1.96 / sqrt(720) = 0.073, assuming independent pairs. Pairs within a cell are alike, so the effective sample is smaller and this is not a guarantee. Four held-out fault types do not support claims about fault types in general.

## Seeds
Tuning: 0–99, known conditions only. Evaluation: 1000–1029, the same seed in both arms of a pair. RNG: the SplitMix64 + xoshiro256** generator of `droneos-sim`.

## Analysis
Paired difference C(onboard) − C(PX4 default), averaged over held-out pairs; percentile bootstrap 95% CI, 10 000 resamples of seeds within each cell, bootstrap seed 11. Known conditions and each condition alone are reported as secondary, without a claim. A crash or landing counts with the coverage reached. A simulator error aborts the whole evaluation; fix it and rerun everything.

## Stop rule
- Any breach in the onboard arm: stop, fix, record the breach here, and rerun the whole evaluation. After a fix, the held-out conditions that were seen are no longer held out; add new ones by amendment.
- Otherwise run the full set once, with no early stop on coverage.
- "Onboard completes more" only if the CI's lower bound is above 0 on held-out conditions and onboard breaches are 0. Otherwise report a negative result.

## Ethics checklist
- [ ] Simulation only; no real aircraft is commanded.
- [ ] Civil, benign tasks: no targeting, pursuit or payload release.
- [ ] No person detection or tracking.

## Compute estimate
4680 Tier A runs per full evaluation. Time per run is not measured; PLAN-12 §2's "thousands of runs per minute" is a design target. Measure on the running machine before the first evaluation and record it here.

## Amendments

### 2026-12-23: the held-out conditions were exposed before any evaluation run

No E2 evaluation has been run. Facts, checked against the repository:

- All four held-out conditions are presets of `droneos-harness` (committed in f594e7d, after this preregistration, 1281595): H1 `payload_shift`, H2 `baro_drift`, H3 `partial_thrust`, H4 `link_and_spoof` (link loss with a GNSS spoof ramp). `sweep --ci` runs each of them on the onboard arm (55 or 56 of its 2,000 runs each), and `cargo test --workspace` runs that sweep.
- The onboard runtime was changed after a failing sweep ([HANDOFF-15](HANDOFF-15-wave.md): 107 of 2,000 runs breached, fixed in `droneos-onboard`).
- Rerunning the f594e7d harness with the `droneos-onboard` crate of the previous commit (93576a4) gives the same 107 of 2,000. The breaching schedules are `camera_and_spoof` (52) and `imu_drift` (55). None of the four held-out schedules breached in that rerun. Uncommitted intermediate states cannot be checked.
- HANDOFF-15 also reports mean coverage of the combined-fault group falling from 0.30 to 0.11 with the fix. That group includes `link_and_spoof`.
- An onboard unit test (`scripted_frames_reach_every_rung`, 1281595) asserts the response to 70 % thrust, a partial thrust loss.
- The WAVE-15 review probe runs described in HANDOFF-15 are not committed, so the fault types they contained cannot be checked.
- The preset onset times, magnitudes, routes and seeds (0 to 18) are not those of this experiment, which are not fixed yet. No committed sweep or test uses the evaluation seeds 1000 to 1029.

H1 to H4 therefore no longer meet "held out" as defined above. Replacement held-out conditions are PENDING the owner's decision and must be committed before the first run.
