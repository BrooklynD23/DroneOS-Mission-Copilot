# PLAN-10 — Platform expansion: automated mission planning for every drone job

Written 2026-12-14 from a design interview with the project owner. Builds on the MVP ([PLAN-00](PLAN-00-overview.md), WAVE-00…07). Companion docs: [PLAN-11](PLAN-11-engine-and-contracts.md) engine and contracts, [PLAN-12](PLAN-12-autonomy-sim-swarm.md) autonomy, simulation and swarm, [PLAN-13](PLAN-13-waves.md) wave map, [INTERFACE-01](INTERFACE-01-neurogenesis.md) shared contract with NeuroGenesis, [RESEARCH-04](RESEARCH-04-platform-expansion.md) evidence.

## 1. One paragraph

The MVP turns one sentence into a short list of waypoints and proves every check. The platform keeps that spine (**LLM drafts → deterministic engine compiles and validates → human approves a visible diff → simulation flies → evidence-linked report**) and widens it in four ways. (1) **Every mission type** commercial tools offer: survey grids, oblique and 3D capture, facades, corridors, search patterns, spraying, raw waypoints. (2) **Flatten-to-3D**: the operator draws on a 2D map; the engine lifts the drawing onto terrain, then onto extruded buildings, then onto a full 3D mesh, the way DJI, UgCS and QGroundControl do. (3) **Onboard autonomy in simulation**: drones that lose the link, lose or get bad GPS, or lose a motor keep working toward the objective inside an envelope the operator pre-approved. (4) **Swarms**: several drones share a job and recover when one drops out. The swarm work is the drone rung of the NeuroGenesis Damage Ladder (R3).

## 2. Decision log (design interview, 2026-12-14)

| # | Question | Decision | Consequence |
|---|---|---|---|
| D1 | How does this relate to NeuroGenesis ("biogenesis")? | All four: swarm/damage recovery, shared 3D viewer, edge-AI onboard, research method. **Superseded 2026-12-14: separate applications** (NeuroGenesis DD-18) | §6 below |
| D2 | Which mission types first? | All of them, plus more drawn from existing programs | Catalogue §4; PLAN-13 tracks |
| D3 | What does "flatten map to 3D" mean? | **Staged**: 2.5D (terrain, extruded buildings) first, full 3D mesh later | PLAN-11 §4 stages S0–S3 |
| D4 | Where may output go? | **Simulation + export files** (QGC `.plan`, DJI KMZ/WPML), labelled not validated for flight | PLAN-11 §8; no live upload, ever, without a new decision |
| D5 | Primary audience? | **Research platform** (single user, no accounts), plus a public demo | Stay on Vercel Hobby (non-commercial); heavy work on the RTX 3080 |
| D6 | What does the LLM produce? | **Both, spec preferred**: a typed `MissionSpec` for patterns; raw waypoints allowed for odd requests | PLAN-11 §2; raw path labelled `RAW WAYPOINTS` |
| D7 | Where does compute run? | **Hybrid**: light work in the web app, heavy 3D and swarm work in Python on the workstation | PLAN-11 §7 |
| D8 | First slice? | No deadline; build all tracks, in dependency order | PLAN-13 |
| D9 | Native engine language? | Owner asked; recommended and adopted **Rust → WASM + PyO3** (§3) | `engine/` spike, PLAN-11 §7 |
| D10 | Where does the validator live? | **Rust validator + independent Python oracle** | TS validator retired in WAVE-11 after parity; oracle stays separate |
| D11 | 3D data? | **Open data** for planning; **Google/Cesium tiles for display only** | PLAN-11 §5; licence rules |
| D12 | How to coordinate with NeuroGenesis sessions? | **Shared interface doc**. **Superseded 2026-12-14**: NeuroGenesis did not adopt it | INTERFACE-01 is now DroneOS-only |
| D13 | Swarm replanning? | **Classical baseline + learned arm** | PLAN-12 §7 |
| D14 | Edge AI onboard? | **Onboard replanning**: keep working through lost link, bad GPS, broken parts or noisy links, using sensors and the plan | PLAN-12 §4–6 |
| D15 | 3D viewer? | Owner asked for the best mix of looks and performance; adopted **MapLibre GL (2D/2.5D editing) + three.js WebGPU with 3d-tiles-renderer (3D)** | PLAN-11 §9 |
| D16 | Deliverables of this phase | PLAN + WAVE docs, explorer page, engine spike code | This doc set, `engine/`, explorer artifact |
| D17 | How to simulate failures? | **Three tiers**: fast Rust sim, PX4 SITL + Gazebo with failure injection, replays | PLAN-12 §2 |
| D18 | Autonomy on lost link? | **Pre-approved envelope** enforced by an onboard Rust safety guard; no LLM onboard | PLAN-12 §4 |
| D19 | GNSS-denied fallbacks? | **VIO + terrain/map matching + swarm cooperative nav** | PLAN-12 §6 |
| D20 | Fault types? | **All four groups**: comms, GNSS (incl. spoofing), actuator/airframe, sensors and power | PLAN-12 §3 |
| D21 | D̃_H and G definitions? (follow-up, 2026-12-14) | **Wait for NeuroGenesis** to freeze theirs, then copy them in as DroneOS definitions | INTERFACE-01 §4: env records raw `P(t)` and signed `P₋ᵢ`; metrics are versioned functions over stored records; EXP-04 not preregistered until then |
| D22 | First real site? | **A real national park, from scanned maps, to stress-test outside urban areas.** Recommended and adopted as default: **Yosemite, Tenaya Canyon mouth / Mirror Lake / base of Half Dome** (about 2 × 2 km) | WAVE-10 T10.5, HUMAN-09; RESEARCH-04 §G. Simulation only: flying there is prohibited (NPS RM-60, 36 CFR 1.5) |
| D23 | PX4 pin? | **Bump to stable `v1.18.0`** | Done: tag confirmed on Docker Hub 2026-12-14 |
| D24 | Photoreal display? | Owner asked for a recommendation; adopted **open data only for now**: NAIP orthoimagery and the scanned USGS topo map draped on 3DEP terrain. Google key (HUMAN-08) deferred | WAVE-12 T12.2; T12.3 stays optional and unbuilt until a key exists |
| D25 | Who trains the learned swarm arm? | **A separate swarm training project**; DroneOS keeps the abstraction (env API, `PolicyFile`, evaluation) | INTERFACE-01 §2, §5; WAVE-15 T15.4, WAVE-16 |

