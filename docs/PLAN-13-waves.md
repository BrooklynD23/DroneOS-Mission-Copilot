# PLAN-13 — Wave map for the platform expansion (WAVE-08…18)

Same rules as [PLAN-02](PLAN-02-waves.md): waves run in order through `.claude/workflows/loop-build.js`; tasks inside a wave run in parallel and are file-disjoint; one named task per wave owns `package.json`, lockfiles and `Cargo.toml` changes. Design: [PLAN-10](PLAN-10-platform-expansion.md), [PLAN-11](PLAN-11-engine-and-contracts.md), [PLAN-12](PLAN-12-autonomy-sim-swarm.md).

**Running it:** WAVE-07 is `blocked-human` (HUMAN-02), so start the loop at 8: `Workflow({name:'loop-build', args:{from:8}})`. WAVE-17 is the only new wave with a human prerequisite (HUMAN-04, Docker/WSL2 for PX4).

Common gate core for WAVE-08+: `pnpm lint && pnpm test && pnpm build && uv run --project sim pytest -q sim/tests && (cd engine && cargo fmt --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace)`.

| Wave | Track | Goal | Parallel tasks | Depends on | Gate extras | Est. h |
|---|---|---|---|---|---|---|
| [WAVE-08](WAVE-08-engine-foundation.md) | Engine | Engine in CI, all pattern contracts, WASM packaged for the app, Python wheel in `sim/` | T08.1 engine restructure + CI + WASM package · T08.2 zod contracts for every pattern · T08.3 Python wheel + 2.5D oracle | 06 | WASM drift, parity 100/100 ×3 | 22 |
| [WAVE-09](WAVE-09-pattern-compilers.md) | Patterns | Every S0/S1 pattern compiles, plus TS wrapper | T09.1 TS engine wrapper + drift test · T09.2 area family · T09.3 linear + UTM guard · T09.4 orbit/perimeter/panorama/patrol/POI · T09.5 SAR + spray · T09.6 split-by-battery | 08 | oracle on every pattern fixture | 34 |
| [WAVE-10](WAVE-10-world-data.md) | 3D lift | Site packs (terrain + buildings), synthetic worlds, S2 obstacle checks | T10.1 world pipeline · T10.2 synthetic worlds · T10.3 site-pack contract + loader + 2 packs · T10.4 obstacle + canopy clearance (engine + oracle) · T10.5 Yosemite site tooling | 09 | pack validation, oracle parity | 30 |
| [WAVE-11](WAVE-11-llm-spec-export.md) | Copilot | LLM writes specs; API v2 on the engine; exporters; spec review UI | T11.1 LLM spec/raw + E1 harness · T11.2 `/api/plan` v2 + flow, retire TS validator · T11.3 exporters (QGC, DJI KMZ) · T11.4 spec review + export UI | 10 | `pnpm e2e` | 30 |
| [WAVE-12](WAVE-12-viewer.md) | Viewer | MapLibre editor + three.js 3D view (+ optional photoreal display) | T12.1 MapLibre editor · T12.2 3D scene lib + component · T12.3 photoreal display (optional key) · T12.4 3D e2e | 11 | `pnpm e2e`, bundle budget | 28 |
| [WAVE-13](WAVE-13-structure-3d.md) | Patterns S2/S3 | Building scans and mesh viewpoint planning | T13.1 structure/facade/line-follow · T13.2 viewpoint_3d on meshes · T13.3 mesh import + ODM tooling · T13.4 coverage view | 12 | coverage fixtures | 30 |
| [WAVE-14](WAVE-14-tier-a-onboard.md) | Autonomy | Tier A simulator and onboard runtime as separate crates; default envelope; EXP-02/03 preregistered | T14.1 `droneos-sim` · T14.2 `droneos-onboard` · T14.3 envelope compiler · T14.4 experiment template + EXP-02/03 | 09 | — | 34 |
| [WAVE-15](WAVE-15-harness-swarm.md) | Autonomy + swarm | Closed loop, Monte Carlo, swarm core, INTERFACE-01 metrics, policy loader | T15.1 harness + CLI + Python env · T15.2 swarm env + CBBA-lite · T15.3 schemas + metrics · T15.4 policy loader | 14 | 0 breaches on CI sweep | 32 |
| [WAVE-16](WAVE-16-swarm-research-api.md) | Swarm research | Python SwarmEnv, E4 preregistration and baseline runs, policy-in-the-loop eval | T16.1 SwarmEnv/Batch · T16.2 EXP-04 + baseline · T16.3 policy arm | 15 | baseline reproducible | 18 |
| [WAVE-17](WAVE-17-tier-b-sitl.md) | Autonomy | PX4 SITL with link proxy and failure injection; Tier A calibration; recorded fault replays | T17.1 link proxy · T17.2 onboard ↔ MAVLink + fault runner · T17.3 calibration + replays | 16 (+HUMAN-04) | proxy unit tests in CI; SITL local | 28 |
| [WAVE-18](WAVE-18-research-ui.md) | Research UI | Fault timelines, swarm replay, contingency evidence, experiments page | T18.1 fault timeline · T18.2 swarm replay · T18.3 report + experiments page · T18.4 e2e | 17 | `pnpm e2e` | 22 |
| | | | | | **Total** | **308** |

```mermaid
graph LR
  W6[WAVE-06] --> W8[08 engine] --> W9[09 patterns] --> W10[10 world data] --> W11[11 LLM + export] --> W12[12 viewer] --> W13[13 structure/3D]
  W9 --> W14[14 Tier A + onboard] --> W15[15 harness + swarm] --> W16[16 swarm research API] --> W17[17 Tier B SITL] --> W18[18 research UI]
  H4[HUMAN-04 Docker] -.-> W17
  H8[HUMAN-08 Google key, optional] -.-> W12
  W10 --> H9[HUMAN-09 Yosemite pack]
  H7[HUMAN-07 workstation GPU] -.-> E4[E4 training, swarm training project]
  E4 -.PolicyFile.-> W16
```

