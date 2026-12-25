# STATUS

| Wave | Status | Last gate result |
|---|---|---|
| WAVE-00 bootstrap | passed | gate ok 2026-10-14 @0a3b615 (r2, .gitignore .coverage fix) |
| WAVE-01 contracts-and-shell | passed | gate ok 2026-10-14 @2ca33d5 |
| WAVE-02 core-logic | passed | gate ok 2026-10-15 @da0c9e8 (r2) |
| WAVE-03 llm-repair-report-sim | passed | gate ok 2026-10-15 @7ca8b21 (r3) |
| WAVE-04 api-and-replays | passed | gate ok 2026-10-15 @6d9c53b (r2) |
| WAVE-05 ui-components | passed | gate ok 2026-10-15 @051191b (r2) |
| WAVE-06 integration | passed | gate ok 2026-10-15 @447a4c0 |
| WAVE-07 e2e-deploy-release | blocked-human | HUMAN-02 (Vercel deploy) verification failed, docs/HUMAN-02-vercel-deploy.md, exit 1: DEMO_URL unset (steps 1-7 not done/exported); deploy, export DEMO_URL, rerun WAVE-07 |
| WAVE-08 engine-foundation | passed | gate ok 2026-12-23, two review rounds plus three small fixes checked by gate rerun only; GitHub CI and e2e not run |
| WAVE-09 pattern-compilers | passed | gate ok 2026-12-23 after two review rounds; last fix (sampling near home) checked by gate rerun and the reviewer repro only; e2e not run |
| WAVE-10 world-data | passed | gate ok 2026-12-23 after one review; its two blockers checked by gate rerun; e2e 11/11 only with a corrected tile stub in a scratch copy |
| WAVE-11 llm-spec-export | passed | gate ok 2026-12-23; review blockers checked by gate rerun; e2e 16/16 by the fix agent; export files not opened in QGC or DJI; E1 not run |
| WAVE-12 viewer | passed | gate ok 2026-12-23; review blocker checked by rerun; e2e 21/21 by the fix agent; T12.3 deferred (no key); Chromium only, no real GPU |
| WAVE-13 structure-3d | passed | gate ok 2026-12-23; review blocker checked by tests that fail without the fix; coverage view not wired (app loads no mesh) |
| WAVE-14 sim-onboard | passed | gate ok 2026-12-23; 3 review blockers fixed with tests; Tier A sim only, not run closed-loop with onboard |
| WAVE-15 harness-swarm | passed | — |
| WAVE-16 swarm-research-api | passed | — |
| WAVE-17 tier-b-sitl | planned | needs HUMAN-04 |
| WAVE-18 research-ui | passed | — |
| WAVE-19 mountain-routes | passed | gate ok 2026-12-25; independent review passed, minor fixes checked by rerun; e2e 27/27 with the installed Chromium; plan only, not flown |
| WAVE-20 weather | planned | needs airframe-twin WAVE-01 and HUMAN-10 |
| WAVE-21 fly-the-mountain | passed | gate ok 2026-12-25; independent review failed once, passed the second time; short route `flyable: true`, landing at the far point not possible, long route not flyable; simulation only |
| WAVE-22 handover | planned | needs WAVE-20, 21 and HUMAN-13 |
| WAVE-23 possible-match | passed | gate ok 2026-12-25; independent review failed once, passed the second time; made-up pictures only; finder is weak, screen says "Demonstration only" |
| WAVE-24 search-score | passed | gate ok 2026-12-25; independent review failed twice (second time one sentence, corrected and rechecked by the coordinator); simulation only; team sooner but costs more drone time and raises more false alerts |
| WAVE-25 case-studies | planned | needs WAVE-22 and HUMAN-12 |

| Human doc | Status |
|---|---|
| HUMAN-01 anthropic-key-spend-cap | pending |
| HUMAN-02 vercel-deploy | pending |
| HUMAN-03 github-repo-actions | pending |
| HUMAN-04 docker-wsl2-sitl | pending |
| HUMAN-05 record-sitl-replays | pending |
| HUMAN-06 demo-video-dns | pending |
| HUMAN-07 workstation-rust-gpu | pending |
| HUMAN-08 google-tiles-key (optional) | deferred (PLAN-10 D24) |
| HUMAN-09 build-yosemite-site-pack | pending (after WAVE-10) |
| HUMAN-10 shared-weather-files | pending (after airframe-twin WAVE-01) |
| HUMAN-11 baldy-extras (optional) | pending |
| HUMAN-12 choose-cases | pending |
| HUMAN-13 shared-messages | pending (after airframe-twin WAVE-02) |

