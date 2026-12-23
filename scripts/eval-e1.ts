// E1: LLM MissionSpec vs raw waypoints (docs/EXP-01-llm-spec-vs-raw.md).
// Calls the live API, so it does nothing without ANTHROPIC_API_KEY.
// Run: pnpm exec tsx scripts/eval-e1.ts
import { execSync } from "node:child_process";
import { createHash } from "node:crypto";
import { mkdirSync, readFileSync, writeFileSync } from "node:fs";
import Anthropic from "@anthropic-ai/sdk";
import * as engine from "@/lib/engine/server";
import { PLAN_MODEL } from "@/lib/llm/anthropic";
import {
  checkPlan,
  createAnthropicPlannerV2,
  pairedDiffCI,
} from "@/lib/llm/plan-v2";
import type { Arm } from "@/lib/llm/prompts/plan-v2";
import type { UpstreamError } from "@/lib/llm/types";
import { getScenario } from "@/lib/scenarios";
import type { LlmPlanOutput } from "@/lib/schema/spec";

const PROMPTS = "src/data/prompts/e1.json";
const OUT = "public/experiments/e1";
const UNRESOLVED = 3;

interface Item {
  id: string;
  category: string;
  scenario_id: string;
  request: string;
}

async function runOne(client: Anthropic, arm: Arm, item: Item) {
  const scenario = getScenario(item.scenario_id);
  if (!scenario) throw new Error(`unknown scenario ${item.scenario_id}`);
  const planner = createAnthropicPlannerV2(client, arm);
  const input = { scenario, request: item.request, area: scenario.area };
  const drafts: { kind?: string; codes: string[]; answer?: LlmPlanOutput }[] =
    [];
  let previous: unknown = null;
  let violations: { code: string; detail: string }[] = [];
  for (const round of [0, 1, 2] as const) {
    try {
      const answer = round
        ? await planner.repair({ ...input, previous, violations, round })
        : await planner.plan(input);
      previous = answer;
      violations = checkPlan(answer, scenario, engine).violations;
      drafts.push({
        kind: answer.kind,
        codes: violations.map((v) => v.code),
        answer,
      });
    } catch (e) {
      const { cause } = e as UpstreamError;
      // An API failure is not data: abort and write nothing.
      if (cause instanceof Anthropic.APIError) throw e;
      violations = [{ code: "invalid_output", detail: String(cause ?? e) }];
      drafts.push({ codes: ["invalid_output"] });
    }
    if (violations.length === 0) break;
  }
  const resolved = violations.length === 0;
  return {
    drafts,
    first_draft_violation: drafts[0]?.codes.length ? 1 : 0,
    repair_rounds: resolved ? drafts.length - 1 : UNRESOLVED,
  };
}

async function main() {
  if (!process.env.ANTHROPIC_API_KEY) {
    console.log(
      "eval-e1: ANTHROPIC_API_KEY is not set; nothing run or written",
    );
    return;
  }
  const source = readFileSync(PROMPTS);
  const items = JSON.parse(source.toString()) as Item[];
  const client = new Anthropic({ timeout: 120_000, maxRetries: 4 });
  const rows: (Item & Record<Arm, Awaited<ReturnType<typeof runOne>>>)[] = [];
  for (const [i, item] of items.entries()) {
    // Alternate which arm goes first.
    const order: Arm[] = i % 2 ? ["raw", "spec"] : ["spec", "raw"];
    const arms: Partial<Record<Arm, Awaited<ReturnType<typeof runOne>>>> = {};
    for (const arm of order) arms[arm] = await runOne(client, arm, item);
    rows.push({ ...item, ...(arms as Required<typeof arms>) });
    console.log(`eval-e1: ${i + 1}/${items.length} ${item.id}`);
  }
  const column = (arm: Arm, key: "first_draft_violation" | "repair_rounds") =>
    rows.map((r) => r[arm][key]);
  const compare = (key: "first_draft_violation" | "repair_rounds") =>
    pairedDiffCI(column("spec", key), column("raw", key));
  const mean = (xs: number[]) => xs.reduce((a, b) => a + b, 0) / xs.length;
  const arm = (a: Arm) => ({
    first_draft_violation_rate: mean(column(a, "first_draft_violation")),
    mean_repair_rounds: mean(column(a, "repair_rounds")),
    unresolved: column(a, "repair_rounds").filter((n) => n === UNRESOLVED)
      .length,
  });
  const primary = compare("first_draft_violation");
  mkdirSync(OUT, { recursive: true });
  writeFileSync(
    `${OUT}/results.json`,
    `${JSON.stringify(
      {
        origin: "computed from live API calls",
        run_at: new Date().toISOString(),
        commit: execSync("git rev-parse HEAD").toString().trim(),
        model: PLAN_MODEL,
        prompts_sha256: createHash("sha256").update(source).digest("hex"),
        n: rows.length,
        spec: arm("spec"),
        raw: arm("raw"),
        spec_minus_raw: {
          first_draft_violation: primary,
          repair_rounds: compare("repair_rounds"),
        },
        spec_is_lower: primary.high < 0,
        rows,
      },
      null,
      2,
    )}\n`,
  );
  console.log(`eval-e1: wrote ${OUT}/results.json`);
}

main().catch((e) => {
  console.error(e instanceof Error ? e.message : e);
  process.exit(1);
});