### Why Rust over C++ (D9)

| Need | Rust | C++ |
|---|---|---|
| Browser + Vercel (WASM) | `wasm-bindgen` builds directly; spike bundle 205 KB raw / 79 KB gzip | Emscripten + CMake; larger glue and build matrix |
| Python on the 3080 | PyO3 + maturin: one abi3 wheel for Python ≥3.12 (spike: built and passing) | pybind11 + scikit-build; one wheel per Python version |
| Onboard safety guard and replanner | Memory safety by default; Ferrocene offers a safety-qualified toolchain if this ever nears real flight | Possible, but needs MISRA-style discipline and tools |
| Geometry/robotics libraries | `geo`, `i_overlay`, `rstar`, `parry3d`, `nalgebra`, `rayon`, `mavlink` (RESEARCH-04 §A) | Stronger: CGAL (GPL/commercial), Open3D, PCL, native PX4/ROS 2 |
| Mitigation for the C++ gap | Use Open3D/PCL from **Python** for offline mesh work; `cxx` bridge if a C++ library must enter the engine | — |

Spike evidence: the Rust validator matches the TS validator on **100/100** fixtures natively, in WASM and in Python, and runs ~2.7× faster than the turf version in Node, including the JSON copies ([RESEARCH-04 §F](RESEARCH-04-platform-expansion.md)).

## 3. Users and jobs

| User | Job | What they need from us |
|---|---|---|
| Owner as researcher | Run fault and swarm experiments; compare LLM-spec vs raw planning | Tier A sim at thousands of runs; preregistered metrics; reproducible seeds |
| Demo audience | See "draw → 3D → validated → flown → reported" in 3–5 minutes | Hosted replay mode, honest labels, no keys |
| Future operator (not now) | Plan real jobs and export them to an aircraft | Export files with a clear not-validated label; nothing more until a new decision |

## 4. Mission catalogue

Every pattern is a `MissionSpec` variant with its own compiler in the engine (PLAN-11 §2). "Seen in" names the products that inspired it ([RESEARCH-04 §E](RESEARCH-04-platform-expansion.md); DJI Pilot 2 names are partly UNVERIFIED there).

