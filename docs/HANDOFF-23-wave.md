# Hand-off: WAVE-23 ("possible match": gear and colours), 2026-12-25

Every number here is computed on **made-up pictures drawn by code**. None says anything about real pictures.

## Done
- **Pictures** (`sim/droneos_sim/clues/scene.py`): ground, rock, shrub, snow, flowers and litter made by code; eight gear items as flat shapes, in eleven colours, partly hidden or not. No human figure, no downloaded asset. Camera, all assumptions: pinhole, straight down, flat ground, no lens distortion, 1280 x 960 pixels, 70 degrees across; 3.3, 6.6 and 9.8 cm per pixel at 30, 60 and 90 m. Items lie at least 5 m apart.
- **Two finders** (`find.py`), no trained model. Both match **colour only**: the item word comes from the description. Settings were chosen on the `tune` seeds, then frozen; how sensitive to be is still open (below).
- **App**: a "Possible matches" panel on Mt. Baldy with a few made-up pictures picked for the demo (one of its four alerts is false, on purpose left in). Confirm, dismiss, or look again. Look again makes a one-point route, 30 m above the ground, that waits in Review for Approve. The button says that this replaces the route in Review with its replay and report, and anything asked for later (approve, repair, new plan) wins over a look-again still being checked. An alert left waiting for 10 minutes becomes "not reviewed"; decisions and that clock last as long as the page. The mark on a picture is the finder's own box. The screen says **Demonstration only** unless the result file clearly says otherwise.

## Result, held-back pictures (seeds 1000 to 1199)
200 pictures, 114 with no item, 177 items in view. Each picture is searched for three colours. 95% intervals: percentile bootstrap over whole pictures (items in one picture are not independent), 10,000 resamples, paired for the difference. Full record: [`clues.json`](../public/experiments/clues.json).

| | Items found | False alerts per 100 pictures | Unhidden items found |
|---|---|---|---|
| Baseline (fixed colour thresholds) | 32 of 177, 18.1% (12.7 to 23.7) | 333.5 (242 to 432) | 23.6% |
| Stands out and close to the colour | 75 of 177, 42.4% (35.4 to 49.6) | 240 (156 to 336) | 47.3% |

- Difference in share found: +24.3 points (16.9 to 32.2). By the rule fixed in the wave document, **the second finder is the default**.
- Neither finds half of the unhidden items at 10 or fewer false alerts per 100 pictures, so the screen carries **demonstration only**. Both raise more than two false alerts per picture.
- Second finder by height: 65% found at 30 m, 41% at 60 m, 29% at 90 m; false alerts 79, 236 and 403 per 100 pictures. By hidden share: none 47%, up to 0.35 40%, over 0.35 32%.
- **50 of the 177 items cover under 20 pixels even with nothing over them.** 20 pixels is the smallest blob either finder keeps, and neither found any of them.
- A second alert on an item already found (a duplicate) is not counted as a false alert: 2 for the second finder, 0 for the baseline.
- `held_back` was first run once, with the finders frozen. It has since been run again only to repeat or rewrite the result file (the wave gate, and after review to add the small-item and duplicate notes). `PARAMS` and the picture code did not change and every score is identical.

## Scope rules as checks
| Rule | Checked by |
|---|---|
| Gear, clothing and tents only; nothing about a person | closed `Description` (vitest and pytest refuse name, face, age, height, ethnicity and unknown fields); closed `Alert`, in the app only (vitest; Python has no `Alert` type); closed item and colour lists; `check-clue-words.ts` |
| No human figure, nothing laid out like a body | the asset list equals the approved list, shapes are rectangle, ellipse or pair; closer than 5 m is refused |
| No trained image model | the clue package holds only `.py` and `.json` and imports no model library |
| An alert never moves a drone | browser: route table, replay length and telemetry at every second of the replay identical with 0 and 100 waiting alerts, and with one confirmed before or after planning (the test was seen to fail when alerts were made to change the speed, and when they shifted telemetry between 30% and 45% of the replay only); the review code and panel have a fixed import list with no flow, replay or engine; look again is checked by the engine and only Approve flies it |
| No real case or person | a description must be marked `made_up: true`; the demo file too |

## For WAVE-24
- `render(seed, height_m, placed)` **refuses** items closer than 5 m to each other, so placement must keep them apart. An item out of view is left off the list.
- `find(rgb, description)` is not told the height, so it cannot use real item size.
- Two described items of one colour share one item word in an alert.
- Expect about 2 to 4 false alerts per picture with these settings.

## Not shown to be true
- Anything about real pictures, real light, real terrain or a real camera.
- The confidence number is the finder's own score, not a chance of being right.
- "An alert moves nothing" holds in the app. The simulator side waits for WAVE-22.
- No manual keyboard or screen-reader pass; only Chromium checked.

## Known limits
- The word check (now part of `pnpm lint`, so CI runs it) reads JSX text, also split by tags, `{" "}` or `+`, string literals, committed JSON, CSS `content` and the exporters' Rust strings. It cannot see words put together from variables or fetched while the app runs (a live model's notes included), words inside pictures, other languages, synonyms not on its list, a word split inside itself by tags, a claim split between two block elements of several words each, compounds such as "found a man-made", the few phrases on its exception list, the docs, or the pattern compilers' warnings (they say "target" for a goal height or coverage share).
- Look again refuses a site with buildings or a surface model (the engine worker has no obstacle check); Baldy has neither.
- Repair is not offered for a refused look-again route.
- The panel is on Mt. Baldy only.
- At 390 px the page is 390 px wide with the panel, and 412 px once Review shows a route table (the older overflow noted in the WAVE-19 hand-off; measured in local Chromium 159 on a production build; the review measured 410).
- The first four browser tests were written with the panel and were not seen failing first; the tests added after review were, except the three for cancelling a look-again (new plan, scenario switch, start over), which were seen to fail once the cancel was removed.
- Changed beyond the wave's file list: `sim/droneos_sim/clues/__init__.py` (new), and `package.json` (the word check added to `lint`).

## Open decisions (the owner's)
**How sensitive the finders are.** On the `tune` pictures only, the most items each finder found at a cap on false alerts, over size, fill and score cuts (found by an independent review, reproduced):

| False alerts per 100 pictures, at most | Second finder found | Baseline found |
|---|---|---|
| 10 | 22.4% | 4.2% |
| 50 | 31.5% | 8.5% |
| 100 | 35.8% | 11.5% |
| 200 | 41.2% | 13.9% |
| now (225 and 308 on `tune`) | 43.0% | 20.6% |

These are optimistic: each row is the best of many settings on the pictures used to choose. No row reaches half of the unhidden items at 10 or fewer, so "demonstration only" stands. Changing the setting needs a new set of held-back seeds, because 1000 to 1199 have been seen.

## Gate
Run after the review's leftovers, all exit 0: lint (biome, tsc, word check of 159 files), 856 vitest, build, the 108 clue pytest tests, and 40 browser tests (local Chromium config and traces off; plain `pnpm e2e` cannot start a browser there).

Not run again since: the full pytest suite (542 passed, 97% coverage), the held-back evaluation (scores identical to the first run; the later change to `find.py` only tightens what a description may hold), and cargo fmt, clippy and 347 Rust tests. WAVE-23 changes no Rust file.
