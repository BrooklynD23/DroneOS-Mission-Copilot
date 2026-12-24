# WAVE-25 — Real cases as repeatable scenarios
Depends on: WAVE-22
Human prerequisites: HUMAN-12

Each scenario is **inspired by** a public case. It is not a reconstruction, and it never names or describes a person who was lost or rescued. Sources: airframe-twin `docs/EXPLORATION.md` §9.

## Shared names
`CaseStudy`: `{id, title, lesson, sources: [{url, opened_on}], what_is_made_up: [...], runner, scenario, schedules (fault schedules, or null), seeds, expected_endings, min_share}`.

| Id | From | The question it asks | Runner |
|---|---|---|---|
| `calm-day-failure` | Zurich, 2019 | the drone's own sensors fail in good weather: does it still end safely? | `droneos-harness sweep --scenario … --schedules …` |
| `no-place-to-land` | Squamish | steep ground: does it say `no_landing_site` instead of improvising? | `droneos-handover demo --scenario …` |
| `night-supply` | Phoenix | supplies left at a site, receipt not confirmed | `droneos-handover demo --scenario …` |

**Later, not in this wave,** because their data does not exist yet: `windy-season` (Meppel to Zwolle; needs 60 forecast files from Airframe Twin) and `every-request-counts` (Gothenburg; needs a model of requests). If HUMAN-12 approves one of these, it waits for its own task.

## Tasks
### T25.1 — Cases, runs, page
- Files: `src/data/cases/**`, `src/lib/schema/case-study.ts`, `src/lib/cases.ts`, `src/lib/cases.test.ts`, `scripts/run-cases.ts`, `public/experiments/cases/**`, `src/app/cases/**`, `src/components/{CaseStudy.tsx,CaseStudy.module.css}`, `e2e/cases.spec.ts`
- Do: one file per approved case. `run-cases.ts --seeds 30 --out <dir>` calls the runner's release binary and stores its records unchanged. The page shows the lesson, what is made up, how often each ending occurred, and what the case cannot tell. Handover cases also list their messages in order; the sweep stores no flight path, so that case has no replay. Practice mode: the reader decides go or no-go before seeing the advice.
- Tests: a case without a source, an `opened_on` date or `what_is_made_up` is refused; a runner that is missing or fails is an error; the page shows "inspired by, not a reconstruction"; practice mode hides the advice first; words and icons, not colour alone.
- Acceptance: `pnpm vitest run src/lib/cases.test.ts && pnpm e2e e2e/cases.spec.ts`

## Wave gate
- Commands: common gate core `&& (cd engine && cargo build --release -p droneos-harness -p droneos-handover) && pnpm exec tsx scripts/run-cases.ts --seeds 30 --out public/experiments/cases && pnpm exec tsx scripts/check-clue-words.ts && pnpm e2e`
- `run-cases.ts` fails if a case ends in one of its `expected_endings` in less than `min_share` of the runs, if a run breaches the envelope, or if a case approved in HUMAN-12 did not run (the two "later" cases excepted). `min_share` is 0.9 `[assumption]` and is written into the case file **before** the first run.
- Review focus: names or details of real people; any claim that reaches beyond the simulator.
