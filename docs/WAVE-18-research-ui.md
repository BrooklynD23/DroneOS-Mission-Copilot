# WAVE-18 — Research UI: fault timelines, swarm replay, contingency evidence, experiments
Depends on: WAVE-17
Human prerequisites: none

Design: [PLAN-12 §4, §8](PLAN-12-autonomy-sim-swarm.md). Components stay props-only; logic in `src/lib` with tests (AGENT.md #2). Works in replay mode with committed data only.

## Tasks
### T18.1 — Fault timeline and envelope rung in the player
- Files: `src/lib/replay/faults.ts`, `src/lib/replay/faults.test.ts`, `src/components/FaultTimeline.tsx`, `src/components/FaultTimeline.module.css`
- Do: timeline track under the scrubber with fault chips (`GNSS LOST`, `LINK LOST`, `MOTOR 3 OUT`…) and the active rung (`CONTINUE`, `HOLD FOR LINK`, `RTH`…), each with icon + text; clicking a chip seeks.
- Tests: timeline builder merges overlapping faults; rung at time t; labels never colour-only.
- Acceptance: `pnpm vitest run src/lib/replay/faults.test.ts`

### T18.2 — Swarm replay (2D and 3D)
- Files: `src/lib/replay/swarm.ts`, `src/lib/replay/swarm.test.ts`, `src/components/SwarmLegend.tsx`, `src/lib/view3d/swarm.ts`, `src/lib/view3d/swarm.test.ts`
- Do: N drone tracks, cell ownership over time (pattern + label, not colour alone), dropout markers, reassignment arrows; 3D adds per-drone ribbons. One committed swarm replay from WAVE-16 baseline runs.
- Tests: ownership at time t; dropout marker position; legend text.
- Acceptance: `pnpm vitest run src/lib/replay/swarm.test.ts src/lib/view3d/swarm.test.ts`

### T18.3 — Contingency evidence in the report; experiments page
- Files: `src/lib/report/contingency.ts`, `src/lib/report/contingency.test.ts`, `src/app/experiments/page.tsx`, `src/components/ExperimentTable.tsx`, `src/lib/experiments.ts`, `src/lib/experiments.test.ts`
- Do: report section "Decisions in flight": each rung change cites telemetry time, sensor evidence and the envelope rule; `/experiments` lists preregistrations (EXP-*) and committed results (E1, E4 baseline) with labels `PREREGISTERED`, `TIER A SIM`, `PX4 SITL`, and explicit "no results yet" when empty.
- Tests: every decision has ≥1 evidence item; experiments loader rejects a results file without a matching preregistration.
- Acceptance: `pnpm vitest run src/lib/report/contingency.test.ts src/lib/experiments.test.ts`

### T18.4 — E2E
- Files: `e2e/faults.spec.ts`, `e2e/swarm.spec.ts`, `e2e/experiments.spec.ts`, `src/components/MissionApp.tsx`
- Do: wire the new panels into the page.
- Tests: fault replay → chip click seeks and shows the rung; swarm replay shows a dropout and reassignment; `/experiments` renders with honest labels; no console errors.
- Acceptance: `pnpm e2e e2e/faults.spec.ts e2e/swarm.spec.ts e2e/experiments.spec.ts`

## Wave gate
- Commands: common gate core (PLAN-13) `&& pnpm e2e`
- Review focus: no claim without a preregistration; labels honest; accessibility (text + icon status, labelled inputs).
