# WAVE-08 — Engine foundation: CI, contracts for every pattern, WASM in the app, Python wheel
Depends on: WAVE-06
Human prerequisites: none

Design: [PLAN-11](PLAN-11-engine-and-contracts.md) §2, §6, §7. Starts from the spike in `engine/` (parity 100/100 native/WASM/Python). Only T08.1 edits `package.json`, `engine/Cargo.toml` and crate `Cargo.toml` files; only T08.3 edits `sim/pyproject.toml` / `sim/uv.lock`.

## Pattern parameter table (shared by T08.1 Rust structs and T08.2 zod)

Common to every pattern: `speed_mps` (1–25), `terrain_follow` (bool, default true), `altitude` = one of `{mode:"agl"|"amsl"|"rel_home", value_m}` or `{gsd_cm}` (camera required), optional `camera`, `gimbal {pitch_deg -90..30, mode:"fixed"|"poi"}`, `trigger {kind:"distance"|"time"|"per_waypoint", value}`, `modifiers {split_by_battery?: bool, partition?: {drones 1..16}}`.

| pattern | Extra fields |
|---|---|
| `area_survey` | `area` Ring, `front_overlap`, `side_overlap` (0–0.95), `heading_deg?`, `terrain_step_m` (5–500, 25), `turnaround_m` (0–100) |
| `double_grid` | as `area_survey`; second grid at +90° |
| `oblique` | as `area_survey` + `tilt_deg` (20–60), `directions` (4) |
| `orbit` | `center` LatLon, `radius_m` (5–500), `laps` (1–5), `points_per_lap` (8–72), `clockwise` |
| `structure_scan` | `footprint` Ring, `standoff_m`, `layer_step_m`, `top_m?` (from site pack when absent) |
| `facade_scan` | `face` [LatLon, LatLon], `base_m`, `top_m`, `standoff_m`, `vertical_overlap`, `horizontal_overlap` |
| `perimeter` | `boundary` Ring, `offset_m` (−100..100), `camera_inward` |
| `panorama` | `point` LatLon, `yaw_steps` (4–36), `pitch_steps` [deg] |
| `viewpoint_3d` | `mesh_id`, `standoff_m`, `max_incidence_deg`, `target_coverage` (0.5–0.99) |
| `poi_inspection` | `pois` [{id, lat, lon, standoff_m, hold_s}] (≤50) |
| `corridor_scan` | `line` LatLon[] (2–200), `width_m`, `side_overlap`, `front_overlap` |
| `line_follow` | `line` LatLon[], `offset_m`, `height_above_line_m` |
| `expanding_square` | `datum` LatLon, `track_spacing_m`, `legs` (4–60) |
| `sector_search` | `datum` LatLon, `radius_m`, `sectors` (3 or 6) |
| `parallel_track` | `area` Ring, `track_spacing_m`, `heading_deg?` |
| `creeping_line` | `area` Ring, `track_spacing_m`, `along_major_axis` |
| `spray_swath` | `field` Ring, `swath_m`, `headland_m`, `heading_deg?` |
| `patrol_loop` | `route` LatLon[] (≥3), `loops` (1–20), `dwell` [{index, hold_s}] |
| `waypoints` | `mission` = MVP `Mission` (raw path, ≤50 waypoints) |

`Envelope` (PLAN-12 §4) and `CompiledMission` / `EngineWaypoint` as in PLAN-11 §2.

## Tasks
### T08.1 — Engine restructure, CI, WASM package
- Files: `engine/**` (except `engine/fixtures/specs/**`), `.github/workflows/engine.yml`, `scripts/build-engine.sh`, `src/lib/engine/pkg/**` (generated), `package.json`
- Do:
  1. Move `spec.rs`/`survey.rs` into `engine/crates/droneos-engine/src/patterns/{mod.rs,<pattern>.rs}`: `mod.rs` holds the `MissionSpec` enum with **every** pattern above; each `<pattern>.rs` holds its params struct (`deny_unknown_fields`, ranges checked in `check()`) and `compile()`. `area_survey` keeps the spike code; every other `compile()` returns `Err("pattern <x> not implemented yet")` (WAVE-09/13 fill them, one file each).
  2. Switch the workspace to `members = ["crates/*"]` (later waves add crates without touching the root manifest). Add `envelope.rs` (Envelope struct + `check()`), `mission_v2.rs` (`EngineWaypoint`, `CompiledMission`), keep `validate.rs` parity unchanged.
  3. Add workspace deps needed by WAVE-09 now, pinned exactly (PLAN-11 §10): `geo 0.34.0`, `i_overlay 9.3.0`, `rstar 0.14.0`, `geographiclib-rs` (latest, record in RESEARCH-04). Do not use them yet beyond compiling.
  4. `scripts/build-engine.sh`: builds the `wasm` profile and runs `wasm-bindgen --target web --remove-name-section --remove-producers-section --out-dir src/lib/engine/pkg`; commit the output (Vercel has no Rust). `package.json` scripts: `engine:build`, `engine:test` (`cd engine && cargo test`).
  5. `.github/workflows/engine.yml`: Rust 1.97.0, `cargo fmt --check`, `clippy -D warnings`, `cargo test`, `cargo install wasm-bindgen-cli --version 0.2.130 --locked` (cached), rebuild WASM and `git diff --exit-code src/lib/engine/pkg` (drift), then `pnpm exec tsx engine/spike/smoke.ts` (parity must print 100/100).
