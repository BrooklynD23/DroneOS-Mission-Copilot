# INTERFACE-01 — DroneOS swarm research interface

Version **0.2.0-draft** · DroneOS only · status: **not a shared contract**

> **Separate applications (owner decision 2026-12-14, recorded on the NeuroGenesis side as DD-18).** DroneOS and NeuroGenesis stay separate. This file is not adopted by NeuroGenesis, which keeps only a reference copy marked "not adopted". DroneOS is **not** the substrate for NeuroGenesis Damage Ladder rung R3 (that stays on their HIVE/VMAS harness), and DroneOS results **never** count toward their stop rule K2. Any future exchange (for example an `AirframeSpec` drone description, or a fault taxonomy mirrored by hash) is opt-in and needs a new decision on both sides. The file keeps its name so existing links still work.

## 1. Why this exists

DroneOS experiment E4 (PLAN-12 §8) compares a learned swarm arm with the CBBA-lite baseline. This file fixes the boundary between the DroneOS swarm environment and whatever trains or runs a learned arm, so that code can drive the environment through the Python API without reading engine internals.

## 2. Ownership

| Thing | Owner | Other side may |
|---|---|---|
| Tier A swarm environment (`droneos-sim`, `droneos-swarm`), fault schedules, classical baseline (CBBA-lite) | DroneOS | — |
| Metric definitions D̃_H, G and the E4 stop rule | DroneOS (§4) | — |
| Learned-arm architectures (GNN / NCA-style / masked controllers) and training code | **Open**: no trainer is assigned (PLAN-10 §9, question 5) | Run through the Python API (§3) |
| Run records and analysis | DroneOS | — |
| 3D scene conventions (three.js) | DroneOS; visual style borrowed from the NeuroGenesis 3D Previews, no shared contract | — |

## 3. Environment API (Python, via the `droneos_swarm` wheel, built in WAVE-16)

```python
env = droneos_swarm.SwarmEnv(scenario: dict, seed: int)      # scenario: §5 SwarmScenario JSON
obs = env.reset()                                            # dict[drone_id] -> obs vector (float32, fixed length, documented in scenario.obs_spec)
obs, reward, done, info = env.step(actions)                  # actions: dict[drone_id] -> action vector; proposals only, validator + guard applied inside
record = env.record()                                        # §5 RunRecord JSON
```

Batched variant `SwarmEnvBatch(scenarios, seeds)` steps many environments in Rust threads for training. No GPU code inside the environment; policies run outside the environment.

## 4. Metrics (DroneOS definitions, provisional until EXP-04 is preregistered)

Let `P` be task performance = fraction of the coverage objective completed within the time and energy budget, envelope breaches counted separately (a run with any breach is invalid, not merely low-scoring).

| Name | Definition | Notes |
|---|---|---|
| `P_pre` | Performance of the same scenario and seed with no dropout | Matched null |
| `P_dmg` | Performance if the dropped units' cells are simply abandoned (no recovery) | Floor |
| **D̃_H** | `(P_H − P_dmg) / (P_pre − P_dmg)` where `P_H` is performance with recovery under a held-out failure schedule `H`; clipped to [0, 1] when the denominator is > 0.01, else undefined | Endpoint form. NeuroGenesis uses an area over the post-damage window for its own D̃_H; the two are not shared or compared |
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

## 6. Workstation time (RTX 3080, also used by NeuroGenesis)

| Block | Estimate |
|---|---|
| E4 learned-arm training, if a trainer is chosen | 10–40 GPU-h `[estimate]` |
| ODM meshing for S3 sites | per site, hours |

The workstation's nights are shared with NeuroGenesis work. Book through the owner, using the NeuroGenesis night types (GPU-train, CPU-wide, exclusive-measure, SAE; their DD-17). VRAM (10 or 12 GB) is unverified until HUMAN-07 step 4 runs.

## 7. Ethics gate

Benign tasks only: coverage, mapping, search and rescue. No pursuit, targeting, or adversarial counter-drone tasks. Simulation only. Same wording as PLAN-10 §5.

## 8. Change log

| Version | Date | By | Change |
|---|---|---|---|
| 0.1.0-draft | 2026-12-14 | DroneOS | First draft; metrics provisional; sent to NeuroGenesis for review |
| 0.2.0-draft | 2026-12-14 | DroneOS | Separate applications (owner decision 2026-12-14, recorded on the NeuroGenesis side as DD-18): DroneOS-only, not R3, not K2; ownership and workstation sections rewritten. NeuroGenesis review suggestions (emit P(t) curves and raw P₋ᵢ and leave D̃_H/G to analysis code; signed I_i; G averaged over start layouts; comms graph and alive mask in `info`; centralised mode; grid view; search-and-rescue targets as abstract beacon cells only) are **held for an owner decision** |
