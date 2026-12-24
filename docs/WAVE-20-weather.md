# WAVE-20 — The weather decision in the app, and on every export
Depends on: WAVE-19; airframe-twin WAVE-01 (files `conditions/0.1`, `flight-decision/0.1`)
Human prerequisites: HUMAN-10

DroneOS **reads** the weather file and the go / no-go decision. It never downloads weather and never makes its own go / no-go. Rules: airframe-twin `docs/WEATHER.md` §2.

**Cut from this wave:** wind in DroneOS's flight time. Airframe Twin's `trip` command answers "there and back in this wind"; building it twice would give two answers. The app says: "Flight time here assumes calm air."

## Shared names
- Contract copies: `src/data/contracts/*.schema.json` with a SHA-256 list. Copied from Studio HQ, never edited here.
- Export input, optional field `weather: {decision: "go"|"no_go"|"cannot_tell", decided_by: string[], override_reason_code: string|null}`.
- Lines in the exported file, exactly:
  - `cannot_tell`: `WEATHER: CANNOT TELL (<reasons>)`
  - `no_go` with an override: `UNSAFE OVERRIDE: WEATHER NO-GO (<reasons>)`
  - `no_go` without an override: the engine **refuses** the export
  - `go`: `WEATHER: INSIDE PUBLISHED LIMITS, NOT A SAFETY APPROVAL`

## Tasks
### T20.1 — Load, show, decide
- Files: `biome.json`, `src/data/contracts/**`, `public/weather/baldy-south/**`, `src/lib/schema/conditions.ts`, `src/lib/weather/**`, `src/lib/ui/spec-form.ts`, `src/lib/ui/spec-form.test.ts`, `src/components/{WeatherPanel.tsx,WeatherPanel.module.css,MissionApp.tsx,ReportPanel.tsx}`, `e2e/weather.spec.ts`
- First: exclude `src/data/contracts`, `public/weather` and `src/data/link-examples` in `biome.json`. These files are copied byte for byte; reformatting them would change their hashes.
- Do: load the two files (three ready examples for Baldy, plus "choose files"). Show the raw numbers, then the decision, then reasons and data age. The app checks that the decision belongs to these files, using the fields inside it: place within 100 m of the scenario's home, the valid hour, the SHA-256 of the conditions file (over its raw bytes), and the **drone**: a small table in `src/lib/weather/` names the drone file hash that belongs to each scenario. Any mismatch, or a scenario without a named drone, counts as `cannot_tell`.
- `no_go` disables Approve and Export until a reason is chosen from the list. After that the screen, the report and the exports carry the override line. `cannot_tell`, **including "no file loaded"**, does not block, but is shown and marked in the same three places. Never blank, never green.
- `exportInput()` always sends `weather`.
- Tests: each decision; no file; stale file; wrong place, hour, hash or drone; changing the scenario drops the loaded files; nothing removes a mark except loading other files.
- Acceptance: `pnpm vitest run src/lib/weather src/lib/ui/spec-form.test.ts`

### T20.2 — The mark inside the exported file
- Files: `engine/crates/droneos-engine/src/export/mod.rs`, `engine/crates/droneos-engine/tests/export_weather.rs`, `src/lib/engine/pkg/**`, `src/lib/schema/engine.ts`
- Do: read the optional `weather` field and add the line to `labels`, which both writers already use. Without the field, output stays byte-identical. Rebuild the browser package.
- Tests: open the real bytes of the `.plan` **and** the `.kmz` and find the line; `no_go` without an override is refused; old exports unchanged.
- Acceptance: `(cd engine && cargo test -p droneos-engine --test export_weather)`

## Wave gate
- Commands: common gate core `&& pnpm e2e`
- `e2e/weather.spec.ts` (runs at the gate, needs both tasks): Baldy with the `no_go` example blocks Approve, then an override lets it continue with the mark visible; and on the roof scenario, which has a compiled route, the **downloaded** file contains `WEATHER: CANNOT TELL` when no file is loaded.
- Review focus: can any screen, report or file look fine while the weather is missing?
