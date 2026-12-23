# WAVE-09 — Pattern compilers (S0/S1) and the TS engine wrapper
Depends on: WAVE-08
Human prerequisites: none

Design: [PLAN-10 §4](PLAN-10-platform-expansion.md) catalogue, [PLAN-11 §2–4](PLAN-11-engine-and-contracts.md). Each task owns exactly its pattern files; `patterns/mod.rs` dispatch already exists (WAVE-08). Dependencies were added in WAVE-08; no task edits a `Cargo.toml` or `package.json`.

Shared property checklist for every compiler (each task writes these as `proptest` tests in `engine/crates/droneos-engine/tests/<pattern>.rs`):
P1 deterministic (same input → byte-identical JSON) · P2 ids `wp1..wpN`, N ≤ `max_waypoints` or a clear error · P3 coverage points inside the drawn shape (or flagged in `warnings`) · P4 with `terrain_follow` on a grid, every waypoint's `alt_agl_m` = target ± 0.01 m and the 2.5D validator reports no `terrain_clearance` on the fixture hill · P5 the compiled route validates clean against a fence 50 m outside the shape · P6 the Python oracle agrees (fixture exported to `engine/fixtures/compiled/<pattern>.json` and checked by `sim/tests/test_compiled_routes.py`, owned by T09.1).

Shared ground (in place): P1–P5 are in `engine/crates/droneos-engine/tests/common/mod.rs` (`mod common;`). `api::compile` runs compiler, battery split, then transit altitude on the home legs; `MissionSpec::compile` is the compiler alone. Compilers set `flights: None` and own the legs between their waypoints. Open for T09.2: turn legs between `area_survey` passes are not terrain-sampled (ignored test `slanted_passes_over_the_hill`).

## Tasks
### T09.1 — TS engine wrapper, drift test, compiled-route fixtures
- Files: `src/lib/engine/index.ts`, `src/lib/engine/server.ts`, `src/lib/engine/client.ts`, `src/lib/engine/worker.ts`, `src/lib/engine/engine.test.ts`, `engine/crates/droneos-engine/tests/spec_fixtures.rs`, `scripts/export-compiled-fixtures.ts`, `engine/fixtures/compiled/**`, `sim/tests/test_compiled_routes.py`, `next.config.ts`
- Do:
  1. `server.ts`: `initSync` from the committed `.wasm` (read once with `fs`, cached); `compile(input)` and `validate(input)` take zod-parsed objects and return zod-parsed results (engine output is re-parsed: trust nothing across the boundary).
  2. `client.ts` + `worker.ts`: same API in a Web Worker, promise-based, one in-flight request per id.
  3. `next.config.ts`: add the `.wasm` to `outputFileTracingIncludes` for `/api/plan`.
  4. Un-ignore the WAVE-08 fixture tests (move them into `tests/spec_fixtures.rs`).
  5. `export-compiled-fixtures.ts` compiles every implemented pattern's spec fixture and writes `engine/fixtures/compiled/<pattern>.json`; Python test runs the oracle on each.
- Tests: zod schema of `CompiledMission` accepts every engine output; a Rust↔zod drift test (every `engine/fixtures/specs/*.json` round-trips through Rust unchanged and parses in zod); worker API tested with a fake `Worker` (pure message handler extracted to `worker-handler.ts`).
- Acceptance: `pnpm vitest run src/lib/engine`, `(cd engine && cargo test --test spec_fixtures)`, `uv run --project sim pytest -q sim/tests/test_compiled_routes.py --no-cov`

### T09.2 — Area family: `area_survey` hardening, `double_grid`, `oblique`
- Files: `engine/crates/droneos-engine/src/patterns/{area_survey,double_grid,oblique}.rs`, `engine/crates/droneos-engine/src/patterns/decompose.rs`, `engine/crates/droneos-engine/tests/{area_survey,double_grid,oblique}.rs`
- Do: boustrophedon cell decomposition for concave areas (split at critical vertices with `i_overlay`, order cells by nearest-neighbour then 2-opt) so no transit leaves the area; removes the spike's `ponytail:`. `double_grid` = two grids at heading and heading+90°. `oblique` = nadir grid + four tilted grids with the footprint shifted by `agl·tan(tilt)` and gimbal pitch set; heights from GSD at the slant range centre.
- Tests: P1–P5; the spike's U-shaped area now produces zero geofence violations against a fence equal to the area; oblique gimbal pitch matches `tilt_deg`.
- Acceptance: `(cd engine && cargo test --test area_survey --test double_grid --test oblique)`

