# Hand-off: WAVE-19 (Mt. Baldy, plan only), 2026-12-25

## Done
- Scenario and site pack `baldy-south` on real USGS terrain ([how it was built](sites/baldy-south.md)). Straight home breaks the height limit (219.4 m above ground); going back the same way passes the validator with 30.9% battery left (demo values, calm air).
- The leg home is drawn on this site. 3D shows it always; when the validator flags it, it is red, dashed and labelled. The 2D map draws it only while flagged, labelled "(drawn beside the way out)". A route split into several flights gets no leg.
- The height-above-ground check is listed and counted when it passes, on every scenario with a site pack. North roof therefore now reads "All 8 checks pass" (before: 7). Solar east and injection have no pack and still read 7.
- In replay mode every scenario now heads its repair "Recorded repair, round N"; "LLM repair round N" is for live mode. The old label was untrue: no script records these fixtures from a model. The `injection` e2e assertions were changed to the exact new text.
- The 3D drone is larger on sites over 1.5 km across.
- Export is off on this site ("this route has not been flown in the simulator"): the exported files say "Simulation-validated only", which would be untrue here.
- The request is "Fly up the mountain and come home" (the route follows no traced ridge).
- The page and the report panel say "Plan only. Not flown in the physics simulator. Calm air assumed.", plus "Route made by a script." in replay mode. The replay's battery reading is replaced by the validator's figure, with "(the replay clock is shorter)".
- Gate: lint, build, 755 vitest, `check-baldy` 4 of 4, e2e 27 passed (builder run, temporary config: the installed Chromium is older than the one Playwright 1.64.1 asks for, so plain `pnpm e2e` could not start a browser there). 320 Rust tests and 439 pytest passed earlier the same day; neither code has changed.
- No engine change. Visible changes to the other three scenarios: North roof's extra passed check, and the replay-mode repair label.

## Not shown to be true
- The route has not been flown in the physics simulator (WAVE-21). No wind.
- Wilderness boundary: not checked (HUMAN-11). Nothing says flying there is legal or safe.

## For WAVE-20
- Decide whether to reopen export on this site once the files carry their own marks.

## Known limits
- The leg home is drawn for this site only.
- In 2D the leg is drawn 32 px beside its true track, so its ends do not touch waypoint 12 and home.
- The export block is tested in `flow.test.ts` only: replay mode never shows the export bar on this site.
- No manual keyboard or screen-reader pass; only Chromium checked.

## Older issues, left as they are
- The Plan button reads "Planning…" whenever a route exists (all scenarios).
- At 390 px wide the page is wider than the screen: 436 px in review and 474 px while flying on this site; 394 px and 474 px on North roof.
