# PLAN-12 — Onboard autonomy, fault simulation, swarm, experiments

Written 2026-12-14. Decisions D13–D14, D17–D20 in [PLAN-10 §2](PLAN-10-platform-expansion.md). Swarm research interface: [INTERFACE-01](INTERFACE-01-neurogenesis.md) (DroneOS-only; NeuroGenesis is a separate application).

## 1. Goal and boundary

A simulated drone that loses its link, loses or gets bad GPS, loses thrust on a motor, or gets noisy sensors keeps working toward its objective using its sensors and the approved plan, **only inside a contingency envelope the operator approved**, and otherwise gets home or lands safely. Simulation only. No LLM onboard. Civil jobs only (PLAN-10 §5). Every experiment states a null, a baseline and a stop rule before it runs (§8).

## 2. Simulation tiers (D17)

| Tier | What | Speed | Fidelity | Runs where | Used for |
|---|---|---|---|---|---|
| **A** `droneos-sim` (Rust crate) | Multi-rotor kinematics with first-order attitude/thrust response, battery, wind, sensor and comms models, fault schedule; seeded, deterministic | Thousands of runs per minute across cores (`rayon`) | Medium | CI (small sweeps), workstation (big sweeps), Python via PyO3 | Fault sweeps, swarm training and evaluation, E1–E5 |
| **B** PX4 SITL + Gazebo | PX4 v1.18 (pin bump pending, RESEARCH-04 §D), gz Harmonic; failures via `failure <component> <type>` with `SYS_FAILURE_EN=1`; link faults through a MAVLink UDP proxy; onboard runtime as a companion process | ~1–10 runs per minute | High (real autopilot, estimator, failsafes) | Workstation, Docker (HUMAN-04) | Confirm the best Tier A policies; record replays |
| **C** Replays | Recorded Tier A/B runs with a fault timeline | Real time with labelled speed | As recorded | Hosted app | Demo and report evidence |

Tier A ↔ Tier B calibration: every Tier A model has a Tier B scenario that measures it (e.g. GNSS-loss drift, motor-out climb capability); WAVE-17 fits Tier A parameters to Tier B logs and stores the fit with the date. Labels: `TIER A SIM`, `PX4 SITL`, `SYNTHETIC`, `RECORDED`.

Isaac Sim / Pegasus (photoreal cameras) is out: the docs ask for an RTX 4080 with 16 GB VRAM (RESEARCH-04 §D). Revisit only for camera-based navigation research.

## 3. Fault taxonomy (D20)

| Group | Fault | Tier A model | Tier B mechanism | Detection signal | Default response ladder (§4) |
|---|---|---|---|---|---|
| Comms | Ground link loss (full) | Link state off for an interval | Proxy drops all packets | Heartbeat timeout | Continue inside envelope → RTH at `t_link_max` |
| Comms | Intermittent / burst loss | Gilbert–Elliott two-state loss | Proxy burst drop | Loss ratio, gaps | Continue; store-and-forward telemetry |
| Comms | Latency / jitter | Delay queue | Proxy delay | RTT | Ignore stale commands (timestamps) |
| Comms | Corruption / noise | Bit errors; CRC fails | Proxy bit flips | MAVLink CRC/signing failures | Drop frames; count; treat as loss above threshold |
| Comms | Drone-to-drone loss | Per-pair link graph | Per-pair proxy routes | Neighbour timeout | Swarm baseline reassigns (§7) |
| GNSS | Degraded accuracy | Noise σ and bias grow | `failure gps wrong` (partial) / gz noise | EKF innovation, reported accuracy | Slow down; widen margins; switch fusion weights |
| GNSS | Loss / jamming | Fix lost; C/N0 drop | `failure gps off` | No fix | Fall back to VIO + terrain match (§6); shrink envelope |
| GNSS | Spoofing | Smooth offset ramp or jump consistent with fake fix | `failure gps wrong` / custom gz plugin | Innovation gating vs IMU/VIO/baro, terrain-match disagreement, swarm disagreement | Reject GNSS; as loss |
| Actuator | Partial thrust loss / prop damage | Max thrust and yaw authority scaled; vibration noise | `failure motor wrong` (needs `CA_FAILURE_MODE`) | Thrust-command saturation, vibration | Reduce speed and payload of plan; re-check battery; skip far segments |
| Actuator | Motor / ESC out | One motor zero (hex+: degraded; quad: land) | `failure motor off`, `failure esc off` | Allocation residual | Hex+: limp home; quad: land now |
| Airframe | Payload shift | CoG offset → attitude bias | gz model edit | Steady-state attitude error | Reduce speed |
| Sensors | Compass / baro / IMU stuck, drift, garbage | Per-sensor fault modes | `failure mag|baro|gyro|accel off|stuck|drift|garbage` | Redundancy votes, innovation | Exclude sensor; degrade |
| Sensors | Camera failure | No frames | gz camera off | Frame timeout | Lose VIO and evidence; RTH if GNSS also bad |
| Power | Faster sag / cell failure | Voltage curve change | `failure battery wrong` | Energy-model residual | Recompute reserve; cut objective |

