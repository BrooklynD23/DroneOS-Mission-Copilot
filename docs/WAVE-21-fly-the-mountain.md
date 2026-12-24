# WAVE-21 — Fly the mountain in the physics simulator
Depends on: WAVE-19. Not on WAVE-20
Human prerequisites: none

**Why this wave exists.** On 2026-12-24 the Baldy route was tried in today's closed-loop simulator, in a scratch folder, 40 runs at 1.5, 3, 5 and 10 m/s: **every run left the height band, and none reached more than 27% of the points.** Causes found by reading the code and by running it:

| Finding | Where |
|---|---|
| The drone climbs at most 2.5 m/s, but the steepest 10 m of the route rises 1.65 m per metre. At 10 m/s it hits the lower height limit | `autopilot.rs`, `VERT_MPS` |
| Returning home, the height to hold is the height **just measured**, so nothing pulls it back to the ground's shape; over falling ground it passes 120 m | `runtime.rs`, `Rung::Rth` |
| Started on the ground, the onboard program gives up in the first second: the first leg is below the minimum height, so no plan is valid and it switches to "return" for good | `replanner.rs` `check_route`, `executive.rs` |
| It has no "land at this place" as part of a mission. Landing exists only as home, or as an emergency | `executive.rs` |

So the handover mission (WAVE-22) **cannot** use the onboard program as it is.

## Shared names
- All new behaviour is off by default. Nothing in `Scenario`, `SwarmScenario`, `Envelope` or `RunRecord` changes; the committed E4 baseline must stay byte-identical.
- `Onboard::with_mountain(self, on: bool) -> Self`: hold the last **commanded** height above ground on the way home.
- `Onboard::start_on_ground(self) -> Self`: straight up to 5 m above the band's lower edge first; planning starts there.
- `Onboard::request_landing(&mut self, site: LatLon) -> Result<(), String>`: refused unless the site is in the approved envelope and the leg is legal. Every emergency rule still wins.
- `Onboard::take_off_again(&mut self, segments) -> Result<(), String>`: only while landed at an approved site. Sensor faults already noticed stay noticed.
- `harness::Extras {wind: Option<Wind>, mountain: bool, start_on_ground: bool}` with `Default`, and `Env::with_extras(...)`. `Env::new` keeps its signature and means "no extras". Wind over 60 m/s, negative spread or NaN is refused.

## Tasks
### T21.1 — Onboard program and harness (one task: the second half cannot compile without the first)
- Files: `engine/crates/droneos-onboard/src/**`, `engine/crates/droneos-onboard/tests/mountain.rs`, `engine/crates/droneos-harness/src/{lib.rs,autopilot.rs,main.rs}`, `engine/crates/droneos-harness/tests/mountain.rs`, `engine/crates/droneos-harness/presets/baldy.json`, `public/experiments/mountain-short.json`
- Do: the functions above. With `mountain`, the autopilot slows down on steep ground so that slope x speed stays under the climb rate. With wind set, it limits speed **through the air** to the drone's cruise speed. Today it holds speed over the **ground** by leaning up to 35 degrees: 282 m in 30 s against 12 m/s of wind, at a cruise speed of 10 m/s. That is too kind.
- Also: `droneos-harness mountain --seeds 0..N --wind E,N --route short|long --out FILE`.
- Tests:
  - without extras: the CI sweep's records are byte-identical to records saved before the change;
  - on a made-up slope the way home stays inside the band with `mountain`, and leaves it without;
  - start on the ground, fly, land at an approved site, take off, come home;
  - a site that is not approved is refused; a dead link, a low battery or a lost position on the way overrides a requested landing;
  - a headwind above cruise speed: never `landed_home` after a completed route, and no gain in distance.
- Acceptance: `(cd engine && cargo test -p droneos-onboard --test mountain && cargo test -p droneos-harness --test mountain)`

## Wave gate
- Commands: common gate core `&& (cd engine && cargo run --release -p droneos-harness -- sweep --ci && cargo run --release -p droneos-harness -- mountain --route short --wind 0,0 --seeds 0..30 --out ../public/experiments/mountain-short.json)`
- Short route: home to 34.2680, -117.6320 and back (477 m away, steepest 10 m 0.79). The command writes `public/experiments/mountain-short.json` with `flyable: true` only if all 30 runs complete the route without a breach, otherwise `flyable: false` with the reasons. **Either answer passes the gate**; a missing file, or fewer than 30 runs, fails it. The made-up-slope tests in T21.1 must pass in any case.
- The long route (the one of WAVE-19) is run and **reported, not required**: nobody has shown yet that it can be flown.
- **Stop rule:** `flyable: false` is a finished result, not a fault to repair in further rounds. Write down why. Do not widen the height band. WAVE-22 reads the file and then uses gentle made-up ground.
- Review focus: no emergency rule got weaker; known gap to state: the guard's energy sum for the way home **ignores wind**.