| Group | Pattern id | What it flies | Seen in | Stage | Wave |
|---|---|---|---|---|---|
| Mapping | `area_survey` | Back-and-forth grid at GSD/overlap; terrain-follow | DJI Area/Mapping, QGC Survey, UgCS Area scan, Pix4Dcapture Grid, Auterion Survey | S1 (spike done) | 08–09 |
| Mapping | `double_grid` | Two perpendicular grids for better 3D surfaces | Pix4Dcapture Double Grid, Site Scan Crosshatch | S1 | 09 |
| Mapping | `oblique` | Nadir pass plus four tilted passes (5-direction) | DJI Oblique / Terra Oblique | S1 | 09 |
| Mapping | `split_by_battery` (modifier) | Cuts any long route into flights that fit the battery, with resume points | DJI mapping flight blocks, QGC resume | S0 | 09 |
| Structure | `orbit` | Circle(s) at radius/height with camera on the centre | Pix4Dcapture Circular, Litchi POI | S1 | 09 |
| Structure | `structure_scan` | Stacked orbits around a footprint, layer by layer | QGC Structure Scan | S2 | 13 |
| Structure | `facade_scan` | Vertical lawnmower in front of one building face | UgCS Vertical scan, Site Scan Vertical Scan | S2 | 13 |
| Structure | `perimeter` | Offset loop around a site boundary, camera inward | Site Scan Perimeter | S1 | 09 |
| Structure | `panorama` | One point, gimbal sweep | Site Scan Panorama | S0 | 09 |
| Structure | `viewpoint_3d` | Close-range viewpoints placed on a mesh for full coverage | DJI Terra Detailed Inspection; Smart-3D-style capture | S3 | 13 |
| Structure | `poi_inspection` | Visit POIs at a standoff with gimbal aim (the MVP north-roof demo, generalised) | DJI Waypoint + POI, Auterion Waypoint with POI | S1 | 11 |
| Linear | `corridor_scan` | Buffered strips along a polyline | QGC Corridor Scan, DJI Linear/Strip, UgCS Corridor, Site Scan Corridor | S1 | 09 |
| Linear | `line_follow` | Tower-to-tower or pipe following at offset and height above the line | DJI Terra power-line inspection | S2 | 13 |
| Search & rescue | `expanding_square`, `sector_search`, `parallel_track`, `creeping_line` | Standard IAMSAR search patterns with track spacing from sweep width | IAMSAR manual patterns; SAR tools | S1 | 09 |
| Agriculture | `spray_swath` | Field coverage at swath width with headland turns, fixed AGL | Agricultural spray planners | S1 | 09 |
| Security | `patrol_loop` | Repeating perimeter or route loop with dwell points | Patrol modes in enterprise tools | S1 | 09 |
| Any | `waypoints` | Raw waypoints (LLM fallback or hand-drawn) | DJI Waypoint, Litchi, QGC | S0–S1 | 11 |
| Swarm | `partition` (modifier) | Splits any coverage pattern across N drones; replans on dropout | Research (PLAN-12 §7) | S1 | 15 |

Stages: S0 = 2D, S1 = 2.5D on terrain, S2 = 2.5D with extruded buildings, S3 = full 3D mesh (PLAN-11 §4).

## 5. Scope boundaries

| In | Out (why) |
|---|---|
| Civil jobs: mapping, inspection, SAR, agriculture, security patrol of own sites | Anything that tracks, pursues or targets people or vehicles; payload release other than spray simulation (ethics gate, mirrors NeuroGenesis "benign swarm" rule) |
| Fault robustness: comms loss, GNSS loss/jamming/spoofing **detection**, actuator and sensor faults | Research into defeating someone else's jamming, spoofing or counter-drone systems |
| Simulation (Tier A/B/C) and file export with a not-validated label | Uploading to a real aircraft, real flight tests, BVLOS (Part 108 not final as of 2026-12-14, RESEARCH-04 §E) |
| Single user, no accounts | Multi-tenant SaaS, billing (would need a paid host; Vercel Hobby is non-commercial) |

## 6. How this relates to NeuroGenesis

**Separate applications (owner decision 2026-12-14, recorded on the NeuroGenesis side as DD-18).** DroneOS is not part of the NeuroGenesis research spine: it is not the substrate for their Damage Ladder rung R3 (that stays on their HIVE/VMAS harness), and DroneOS results never count toward their stop rule K2. [INTERFACE-01](INTERFACE-01-neurogenesis.md) is a DroneOS-only document. Any future exchange (for example their draft `AirframeSpec` drone description, or a fault taxonomy mirrored by hash) is opt-in and needs a new decision on both sides.

What remains is borrowed ideas, not links. Source: the NeuroGenesis Program Report and 3D Previews artifacts.

