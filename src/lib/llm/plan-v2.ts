// LLM spec-or-raw planning (PLAN-11 §2, E1 in PLAN-12 §8).
import type Anthropic from "@anthropic-ai/sdk";
import { zodOutputFormat } from "@anthropic-ai/sdk/helpers/zod";
import { z } from "zod";
import type { compile, validate } from "../engine/server";
import { Mission } from "../schema/mission";
import type { Scenario } from "../schema/scenario";
import { LlmPlanOutput } from "../schema/spec";
import { PLAN_MODEL } from "./anthropic";
import injection from "./fixtures/plan-v2/injection.json";
import presets from "./fixtures/plan-v2/presets.json";
import { replayKey } from "./key";
import {
  type Arm,
  type PlanInput,
  planPrompt,
  type RepairInput,
  repairPrompt,
} from "./prompts/plan-v2";
import { ReplayMissError, UpstreamError } from "./types";

/**
 * Wire format of the structured output. `LlmPlanOutput` itself cannot be sent:
 * SDK 0.134.0 cannot convert it, and claude-sonnet-5-5 caps a schema at 24
 * optional and 16 union parameters. zod checks the decoded value instead.
 */
export const Wire = z
  .object({ kind: z.enum(["spec", "raw"]), json: z.string() })
  .strict();

export function decodeWire(wire: unknown, arm: Arm): LlmPlanOutput {
  // Enum capitalisation is not guaranteed on this model.
  const { kind, json } = Wire.extend({
    kind: z.string().toLowerCase().pipe(Wire.shape.kind),
  }).parse(wire);
  const body: unknown = JSON.parse(json);
  const out = LlmPlanOutput.parse(
    kind === "spec" ? { kind, spec: body } : { kind, mission: body },
  );
  if (arm === "raw" && out.kind !== "raw") throw new Error("expected raw");
  if (arm === "spec" && out.kind === "raw" && out.mission.notes.length === 0)
    throw new Error("raw answer without a reason in notes");
  return out;
}

export interface PlannerV2 {
  name: "anthropic" | "replay";
  plan(input: PlanInput): Promise<LlmPlanOutput>;
  repair(input: RepairInput): Promise<LlmPlanOutput>;
}

export function createAnthropicPlannerV2(
  client: Pick<Anthropic, "messages">,
  arm: Arm = "spec",
): PlannerV2 {
  async function call({ system, user }: { system: string; user: string }) {
    try {
      const res = await client.messages.parse({
        model: PLAN_MODEL,
        max_tokens: 16_000,
        system,
        messages: [{ role: "user", content: user }],
        output_config: { format: zodOutputFormat(Wire) },
      });
      if (res.stop_reason !== "end_turn") throw new Error(`${res.stop_reason}`);
      return decodeWire(res.parsed_output, arm);
    } catch (cause) {
      throw new UpstreamError("The planning service failed", { cause });
    }
  }
  return {
    name: "anthropic",
    plan: (input) => call(planPrompt(arm, input)),
    repair: (input) => call(repairPrompt(arm, input)),
  };
}

export const FixtureV2 = z
  .object({
    /** Written by hand. Never recorded from the model. */
    provenance: z.literal("synthetic-hand-written"),
    scenario_id: z.string(),
    request: z.string(),
    plan: LlmPlanOutput,
    repairs: z.array(LlmPlanOutput).max(2),
  })
  .strict();
export type FixtureV2 = z.infer<typeof FixtureV2>;

export const FIXTURES_V2: FixtureV2[] = [...presets, ...injection].map((f) =>
  FixtureV2.parse(f),
);

export function createReplayPlannerV2(
  fixtures: FixtureV2[] = FIXTURES_V2,
): PlannerV2 {
  const find = ({ scenario, request }: PlanInput) => {
    const key = replayKey(scenario.id, request);
    const hit = fixtures.find(
      (f) => replayKey(f.scenario_id, f.request) === key,
    );
    if (!hit) throw new ReplayMissError();
    return hit;
  };
  return {
    name: "replay",
    plan: async (input) => find(input).plan,
    repair: async (input) => {
      const r = find(input).repairs[input.round - 1];
      if (!r) throw new ReplayMissError();
      return r;
    },
  };
}

export interface Engine {
  compile: typeof compile;
  validate: typeof validate;
}

export interface Check {
  violations: { code: string; detail: string }[];
  waypoints: number;
}

/**
 * Compile (spec) and validate an answer against a scenario, over flat ground.
 * A spec the engine cannot compile counts as a `compile_error` violation.
 */
export function checkPlan(
  plan: LlmPlanOutput,
  scenario: Scenario,
  engine: Engine,
): Check {
  const { home, constraints: c } = scenario;
  let mission: Parameters<Engine["validate"]>[0]["mission"];
  if (plan.kind === "raw") mission = Mission.parse(plan.mission);
  else {
    try {
      const out = engine.compile({
        spec: plan.spec,
        home,
        terrain: { kind: "flat", elev_m: 0 },
        max_waypoints: 999,
        limits: {
          min_agl_m: c.min_alt_m,
          max_agl_m: c.ceiling_m,
          ceiling_m: c.ceiling_m,
          max_leg_m: c.max_leg_m,
        },
      });
      mission = {
        mission_id: "compiled",
        speed_mps: plan.spec.speed_mps,
        notes: [],
        waypoints: out.waypoints.map((w) => ({
          id: w.id,
          lat: w.lat,
          lon: w.lon,
          alt_m: w.alt_rel_home_m,
          action: w.action,
          hold_s: w.hold_s ?? 0,
        })),
      };
    } catch (e) {
      const detail = e instanceof Error ? e.message : String(e);
      return {
        violations: [{ code: "compile_error", detail }],
        waypoints: 0,
      };
    }
  }
  const { violations } = engine.validate({
    mission,
    site: { home, constraints: c },
  });
  return { violations, waypoints: mission.waypoints.length };
}

/**
 * Mean of `spec - raw` over paired prompts with a percentile bootstrap 95% CI.
 * Seeded (mulberry32), so the analysis is reproducible.
 */
export function pairedDiffCI(
  spec: number[],
  raw: number[],
  seed = 11,
  resamples = 10_000,
) {
  if (spec.length === 0 || spec.length !== raw.length)
    throw new Error("arms must be paired and non-empty");
  const d = spec.map((x, i) => x - (raw[i] as number));
  const mean = (xs: number[]) => xs.reduce((a, b) => a + b, 0) / xs.length;
  let s = seed;
  const random = () => {
    s = (s + 0x6d2b79f5) | 0;
    let t = Math.imul(s ^ (s >>> 15), 1 | s);
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
    return ((t ^ (t >>> 14)) >>> 0) / 2 ** 32;
  };
  const means = Array.from({ length: resamples }, () =>
    mean(d.map(() => d[Math.floor(random() * d.length)] as number)),
  ).sort((a, b) => a - b);
  return {
    diff: mean(d),
    low: means[Math.floor(0.025 * (resamples - 1))] as number,
    high: means[Math.ceil(0.975 * (resamples - 1))] as number,
  };
}
