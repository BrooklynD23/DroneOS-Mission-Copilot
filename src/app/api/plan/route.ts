import { readFile } from "node:fs/promises";
import path from "node:path";
import { isDeepStrictEqual } from "node:util";
import Anthropic from "@anthropic-ai/sdk";
import { getServerConfig, isLive } from "@/lib/env";
import {
  clientIp,
  errorResponse,
  HttpError,
  MAX_BODY_BYTES,
  RATE_LIMIT,
  RATE_WINDOW_MS,
  readJsonBody,
} from "@/lib/http/guard";
import { createRateLimiter } from "@/lib/http/rate-limit";
import { CAPTION_MODEL, PLAN_MODEL } from "@/lib/llm/anthropic";
import {
  createAnthropicPlannerV2,
  createReplayPlannerV2,
  type PlannerV2,
} from "@/lib/llm/plan-v2";
import { selectProvider } from "@/lib/llm/select";
import { type Provider, ReplayMissError, UpstreamError } from "@/lib/llm/types";
import { autoFix } from "@/lib/repair/autofix";
import { CompileError, compileSpec } from "@/lib/repair/compile";
import { fixSpec } from "@/lib/repair/spec-fix";
import { applyCaptions, buildFindings } from "@/lib/report/report";
import { getScenario } from "@/lib/scenarios";
import { PlanRequest, type PlanResponse } from "@/lib/schema/api";
import { Mission } from "@/lib/schema/mission";
import { TelemetrySample } from "@/lib/schema/replay";
import type { Finding } from "@/lib/schema/report";
import type { Scenario } from "@/lib/schema/scenario";
import type { LlmPlanOutput, MissionSpec } from "@/lib/schema/spec";
import { type LoadedSite, loadScenarioSite } from "@/lib/sites";
import { validate } from "@/lib/validator/validate";

/** The user-drawn obstacle a spec's route is checked against, if any. */
const drawn = (s: MissionSpec) =>
  s.pattern === "structure_scan"
    ? [s.pattern, s.footprint, s.top_m]
    : s.pattern === "facade_scan"
      ? [s.pattern, s.face, s.top_m]
      : null;

export const maxDuration = 60;

/** Only spec payloads may use this; everything else keeps MAX_BODY_BYTES. */
const MAX_SPEC_BODY_BYTES = 64 * 1024;

type Ok = Extract<PlanResponse, { ok: true }>;
type Answer = Pick<
  Ok,
  | "source"
  | "spec"
  | "pattern"
  | "compiled"
  | "warnings"
  | "mission"
  | "validation"
>;

/** Compile (spec) or take (raw) the route, then validate it on the server. */
function answer(
  out: LlmPlanOutput,
  scenario: Scenario,
  site: LoadedSite | null,
): Answer {
  if (out.kind === "raw")
    return {
      source: "raw",
      warnings: [],
      mission: out.mission,
      validation: validate(out.mission, scenario, site),
    };
  const { compiled, mission, validation } = compileSpec(
    out.spec,
    scenario,
    site,
  );
  return {
    source: "spec",
    spec: out.spec,
    pattern: compiled.pattern,
    compiled,
    warnings: compiled.warnings,
    mission,
    validation,
  };
}

function planners(live: boolean, apiKey: string | undefined) {
  const provider = selectProvider({ live, apiKey });
  if (live) {
    const client = new Anthropic({ apiKey, timeout: 20_000, maxRetries: 1 });
    return { provider, planner: createAnthropicPlannerV2(client) };
  }
  return { provider, planner: createReplayPlannerV2() };
}

// Replay mode: the recorded raw demo routes first (their flights are recorded
// too), then the spec fixtures. Live mode goes straight to the spec planner.
async function plan(
  live: boolean,
  { provider, planner }: { provider: Provider; planner: PlannerV2 },
  input: Parameters<PlannerV2["plan"]>[0],
): Promise<LlmPlanOutput> {
  if (!live) {
    try {
      return { kind: "raw", mission: await provider.plan(input) };
    } catch (e) {
      if (!(e instanceof ReplayMissError)) throw e;
    }
  }
  return planner.plan(input);
}

const limiter = createRateLimiter({
  limit: RATE_LIMIT,
  windowMs: RATE_WINDOW_MS,
});

export async function GET(): Promise<Response> {
  return Response.json({ live_available: getServerConfig().liveConfigured });
}

// Findings from the committed replay when the mission matches it; any miss -> null.
async function committedFindings(
  scenario: Scenario,
  mission: Mission,
): Promise<Finding[] | null> {
  try {
    const dir = path.join(process.cwd(), "public", "replays", scenario.id);
    const committed = Mission.parse(
      JSON.parse(await readFile(path.join(dir, "mission.json"), "utf8")),
    );
    if (!isDeepStrictEqual(committed, mission)) return null;
    const lines = (await readFile(path.join(dir, "telemetry.jsonl"), "utf8"))
      .split("\n")
      .filter(Boolean);
    return buildFindings(
      scenario,
      lines.map((l) => TelemetrySample.parse(JSON.parse(l))),
    );
  } catch {
    return null;
  }
}

