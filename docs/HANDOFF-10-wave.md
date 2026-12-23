# Hand-off: WAVE-10 (world data), 2026-12-23

## Done
- World pipeline (`sim/droneos_sim/world/`), two synthetic site packs, `SitePack` schema and loader.
- Obstacle and surface clearance in the engine and, separately written code, the oracle. One agent wrote both; the review added its own brute-force check.
- Yosemite canopy/display/regulatory tooling. The real pack is HUMAN-09; nothing was downloaded.

## Open, with where each belongs
- WAVE-11: `compile()` does not yet warn on obstacle or surface breaches. Needs `buildings`, `surface`, `min_clearance_m` in `CompileInput` (Rust, zod, TS), then `check_obstacles` per flight in `pipeline::violations`. Transit climbs over terrain only.
- WAVE-11: first API route that loads a pack needs `outputFileTracingIncludes` for `public/sites`.
- WAVE-11: `e2e/helpers.ts` tile stub misses bare `tile.openstreetmap.org` (2 of 11 e2e tests fail on it here).
- `north-roof` now has `site_pack_id: synthetic-campus`; recheck its replay once obstacles are wired in.
- A DEM with very few valid pixels is filled without complaint; `check_obstacles` does not range-check lat/lon.

## Not checked
Real DEM, lidar or building data; hostile inputs to the `canopy` and `display` commands; GitHub Actions.
