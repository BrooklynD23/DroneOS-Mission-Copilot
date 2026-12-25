# Hand-off: WAVE-24 (a team against one drone: search score), 2026-12-25

**Simulation only.** Made-up gear on made-up pictures, a simulated reviewer, a simulated drone. Nothing here is a flight or search result, and nothing says a team finds anything sooner in the real world.

## Done
- **Tracks** (`search-tracks`): one `tracks/0.1` file per seed and arm, true positions once a second, and a sidecar `tracks-settings.json` (per run: checksum, wind, drones refused at preflight). `--wind E,N` goes into the swarm crate's `Options`, the sorties and the preflight check. INTERFACE-01 and the Python package are unchanged.
- **Join** (`sim/droneos_sim/search.py`): items by seed, pictures along the tracks, the WAVE-23 finder, the simulated reviewer, one `search-run/0.1` file per run, and `settings.json`. Each run's score carries the settings hash and its wind.
- **Score** (`sim/droneos_sim/score.py`): pairs by seed, 95% intervals, total and per drone, the caveats, and a sensitivity block. Full record: [`search.json`](../public/experiments/search.json). Read its `caveats` with its figures.

## Fixed before the first run, and not changed afterwards
All are choices (assumptions).

| | |
|---|---|
| Ground | `synthetic-hill`, a 200 m x 200 m area with no buildings |
| Drones | hex, 77 Wh, 350 W, 8 m/s, battery floor 20%. Team of 4; the one drone is the team's `d1` alone |
| Search | parallel straight lines, north-south, the same cells for both |
| Line spacing | 30 m: a picture at 25 m is 35 m across, so about 15% overlap. North-south because the picture's wide side is east-west |
| Heights | the swarm's layers, 25, 33, 41 and 49 m; the one drone takes the lowest (best resolution) |
| Pictures | every 3 s while flying (24 m; a picture at 25 m reaches 26 m along the track) |
| Time limit | 900 s, also the time of a miss |
| Seeds, wind | 0 to 29; the sim's default wind: **mean 3 m/s east and 1 m/s north, gusts 1 m/s** |
| Items | 3 per seed: any of 8 items, distinct colours of 11, 40% partly hidden (0.2 to 0.7), at least 30 m apart |
| Reviewer | answers after 30 s, always right, never queues; confirms only an alert that is on the item |
| Finder | the WAVE-23 default with its frozen settings; colour only |

**Correction:** the first version of this hand-off said the default wind was mean 0. It is not: `World::noisy` flies in (3, 1) m/s. The setting chosen was "the sim's default" and the runs did not change; the description was wrong.

## Result, 30 pairs
95% intervals: percentile bootstrap over seeds, paired for the difference; Wilson for a side's share.

| Total | Team of 4 | One drone | Team minus one | Reading |
|---|---|---|---|---|
| Time to first correct clue, s (mean) | 64.9 (59.4 to 70.6) | 165.2 (105.2 to 247.3) | -100.3 (-181.4 to -41.3) | team sooner |
| Runs with a clue found | 30 of 30 (88.6 to 100%) | 28 of 30 (78.7 to 98.2%) | +6.7 points (0 to 16.7) | too uncertain to call |
| Area covered | 99.6% (99.5 to 99.7) | 96.6% (89.9 to 99.95) | +3.1 points (-0.3 to 9.8) | too uncertain to call |
| False alerts per km2 (29 pairs) | 2583 (1954 to 3252) | 1540 (1343 to 1730) | +1043 (495 to 1648) | **team worse** |
| Runs with every drone returned safely | 30 of 30 (88.6 to 100%) | 30 of 30 (88.6 to 100%) | 0 | no difference seen |

