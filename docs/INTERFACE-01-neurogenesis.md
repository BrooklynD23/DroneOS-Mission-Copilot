# INTERFACE-01 — DroneOS swarm research interface

Version **0.3.0-draft** · DroneOS only · status: **not a shared contract**

> **Separate applications (owner decision 2026-12-14, recorded on the NeuroGenesis side as DD-18).** DroneOS and NeuroGenesis stay separate. This file is not adopted by NeuroGenesis, which keeps only a reference copy marked "not adopted". DroneOS is **not** the substrate for NeuroGenesis Damage Ladder rung R3 (that stays on their HIVE/VMAS harness), and DroneOS results **never** count toward their stop rule K2. Any future exchange (for example an `AirframeSpec` drone description, or a fault taxonomy mirrored by hash) is opt-in and needs a new decision on both sides. The file keeps its name so existing links still work.

## 1. Why this exists

DroneOS experiment E4 (PLAN-12 §8) compares a learned swarm arm with the CBBA-lite baseline. This file fixes the boundary between the DroneOS swarm environment and whatever trains or runs a learned arm, so that code can drive the environment through the Python API without reading engine internals. Training happens in a separate swarm training project (PLAN-10 D25); DroneOS keeps only the abstraction: the environment API (§3), the policy file format (§5) and policy-in-the-loop evaluation (WAVE-16 T16.3).

## 2. Ownership

| Thing | Owner | Other side may |
|---|---|---|
| Tier A swarm environment (`droneos-sim`, `droneos-swarm`), fault schedules, classical baseline (CBBA-lite) | DroneOS | — |
| Metric definitions D̃_H, G and the E4 stop rule | DroneOS (§4); D̃_H and G wait for the NeuroGenesis frozen definitions (PLAN-10 D21) | — |
| Learned-arm architectures (GNN / NCA-style / masked controllers) and training code | **Separate swarm training project** (PLAN-10 D25; not created yet) | Drive the environment through the Python API (§3); hand back a `PolicyFile` (§5) |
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

## 4. Metrics (DroneOS definitions; D̃_H and G pending)

**Owner decision D21:** wait for NeuroGenesis to freeze its own D̃_H and G (their damage-contract v0, after their rung R0), then copy those definitions into this section as DroneOS definitions. That is a one-way copy of a published definition, not a shared contract, and the owner brings it over. Until then:

- The environment records **raw data only** (§5 `RunRecord`): the per-step performance curve `P(t)` for the matched null, no-recovery and recovery runs, `P_pre`, `P_dmg`, and the signed single-unit ablation results `P_{−i}`.
- `droneos-metrics` computes D̃_H and G from stored RunRecords as versioned functions (`metrics_version`), so they can be recomputed when the definitions change without rerunning anything. The rows below are `metrics_version = "provisional-0"`.
- EXP-04 is not preregistered until the definitions are frozen.

Let `P` be task performance = fraction of the coverage objective completed within the time and energy budget, envelope breaches counted separately (a run with any breach is invalid, not merely low-scoring).

| Name | Definition | Notes |
|---|---|---|
| `P_pre` | Performance of the same scenario and seed with no dropout | Matched null |
| `P_dmg` | Performance if the dropped units' cells are simply abandoned (no recovery) | Floor |
| **D̃_H** | `(P_H − P_dmg) / (P_pre − P_dmg)` where `P_H` is performance with recovery under a held-out failure schedule `H`; clipped to [0, 1] when the denominator is > 0.01, else undefined | `provisional-0`, endpoint form. NeuroGenesis's own D̃_H is an area over the post-damage window, normalised between the matched-null and no-recovery curves; expect to switch to that form (needs `P(t)`) |
| **G** | Gini coefficient over per-unit lesion impact `I_i = P_pre − P_{−i}` (performance with only unit `i` removed), `I_i` floored at 0 for the Gini; signed `I_i` kept in the record | `provisional-0`. 0 = function spread evenly; 1 = one unit carries everything. Average over several start layouts (a single layout can make G meaningless at swarm scale) |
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
RunRecord     = { scenario_id, schedule_id, seed, layout_id, arm: "baseline"|"learned:<policy sha256>", engine_version,
                  P, P_pre, P_dmg, P_t: { dt_s, pre: number[], dmg: number[], rec: number[] },
                  P_minus_i: { [drone_id]: number },        // signed; single-unit ablations
                  breaches, per_drone: [...], telemetry_path }
                  // no D_H or G here: droneos-metrics derives them, tagged with metrics_version
PolicyFile    = { format_version, arch: "mlp"|"gnn", layers: [...], activations: [...],
                  weights_f32_b64, sha256,
                  provenance: { trainer: "<project name and commit>", engine_version,
                                trained_on_schedules: [schedule_id...] } }   // must not list any held_out schedule
```

`policy_arm` (WAVE-16 T16.3) refuses a `PolicyFile` whose checksum fails or whose `trained_on_schedules` includes a held-out schedule.

Seeds: `seed = hash(scenario_id, schedule_id, layout_id, replicate)`; the trainer logs it too. Engine version is recorded in every RunRecord.

## 6. Workstation time (RTX 3080, also used by NeuroGenesis)

| Block | Estimate |
|---|---|
| E4 learned-arm training (swarm training project) | 10–40 GPU-h `[estimate]` |
| ODM meshing for S3 sites | per site, hours |

The workstation's nights are shared with NeuroGenesis work. Book through the owner, using the NeuroGenesis night types (GPU-train, CPU-wide, exclusive-measure, SAE; their DD-17). VRAM (10 or 12 GB) is unverified until HUMAN-07 step 4 runs.

## 7. Ethics gate

Benign tasks only: coverage, mapping, search and rescue. No pursuit, targeting, or adversarial counter-drone tasks. Simulation only. Same wording as PLAN-10 §5.

## 8. Change log

| Version | Date | By | Change |
|---|---|---|---|
| 0.1.0-draft | 2026-12-14 | DroneOS | First draft; metrics provisional; sent to NeuroGenesis for review |
| 0.2.0-draft | 2026-12-14 | DroneOS | Separate applications (owner decision 2026-12-14, recorded on the NeuroGenesis side as DD-18): DroneOS-only, not R3, not K2; ownership and workstation sections rewritten. NeuroGenesis review suggestions (emit P(t) curves and raw P₋ᵢ and leave D̃_H/G to analysis code; signed I_i; G averaged over start layouts; comms graph and alive mask in `info`; centralised mode; grid view; search-and-rescue targets as abstract beacon cells only) are **held for an owner decision** |
| 0.3.0-draft | 2026-12-14 | DroneOS | Owner decisions D21 and D25. D21: D̃_H and G wait for the NeuroGenesis frozen definitions; the environment records raw `P(t)` curves and signed `P_{−i}`, and metrics are versioned functions over stored records (this adopts the review's raw-data, signed-impact and layout-averaging points). D25: training lives in a separate swarm training project; `PolicyFile` with provenance added; held-out schedules can never appear in training provenance |
