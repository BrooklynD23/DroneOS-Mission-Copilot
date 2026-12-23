# PLAN-11 — Engine, contracts, flatten-to-3D, viewer

Written 2026-12-14. Decisions D3–D11, D15 in [PLAN-10 §2](PLAN-10-platform-expansion.md). Spike: [`engine/`](../engine/README.md). Evidence: [RESEARCH-04](RESEARCH-04-platform-expansion.md).

## 1. Architecture

```mermaid
graph LR
  subgraph Browser
    ED[MapLibre 2D/2.5D editor] --> UI[Mission UI]
    V3[three.js 3D view] --- UI
    UI --> EW[engine WASM in a Web Worker]
  end
  subgraph Vercel
    API["/api/plan"] --> LLM[Claude: MissionSpec or raw waypoints]
    API --> ES[engine WASM in Node]
  end
  subgraph Workstation["Workstation (RTX 3080)"]
    PY[Python sim/ + droneos_engine wheel]
    TA[Tier A Rust sim + Monte Carlo]
    TB[Tier B PX4 SITL + gz + link proxy]
    ONB[onboard runtime binary]
    WP[world pipeline: DEM, buildings, ODM meshes]
    OR[Python oracle - independent]
  end
  UI -->|request + area| API
  API -->|spec, compiled route, validation| UI
  UI -->|approve diff| EX[exporters: QGC .plan, DJI KMZ, MAVLink]
  WP -->|site packs| ED
  PY --> TA & TB
  TB --- ONB
  TA --- ONB
  TB & TA -->|replays + fault timelines| UI
  OR -->|checks every replay and compiled fixture| TB
```

