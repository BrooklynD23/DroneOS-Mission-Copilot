# Hand-off: WAVE-14 (Tier A sim and onboard runtime), 2026-12-23

## Done
- `droneos-sim` (seeded, deterministic), `droneos-onboard` (EKF, health, executive, replanner, guard), default envelope, EXP-02/03 preregistrations (no results).

## Still undetectable by the spoof check
- Spoofing already present at the first fix (the anchor); walks slower than about 3% of ground speed or than VIO drift; offsets under max(4*acc, 8) m + 3% of distance + the no-VIO allowance; flights without VIO.
- Larger real VIO drift than 3% (e.g. long hover) would latch a false "Spoofed". The noise model is synthetic.

## Open for WAVE-15
- Sim and onboard have never run closed-loop.
- Return-home in a concave fence may hold, then land away from home; two-corner routes land.
- The guard does not react to actual height outside the AGL band. "Degraded" does not slow the drone.
- After a non-VIO spoof detection the estimate is not reset.
- Replanner does not reject a home inside a no-fly zone on the last leg.
- Sim is optimistic about motor-out on a quad, and snaps to the surface when flying into rising terrain (matters for EXP-02 K9).
- EXP-02/03 need onset times, magnitudes and noise values added as amendments before any run.
- Huge but finite sensor values are not rejected.