| NeuroGenesis idea | DroneOS counterpart | What is borrowed |
|---|---|---|
| Damage Ladder **R3**: swarm unit dropout × architecture | E4 (PLAN-12 §8), WAVE-15/16 | The question shape only; DroneOS runs its own E4 |
| Normalised post-damage recovery **D̃_H**, lesion-impact Gini **G** | DroneOS definitions in INTERFACE-01 §4 | Names and intent; definitions are DroneOS's own and not compared with NeuroGenesis numbers |
| Stop rule **K2** | E4 stop rule | "No held-out benefit → publish the negative"; nothing counts toward K2 |
| **Limp-Home (B3)** and Servo-Honest Legs (B2): recovering from body damage | Actuator-fault experiments, onboard replanning after motor loss (E2) | The "train under local failure, test on unseen failure" protocol |
| **Wave 9 Edge AI** (Edge Chip scene: quantisation, fault injection, checksum protection) | Onboard runtime under bit-flip and quantisation faults with a checksum-protected guard (E5) | Fault-injection ideas; no shared vocabulary file |
| **3D Previews** (three.js scenes) | three.js 3D mission view (PLAN-11 §9) | Visual style |
| Preregistration, matched nulls, honest labels | PLAN-12 §8 preregistered experiments; existing label rules (AGENT.md #7) | The review discipline |
| RTX 3080 GPU calendar (10 or 12 GB, VRAM unverified) | Tier A training runs, ODM meshing | Same workstation; book nights through the owner (INTERFACE-01 §6) |

## 7. Success metrics (platform level)

| Metric | Target | Measured by |
|---|---|---|
| Engine parity while both validators exist | 100% on the TS fixtures, native + WASM + Python | `cargo test`, `engine/spike/smoke.*` (WAVE-08 CI) |
| Pattern compilers | Property tests: inside area (or flagged), spacing = computed, AGL held within 1 m on terrain fixtures | `cargo test` per compiler |
| Oracle independence | Python oracle: 0 violations on every compiled fixture route and every replay | WAVE-08 T08.3, WAVE-10 |
| LLM spec vs raw (E1) | Spec path has a lower violation rate than raw waypoints on a frozen 60-prompt set | PLAN-12 §8 |
| Envelope safety | **0** envelope breaches across all Tier A and B runs (hard gate, not a target) | Tier A harness, Tier B logs |
| Mission completion under faults (E2) | Onboard contingency beats PX4 default failsafes on coverage completed, at 0 breaches | PLAN-12 §8 |
| Hosted demo | Same replay-mode guarantees as the MVP, plus a 3D view | `pnpm e2e` |

## 8. Risks

| Risk | Likelihood | Mitigation |
|---|---|---|
| Scope sprawl (every pattern, 3D, swarm, autonomy) | High | Tracks in PLAN-13 each ship a usable slice; spec-first architecture makes a new pattern a new compiler module only |
| Rust build adds CI and onboarding cost | Med | Toolchain pinned; WASM built in CI and committed as a package artifact only in WAVE-08; Python wheel built by `uv`/maturin |
| Licence breach with Google tiles | Med | Display-only, never cached or used for planning (PLAN-11 §5); lint rule: planning code cannot import the tiles module |
| Dual-use concerns (swarm + GNSS-denied autonomy) | Med | §5 boundaries; ethics checklist on every PLAN-12 experiment |
| Simulated robustness overstated as real | Med | Labels: `TIER A SIM`, `PX4 SITL`, `NOT VALIDATED FOR FLIGHT` on exports |
| VIO licence (OpenVINS is GPL-3.0) | Low | Run as a separate process over ROS/MAVLink, never linked into the engine (PLAN-12 §6) |
| 3080 VRAM too small for Isaac Sim (docs ask 16 GB) | Known | Isaac Sim is not in the plan; Tier A + gz only |
| National-park site read as permission to fly there | Med | Drones are prohibited in national parks without the superintendent's written approval (NPS RM-60 ch. 12, 36 CFR 1.5). The site pack carries a `regulatory` block; the UI and every export say `FLIGHT PROHIBITED AT THIS SITE`; simulation only |

## 9. Open questions for the owner

Answered 2026-12-14 as D21–D25 (§2). Still open:

1. **Confirm the site:** Yosemite, Tenaya Canyon box (SW 37.733 N, 119.575 W; NE 37.751 N, 119.552 W) is the recommended default. If you had a specific park or scanned map in mind, name it; the pipeline is park-agnostic and only the box and source files change (HUMAN-09).
2. **NeuroGenesis freeze (D21):** tell this project when NeuroGenesis freezes D̃_H and G, so they can be copied into INTERFACE-01 §4 before EXP-04 is preregistered.
3. **Swarm training project (D25):** name and create it when E4 training is near (after WAVE-16). Nothing in DroneOS waits on it.
