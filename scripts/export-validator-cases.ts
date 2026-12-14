// Writes engine/fixtures/validator-cases.json: every TS validator fixture plus the
// TS validator's own result, so the Rust engine can prove rule-for-rule parity
// (engine/crates/droneos-engine/tests/parity.rs). Rerun after changing cases.ts.
import { mkdirSync, writeFileSync } from "node:fs";
import { invalidCases, validCases } from "../src/lib/validator/cases";
import { validate } from "../src/lib/validator/validate";

const rows = [
  ...validCases.map((c) => ({ ...c, codes: [] as string[] })),
  ...invalidCases,
].map((c) => ({
  name: c.name,
  scenario: c.scenario,
  mission: c.mission,
  codes: c.codes,
  expected: validate(c.mission, c.scenario),
}));

mkdirSync("engine/fixtures", { recursive: true });
writeFileSync(
  "engine/fixtures/validator-cases.json",
  `${JSON.stringify(rows, null, 1)}\n`,
);
console.log(`wrote ${rows.length} cases`);
