# WAVE-11 — LLM writes specs; API v2 on the engine; exporters; spec review UI
Depends on: WAVE-10
Human prerequisites: none

Design: [PLAN-11 §2, §6, §8](PLAN-11-engine-and-contracts.md), E1 in [PLAN-12 §8](PLAN-12-autonomy-sim-swarm.md). Replay mode keeps working with zero keys: every new LLM path has recorded fixtures. AGENT.md #5, #6, #7, #9 apply unchanged.

## Tasks
### T11.1 — LLM spec/raw output, prompts, fixtures, E1 harness
- Files: `src/lib/llm/plan-v2.ts`, `src/lib/llm/plan-v2.test.ts`, `src/lib/llm/prompts/plan-v2.ts`, `src/lib/llm/fixtures/plan-v2/**`, `src/data/prompts/e1.json`, `scripts/eval-e1.ts`, `docs/EXP-01-llm-spec-vs-raw.md`
- Do: structured output `LlmPlanOutput` (zod) via the existing provider; system prompt lists the catalogue with parameter ranges; request stays inside `<request>…</request>`; the model may choose `raw` only when no pattern fits and must say why in `notes`. Freeze 60 prompts (20 mapping, 15 structure, 10 linear, 10 SAR/agri, 5 injection) in `e1.json`. `eval-e1.ts` runs both arms (spec prompt vs raw-only prompt) against live Claude **only when `ANTHROPIC_API_KEY` is set**, compiles and validates each, writes `public/experiments/e1/results.json`. Write the EXP-01 preregistration before any run.
- Tests: fixtures parse; injection prompts produce specs whose compiled routes still fail validation where they should; the prompt builder never puts request text in the system prompt.
- Acceptance: `pnpm vitest run src/lib/llm`

### T11.2 — `/api/plan` v2 on the engine; retire the TS validator
- Files: `src/app/api/plan/route.ts`, `src/app/api/plan/route.test.ts`, `src/lib/flow.ts`, `src/lib/flow.test.ts`, `src/lib/schema/api.ts`, `src/lib/validator/validate.ts`, `src/lib/validator/validate.test.ts`, `src/lib/repair/**`
- Do: `op: "plan"` → LLM → `{spec}` compiled by `src/lib/engine/server` → validated by the engine (site pack terrain when present); `{raw}` → engine validate only. Response carries `pattern`, `compiled`, `validation`, `warnings`, `source: "spec"|"raw"`. Repair for spec outputs edits **parameters** (LLM round or deterministic fix such as raising AGL or shrinking the area by the violating cell); raw repair unchanged. `validate.ts` becomes a thin call to the engine; the 100 cases stay as tests through the engine (parity proven in WAVE-08, so this is a swap, not a rewrite). Body cap rises to 64 KB for spec payloads; everything else in the security table holds.
- Tests: route tests for spec, raw, injection, oversize, bad access code; flow reducer handles `source`; validator cases 100/100 through the engine.
- Acceptance: `pnpm vitest run src/app/api src/lib/flow.test.ts src/lib/validator src/lib/repair`

### T11.3 — Exporters (engine)
- Files: `engine/crates/droneos-engine/src/export/{mod.rs,qgc.rs,wpml.rs,zip.rs}`, `engine/crates/droneos-engine/tests/export.rs`, `engine/fixtures/export/**`, `engine/crates/droneos-engine-wasm/src/lib.rs`
- Do: QGC `.plan` v1 (simple items, `MAV_CMD_DO_SET_CAM_TRIGG_DIST`, geofence, home); DJI KMZ = stored (uncompressed) ZIP written by `zip.rs` with CRC32 (no new crate) containing `wpmz/template.kml` and `wpmz/waylines.wpml`; height mode recorded; both carry "Simulation-validated only. Not validated for flight." (plus "FLIGHT PROHIBITED AT THIS SITE: <authority>" when the site pack has `regulatory.flight_prohibited`) and the SHA-256 of the approved `CompiledMission` (implement SHA-256 in `export/sha256.rs` with NIST test vectors, or add `sha2` with a PLAN-01 row; pick one and record it). Expose `exportMission(json, format)` in WASM.
- Tests: golden files; ZIP opens with Python `zipfile` (`sim/tests` not owned — use a Rust test that re-parses the central directory); QGC JSON parses and has `fileType: "Plan"`; hash changes when one waypoint moves.
- Acceptance: `(cd engine && cargo test --test export)`

### T11.4 — Spec review and export UI
- Files: `src/components/SpecPanel.tsx`, `src/components/SpecPanel.module.css`, `src/components/ExportBar.tsx`, `src/components/ExportBar.module.css`, `src/lib/ui/spec-form.ts`, `src/lib/ui/spec-form.test.ts`, `src/components/MissionApp.tsx`, `e2e/spec.spec.ts`
- Do: props-only panel showing pattern, parameters (editable, labelled inputs, ranges from zod), compiler warnings verbatim, badge `SPEC: <pattern>` or `RAW WAYPOINTS`; edits recompile in the worker and revalidate; export buttons disabled while violations exist, each download labelled not validated for flight.
- Tests: `spec-form.ts` maps zod ranges to input attributes; e2e: replay-mode preset "Map the field north of home at 2 cm" → `SPEC: area_survey` → change overlap → route redraws → export `.plan` downloads with the label text.
- Acceptance: `pnpm vitest run src/lib/ui/spec-form.test.ts`, `pnpm e2e e2e/spec.spec.ts`

## Wave gate
- Commands: common gate core (PLAN-13) `&& bash scripts/build-engine.sh && git diff --exit-code src/lib/engine/pkg && pnpm e2e`
- Review focus: replay mode needs zero keys; server recompiles and revalidates everything; Approve and Export impossible with violations; labels honest; E1 preregistration exists before any results file.