| Per drone | Team | One drone | Team minus one | Reading |
|---|---|---|---|---|
| Drone-seconds to first correct clue | 259.6 (237.6 to 282.4) | 165.2 (105.2 to 247.3) | +94.4 (13.6 to 153.4) | **team worse** |
| Own clue found (mean over a run's drones) | 61.7% (55.0 to 67.5) | 93.3% (83.3 to 100) | -31.7 points (-40.8 to -20.8) | no verdict: a team drone searches only its part |
| Own false alerts per km2 (29 pairs) | 1432 (1111 to 1772) | 1540 (1343 to 1730) | -108 (-369 to 182) | too uncertain to call |
| Area covered, team total / 4 | 24.9% | 96.6% | | no verdict: arithmetic |
| False alerts per run, team total / 4 | 39.6 | 79.0 | | no verdict: arithmetic |
| Share of drones returned safely | 100% | 100% | 0 | no difference seen |

**Can be said:** in this simulator, with these settings, the team got a first confirmed clue about 2.5 times sooner, using four times the drones (mean 65 s against 165 s; medians 62 and 108 s, about 1.8 times). So each clue cost more drone-seconds. Over the same searched ground the team raised more false alerts per square kilometre.

**Cannot be said:** that a team finds more, or covers more. That any of this holds for real pictures, people, ground or weather. That four is the right number. **How much of any difference comes from team size:** the team's other three drones search higher than the lone drone, so size and height are mixed.

## Read the numbers with this (also in `search.json`, computed from the runs)
- **First clue by team drone:** `d1` (25 m) 7 runs, `d2` (33 m) 12, `d3` (41 m) 6, `d4` (49 m) 4, `d1` and `d3` together 1.
- **Reviewer load is not believable for one person:** team runs raise 190 alerts on average (at most 431), up to 166 waiting at once; one-drone runs 94 (at most 143), up to 34. Each is answered 30 s later with no queue, which favours the side that raises more.
- **Preflight grounded** `d3` in seed 1, `d1` in seed 12 and `d2` in seed 27 of the team (3 of 120 launches), and the lone drone in seed 12 (1 of 30), which therefore found nothing and saw no ground. A grounded drone counts as returned safely. In 3 team runs some drone had not launched at the first clue; drone-seconds still count it.
- **Alerts are placed from the drone's true position:** there is no GNSS or attitude error.
- **The finder looks at colour only.** A clue counts only if the alert is on the item; the 25 m radius only decides what is not counted as a false alert. 683 (team) and 332 (one drone) wrong alerts lay inside it.
- **False alerts:** team 4751, of which 1565 landed outside the searched area; one drone 2370, of which 586. Only those inside count per km2. The team took more pictures (3783 against 2456). The same ground pictured again counts again.
- Each picture has its own made-up ground, and pictures assume flat ground seen straight down. The take-off climb is not modelled; the way home is flown higher and its pictures count.
- The sortie check against the battery ignores wind. In the sim a parked drone is pushed by wind, which adds to the preflight position error; in a 55 m/s test wind it refused the last launch. Whether this is behind any of the four refusals at 3.2 m/s was not measured.
- Breaches are counted per run, so one breach would mark every drone unsafe. There were none.
- Baldy is not used: WAVE-21 showed that its long route cannot be flown.

- **Team worse, own drones too uncertain:** both are right. The team's drones saw some of the same ground, so the same place can raise a false alert more than once. That counts against the team's total but not against each drone's own rate.
- **`--wind` changes more than the weather:** the autopilot is then also told the mean wind and limits its airspeed. So `--wind 3,1` is not the default run. Compare windy runs with each other, not with this one.
- **Known gap:** `tracks-settings.json` holds no hash of the scenario or terrain the tracks were flown from. Tracks from a changed scenario with the same id would not be noticed. Make tracks and search in one go.

## Sensitivity (made after the results were seen)
| Reading | Time s, team | Time s, one drone | Difference |
|---|---|---|---|
| Main rule (miss = 900 s), mean | 64.9 | 165.2 | -100.3 (-181.4 to -41.3) |
| Median, and median of paired differences | 61.5 | 108.0 | -48.0 (-58.5 to -19.5) |
| Miss scored at the lone drone's flight end (29 pairs; seed 12 left out, it never flew) | 65.4 | 117.7 | -52.3 (-71.8 to -34.6) |
| Without seeds with a grounded drone (27 pairs) | 64.8 | 141.4 | -76.7 (-141.1 to -35.0) |

The team is sooner in every reading; by how much depends strongly on how a miss is scored. Drone-seconds stay worse for the team in the last two. Without the grounded seeds, area covered turns from "too uncertain" to team slightly **worse** (99.6% against 99.9%).

## What changed after the results were seen, and why
An independent review found that the published file left out caveats and could carry false provenance. Settings, runs and every alert are unchanged: the rerun matches the first run for all 60 runs.

| Figure | First published | Now | Why |
|---|---|---|---|
| False alerts per km2, team / one drone | 3976 / 1977 (difference +1999) | 2583 / 1540 (+1043) | the first counted alerts from anywhere over ground seen only inside the area. The old figures stay in `search.json` as superseded |
| Lone drone in seed 12, per km2 | 0 | none; the pair is left out of that rate (29 pairs) | no ground seen is not a rate of zero. With 0 over 30 pairs it would be 2666 / 1488 |
| False alerts and area per drone | "team better" / "team worse" | no verdict | a division by 4 |
| Found share and false alerts per km2 per drone | not given | given | |
| Wind | "mean 0" (wrong) | mean (3, 1) m/s, recorded per run | |

All other totals are the same.

## Run it again (one experiment)
The three commands of the wave gate, **into empty folders**: `search-tracks` and `search` refuse a folder with anything in it, so a second run of the gate with the same output folders stops until they are emptied. `score` refuses runs of mixed settings or wind, and writes nothing when there are too few pairs. For another finder sensitivity (the owner's open decision) add `--finder-params '{"min_confidence": 0.7}'` to `droneos_sim.search`. About 25 to 30 minutes on 3 or 4 cores, nearly all of it pictures.

## Gate
All exit 0: lint (biome, tsc, word check), 856 vitest, build, 580 pytest (97% coverage), ruff, cargo fmt, clippy, 353 Rust tests (they include both T24.1 test files), the T24.2 acceptance (33 tests) and the three experiment commands, run into empty folders with `--jobs 4` added to `search`. 40 browser tests pass with a local Chromium config and traces off (plain `pnpm e2e` cannot start a browser there); the wave gate does not list them. Without `--wind` the E4 baseline files and the committed swarm replay run are byte-identical to those made before the change.

## Changed beyond the wave's file list
None. `public/experiments/search.json` is the gate's output; `sim/tests/test_search.py` reads the hill terrain from `public/sites/synthetic-hill`.
