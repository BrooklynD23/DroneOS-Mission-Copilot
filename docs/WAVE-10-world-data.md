# WAVE-10 — World data: site packs, synthetic worlds, S2 obstacle checks
Depends on: WAVE-09
Human prerequisites: none

Design: [PLAN-11 §4–5](PLAN-11-engine-and-contracts.md). CI never downloads data: real-data packs are built offline by the owner and committed; tests use tiny fixture rasters. Only T10.1 edits `sim/pyproject.toml` / `sim/uv.lock` (adds numpy, rasterio, pyproj, laspy, lazrs, pinned exactly and recorded in RESEARCH-04).

## Tasks
### T10.1 — World pipeline (Python, offline)
- Files: `sim/pyproject.toml`, `sim/uv.lock`, `sim/droneos_sim/world/__init__.py`, `sim/droneos_sim/world/dem.py`, `sim/droneos_sim/world/buildings.py`, `sim/droneos_sim/world/pack.py`, `sim/tests/test_world.py`, `sim/tests/fixtures/world/**`
- Do: `dem.py` crops a GeoTIFF (GLO-30 or 3DEP) to a bbox + margin, resamples to a regular lat/lon grid, fills voids, writes `Terrain::Grid` JSON (float32 heights); `buildings.py` reads Overture/OSM GeoJSON, picks `height` > `num_floors×3` > `building:levels×3` > default 6 m, writes footprints with base elevation from the DEM; `pack.py` CLI: `python -m droneos_sim.world.pack --name <id> --bbox … --dem <tif> --buildings <geojson> --out public/sites/<id>` writing `site.json`, `terrain.json`, `buildings.json`, `ATTRIBUTION.md` (source, licence, date).
- Tests: tiny 10×10 synthetic GeoTIFF fixture → expected grid; height precedence rules; attribution file always written; refuses a pack > 2 MB terrain JSON.
- Acceptance: `uv run --project sim pytest -q sim/tests/test_world.py --no-cov`

### T10.2 — Synthetic worlds
- Files: `sim/droneos_sim/world/synthetic.py`, `sim/tests/test_synthetic.py`
- Do: deterministic generator (seeded, numpy `Generator(PCG64(seed))`) for terrain (sum of Gaussian hills + ridge) and buildings (rectangles with heights) around the PX4 SITL home; writes the same pack format; two named presets `synthetic-hill`, `synthetic-campus`.
- Tests: same seed → identical files; buildings never overlap; relief within requested bounds.
- Acceptance: `uv run --project sim pytest -q sim/tests/test_synthetic.py --no-cov`

### T10.3 — Site-pack contract, loader, committed packs
- Files: `src/lib/schema/site.ts`, `src/lib/sites.ts`, `src/lib/sites.test.ts`, `public/sites/synthetic-hill/**`, `public/sites/synthetic-campus/**`, `src/data/scenarios/*.json` (add optional `site_pack_id`)
- Do: zod `SitePack` (`site.json`: id, title, home, geofence, no_fly, ceiling/agl band, attribution, optional `regulatory: {flight_prohibited, authority, note}`, optional `display: [{id, kind: "orthoimagery"|"scanned_topo", file, bounds, attribution}]`; optional `surface.json` = `Terrain` grid of the top surface incl. canopy; `terrain.json` = `Terrain`; `buildings.json` = `[{id, footprint, base_m, height_m}]`); loader by id (server: fs; client: fetch). Generate the two packs with T10.2's tool (commit outputs; the command is recorded in each `ATTRIBUTION.md`). Existing scenarios keep working without a pack.
- Tests: both packs parse; unknown id → typed error; scenario with `site_pack_id` loads terrain.
- Acceptance: `pnpm vitest run src/lib/sites.test.ts src/lib/schema`

### T10.4 — S2 obstacle clearance (engine + oracle)
- Files: `engine/crates/droneos-engine/src/obstacles.rs`, `engine/crates/droneos-engine/tests/obstacles.rs`, `engine/crates/droneos-engine/src/validate_ext.rs`, `sim/droneos_sim/obstacles.py`, `sim/tests/test_obstacles.py`
- Do: buildings → vertical prisms; validator extension `obstacle_clearance` (minimum 3D distance from each sampled leg point to any prism < `min_clearance_m` → violation with building id); R-tree (`rstar`) for prism lookup. When the pack has `surface.json`, `surface_clearance`: a sampled leg point less than `min_clearance_m` above the surface (trees) is a violation. AGL and GSD still use bare-earth terrain. Python oracle does the same with shapely and its own grid sampling, independently.
- Tests: leg passing 3 m beside a 20 m building at 10 m AGL flagged; same leg at 25 m AGL clear; leg at 30 m AGL over 35 m canopy flagged by `surface_clearance` only; engine and oracle agree on 50 generated cases (seeded).
- Acceptance: `(cd engine && cargo test --test obstacles)`, `uv run --project sim pytest -q sim/tests/test_obstacles.py --no-cov`

### T10.5 — First real site: Yosemite, Tenaya Canyon (tooling; owner builds the pack)
- Files: `sim/droneos_sim/world/canopy.py`, `sim/droneos_sim/world/display.py`, `sim/droneos_sim/world/regulatory.py`, `sim/tests/test_canopy.py`, `sim/tests/test_display.py`, `sim/tests/fixtures/world/canopy/**`, `docs/sites/yosemite-tenaya.md`
- Do: owner decision D22 (PLAN-10): a non-urban stress-test site from public-domain scanned maps and lidar. Box SW 37.733 N, 119.575 W; NE 37.751 N, 119.552 W: granite walls (GNSS and radio shadowing from a Curry Village ground station), canopy on the valley floor, 2019 park-wide lidar. `canopy.py`: 3DEP LAZ tiles → max first-return height per cell (drop classes 7 and 18, noise) → `surface.json` on the same grid as `terrain.json`, never below terrain (`ponytail:` no further outlier filtering; upgrade = PDAL pipeline). `display.py`: crop a GeoTIFF (NAIP orthoimage, or the scanned USGS topo map) to the box, ≤ 2048 px JPEG + WGS84 bounds + attribution line. `regulatory.py`: `regulatory` block for national-park packs (`flight_prohibited: true`, authority "NPS RM-60 ch. 12; 36 CFR 1.5"). Terrain and surface resampled to 5 m so `terrain.json` stays under the 2 MB cap. `docs/sites/yosemite-tenaya.md` records the box, source tiles, download dates and the exact `pack` command. The real pack is built offline by the owner (HUMAN-09); CI only runs fixtures.
- Tests: synthetic 3-point-class LAZ fixture → expected DSM (noise dropped, never below DTM); display crop bounds and size cap; national-park pack always has `regulatory`; attribution lines present.
- Acceptance: `uv run --project sim pytest -q sim/tests/test_canopy.py sim/tests/test_display.py --no-cov`

## Wave gate
- Commands: common gate core (PLAN-13) `&& bash scripts/build-engine.sh && git diff --exit-code src/lib/engine/pkg`
- Review focus: no network in tests; attribution present for every pack; `regulatory` present on the national-park pack; oracle independent of engine code; Google tiles are never a data source.
