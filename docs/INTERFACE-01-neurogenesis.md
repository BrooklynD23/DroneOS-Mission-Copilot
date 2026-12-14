# INTERFACE-01 — DroneOS ↔ NeuroGenesis shared contract

Version **0.1.0-draft** · written 2026-12-14 by the DroneOS session · status: **awaiting NeuroGenesis review**

This file is copied verbatim into both repositories (`docs/INTERFACE-01-neurogenesis.md` here; the NeuroGenesis session picks the path on its side). Either side proposes a change by bumping the version and listing it in §8; the other side accepts by copying the file. Until NeuroGenesis accepts, every definition marked *provisional* is a DroneOS guess.

## 1. Why this exists

NeuroGenesis rung **R3** ("benign simulated swarm, unit dropout × architecture") needs a swarm environment. DroneOS needs learned-swarm architectures and an analysis discipline. This contract lets both sessions build in parallel without reading each other's code.

## 2. Ownership

| Thing | Owner | Other side may |
|---|---|---|
| Tier A swarm environment (`droneos-sim`, `droneos-swarm`), fault schedules, classical baseline (CBBA-lite) | DroneOS | Request features; not edit |
| Learned-arm architectures (NCA / GNN / masked controllers), training code | NeuroGenesis | Run them through the DroneOS Python API |
| Metric definitions D̃_H, G and stop rule K2 | NeuroGenesis | Propose drone-specific variants (§4) |
| Run records and analysis notebooks | Whoever ran them | Read |
| 3D scene conventions (three.js) | Shared | Propose via §8 |

## 3. Environment API (Python, via the `droneos_swarm` wheel, built in WAVE-16)

```python
env = droneos_swarm.SwarmEnv(scenario: dict, seed: int)      # scenario: §5 SwarmScenario JSON
obs = env.reset()                                            # dict[drone_id] -> obs vector (float32, fixed length, documented in scenario.obs_spec)
obs, reward, done, info = env.step(actions)                  # actions: dict[drone_id] -> action vector; proposals only, validator + guard applied inside
record = env.record()                                        # §5 RunRecord JSON
```

Batched variant `SwarmEnvBatch(scenarios, seeds)` steps many environments in Rust threads for training. No GPU code inside the environment; policies run on the NeuroGenesis side.

## 4. Metrics (provisional drone versions)

Let `P` be task performance = fraction of the coverage objective completed within the time and energy budget, envelope breaches counted separately (a run with any breach is invalid, not merely low-scoring).

| Name | Provisional definition | Notes |
|---|---|---|
| `P_pre` | Performance of the same scenario and seed with no dropout | Matched null |
| `P_dmg` | Performance if the dropped units' cells are simply abandoned (no recovery) | Floor |
| **D̃_H** | `(P_H − P_dmg) / (P_pre − P_dmg)` where `P_H` is performance with recovery under a held-out failure schedule `H`; clipped to [0, 1] when the denominator is > 0.01, else undefined | "Normalised post-damage recovery"; NeuroGenesis definition wins |
| **G** | Gini coefficient over per-unit lesion impact `I_i = P_pre − P_{−i}` (performance with only unit `i` removed), `I_i` floored at 0 | 0 = function spread evenly; 1 = one unit carries everything |
| Breaches | Count of envelope violations | Must be 0 |
| Held-out | Failure types and schedules never seen in training (listed per experiment) | Required for any claim |

## 5. Data shapes (JSON; JSON Schemas generated in WAVE-15 under `schemas/interface-01/`)

```
SwarmScenario = { id, version, site_pack_id | synthetic: {seed, size_m, relief_m},
                  drones: [{ id, airframe: "quad"|"hex", battery_wh, home }],
                  objective: { pattern: "area_survey"|"expanding_square"|..., spec },
                  comms: { model: "gilbert_elliott", p_gb, p_bg, loss_good, loss_bad, latency_ms, range_m },
                  envelope: Envelope,                       // PLAN-12 §4
                  obs_spec: { fields: [...], length }, action_spec: { kind: "waypoint_proposal", length },
                  budget: { t_max_s } }
FaultEvent    = { t_s, drone_id, group: "comms"|"gnss"|"actuator"|"sensor"|"power",
                  kind, params, duration_s | null }        // PLAN-12 §3 names
FaultSchedule = { id, held_out: bool, events: FaultEvent[] }
RunRecord     = { scenario_id, schedule_id, seed, arm: "baseline"|"learned:<name>", engine_version,
                  P, P_pre, P_dmg, D_H, G, breaches, per_drone: [...], telemetry_path }
```

Seeds: `seed = hash(scenario_id, schedule_id, replicate)`; both sides log it. Engine version is recorded in every RunRecord.

## 6. GPU calendar (RTX 3080, shared)

| Block | Who | Estimate |
|---|---|---|
| R3 / E4 learned-arm training | NeuroGenesis, using the DroneOS env | 10–40 GPU-h `[estimate]` |
| ODM meshing for S3 sites | DroneOS | per site, hours |
| Other NeuroGenesis rungs | NeuroGenesis | per their GPU calendar |

Book blocks by adding rows here with dates; whoever is running owns the card.

## 7. Ethics gate (both sides)

Benign tasks only: coverage, mapping, search and rescue. No pursuit, targeting, or adversarial counter-drone tasks. Simulation only. Same wording as PLAN-10 §5.

## 8. Change log

| Version | Date | By | Change |
|---|---|---|---|
| 0.1.0-draft | 2026-12-14 | DroneOS | First draft; metrics provisional |
