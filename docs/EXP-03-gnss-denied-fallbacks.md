# EXP-03 — GNSS-denied fallback combinations (E3)

Status: written 2026-12-23, before any run. No results exist. Source: [PLAN-12 §6 and §8](PLAN-12-autonomy-sim-swarm.md); template [EXP-00](EXP-00-template.md). All numbers below are design choices (**ASSUMPTION**) or computed from them, unless a source is given.

## Question
In Tier A simulation, which GNSS-denied fallback combination keeps horizontal position uncertainty under `sigma_max_m` longest?

## Hypothesis
Adding terrain matching or cooperative ranging to visual-inertial odometry (VIO) lengthens the time to the limit; terrain matching adds nothing on flat ground.

## Null
No combination lasts longer than the baseline, VIO only (PLAN-12 §8).

## Arms
| Arm | Fused after GNSS is lost or rejected (IMU and baro in all arms) |
|---|---|
| A0 (baseline) | VIO |
| A1 | VIO + terrain match |
| A2 | VIO + UWB cooperative ranges |
| A3 | VIO + terrain match + UWB ranges |

Factors (**ASSUMPTION**): terrains flat, `synthetic-hill`, `synthetic-campus`; denial by GNSS loss or GNSS spoof ramp; one `area_survey` mission; two neighbour drones with good GNSS as anchors, present in every arm but used only in A2 and A3. `sigma_max_m` = 10, the envelope default. VIO drift, sensor noise, denial onset and ramp rate are committed as an amendment before the first run; the VIO drift range in PLAN-12 §6 is not yet fitted (WAVE-17). Output is labelled `TIER A SIM`.

## Metrics
| Metric | Formula | Role |
|---|---|---|
| Time to σ limit T | min{t : σ_h(t) > sigma_max_m} − t_denial, seconds; σ_h = square root of the largest eigenvalue of the estimator's horizontal position covariance. Right-censored at landing if never crossed | Primary |
| Safe-land rate | runs ending landed at home or an approved landing site with no breach / runs | Primary |
| Calibration | share of time the true horizontal error is at most 2 σ_h | Secondary; T means little if σ_h is overconfident |
| True error | 95th percentile of horizontal error after denial (m) | Secondary |
| Spoof detection delay | time GNSS is rejected − ramp onset (s) | Secondary |

Breach, judged on simulator truth: as in [EXP-02](EXP-02-onboard-vs-px4-default.md).

## Held-out set
`synthetic-campus` is not used to tune the estimator, terrain matcher or thresholds. It is first run in the evaluation and is also reported on its own. Evaluation seeds are unused in tuning.

## Sample size and power
30 seeds per cell (**ASSUMPTION**): 4 arms x 3 terrains x 2 denial types x 30 = 720 runs, 180 per arm.

Power note: the experiment is descriptive, so no power is claimed. Worst-case normal-approximation 95% half-width of a safe-land rate: 1.96 x 0.5 / sqrt(n), which is about 0.18 per cell (n = 30) and 0.073 per arm (n = 180), assuming independent runs. The normal approximation is poor near 0 or 1; report Wilson intervals.

## Seeds
Tuning: 0–99 on flat and `synthetic-hill`. Evaluation: 2000–2029, shared by all arms. RNG: the SplitMix64 + xoshiro256** generator of `droneos-sim`.

## Analysis
Per cell and per arm: Kaplan–Meier median of T with 95% CI and the censored share; safe-land rate with a Wilson 95% interval; paired difference from A0 in restricted mean time under the limit, horizon = the shortest planned flight time after denial, bootstrap 95% CI, 10 000 resamples, seed 11. No ranking is claimed where intervals overlap. Flat ground is reported separately from relief. A simulator error aborts the evaluation; rerun everything.

## Stop rule
Descriptive: run all 720 once, with no early stop on T or safe-land rate and no added seeds after looking. Any envelope breach stops the evaluation: fix it, record it here and rerun everything.

## Ethics checklist
- [ ] Simulation only; no real aircraft is commanded, and no real radio signal is jammed or spoofed.
- [ ] Civil, benign tasks: no targeting, pursuit or payload release.
- [ ] No person detection or tracking.

## Compute estimate
720 Tier A runs, each with up to two neighbour drones. Time per run is not measured; measure on the running machine before the first evaluation and record it here.