One engine crate (`droneos-engine`) is compiled four ways: WASM for the browser (Web Worker, so long compiles never block the map), WASM for Node on Vercel (the server recomputes everything, AGENT.md #5), a PyO3 wheel for the workstation, and a native binary for the simulated companion computer (WAVE-14). The LLM never sees or emits coordinates for a pattern; it fills a `MissionSpec`.

## 2. MissionSpec contract

Single source of truth stays zod in `src/lib/schema/spec.ts` (AGENT.md #1); the Rust structs mirror it and a drift test (WAVE-08 T08.2) compares the exported JSON Schema with Rust round-trips of every fixture.

```
MissionSpec = AreaSurvey | DoubleGrid | Oblique | Orbit | StructureScan | FacadeScan
            | Perimeter | Panorama | Viewpoint3d | PoiInspection | CorridorScan | LineFollow
            | ExpandingSquare | SectorSearch | ParallelTrack | CreepingLine | SpraySwath
            | PatrolLoop | Waypoints
Common: { pattern, altitude: {mode: agl|amsl|rel_home, value_m} | {gsd_cm},
          speed_mps, camera?, gimbal?: {pitch_deg, mode}, trigger?: distance|time|per_waypoint,
          terrain_follow: bool, modifiers?: {split_by_battery?, partition?: {drones}} }
CompileInput = { spec, home, site_pack_id | terrain, max_waypoints,
                 limits?: {min_agl_m?, max_agl_m?, ceiling_m?, max_leg_m?, battery?: {battery_wh, cruise_power_w, reserve_pct}} }
CompiledMission = { pattern, waypoints: EngineWaypoint[], meta, warnings, envelope?, flights? }
Flight = { first, count, transit_out, transit_back, resume_index }
EngineWaypoint = { id, lat, lon, alt_amsl_m, alt_agl_m, alt_rel_home_m, action, gimbal?, hold_s? }
```

| Rule | Why |
|---|---|
| LLM output = `{ kind: "spec", spec }` or `{ kind: "raw", mission }` (D6) | Spec preferred; raw for odd requests |
| Raw path shows a `RAW WAYPOINTS` badge and keeps the MVP's stricter limits (≤50 waypoints) | Honest labels; raw routes are where LLM errors live (E1 measures it) |
| Spec numbers are bounded in zod **and** in Rust (`deny_unknown_fields`, ranges) | Defence in depth; spike test rejects `"ignore_geofence": true` |
| `Mission` v2: up to 999 waypoints, three altitude frames, gimbal | Survey routes exceed the MVP's 50 (spike: 462 waypoints for 1 km²) |
| Pipeline: pattern compiler, then `split_by_battery`, then transit altitude per flight | Shared behaviour lives once, not in each pattern |
| Transit: a home leg that would raise `terrain_clearance` becomes climb above home, level cross, vertical descent (`meta.transit`, `transit_out`, `transit_back`; per flight in `flights`). If the ceiling or AGL limit forbids it, the leg stays and a warning says so | Without `limits`: minimum is 0.8 x the lowest pattern waypoint AGL, maximum 120 m. Legs between waypoints are the compiler's job |
| `flights` is absent for one flight; when present each flight starts and ends at home and must be validated on its own | `waypoints` stays one list with ids `wp1..wpN` |
| Compiler warnings are surfaced verbatim in the review panel | e.g. "pass 3 has 2 segments (concave area)" |

## 3. Altitude frames and geodesy

| Frame | Meaning | Used by |
|---|---|---|
| `alt_amsl_m` (canonical) | Height above mean sea level (orthometric, EGM2008 like GLO-30 and 3DEP) | Engine, terrain checks, MAVLink global frame |
| `alt_agl_m` | Height above the terrain model under the aircraft | Regulatory ceiling (120 m), GSD, terrain clearance |
| `alt_rel_home_m` | Height above take-off ground | MVP contract, PX4 relative-alt missions, DJI relative mode |

Exporters convert from AMSL and record the datum. DJI WPML height modes (relative / EGM96 / WGS84 ellipsoid) need a geoid conversion; WAVE-11 pins the geoid model before KMZ export ships (UNVERIFIED which DJI products accept which mode).

Projection: local ENU tangent plane per mission (spike `geo::Enu`). `ponytail:` ~0.1% error at 5 km; upgrade to UTM via `geographiclib-rs` when corridor missions exceed ~10 km (WAVE-09 T09.3 adds the check that rejects longer corridors until then).

## 4. Flatten-to-3D pipeline

| Stage | Input the operator draws | World model | What the engine adds | New validator checks |
|---|---|---|---|---|
| S0 2D | Polygon / line / points on a map | None (flat) | Patterns in the plane | MVP checks (geofence, no-fly, ceiling, battery, legs) |
| S1 2.5D terrain | Same | DEM grid (`Terrain::Grid`) | Terrain-following altitude; sampled extra waypoints | `terrain_clearance`, `agl_ceiling` (spike: done) |
| S2 2.5D buildings | Same + pick a building | DEM + extruded footprints with height (Overture/OSM) | Orbits and facades from footprint + height; obstacle volumes | `obstacle_clearance` (3D distance to prisms), camera standoff |
| S3 3D mesh | Pick a structure in the 3D view | Mesh from own scans (OpenDroneMap) or synthetic worlds | Viewpoint planning for coverage; collision-free paths | Mesh clearance (`parry3d`), coverage % per face |

The 2D drawing never goes away: every stage keeps the plan editable on the map, and the 3D view shows the lifted result. This mirrors how DJI, UgCS and QGroundControl hide the 3D work behind a 2D editor.

## 5. World data and licences

| Source | Use | Licence and limits | Status |
|---|---|---|---|
| Copernicus GLO-30 (AWS `copernicus-dem-30m`, no sign-in) | Terrain for any site | Free under the Copernicus licence; view-service restriction from 2026-07-28, AWS impact UNVERIFIED | Primary DEM |
| USGS 3DEP (`usgs-lidar-public`, EPT) | US sites, lidar-grade terrain | Public domain | US DEM |
| USGS 3DEP 1 m DEM + lidar point cloud (LAZ) | First real site (D22): bare-earth terrain; canopy surface = first-return DSM − DTM | Public domain ("free of charge and without use restrictions"; check the record you download, one mirror says CC BY 4.0) | WAVE-10 T10.5 |
| USGS topo maps (US Topo GeoPDF/GeoTIFF, historical scans via topoView) | **The scanned map**: display layer draped on terrain; drawing reference | Public domain | WAVE-10 T10.5, WAVE-12 T12.2 |
| USDA NAIP orthoimagery (60 cm, leaf-on) | Display imagery draped on terrain | Public domain, credit requested | WAVE-10 T10.5, WAVE-12 T12.2 |
| NPS park boundaries, trails, roads | Geofence context, no-fly labels | Boundaries CC0 (data.gov); trails/roads US government works, per-dataset licence UNVERIFIED | WAVE-10 T10.5 |
| Overture Maps buildings | Footprints, `height`, `num_floors` | ODbL (+ CC BY 4.0 sources); attribution required | Primary buildings |
| OpenStreetMap | `height`, `building:levels` (×3 m when no height) | ODbL | Fallback |
| Own scans via OpenDroneMap | S3 meshes | Ours | WAVE-13 |
| Synthetic worlds (procedural, gz) | Experiments with exact ground truth | Ours | WAVE-10, 14 |
| Google Photorealistic 3D Tiles | **Display only**; deferred (D24): outside cities Google has terrain + satellite imagery, not 3D surfaces | Terms forbid caching, pre-fetching, deriving or tracing 3D objects, and "non-visualization" uses; attributions must be shown in a line (RESEARCH-04 §B) | HUMAN-08 optional |
| Cesium ion | Display alternative | Separate terms, UNVERIFIED | Not planned |

Site packs: an offline Python tool (WAVE-10) crops data to a site and writes `public/sites/<id>/{site.json, terrain.json, buildings.json, ATTRIBUTION.md}`, plus optional `surface.json` (DSM incl. canopy) and display rasters (`display/*.jpg` with bounds). `site.json` carries a `regulatory` block when flying the real place is prohibited. Planning reads only site packs. A Biome/`tsc` path rule keeps `src/lib/engine/**` from importing the display-tiles module.

## 6. Safety layers

| Layer | Where | What it guarantees |
|---|---|---|
| L0 Schema | zod `.strict()` + Rust `deny_unknown_fields` | No unknown fields or out-of-range numbers reach a compiler |
| L1 Engine validator | Rust, same code in browser, server, Python, onboard | Geofence, no-fly, ceiling, min altitude, battery, legs, terrain, obstacles; server result is authoritative |
| L2 Oracle | Python + shapely + own numpy DEM sampler, owned by a different person | Independent re-check of every replay and compiled fixture route |
| L3 Human | Review diff, envelope shown with the route | Approve disabled while any violation exists |
| L4 Onboard guard | Rust `droneos-onboard` guard (WAVE-14) | Enforces the approved envelope in flight even if the replanner is wrong |
| L5 Autopilot | PX4 geofence, `NAV_DLL_ACT`, `COM_POS_FS_ACT` | Last line in Tier B |

L1 and L2 stay independent implementations (D10). The TS validator is retired in WAVE-11 once the Rust validator is wired into the app; until then `engine/crates/droneos-engine/tests/parity.rs` holds them equal.

## 7. Runtimes and packaging

| Runtime | Build | Loaded by |
|---|---|---|
| Browser | `cargo build --target wasm32-unknown-unknown --profile wasm` → `wasm-bindgen --target web` (no wasm-pack; RESEARCH-04 §A) | `src/lib/engine/client.ts` in a Web Worker |
| Node / Vercel | Same `.wasm`, `--target nodejs` or `web` with `initSync` | `src/lib/engine/server.ts`; traced by `outputFileTracingIncludes` |
| Python | `maturin build` abi3-py312 wheel | `sim/pyproject.toml` path dependency |
| Companion (sim) | Native binary `droneos-onboard` (x86_64 now, aarch64 later) | Tier A in-process, Tier B over MAVLink |

The JSON boundary is a `ponytail:` (copies cost O(n)); upgrade to typed arrays for meshes and swarm batches in WAVE-13/15.

## 8. Exporters

| Format | Content | Label |
|---|---|---|
| QGroundControl `.plan` (JSON, `fileType: "Plan"`, `version: 1`) | Simple mission items + `MAV_CMD_DO_SET_CAM_TRIGG_DIST`, geofence polygons, rally points | `notes`: "Simulation-validated only. Not validated for flight." |
| DJI KMZ (WPML: `wpmz/template.kml` + `waylines.wpml`) | Waypoints, heights with recorded height mode, gimbal, actions | Same text in the KML description |
| MAVLink mission (for Tier B) | `MISSION_ITEM_INT` list via the `mavlink` crate | n/a (simulation) |

Each export embeds the SHA-256 of the approved `CompiledMission` JSON so a changed file is detectable. Exporters are pure functions in the engine with golden-file tests.

## 9. Viewer stack

| Option | Verdict | Why |
|---|---|---|
| **MapLibre GL JS 6.22 (BSD-3) for the 2D/2.5D editor** | ✓ | Vector tiles, terrain, fill-extrusion buildings, smooth on mobile; replaces Leaflet in WAVE-12 (Geoman → MapLibre draw tools, version pinned in WAVE-12) |
| **three r187 `WebGPURenderer` (WebGL 2 fallback) + NASA-AMMOS `3d-tiles-renderer` 0.5.4 for the 3D view** | ✓ | Same stack as the NeuroGenesis 3D Previews; best-looking result; draws terrain meshes, extruded buildings, route ribbons, drone and swarm; shows Google tiles for display. WebGPU production readiness UNVERIFIED, hence the fallback |
| CesiumJS 1.148 | ✗ | Best geodesy, but heavy bundle and a different look from NeuroGenesis |
| deck.gl 9.4 | ✗ | Great for data layers; weaker for close-range 3D facade work |

Geodesy in three.js: the scene uses the mission's ENU frame (metres, Z up), matching the engine, so no globe maths in the view. Google tiles are placed with the renderer's ellipsoid helpers. Labels follow AGENT.md #7 (`3D PREVIEW`, `PHOTOREAL DISPLAY ONLY`).

## 10. Proposed stack additions (rows for PLAN-01 §7)

Pinned when the owning wave runs; versions from RESEARCH-04 (2026-12-14).

| Dependency | Version | Why | Wave |
|---|---|---|---|
| Rust toolchain | 1.97.0 | Engine; pinned in `engine/rust-toolchain.toml` | 08 (spike done) |
| serde / serde_json | 1.0.230 / 1.0.157 | JSON boundary | 08 (spike done) |
| wasm-bindgen + wasm-bindgen-cli | 0.2.130 | WASM bindings | 08 (spike done) |
| pyo3 (abi3-py312) / maturin | 0.30.1 / 1.16.0 | Python wheel | 08 (spike done) |
| proptest | 1.12.0 | Property tests | 08 (spike done) |
| geo / i_overlay / rstar | 0.34.0 / 9.3.0 / 0.14.0 | Polygon ops, cell decomposition, spatial index | 09 |
| geographiclib-rs | pin in WAVE-09 | UTM for long corridors | 09 |
| parry3d / nalgebra | 0.31.1 / 0.35.0 | Mesh clearance, maths | 13 |
| rayon | 1.12.0 | Monte Carlo parallelism (not in the WASM build) | 15 |
| mavlink (crate) | 0.21.0 | Onboard runtime ↔ PX4 | 17 |
| maplibre-gl | 6.22.0 | 2D/2.5D editor | 12 |
| three | 0.187.0 | 3D view | 12 |
| 3d-tiles-renderer | 0.5.4 | 3D Tiles display | 12 |
| Python: numpy, rasterio, pyproj | pin in WAVE-10 | World pipeline | 10 |

## 11. Spike results (2026-12-14)

| Check | Result |
|---|---|
| Rust unit + property + parity tests | 14 pass (`cargo test`); clippy `-D warnings` clean |
| Validator parity vs TS | 100/100 native, 100/100 WASM, 100/100 Python |
| Validate 100 fixtures in Node | TS/turf 5.7 ms, WASM 2.1 ms (median of 30, incl. JSON) |
| Compile 1 km² terrain-following survey | 462 waypoints, 21 passes, 91 m AGL at 2.5 cm GSD, 23.9 km: 5.8 ms in WASM (mostly parsing a 725 KB DEM) |
| Compile 1 km² flat survey in Python | 0.017 ms median |
| WASM size | 205 KB raw, 79 KB gzip (serde_json dominates) |
| 2.5D value | Fixed-altitude survey over a 60 m hill passes the 2D validator and is caught by `terrain_clearance` (`tests/survey.rs`) |
| Turf concave-fence check | Verified correct in turf 7 (no bug in the TS validator) |