### T09.3 — Linear: `corridor_scan`, `line_follow` (S1), long-route guard
- Files: `engine/crates/droneos-engine/src/patterns/{corridor_scan,line_follow}.rs`, `engine/crates/droneos-engine/src/geo_utm.rs`, `engine/crates/droneos-engine/tests/{corridor_scan,line_follow,geo_utm}.rs`
- Do: corridor = buffered strips parallel to each polyline segment with mitred joins; strip count from width and side overlap; `line_follow` offsets the line and holds `height_above_line_m` over terrain. `geo_utm.rs`: UTM via `geographiclib-rs` used when the route spans > 5 km; error if > 50 km.
- Tests: P1–P5; ENU vs UTM agree within 0.5% at 5 km; a 60 km corridor is rejected with a clear message.
- Acceptance: `(cd engine && cargo test --test corridor_scan --test line_follow --test geo_utm)`

### T09.4 — Point patterns: `orbit`, `perimeter`, `panorama`, `patrol_loop`, `poi_inspection`
- Files: `engine/crates/droneos-engine/src/patterns/{orbit,perimeter,panorama,patrol_loop,poi_inspection}.rs`, matching `tests/*.rs`
- Do: orbit points with gimbal yaw toward centre; perimeter = polygon offset (`i_overlay` buffer) with inward camera; panorama = one waypoint with yaw/pitch steps as actions; patrol loops with dwell; POI inspection = MVP north-roof generalised (standoff point on the home side of each POI, hold, photo).
- Tests: P1–P5; orbit radius error < 0.5 m; perimeter offset distance within 0.5 m of `offset_m` on a square.
- Acceptance: `(cd engine && cargo test --test orbit --test perimeter --test panorama --test patrol_loop --test poi_inspection)`

### T09.5 — Search and agriculture: `expanding_square`, `sector_search`, `parallel_track`, `creeping_line`, `spray_swath`
- Files: `engine/crates/droneos-engine/src/patterns/{expanding_square,sector_search,parallel_track,creeping_line,spray_swath}.rs`, matching `tests/*.rs`
- Do: IAMSAR geometry (expanding square legs 1,1,2,2,3,3…×spacing; sector search 3 or 6 sectors at 120°/60° turns); parallel track and creeping line reuse `decompose.rs` only through its public API (owned by T09.2 — if it is not merged yet, implement on convex areas and leave a `ponytail:`); spray swath with headland loop then swaths at fixed AGL.
- Tests: P1–P5; expanding square leg lengths exact; sector search returns to datum.
- Acceptance: `(cd engine && cargo test --test expanding_square --test sector_search --test parallel_track --test creeping_line --test spray_swath)`

### T09.6 — Modifier: `split_by_battery`
- Files: `engine/crates/droneos-engine/src/modifiers/split.rs`, `engine/crates/droneos-engine/src/modifiers/mod.rs`, `engine/crates/droneos-engine/tests/split.rs`
- Do: cut a compiled route into flights so each flight's battery model (same model as the validator) keeps the reserve; each flight starts and ends at home; resume index recorded.
- Tests: every flight validates clean on battery; concatenated coverage equals the original; a route that fits one battery is unchanged.
- Acceptance: `(cd engine && cargo test --test split)`

## Wave gate
- Commands: common gate core (PLAN-13) `&& bash scripts/build-engine.sh && git diff --exit-code src/lib/engine/pkg && pnpm exec tsx scripts/export-compiled-fixtures.ts && git diff --exit-code engine/fixtures/compiled && uv run --project sim pytest -q sim/tests/test_compiled_routes.py --no-cov`
- Review focus: every pattern meets P1–P6; no compiler emits a route that the validator flags without also emitting a warning; engine output re-parsed by zod on the TS side; no `unwrap()` on user input paths.