- Tests (write first): one Rust test per pattern that its JSON example (`engine/fixtures/specs/<pattern>.json`, written by T08.2) deserialises — mark these `#[ignore]` until the fixture exists, and un-ignore in WAVE-09 T09.1; a test that every non-implemented pattern returns the not-implemented error; envelope `check()` unit tests; existing 14 tests still pass.
- Acceptance: `cd engine && cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test`, `bash scripts/build-engine.sh && git diff --exit-code src/lib/engine/pkg`

### T08.2 — zod contracts for every pattern, Envelope, Mission v2
- Files: `src/lib/schema/spec.ts`, `src/lib/schema/envelope.ts`, `src/lib/schema/mission-v2.ts`, `src/lib/schema/spec.test.ts`, `scripts/export-schema.ts`, `schemas/*.json` (generated), `engine/fixtures/specs/*.json`
- Do:
  1. zod `.strict()` schemas for every row of the table above, a discriminated union `MissionSpec` on `pattern`, `Envelope`, `EngineWaypoint`, `CompiledMission`, `LlmPlanOutput = {kind:"spec", spec} | {kind:"raw", mission}`.
  2. Extend `export-schema.ts` to write `schemas/spec.schema.json`, `schemas/envelope.schema.json`, `schemas/compiled-mission.schema.json`.
  3. One valid example per pattern in `engine/fixtures/specs/<pattern>.json` (around the PX4 SITL home, inside the north-roof geofence where sensible).
- Tests: every fixture parses; each pattern rejects one unknown field and one out-of-range number; `LlmPlanOutput` rejects a spec with coordinates in a field that should not have them (e.g. `area_survey.waypoints`); schema drift check as in WAVE-01.
- Acceptance: `pnpm vitest run src/lib/schema`, `pnpm schema:export && git diff --exit-code schemas`

### T08.3 — Python wheel in `sim/`, 2.5D oracle, cross-language parity
- Files: `sim/pyproject.toml`, `sim/uv.lock`, `sim/droneos_sim/oracle.py`, `sim/droneos_sim/terrain.py`, `sim/tests/test_engine_parity.py`, `sim/tests/test_terrain_oracle.py`
- Do:
  1. Add `droneos-engine` as a path dependency built by maturin (`[tool.uv.sources] droneos-engine = { path = "../engine/crates/droneos-engine-py" }`, maturin 1.16.0 build backend).
  2. `terrain.py`: numpy bilinear sampler for the same `Terrain` JSON, written independently of the Rust code (do not read `terrain.rs`).
  3. Oracle gains optional terrain checks (`terrain_clearance`, `agl_ceiling`) using its own sampler and shapely.
- Tests: all 100 TS fixtures through `droneos_engine.validate_mission` equal the fixture's expected violations; the oracle agrees with the engine on the hill fixtures from `engine/crates/droneos-engine/tests/survey.rs` (re-create them in Python from the same parameters); terrain sampler unit tests (corners, clamping, bilinear midpoint).
- Acceptance: `uv sync --project sim --locked && uv run --project sim pytest -q sim/tests && uv run --project sim ruff check sim && uv run --project sim ruff format --check sim`

## Wave gate
- Commands: `pnpm lint && pnpm test && pnpm build && uv run --project sim pytest -q sim/tests && (cd engine && cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test) && pnpm exec tsx engine/spike/smoke.ts`
- Review focus: Rust and zod parameter names and ranges match the table exactly; no pattern compiles silently to an empty route; WASM output in `src/lib/engine/pkg` is reproducible; the oracle's terrain code is independent of the Rust code; no new npm dependency.
