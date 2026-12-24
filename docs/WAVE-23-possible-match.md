# WAVE-23 — "Possible match": gear and colours, checked by a human
Depends on: WAVE-19. Not on the weather or handover waves
Human prerequisites: none (own photos are optional, HUMAN-11)

Scope is the owner's decision of 2026-12-24 (Studio HQ `docs/design/DECISIONS.md`): gear, clothing and tents matched to a description. **Not** in scope: detecting people, identity, following. Evidence and limits: airframe-twin `docs/EXPLORATION.md` §8 and §10.

## Shared names
- `Description`: `{items: [{item, colour}], last_known: {lat, lon, radius_m, time}, made_up: true}`. `item`: jacket, trousers, hat, helmet, boots, pack, tent, blanket. `colour`: 11 basic colour names. Closed: no other field, no free text.
- `Alert`: `{id, item, colour, confidence, picture, place, seen_at, status: "waiting"|"confirmed"|"dismissed"|"not_reviewed"}`.
- Between the two Python tasks: `render(seed, height_m, placed) -> Picture(rgb, items)`, where `placed` is a list of `{item, colour, x_m, y_m, hidden_share}` measured from the picture's centre (WAVE-24 passes the items in view), and `random_placed(seed)` makes one for the picture sets. `rgb` is an array (rows, columns, 3) of bytes, and `items` lists `{item, colour, box, hidden_share}`; `find(rgb, description) -> [{item, colour, confidence, box}]`. T23.2 is built and tested against this shape only.
- Text shown: exactly `possible match: <colour> <item>`.
- Picture sets: `tune` seeds 0–199, `held_back` seeds 1000–1199.

## Tasks
### T23.1 — Made-up pictures
- Files: `sim/droneos_sim/clues/scene.py`, `sim/droneos_sim/clues/assets/**`, `sim/tests/test_clue_scene.py`
- Do: ground, rock, shrub and snow textures made by code; gear items lying on their own, partly hidden or not; distractors in similar colours (rock, flowers, litter). Size on the picture follows height above ground and camera. The asset list is closed and holds **no human figure**.
- Tests: same seed, same picture; item size in pixels matches the geometry; the asset list equals the approved list; a scene with no item is common (at least half).
- Acceptance: `uv run --project sim pytest -q sim/tests/test_clue_scene.py --no-cov`

### T23.2 — Simple finder, then a better one
- Files: `sim/droneos_sim/clues/find.py`, `sim/droneos_sim/clues/evaluate.py`, `sim/tests/test_clue_find.py`
- Do: baseline = fixed colour thresholds. Second version = stands out from its surroundings **and** is close to the described colour. No trained image model. Tests here use tiny hand-made arrays; the full picture set is used only at the gate.
- Tests: known patches; an item of another colour is not matched; an empty picture returns nothing.
- Acceptance: `uv run --project sim pytest -q sim/tests/test_clue_find.py --no-cov`

### T23.3 — The human decides
- Files: `src/lib/clues/**`, `src/components/{ClueReview.tsx,ClueReview.module.css,MissionApp.tsx}`, `public/clues/demo/**`, `scripts/check-clue-words.ts`, `e2e/clues.spec.ts`
- Do: show picture, text and confidence; confirm, dismiss, or "look again". "Look again" makes a **new one-point route** that goes through the same validator and the same Approve button as any route, and is then played by the existing replay. It is in the page, on the Baldy scenario, with a few committed demo pictures, placed near home: the replay flies straight home, and from far points on Baldy that breaks the height limit. An alert nobody looks at becomes `not_reviewed`.
- Tests, these are the scope rules as checks:
  1. a description with `name`, `face`, `age`, `height`, `ethnicity` or any unknown field is refused;
  2. with and without 100 waiting alerts, the approved route and the replay's telemetry are **identical**;
  3. confirming an alert alone also leaves both identical;
  4. "look again" outside the fence or below the battery floor is refused;
  5. with no alerts the text reads "Nothing matched here. That does not mean nothing is here."
- `check-clue-words.ts` scans only text that users can see (JSX text, labels, report and export strings), not code such as `e.target`, for banned wording ("person found", "hiker found", "victim", "target", "survivor") and fails if it scanned no files.
- `e2e/clues.spec.ts`: an alert appears; confirming it changes nothing on the map; "look again" shows a route that waits for Approve.
- Acceptance: `pnpm vitest run src/lib/clues && pnpm exec tsx scripts/check-clue-words.ts && pnpm e2e e2e/clues.spec.ts`

## Wave gate
- Commands: common gate core `&& uv run --project sim python -m droneos_sim.clues.evaluate --set held_back --out public/experiments/clues.json && pnpm exec tsx scripts/check-clue-words.ts && pnpm e2e`
- The simulator side of "an alert moves nothing" is tested in WAVE-22 with clue notices. Until WAVE-22 has passed, say only that it holds in the app.
- `evaluate` reports both finders: share of visible items found, false alerts per 100 pictures, by height and by how much is hidden. It fails if either finder is missing or fewer than 200 pictures ran.
- Fixed now `[assumption]`: the second finder becomes the default only if, at the baseline's rate of false alerts or lower, it finds more items and the 95% interval of the difference excludes zero. If neither finds half of the unhidden items at 10 or fewer false alerts per 100 pictures, the screen carries "demonstration only". A poor result still passes the gate; a missing result does not.
- These are results on **made-up pictures**. No sentence may suggest they hold for real ones.
- Review focus: any path from alert to movement without two human actions; any human figure in the assets.