The loop runs waves in number order, so WAVE-14 runs after WAVE-13 even though it only needs WAVE-09. To build autonomy first, run `{from:14, to:18}` after WAVE-09 and come back with `{from:10, to:13}` (WAVE-18 only needs the 3D view from WAVE-12 for its swarm 3D task; skip T18.2's 3D part if run early); the dependencies above allow it.

## New human docs

| Doc | Needed before | Blocks a code wave? |
|---|---|---|
| [HUMAN-07](HUMAN-07-workstation-rust-gpu.md) Workstation: Rust, maturin, CUDA, Docker | Big Tier A sweeps, E4 training, ODM | No (CI runs small sweeps) |
| [HUMAN-08](HUMAN-08-google-tiles-key.md) Google Map Tiles key (optional, deferred by D24) | Photoreal display | No (feature hidden without key) |
| [HUMAN-09](HUMAN-09-build-yosemite-site-pack.md) Build the Yosemite site pack | Real-site demos and E2/E3 runs on real terrain | No (tooling and fixtures ship in WAVE-10 T10.5) |

## Ownership suggestion

| Person | Tracks |
|---|---|
| Safety / validator | Engine validator, envelope, guard (T08.1, T10.4, T14.2, T14.3) — **not** the oracle |
| Robotics / sim | Oracle, Tier A/B, link proxy, calibration (T08.3, T14.1, T15.1, WAVE-17) |
| GenAI / API | LLM spec, E1, API v2 (T11.1, T11.2) |
| Frontend | MapLibre, three.js, research UI (WAVE-12, 18) |
| Swarm research | INTERFACE-01, swarm research API (T15.3, WAVE-16) |

---

## Added 2026-12-24: mountain missions, WAVE-19…25

Appended; nothing above was changed by this section. Source: the owner's scope decisions of 2026-12-24 (Studio HQ `docs/design/DECISIONS.md`, last sections). Facts and evidence: airframe-twin `docs/EXPLORATION.md`, `docs/WEATHER.md`, `docs/PROTOCOL.md`. No hours are estimated. Revised the same day after two rounds of independent review.

**Split of work:** DroneOS keeps maps, 3D, planning, simulation, swarm, replay and the clue finder. Airframe Twin keeps drone files, performance (trip time in wind included), weather data, the go / no-go rule and the shared messages. Nothing is built twice.

| Wave | Goal | Parallel tasks | Depends on | Gate extras |
|---|---|---|---|---|
| [WAVE-19](WAVE-19-mountain-routes.md) | Baldy in the app: why straight home fails, and the fix. Plan only | T19.1 | 16 | four known answers; e2e |
| [WAVE-20](WAVE-20-weather.md) | The weather decision on screen, in the report and in every export | T20.1 load and show · T20.2 mark in the file | 19, airframe-twin 01, HUMAN-10 | e2e reads the downloaded file |
| [WAVE-21](WAVE-21-fly-the-mountain.md) | Fly the mountain in the physics simulator, in a chosen wind | T21.1 | 19 | 30 runs recorded as flyable or not; old records unchanged |
| [WAVE-22](WAVE-22-handover.md) | Land, hand over, come home; drone, base station, beacon | T22.1 second message reader · T22.2 mission · T22.3 landing places | 20, 21, airframe-twin 02, HUMAN-13 | 50 runs without a rule finding |
| [WAVE-23](WAVE-23-possible-match.md) | "Possible match" for gear and colours, human decides | T23.1 made-up pictures · T23.2 finders · T23.3 review | 19 | held-back pictures; word check |
| [WAVE-24](WAVE-24-search-score.md) | A team against one drone, an honest score | T24.1 tracks · T24.2 join and score | 16, 21, 23 | 30 pairs; losing is allowed |
| [WAVE-25](WAVE-25-case-studies.md) | Public cases as scenarios | T25.1 | 22, HUMAN-12 | 30 runs per case |

**Running it:** WAVE-07 and WAVE-17 stay blocked on their own human steps and are not needed here. Start with `Workflow({name:'loop-build', args:{from:19, to:19}})`. The loop goes in number order and stops at WAVE-20 until HUMAN-10 is done; WAVE-21 and 23 do not need it and can be started with `from`/`to`.

**Rust tasks in parallel:** `uv run` rebuilds the Rust packages, so a half-finished Rust task can break a Python task beside it. Where a wave has both, a Python failure during a Rust task is run again after it, before it counts.

**Limits that stay (PLAN-10 §5):** simulation only; no tracking, pursuit or targeting; no release in flight; no detection of people. A beacon announces itself; a clue is an object.

**Unchanged:** INTERFACE-01 schemas, `RunRecord`, `Envelope`, EXP-04 and its baseline. HUMAN-10 adds a dated note to INTERFACE-01; no agent edits it.

**Put off on purpose:** wind in DroneOS's flight time; a way-home option in the route compiler; the weather model's note on screen; hazards and beacon symbols found by camera; the two cases without data.

| Doc | Needed before | Blocks a code wave? |
|---|---|---|
| [HUMAN-10](HUMAN-10-shared-files.md) Approve the shared weather files | WAVE-20 | Yes |
| [HUMAN-13](HUMAN-13-shared-messages.md) Approve the shared messages | WAVE-22 | Yes |
| [HUMAN-11](HUMAN-11-baldy-extras.md) Wilderness boundary, aerial photo | nothing | No |
| [HUMAN-12](HUMAN-12-choose-cases.md) Choose cases, read the sources | WAVE-25 | Yes |
