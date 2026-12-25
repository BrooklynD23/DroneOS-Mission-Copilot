# Hand-off: WAVE-21 (fly the mountain in the physics simulator), 2026-12-25

Everything below is simulation (TIER A SIM). No constant of the drone model is measured. It is not a flight result.

## Done
- Onboard program, all off by default: `with_mountain`, `start_on_ground`, `request_landing`, `take_off_again`. Harness: `Extras` (wind, mountain, start on ground), `Env::with_extras`, and `droneos-harness mountain`.
- **Short route** (home to 34.2680, -117.6320 and back, 477 m each way, 60 m above ground): [`mountain-short.json`](../public/experiments/mountain-short.json) says `flyable: true`. 30 of 30 runs (seeds 0 to 29) completed and landed at home, 0 breaches. Wind: mean 0,0 with the sim's assumed 1 m/s gusts.
- **`flyable: true` holds for those seeds and that wind only.** The same file records:
  - seeds 0 to 199, calm: **195 of 200** completed (97.5%), 0 breaches; the five others pass the far point outside the 5 m radius. Seeds, radius and gate rule are unchanged.
  - a 9 m/s headwind on the way out, seeds 100 to 149: **20 of 50** completed, 0 breaches.
- **Landing on Baldy does not work at the far point** (`landing_mission.possible: false`). Land, take off and come home worked 3 of 3 at 119, 238 and 358 m and 0 of 3 at 477 m, where the planner refuses the straight way home and the drone returns instead. WAVE-22 now reads this field.
- **Long route** (the WAVE-19 out and back), reported, not required: **0 of 30 completed**, 0 breaches, all 30 landed at home.
- The CI sweep's "0 breaches" means no fence, no-fly, ceiling or empty-battery breach, and no low flight outside a descent; a descent is allowed wherever it happens (442 of 2,000 runs came down more than 10 m from home and every approved site, 35 of them faster than 2 m/s sideways).
- Without the new options, outputs are byte-identical to the code before: the CI sweep (2,000 records), the same sweep on the `px4_default` arm, and the fault replay. The committed E4 baseline is unchanged.

- Gate: fmt and clippy clean; 347 Rust tests passed, 0 failed, 0 ignored; 755 web tests; 439 Python tests; ruff clean; lint and build pass; no schema drift; 27 browser tests (local Chromium config, traces off).

## A finding about the existing records (needs a decision)
The old breach check excused **all** low height while the autopilot was descending. A stricter check now applies to opted-in runs (any extra, or a requested landing): low is allowed only at home, at an approved site, or within 10 m of where the descent began. **Applied to every run it would turn records that now say 0 breaches into breaches:**

| Sweep | Runs that would gain an `agl_low` breach | Where |
|---|---|---|
| CI sweep, 2,000 runs | 74 | `camera_and_spoof` 55 (11 to 18 m from where the descent began), `motor_out` 19 (16 to 44 m) |
| `px4_default`, 2,000 runs | 65 | `link_and_spoof` 55, `gnss_degraded` 10 |

So it is **not** applied to them, and their records are unchanged. The CI sweep's "0 breaches" rests on the old, blanket excuse: no fence, no-fly, ceiling or empty-battery breach, and no low flight outside a descent; a descent is allowed wherever it happens (442 of 2,000 runs came down more than 10 m from home and every approved site, 35 of them faster than 2 m/s sideways).

The 74 were traced by the independent review, and the counts and speeds below were reproduced:

- `camera_and_spoof`, 55: **a real fault.** While descending, the autopilot chases the drifting spoofed position. Each correction is under 10 m, so the fix below never triggers. Touchdown is a median 26.5 m from home or a site (most 29.3 m); sideways speed median 1.95 m/s, most 3.0. With every descent flown straight down, all 55 land at home without a breach.
- `motor_out`, 19: an emergency descent that drifts while it slows down. Sideways speed median 2.1 m/s, most 4.5; vertical median 3.3, most 4.7 (the review's reading: not a safe landing). Flying straight down does not change these.

The autopilot fix (a descent under way no longer sets off for a target more than 10 m from the position estimate; it goes straight down) is limited to opted-in runs for the same reason: everywhere, it would change 56 `px4_default` records.

## Fixed after review
- A fault during a requested-landing descent flew the drone sideways towards home while still descending; it came down 61 to 109 m from home with `breaches: 0`. It now goes straight down when the new target (return, land now, or a landing at another site) is more than 10 m from the drone's **position estimate**. A nearer target is still followed.
- **Still open:** camera loss plus GNSS spoofing drags a requested landing sideways. The review ran 480 compound-fault runs: 161 recorded a breach; 27 recorded none, yet came down more than 10 m from home and every site (farthest 62 m, fastest 1.6 m/s). These counts are the review's and were not rerun here.
- The stricter check excuses a descent begun at a falsely believed site: it goes straight down from where it began, however far that is from the real one. A test now fails if the stricter check is switched off.
- `take_off_again` is refused with a spoofed or lost position, a bad IMU or degraded thrust. `request_landing` is an error once a return or landing has been forced.
- A return forced just after a take-off away from home now climbs first, in the onboard program too.
- With no route left, `take_off_again` ended the harness run on the ground before lifting off.

## Energy: what the sums leave out
- The guard's and the replanner's sums for the way home **ignore wind and assume 10 m/s**. With `mountain` the drone averages about 3 m/s on Baldy.
- In calm air this led to no landing away from home and none below the 20% floor: both routes, 20 battery sizes from 14 to 120 Wh, 10 seeds each. The same held with a 9 m/s headwind on the way out and with a 6 m/s east, 6 m/s south wind. These runs flew the route only; no requested landing.
- **With a tailwind on the way out (a headwind home) it does.** Battery sizes (Wh): 14, 16, 18, 20, 24, 28, 30, 33, 36, 40, 42, 45, 48, 50, 55, 60, 70, 80, 100, 120. Seeds 0 to 9, gusts 1.0 m/s (time constant 5 s). Mean wind (east, north) m/s, along the line from home to the far point: 3 = (-1.7341, 2.4480); 6 = (-3.4683, 4.8960); 8 = (-4.6244, 6.5280); 9 = (-5.2024, 7.3440). Rerun with these values; same counts. Short route:

| Tailwind out | Not landed at home | Below the floor | Battery sizes affected | Least battery left |
|---|---|---|---|---|
| 3 m/s | 0 of 200 | 0 | none | 29.3% |
| 6 m/s | 0 | 5 | 18 Wh | 19.1% |
| 8 m/s | 20 | 124 | up to 55 Wh | 1.4% |
| 9 m/s | 160 | 180 | up to 80 Wh | 1.5% |

The long route gave 0, 0, 11 and 150 of 200 not landed at home. At the preset 120 Wh none of this happened. No breach is recorded for going below the floor: the harness counts only an empty battery.

- **The long route does not fit this battery.** With the planner's battery and route refusals switched off (temporarily, to see), 29 of 30 runs landed elsewhere with a median of about 6% left. In the normal run it turns back early: the battery estimate for the rest of the route plus the way home stops passing the margin, every shorter route ends in a straight line home that the validator refuses, and it returns.

## Behaviour to know (WAVE-22)
- A requested landing happens **after the remaining route is flown**. To land now, give no route. If the whole route cannot be flown, the drone goes home, not to the site.
- Once down at the site, nothing lifts it until `take_off_again`, a dead link included.
- `take_off_again` is refused while anything forbids flying. Latched faults and responses stay latched.
- "Landed" is inferred: altimeter at or under 0.5 m for 1 s within 10 m of the site. There is no touchdown sensor.
- Added beyond the shared names: `Onboard::landed`, `Guard::would_force`, `Env::{request_landing, landed, take_off_again}`, `droneos_harness::Wind`.
- With `mountain`, the autopilot also stops on rising ground until the height still missing is made up. Without this the drone does not reach its commanded height after take-off. It was chosen on made-up ground before any Baldy run.
- The guard passes a legal landing through while it is returning home. The runtime therefore proposes a requested landing only when the guard forces nothing.

## Open decisions
- **Stop horizontal correction once descending.** It removes the 55 `camera_and_spoof` cases, but changes existing records (in a trial, 1,981 of 2,000 CI sweep records differed in more than the breach fields), so it needs its own wave. The 19 `motor_out` cases stay.
- Whether the stricter low-height check should apply to the existing sweeps, which changes their records.
- [EXP-02](EXP-02-onboard-vs-px4-default.md) excuses low height during take-off and a **commanded** landing; the harness excuses any descent. Not edited: it is a preregistration.

## Not shown to be true
- Real faults around landing and take-off (camera, link, GNSS loss, fast battery sag) were run on made-up ground, 3 seeds, at fixed moments. No motor, IMU or spoofing fault was run in an opted-in run, and no fault schedule was swept with the new options.
- Under the stricter check, an emergency landing from cruise speed could drift more than 10 m and count as a breach. No sweep has measured how often.
- Landing on Baldy was tried with 3 seeds per point, calm, on the short route's points only.
- The autopilot is told the mean wind exactly.
- The terrain is bare earth: no trees or rocks. Wilderness boundary not checked. Nothing says flying there is legal or safe.
- The Baldy battery, power and speed are demo values; the link and position limits are the engine's default assumptions.
- A route counts as completed when every point was passed and the drone landed at home. Out and back share points, so the file alone does not prove the way back was flown along them. A temporary trace showed all 30 gate runs started the return only after the last point.

## Known limits
- The validator refuses the straight way home on steep ground, including a uniform made-up slope of 0.9. The onboard program then returns early.
- The onboard program still commands "return" during a descent; it is the harness autopilot that keeps going down. Another autopilot must do the same.
- Coverage (`P`) counts the scenario's route only, not segments given to `take_off_again`.