PX4 failure types from the PX4 failure-injection docs (RESEARCH-04 §D).

## 4. Contingency envelope (D18)

Approved together with the route; shown in the review diff; compiled by the engine; enforced onboard by the guard.

```
Envelope = {
  hard_fence: Ring, no_fly: Zone[], agl_band_m: [min, max],
  battery_floor: { mode: "dynamic_rth", margin_pct },      // reserve to reach home/landing from here, recomputed
  t_link_max_s,                                            // longest time allowed without ground link
  sigma_max_m,                                             // largest allowed horizontal position uncertainty (1σ)
  landing_sites: LatLon[],                                 // pre-approved safe landing points
  allowed: ("continue"|"continue_degraded"|"skip_segment"|"hold_for_link"|"rth"|"land_site"|"land_now")[],
  objective_priority: SegmentId[]                          // what to keep when cutting
}
```

| Rung | Condition (examples) | Action |
|---|---|---|
| 0 Continue | All healthy | Fly the plan |
| 1 Continue degraded | GNSS degraded, partial thrust loss, link intermittent | Slower, wider margins, keep objective order |
| 2 Skip segment | Energy or σ budget insufficient for the next segment | Drop lowest-priority remaining segments; replan the rest |
| 3 Hold for link | Link lost, `t < t_link_max`, holding is cheaper than continuing | Hover/loiter at a safe point |
| 4 RTH | `t ≥ t_link_max`, battery at dynamic floor, σ approaching `sigma_max` | Return along a validated path |
| 5 Land at site | Home unreachable within budget | Nearest reachable approved landing site |
| 6 Land now | Motor out on a quad, σ > `sigma_max` with no fallback, any guard breach imminent | Controlled descent |

Rules: the replanner may only choose actions listed in `allowed`; every replanned route is re-validated by the same engine validator against the envelope before it is flown; the guard is a separate module that checks position, altitude and battery every tick and can always force rung 4–6. **Envelope breaches must be 0 across every run**; one breach blocks the wave.

FAA context: Part 107 has no explicit lost-link provision found (UNVERIFIED); Part 108 (BVLOS) is not final as of 2026-12-14 (RESEARCH-04 §E). The envelope is a research design, not a compliance claim.

## 5. Onboard runtime (`droneos-onboard`, Rust)

```mermaid
graph TD
  S[Sensors: IMU, baro, mag, GNSS, camera-VIO, altimeter, radio] --> E[Estimator: EKF + fallback fusion]
  S --> H[Health monitor: residual tests, spoof detection, link state]
  E --> X[Mission executive: state machine over the plan]
  H --> X
  X -->|needs new route| R[Local replanner: engine compilers on remaining objective]
  R -->|candidate| VAL[Engine validator vs envelope]
  VAL -->|ok| X
  X --> G[Safety guard: envelope check every tick]
  E --> G
  G -->|setpoints or forced RTH/land| AP[Autopilot: Tier A dynamics or PX4 via MAVLink]
  X --> C[Comms manager: heartbeat, store-and-forward, swarm messages]
```

| Module | Notes |
|---|---|
| Estimator | Tier A: EKF over position/velocity with GNSS, baro, VIO-proxy, terrain-match and cooperative ranges. Tier B: reads PX4 EKF2 outputs and adds the terrain-match and cooperative layers outside PX4 |
| Health monitor | Chi-square innovation gating; GNSS vs IMU/VIO consistency; terrain-match vs GNSS; neighbour consistency for spoof detection |
| Executive | Explicit state machine (testable, no behaviour-tree library) |
| Replanner | Re-runs the same compilers on what is left (e.g. remaining survey passes) with the current energy and σ budget |
| Guard | Small, separate, `no_std`-ready; shares only geometry code with the validator; fuzzed |
| Learned policy (research arm only) | Small MLP/GNN weights loaded from JSON; outputs only waypoint proposals that go through validator and guard |

