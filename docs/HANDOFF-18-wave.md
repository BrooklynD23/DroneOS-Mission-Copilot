# Hand-off: WAVE-18 (research UI), 2026-12-23

## Done
- Fault timeline and "Decisions in flight", swarm replay (2D/3D), `/experiments`, two committed simulator replays (TIER A SIM).
- Gate: 320 Rust tests, 439 pytest, 726 vitest, lint, build, WASM clean, `sweep --ci` 2,000 runs with 0 breaches; e2e 26 passed (builder run, temporary config).
- Review failed once (swarm legend credit, a height clamp shown as a guard override, EXP-02 held-out exposure); fixed.

## WAVE-17 (PX4 SITL) not built
Needs Docker/WSL2 (HUMAN-04). No PX4 results exist; the loader rejects that label.

## Owner decisions before any experiment runs
- EXP-02: its held-out fault types have been run; choose and commit replacements (see its Amendments).
- EXP-01: it says `facade_scan` and `structure_scan` are not offered to the LLM, but WAVE-13 (ab918b3) offers them. Amend or change the code before E1.
- EXP-04: not preregistered (see HANDOFF-16).
- Convention chosen for closing an experiment's open items: a later line `Open items: closed YYYY-MM-DD`.

## Known limits
- A position estimate can count a swarm cell as passed when it was not; it is never reassigned.
- Proposals plus GNSS faults can still breach (HANDOFF-15).
- No manual keyboard or screen-reader pass; only Chromium checked.
