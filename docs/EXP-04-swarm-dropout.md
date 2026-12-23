# EXP-04 — Learned swarm recovery vs CBBA-lite under unit dropout (E4)

**Status: DRAFT, NOT PREREGISTERED.** Written 2026-12-23. It stays unregistered until the D̃_H and G definitions are frozen (PLAN-10 D21). Source: [PLAN-12 §8](PLAN-12-autonomy-sim-swarm.md); template [EXP-00](EXP-00-template.md). All numbers below are design choices (**ASSUMPTION**) unless a source is given.

Disclosure: a small CBBA-lite baseline set, **held-out schedules included**, was run while this draft was written ([`public/experiments/e4/baseline/`](../public/experiments/e4/baseline/summary.json)). The authors have seen those baseline results. No learned arm exists. Results do not go in this file.

## Question
In Tier A simulation, after one drone of a swarm drops out, does a learned decentralised policy recover more of the coverage objective than the CBBA-lite auction, on failure types it was not trained on?

## Hypothesis
On held-out schedules, D̃_H is higher for the learned arm than for CBBA-lite, with 0 breaches.

## Null
No difference (learned minus baseline is at most 0). Simple baseline: CBBA-lite (`droneos-swarm`). Floor for both: `P_dmg`, orphaned cells abandoned.

## Arms
| Arm | Behaviour |
|---|---|
| `baseline` | CBBA-lite auction: orphaned cells become follow-on sorties of reachable drones |
| `learned:<sha256>` | Auction off; the policy of a `PolicyFile` proposes waypoints to flying drones ([INTERFACE-01 §3](INTERFACE-01-neurogenesis.md)); validator and guard may refuse them |

Only `learned:` records written by `swarm-eval` count for E4: it loads the file, checks its checksum and provenance, and drives the run itself. The same label set through the Python API is self-declared and does not count.

Held equal: scenario, start layout, fault schedule, seed, onboard runtime, guard, altitude layers. Trained elsewhere (PLAN-10 D25); this repository holds no training code.

**The arms do not have the same means (open, must be settled before preregistration):** the auction can give a landed or waiting drone a new sortie; the policy can only divert a drone that is already flying, within the battery of its current sortie.

## Metrics
D̃_H (primary) and G (secondary) as in [INTERFACE-01 §4](INTERFACE-01-neurogenesis.md), computed by `droneos-metrics` and tagged with `metrics_version` (now `provisional-0`; **not frozen**). Also reported: `P`, `P_pre`, `P_dmg`; breaches (must be 0; a record with any breach is invalid); collisions (drone centres under 1 m, **ASSUMPTION**); proposals accepted and refused. D̃_H is undefined when `P_pre − P_dmg <= 0.01`; such pairs are counted and reported, not dropped silently.

## Schedules
All faults hit drone `d2`. Onset times and magnitudes are in `public/experiments/e4/baseline/schedules.json`.

| Schedule | Fault types | Set |
|---|---|---|
| `motor_out` | motor out (quad) | training |
| `sag_3x` | faster battery sag, 3x | training |
| `link_loss` | ground link lost | training |
| `camera` | camera dead | held out |
| `spoof_ramp` | GNSS spoof ramp | held out |
| `payload_shift` | payload shift | held out |
| `d2d_and_motor` | peer link lost, then motor out | held out (`d2d_loss` is new; motor out is not) |

## Held-out set
The four held-out schedules above. No held-out fault type may be used to design, train or tune the learned arm. A `PolicyFile` whose provenance lists one is refused. Limit: the same project writes the faults and the simulator, and the baseline has already been run on them.

## Sample size and power
Small committed set: 7 schedules x 2 start layouts (`line`, `box`) x 3 replicates = 42 records per arm; 24 of them held out. It checks the pipeline and supports **no claim**. The full sweep runs on the workstation (HUMAN-07); its size is fixed here before preregistration (**open**).

## Seeds
`seed` = first 48 bits of SHA-256 of `scenario_id|schedule_id|layout_id|replicate`; the same in both arms. The trainer logs its own seeds.

## Analysis
Paired difference per (schedule, layout, seed), averaged over held-out pairs; percentile bootstrap 95% CI, 10 000 resamples of seeds within each cell, bootstrap seed 11 (**ASSUMPTION**). G is averaged over start layouts. A simulator error aborts the evaluation.

## Stop rule
- No held-out benefit (CI lower bound not above 0): publish the negative. DroneOS only; it never counts toward NeuroGenesis K2.
- Any breach in either arm: stop, report it, fix, rerun everything; held-out schedules already seen are then replaced.

## To fix before preregistration
From the baseline set (see `summary.json`) and the Wave 16 review:
1. Freeze D̃_H and G (D21) and set `metrics_version`.
2. Headroom: where CBBA-lite already reaches the matched-null `P`, a learned arm cannot beat it. Harder objectives or tighter batteries are needed.
3. Some schedules cost no coverage (`P_dmg = P_pre`), so D̃_H is undefined there.
4. Where cells are missed without the swarm knowing (claimed but not truly passed), neither the auction nor the policy observation can see them.
5. The unequal means of the two arms (see "Arms").
6. Waypoint proposals under GNSS loss or spoofing can breach the fence or a no-fly zone (known limit, [HANDOFF-15](HANDOFF-15-wave.md)). Breaching runs are invalid and must be reported.
7. The current held-out schedules and their seeds have been seen (baseline runs and review probes). Commit new held-out schedules and seeds before preregistration; design and tune only on the training schedules.
8. Claims are gossiped over links, but the list of cells without a drone is still known to every drone without one. Model it or keep it as a stated assumption.

## Ethics checklist
Ethics gate (INTERFACE-01 §7): Benign tasks only: coverage, mapping, search and rescue. No pursuit, targeting, or adversarial counter-drone tasks. Simulation only.

- [ ] Simulation only; no real aircraft is commanded.
- [ ] Civil, benign tasks: no targeting, pursuit or payload release.
- [ ] No person detection or tracking.

## Compute estimate
Small set: 42 records, each the matched null, no-recovery, recovery and four ablation runs; runs on a CI machine, time not recorded here. Learned-arm training: 10-40 GPU-h `[estimate]` (INTERFACE-01 §6), outside this repository.
