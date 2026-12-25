# WAVE-22 — Land, hand over, come home: drone, base station, beacon
Depends on: WAVE-20, WAVE-21; airframe-twin WAVE-02 (`mission-link/0.1` schema and examples)
Human prerequisites: HUMAN-13

Rules and messages: airframe-twin `docs/PROTOCOL.md` §9–10. Delivery means landing at a site a human chose. Nothing is released in flight.

## Shared names
- `handover-scenario/0.1`, separate from `SwarmScenario`: `{id, seed, terrain or site_pack_id, base, sites: [{site_id, lat, lon}], parties: [{id, kind}], item: {item_id, item, mass_kg}, wind_out, wind_back, approvals: [{approval_id, role, for_id, at_s}], weather: {decision, decided_by}, max_s}`. Approvals are **simulated** and marked so. Without the matching approval, nothing takes off.
- One folder per run: `link.jsonl` (messages) and `ending.json` (`{ending, holder, breaches, battery_pct_left, simulated: true}`). A mission ending is not a message, so it has its own file.
- Endings: `received`, `left_at_site`, `no_landing_site`, `refused_weather`, `returned_with_item`, `unclear`, `lost_vehicle`.

## Tasks
### T22.1 — Second, independent reader of the messages
- Files: `src/lib/link/**`, `src/data/link-examples/**`, `scripts/check-link.ts`
- Do: write rules R1–R9 in TypeScript **from PROTOCOL.md, without opening airframe-twin's Python**. Copy the example files with their hashes.
- Tests: every example gives the rule ids and the end state in `expected.json`; an empty recording is an **error**, not "clean"; a run whose `ending.json` disagrees with its messages is a finding.
- Acceptance: `pnpm vitest run src/lib/link && pnpm exec tsx scripts/check-link.ts --examples`

### T22.2 — The mission in the simulator
- Files: `engine/crates/droneos-handover/**`, `engine/Cargo.toml`, `engine/Cargo.lock`
- Do: new crate on top of WAVE-21: take off, fly to the approved site, land, stop rotors, hand over, take off, come home. Every `carry_to_site` offer carries its approval. Carried mass raises power by (mass ratio)^1.5 `[ideal theory]`. The beacon only reports a position with an error radius.
- **Before take-off** the crate checks the energy for the whole trip, back included. The onboard program checks only the way home from where it is.
- Command: `droneos-handover demo [--scenario <handover-scenario json>] --seeds A..B --out <dir>`. Without `--scenario` it uses the built-in one.
- Tests: rotors still turning = no handover; no approval, or an approval for another task = no take-off; wind rises on the way = `returned_with_item`; no site reachable = `no_landing_site`, not a drop; the same run with and without 100 beacon and clue notices gives identical flight commands; every ending occurs in at least one test.
- Acceptance: `(cd engine && cargo test -p droneos-handover)`

### T22.3 — Landing places from the map
- Files: `sim/droneos_sim/world/landing.py`, `sim/tests/test_landing.py`
- Do: list candidate places from slope and roughness: 5 x 5 m, under 10 degrees `[assumption]`, clear of the fence and of canopy when a surface layer exists. Output says "from map data of <year>; trees, rocks and snow may differ". A human picks; nothing picks itself.
- Tests: flat, tilted and rough made-up patches; no candidate is a normal answer.
- Acceptance: `uv run --project sim pytest -q sim/tests/test_landing.py --no-cov`

## Wave gate
- Commands: common gate core `&& (cd engine && cargo run --release -p droneos-handover -- demo --seeds 0..50 --out /tmp/handover) && pnpm exec tsx scripts/check-link.ts --recordings /tmp/handover --min-runs 50 --min-messages 6`
- `demo` reads `landing_mission` in `public/experiments/mountain-short.json`. It uses the short Baldy route only if `flyable` and `landing_mission.possible` are both true, otherwise gentle made-up ground. It prints which. `flyable` alone says nothing about landing: at the far point (477 m) `possible` is false (WAVE-21).
- The checker fails on any rule finding, fewer than 50 runs, a run with fewer than 6 messages (a run refused before take-off may have fewer if its ending says so), any envelope breach, or fewer than three different endings.
- When airframe-twin is next to this repo: its `link check` gives the same findings on the same recordings. Only then may the docs say "two independent implementations agree".
- Review focus: can any message start or change a flight without an approval for exactly that task?
