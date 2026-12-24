# WAVE-24 — A team against one drone: an honest search score
Depends on: WAVE-21 (`Env::with_extras`, for wind), WAVE-23, WAVE-16
Human prerequisites: none

One record per run holds everything the score needs. Until this wave, nothing joins flight tracks, pictures, finder, reviewer and items.

## Shared names
- `tracks/0.1` (from the swarm simulator, one JSON per run): `{scenario_id, seed, arm: "team"|"one_drone", drones: [{id, home, battery_wh}], tracks: [[{t_s, lat, lon, height_m, flying}]], end: ["home"|"site"|"elsewhere"|"airborne"], breaches, battery_pct_left: [...], simulated: true}`.
- `search-run/0.1` (from the Python join): `{tracks_sha256, items: [{item, colour, lat, lon}], pictures, alerts: [{t_s, item, colour, lat, lon, correct, reviewed_at_s}], cells_seen, cells_total, score}`.
- Ground: the committed `synthetic-hill` pack. Baldy only if a run of WAVE-21's long route showed that it can be flown.

**Score**, fixed now:
- *Time to first correct clue:* simulated seconds from first take-off until a confirmed alert within 25 m `[assumption]` of a placed item. Never found = the time limit, and counted separately.
- *Area covered:* share of 10 m cells seen from allowed height with a clear line of sight.
- *False alerts:* alerts farther than 25 m from every item, per square kilometre covered.
- *Returned safely:* `end` is home or an approved site, no breach, battery at or above the floor.
- *Compared with:* **one drone flying straight lines**, same drone, battery, items and seeds. A simulated reviewer answers after 30 s and is always right `[assumption]`. A team has more batteries, so every score is also given **per drone**.

## Tasks
### T24.1 — Tracks out of the swarm simulator
- Files: `engine/crates/droneos-swarm/src/{lib.rs,episode.rs}`, `engine/crates/droneos-swarm/src/bin/search-tracks.rs`, `engine/crates/droneos-swarm/tests/{swarm.rs,search_tracks.rs}`
- Do: `search-tracks --scenario <SwarmScenario json> --terrain <json> --seeds A..B [--wind E,N] --out <dir>`. For each seed it writes the team and the one-drone run. Wind goes into the crate's `Options`, not into `SwarmScenario`; the INTERFACE-01 file and the Python package do not change. Preflight uses the same wind.
- Tests: `tracks/0.1` shape; without `--wind` the E4 baseline records are unchanged; same seed, same file.
- Acceptance: `(cd engine && cargo test -p droneos-swarm --test search_tracks --test swarm)`

### T24.2 — Join and score
- Files: `sim/droneos_sim/search.py`, `sim/droneos_sim/score.py`, `sim/tests/test_search.py`, `sim/tests/test_score.py`, `sim/tests/fixtures/search/**`
- Do: `python -m droneos_sim.search --tracks <dir> --out <dir>` places items by seed, renders pictures along the tracks, runs WAVE-23's finder and the simulated reviewer. `python -m droneos_sim.score <dir> --min-seeds 30` compares pairs, with 95% intervals.
- Tests, on small hand-made tracks: hand-worked scores; no clue found; a team that loses is reported as losing; fewer than 30 pairs gives "too few runs"; a pair with different items is refused.
- Acceptance: `uv run --project sim pytest -q sim/tests/test_search.py sim/tests/test_score.py --no-cov`

## Wave gate
- Commands: common gate core `&& (cd engine && cargo run --release -p droneos-swarm --bin search-tracks -- --scenario ../sim/tests/fixtures/search/scenario.json --terrain ../public/sites/synthetic-hill/terrain.json --seeds 0..30 --out /tmp/tracks) && uv run --project sim python -m droneos_sim.search --tracks /tmp/tracks --out /tmp/search && uv run --project sim python -m droneos_sim.score /tmp/search --min-seeds 30 --out public/experiments/search.json`
- The gate does **not** require the team to win. The result is published either way.
- Review focus: did both sides get the same items, weather and reviewer? Any claim that reaches beyond the simulator?
