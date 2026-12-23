# Hand-off: WAVE-09 (pattern compilers), 2026-12-23

## Done
- 15 patterns compile (all but facade_scan, structure_scan, viewpoint_3d, waypoints).
- `api::compile` = compiler, then battery split, then transit altitude per flight, then the validator, which adds one `route breaks <code>` warning per broken rule. Routes are never silently changed to hide a breach.
- `src/lib/engine/` (server and Web Worker API); compiled fixtures checked by the Python oracle.

## Open, with where each belongs
- WAVE-11 (export): no camera yaw field on waypoints. Oblique, orbit, perimeter and panorama keep it in `meta` and warnings.
- WAVE-12 (viewer): the CSP in `next.config.ts` has no `'wasm-unsafe-eval'`, so the browser worker is expected to be blocked. Not tested in a browser.
- A collinear survey area returns a 2-waypoint route with no warning.
- `Limits` is not in the exported JSON schema.
- Without explicit limits, routes are checked against 120 m AGL, so some carry both a compiler and a validator warning.

## Not checked
GitHub Actions, E2E, a real browser, Vercel file tracing, UTM accuracy.