export async function POST(req: Request): Promise<Response> {
  let op = "unknown";
  try {
    const rl = limiter.check(clientIp(req));
    if (!rl.ok) {
      return errorResponse("rate_limited", "Too many requests", 429, {
        "Retry-After": String(rl.retryAfterS),
      });
    }
    const json = await readJsonBody(req, MAX_SPEC_BODY_BYTES);
    const parsed = PlanRequest.safeParse(json);
    const hasSpec =
      parsed.success && parsed.data.op === "repair" && !!parsed.data.spec;
    // ponytail: measured on the re-serialised JSON, so padding is not counted
    if (
      !hasSpec &&
      new TextEncoder().encode(JSON.stringify(json)).length > MAX_BODY_BYTES
    ) {
      return errorResponse(
        "too_large",
        `body exceeds ${MAX_BODY_BYTES}-byte limit`,
        413,
      );
    }
    if (!parsed.success) {
      const fields = [
        ...new Set(
          parsed.error.issues.map((i) => i.path.join(".") || "(body)"),
        ),
      ];
      return errorResponse(
        "bad_request",
        `Invalid request: ${fields.join(", ")}`,
        400,
      );
    }
    const body = parsed.data;
    op = body.op;
    const scenario = getScenario(body.scenario_id);
    if (!scenario) return errorResponse("bad_request", "Unknown scenario", 400);

    const config = getServerConfig();
    const live = isLive(config, body.access_code);
    if (body.access_code && !live) {
      return errorResponse("unauthorized", "Invalid access code", 401);
    }
    const llm = planners(live, config.apiKey);
    const { provider, planner } = llm;
    const mode = live ? "live" : "replay";

    if (body.op === "report") {
      const findings =
        (await committedFindings(scenario, body.mission)) ??
        // ponytail: client evidence trusted for captions only; no safety impact, captions still pass applyCaptions
        body.evidence;
      const captioned = await provider.caption({ scenario, findings });
      const captions = Object.fromEntries(
        captioned.map((f) => [f.poi_id, f.caption]),
      );
      return Response.json({
        ok: true,
        mode,
        report: {
          scenario_id: scenario.id,
          mission_id: body.mission.mission_id,
          generated_by: live ? CAPTION_MODEL : "template",
          findings: applyCaptions(findings, captions),
        },
      } satisfies PlanResponse);
    }

    const site = await loadScenarioSite(scenario);
    const reply = (a: Answer) =>
      Response.json({
        ok: true,
        mode,
        model: live ? PLAN_MODEL : undefined,
        ...a,
      } satisfies PlanResponse);

    if (body.op === "plan") {
      const input = { scenario, request: body.request, area: body.area };
      return reply(answer(await plan(live, llm, input), scenario, site));
    }

    const previous: LlmPlanOutput = body.spec
      ? { kind: "spec", spec: body.spec }
      : // the request schema requires one of the two
        { kind: "raw", mission: body.mission as Mission };
    const current = answer(previous, scenario, site);
    if (current.validation?.ok) return reply(current);
    const violations = current.validation?.violations ?? [];

    if (body.method === "deterministic") {
      if (previous.kind === "spec") {
        const { spec } = fixSpec(previous.spec, scenario, site);
        return reply(answer({ kind: "spec", spec }, scenario, site));
      }
      const { mission } = autoFix(previous.mission, scenario, site);
      if (mission.waypoints.length === 0)
        return errorResponse(
          "unprocessable",
          "No waypoint survives the deterministic fix",
          422,
        );
      return reply(answer({ kind: "raw", mission }, scenario, site));
    }

    const input = { scenario, request: body.request, round: body.round };
    const next: LlmPlanOutput =
      previous.kind === "spec"
        ? await planner.repair({
            ...input,
            previous: previous.spec,
            violations,
          })
        : {
            kind: "raw",
            mission: await provider.repair({
              ...input,
              mission: previous.mission,
              violations,
            }),
          };
    // Clearance from a drawn structure is checked only while the spec carries
    // it, so a repair may not drop or change it.
    if (
      previous.kind === "spec" &&
      drawn(previous.spec) &&
      !(
        next.kind === "spec" &&
        isDeepStrictEqual(drawn(next.spec), drawn(previous.spec))
      )
    ) {
      return errorResponse(
        "unprocessable",
        "The repair dropped or changed the drawn structure",
        422,
      );
    }
    return reply(answer(next, scenario, site));
  } catch (err) {
    const name = err instanceof Error ? err.name : "unknown";
    if (err instanceof HttpError)
      return errorResponse(err.code, err.message, err.status);
    if (err instanceof CompileError)
      return errorResponse("unprocessable", err.message, 422);
    console.error({
      route: "plan",
      op,
      code: err instanceof ReplayMissError ? "replay_miss" : "error",
      cause: name,
    });
    if (err instanceof ReplayMissError)
      return errorResponse("replay_miss", err.message, 422);
    if (err instanceof UpstreamError)
      return errorResponse("upstream", "The planning service failed", 502);
    return errorResponse("upstream", "Internal error", 500);
  }
}
