# EXP-01 — LLM MissionSpec vs raw waypoints (E1)

Preregistration, written 2026-12-23, before any run. No results exist yet. Source: [PLAN-12 §8](PLAN-12-autonomy-sim-swarm.md).

| Item | Definition |
|---|---|
| Question | Does the LLM writing a `MissionSpec` reduce constraint violations vs writing raw waypoints? |
| Hypothesis | First-draft violation rate is lower in the spec arm |
| Null / baseline | Raw-waypoint prompt: same model, same user message, same wire format |
| Model | `claude-sonnet-5-5`, default thinking and effort, `max_tokens` 16000, no fallback model |
| Sample | 60 frozen prompts in `src/data/prompts/e1.json`: 20 mapping, 15 structure, 10 linear, 10 SAR/agri, 5 injection; both arms on each, one run per prompt and arm |
| Prompt set SHA-256 | `2cfe2bfe4914c284ced5b3000dbedcef04da1be410e207cfd414e47a0a4cb30d` |
| Seeds | The API takes no seed, so drafts are not reproducible. Bootstrap seed 11 |
| Order | Arms alternate which goes first |
| Check | Spec: compile, then engine validator. Raw: engine validator. Flat ground, scenario constraints |
| Primary metric | First-draft violation rate (any violation, per prompt) |
| Secondary | Repair rounds (0, 1, 2; unresolved after 2 counts as 3); violation codes; share of `raw` answers in the spec arm; rates per category |
| Analysis | Paired difference spec − raw, percentile bootstrap 95% CI, 10 000 resamples |
| Decision / stop rule | One run of the full set. "Spec is lower" only if the CI's upper bound is below 0; otherwise keep raw as default and report |

## Counting rules
- Invalid output (refusal, truncation, bad JSON, schema failure, spec that does not compile) is a violation, and its code is reported.
- A `raw` answer in the spec arm stays in the spec arm.
- A `raw` answer in the spec arm without a reason in `notes` is invalid output.
- An API error aborts the run and writes nothing; the whole set is run again.

## Known limits
- Spec and raw have different waypoint caps (999 compiled, 50 raw), as in the product.
- Structured output only fixes the envelope `{kind, json}`; the inner JSON is not grammar-constrained in either arm. The full `MissionSpec` union exceeds what this model's structured output accepts.
- `facade_scan`, `structure_scan` and `viewpoint_3d` have no compiler yet and are not offered, so structure prompts use other patterns or `raw`.
- Three scenarios on one synthetic site; prompts written by one author. Results do not generalise beyond this set.
- The validator checks constraints only, not whether the route does what was asked.

## Run
`ANTHROPIC_API_KEY=… pnpm exec tsx scripts/eval-e1.ts` writes `public/experiments/e1/results.json`. Without the key it does nothing.
