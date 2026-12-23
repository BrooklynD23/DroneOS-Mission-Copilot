# Hand-off: WAVE-08 (engine foundation), 2026-12-23

## Done
- Every pattern has a params struct in `engine/crates/droneos-engine/src/patterns/`; only `area_survey` compiles. The rest return "not implemented".
- zod contracts for all patterns, `Envelope`, `CompiledMission`; 19 fixtures in `engine/fixtures/specs/`.
- WASM committed in `src/lib/engine/pkg`; Python wheel built from `sim/`; independent 2.5D oracle.

## Changed behaviour
- Terrain clearance now covers the home legs. Only a climb-out or let-down of at least 5 % gradient, over ground no more than 2 m above home, is excused.

## For WAVE-09
- `area_survey` has no transit altitude, so some hill surveys now fail validation on the way out or back (the home leg crosses the summit). Add a transit altitude before relying on terrain surveys.
- The fixture tests are still `#[ignore]` (WAVE-09 T09.1 un-ignores them); all 19 deserialised with `cargo test -- --ignored`.

## Known limits
- Terrain outside the grid takes the nearest edge value.
- `oracle.check()` on flown telemetry has no take-off exemption, so take-off and landing would be flagged.
- Collinear survey areas with an explicit heading may yield coincident waypoints.
- Rust accepts `null` for optional fields; zod does not.
- WASM grew from 205 KB (spike) to about 372 KB before gzip.

## Not checked
- GitHub Actions, including `sim.yml`, which now needs Rust to install. Browser loading of the WASM. E2E. Vercel.

## Pending owner choice
- Next.js 16.4.1 has published advisories (`pnpm audit`); the first `pnpm build` in a fresh session can stop on its notice and pass on retry.
