# WAVE-19 — Mt. Baldy in the app: why "straight home" fails, and the fix
Depends on: WAVE-16
Human prerequisites: none

Smallest useful slice. In the app you choose "Mt. Baldy south", see real ground in 3D, plan a trip, and see that flying straight home breaks the height limit, because the valley drops away below. The repair goes home along the way it came. You approve it and watch the replay.

**No engine change.** Checked on 2026-12-24 with today's validator on the real ground: both routes below behave as in the table.

This is a **plan**, not a proven flight. The replay moves the drone along the route; it does not simulate motors or wind. The closed-loop simulator cannot fly this route yet (WAVE-21), and the page must say so.

## Shared names (fixed before the task starts)
- Site pack and scenario id: `baldy-south`. Box 34.2620, -117.6480 to 34.2800, -117.6263. Home 34.2645, -117.6290. Far end 34.2760, -117.6400.
- Scenario values: 120 Wh and 350 W `[assumption: demo values]`, 20% reserve, longest leg 2,000 m, height band 20–120 m above **ground**, `ceiling_m` 900 above **home** (the far end is about 600 m higher).
- Request text: "Fly up the mountain and come home".

## Tasks
### T19.1 — Pack, scenario, route, page
- Files: `public/sites/baldy-south/**`, `docs/sites/baldy-south.md`, `src/data/scenarios/baldy-south.json`, `src/lib/scenarios.ts`, `src/lib/scenarios.test.ts`, `src/lib/sites.test.ts`, `src/lib/llm/fixtures/baldy-south.json`, `src/lib/llm/select.ts`, `src/lib/llm/fixtures.test.ts`, `scripts/make-baldy.ts`, `scripts/check-baldy.ts`, `src/components/{MissionApp.tsx,ReplayPlayer.tsx,TelemetryStrip.tsx}`, `e2e/baldy.spec.ts`
- Do, in this order:
  1. Build the pack with today's `pack` command, 5 m cells, from the USGS 3DEP 1/3 arc-second tile `n35w118` (public bucket, public domain; 1.5 MB result, under the 2 MB limit). Then set `ceiling_m` 900 and the band 20–120 in `site.json` and write down this hand change. Attribution says "Wilderness boundary: not checked". Do not commit the tile.
  2. `scripts/make-baldy.ts` writes the fixture from the pack: 12 points out, 60 m above ground, 10 m/s. `plan` = then straight home. `repairs[0]` = the same points back.
  3. Add the scenario and the fixture. `scenarios.test.ts` today expects three scenarios that share one set of values: extend it, do not loosen it for the old three.
  4. The replay takes about half as long as the validator's flight time (406 s against 853 s in a try-out), so its battery reading is too kind. On this site hide the replay's battery reading and show the validator's figure instead. The app shows, for this site: "Plan only. Not flown in the physics simulator. Calm air assumed."
- Tests: pack loads, has no missing heights and is under 2 MB; the fixture made from the pack equals the committed one; e2e below.
- Acceptance: `pnpm vitest run src/lib/scenarios.test.ts src/lib/sites.test.ts src/lib/llm && pnpm exec tsx scripts/check-baldy.ts && pnpm e2e e2e/baldy.spec.ts`

`check-baldy.ts` validates four cases and compares the violation codes:

| Case | Expected |
|---|---|
| straight home, 77 Wh | `battery` and `agl_ceiling` |
| straight home, 120 Wh | `agl_ceiling` only (about 219 m above ground) |
| back the same way, 77 Wh | `battery` only |
| back the same way, 120 Wh | no violation, 30–32% left |

`e2e/baldy.spec.ts`: choose the scenario, click the request, Plan: `AGL_CEILING` is shown and Approve is disabled; Repair; Approve; open the 3D view; the replay plays; the "Plan only" text is visible; no console errors.

## Wave gate
- Commands: common gate core (PLAN-13) `&& pnpm exec tsx scripts/check-baldy.ts && pnpm e2e`
- Review focus: the other three scenarios are unchanged; nothing claims the route is legal, safe, or flown.

**Not in this wave:** a way-home option in the route compiler. Add it when a planner other than the fixture needs it.