## 6. GNSS-denied navigation (D19)

| Fallback | Tier A | Tier B | Bounds drift by |
|---|---|---|---|
| Visual-inertial odometry | Drift model: error grows ~1–3% of distance flown (parameter fitted in WAVE-17) | PX4 optical flow / external vision input; OpenVINS as an optional separate process (GPL-3.0, never linked into the engine) | Nothing; slows growth |
| Terrain / map matching | Altimeter profile vs site-pack DEM (TERCOM-style correlation); later camera vs orthomosaic | Same algorithm on gz rangefinder data | DEM features; fails on flat ground (detectable from the DEM's local relief) |
| Swarm cooperative navigation | Range (and optional bearing) between drones; drones with good GNSS act as anchors | Simulated UWB ranges published over the link proxy | Anchor geometry; needs ≥1 anchor with a good fix |

Selection: the estimator fuses what is healthy; the executive reads the resulting σ. If σ will exceed `sigma_max` before the objective is done, the replanner cuts segments (rung 2) or the guard forces RTH/landing.

## 7. Swarm (D13)

| Part | Classical baseline (ships first) | Learned arm (research) |
|---|---|---|
| Task split | Coverage partition weighted by remaining energy (strips for surveys, Voronoi-like for search) | Same initial split |
| On dropout | Auction-style reassignment of orphaned cells (CBBA-lite); comms-aware (only reachable neighbours bid) | Decentralised local policy (GNN or NCA-style) trained in Tier A on the 3080 by a separate swarm training project (PLAN-10 D25); DroneOS loads the resulting `PolicyFile` |
| Comms | Lossy graph from §3; gossip of claimed cells | Same channel |
| Safety | Every reassigned route re-validated; per-drone envelope and guard; deconfliction by altitude layers + time windows | Identical; policy outputs are proposals only |
| Evaluation | Matched failure schedules (same seeds) for both arms; held-out failure types never seen in training | — |

## 8. Preregistered experiments

Each experiment gets a `docs/EXP-0N-*.md` preregistration before its first run: hypothesis, null, metrics, sample size, seeds, analysis, stop rule. Template in WAVE-14 T14.4.

| Id | Question | Baseline / null | Primary metric | Stop rule |
|---|---|---|---|---|
| E1 | Does the LLM writing a `MissionSpec` reduce constraint violations vs writing raw waypoints? | Raw-waypoint prompt, same model, frozen 60-prompt set | First-draft violation rate; repair rounds needed | If spec is not lower with 95% CI, keep raw as default and report |
| E2 | Does onboard contingency complete more of the objective than PX4 default failsafes, at 0 breaches? | PX4 defaults (`NAV_DLL_ACT` RTH, `COM_POS_FS_ACT`) | Fraction of objective covered; breaches (must be 0) | Any breach → stop and fix; no gain on held-out faults → report negative |
| E3 | Which GNSS-denied fallback combination keeps σ under `sigma_max` longest? | VIO only | Time-to-σ-limit; safe-land rate | — (descriptive) |
| E4 | Does a learned decentralised swarm recover from unit dropout better than the auction baseline on held-out failures? | CBBA-lite baseline, matched seeds | D̃_H and lesion-impact Gini G (INTERFACE-01 §4; definitions wait for NeuroGenesis, D21) | No held-out benefit → publish the negative (DroneOS only; never counts toward NeuroGenesis K2) |
| E5 | Does the onboard runtime stay safe under bit-flip and quantisation faults in its learned policy (Wave 9 link)? | Unprotected policy | Breaches; objective covered | Any breach with checksum guard on → blocker |

## 9. Compute

| Work | Resource | Estimate `[estimate]` |
|---|---|---|
| Tier A sweeps (E2, E3) | CPU cores, `rayon` | 10⁴–10⁵ runs; hours on a desktop CPU |
| Learned swarm arm (E4) | RTX 3080 | 10–40 GPU-h; book nights through the owner (INTERFACE-01 §6) |
| ODM meshing (S3) | RTX 3080 / CPU | Per site, hours |
| Tier B confirmations | CPU + Docker | Tens of runs per configuration |

## 10. Later (not planned yet)

Hardware-in-the-loop on a companion computer (Jetson Orin Nano or Raspberry Pi 5 + Hailo) to measure latency and power, still flown in simulation. Opens only after E2 passes.