## Blockers
| 2026-10-15 | WAVE-07-e2e-deploy-release.md | blocked-human | HUMAN-02 (Vercel deploy) verification failed.   - Doc: docs/HUMAN-02-vercel-deploy.md   - Command (run from P3-droneos-mission-copilot): test -n "$DEMO_URL" && curl -fsS "$DEMO_URL/api/plan" | grep -q '"live_available"' && curl -fsS -o /dev/null "$DEMO_URL/replays/north-roof/manifest.json"   - Exit code: 1   - Output: none. DEMO_URL is unset in this shell, so the first test fails and curl never runs.   - Cause: HUMAN-02 steps 1-7 (Vercel deploy, export DEMO_URL, GitHub variable) are not done or not exported to this shell.   - Next: deploy on Vercel, export DEMO_URL=https://<project>.vercel.app in your shell profile, rerun the command, then rerun WAVE-07. |

## Log

- 2026-12-23: WAVE-14 done; see HANDOFF-14-wave.md.
- 2026-12-23: WAVE-15 passed after one review failure (proposal breaches); see HANDOFF-15-wave.md, including its known limits.
- 2026-12-23: WAVE-16 passed after one review failure (unfair no-op credit and labelling); see HANDOFF-16-wave.md.
- 2026-12-23: WAVE-18 passed after one review failure; WAVE-17 skipped (HUMAN-04). See HANDOFF-18-wave.md for owner decisions.
- 2026-12-25: WAVE-19 passed; Mt. Baldy is in the app as a plan only. See HANDOFF-19-wave.md. Next: WAVE-21 (WAVE-20 waits for airframe-twin WAVE-01).
- 2026-12-25: WAVE-21 passed after one review failure (a fault during landing flew the drone sideways into the ground, unrecorded). See HANDOFF-21-wave.md, including its open decisions. Next: WAVE-23.
- 2026-12-25: WAVE-23 passed after one review failure (free text could enter the description; one scope test could not fail). See HANDOFF-23-wave.md; the finder's sensitivity is an open owner decision. Next: WAVE-24.
- 2026-12-25: WAVE-24 passed after two review failures (cautions missing from search.json, false alerts counted over the wrong ground, mixed runs accepted; then one untrue sentence). See HANDOFF-24-wave.md. Next: nothing can start in DroneOS until airframe-twin WAVE-01 (WAVE-20) is done; it needs the owner's weather hours.

- 2026-12-23: WAVE-13 done; see HANDOFF-13-wave.md.

- 2026-12-23: WAVE-12 done; see HANDOFF-12-wave.md.

- 2026-12-23: WAVE-11 done; see HANDOFF-11-wave.md.

- 2026-12-23: WAVE-10 done; see HANDOFF-10-wave.md.

- 2026-12-23: WAVE-09 done: 15 patterns compile, with transit altitude and battery split; see HANDOFF-09-wave.md.

- 2026-12-23: WAVE-08 built by Sonnet agents on `claude/vibrant-dirac-wkuxvk`; see HANDOFF-08-wave.md. Home legs are now checked for terrain clearance.

- 2026-12-14: platform expansion designed (PLAN-10…13, INTERFACE-01, RESEARCH-04, WAVE-08…18). Rust engine spike committed in `engine/`. Start the loop with `{from: 8}` because WAVE-07 is blocked on HUMAN-02.
- 2026-12-14: owner decided DroneOS and NeuroGenesis stay separate applications (NeuroGenesis DD-18). INTERFACE-01 0.2.0 is DroneOS-only; DroneOS is not NeuroGenesis R3 and never counts toward K2. Open: who trains the E4 learned arm (PLAN-10 §9 Q5).
- 2026-12-14: owner decisions D21–D25 (PLAN-10 §2): metrics wait for NeuroGenesis; first site Yosemite Tenaya Canyon (WAVE-10 T10.5, HUMAN-09); PX4 pinned to `v1.18.0`; open-data display, Google key deferred; training in a separate swarm project.

## Cross-review 2026-10-14
- WAVE-01 T01.2: dropped `pnpm build` + `pnpm e2e` from task acceptance (collide with T01.1 edits); `playwright test --list` instead; both stay in the wave gate.
- WAVE-04 T04.1: dropped `pnpm build` from task acceptance (gate runs it); `outputFileTracingIncludes` now also traces `telemetry.jsonl` (`buildFindings` needs samples) and read errors fall back to client evidence.
- WAVE-07 T07.1: acceptance `pnpm e2e` -> `playwright test --list`; full E2E stays in the wave gate.
- HUMAN-03: step 4 no longer expects `e2e` to run on push (it triggers on `deployment_status`); step 5 clarifies required checks are job names from `web`/`sim`.
- WAVE-01 T01.1 + gate: schema drift check now stages output, regenerates, then diffs (was trivially passing on untracked files).

## Replans
| 2026-10-14 | T00.1 | added pnpm-workspace.yaml to Files + ignoredBuiltDependencies step | pnpm 12 ignores package.json pnpm field; ERR_PNPM_IGNORED_BUILDS blocked install |
