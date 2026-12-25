import type { Ring } from "./schema/geo";
import type { Mission } from "./schema/mission";
import type { CompiledMission } from "./schema/mission-v2";
import type { MissionSpec } from "./schema/spec";
import type { RepairDiff, ValidationResult } from "./schema/validation";

export type Phase =
  | "idle"
  | "planning"
  | "review"
  | "repairing"
  | "approved"
  | "flying"
  | "report";
export type FlowError = { code: string; message: string };

type Source = "spec" | "raw";
type Origin = { source?: Source; spec?: MissionSpec };
/** A spec route may have no `mission`: split, too long or too fast. */
type Route = Origin & {
  mission?: Mission;
  compiled?: CompiledMission;
  validation: ValidationResult;
};

export type FlowState = {
  phase: Phase;
  scenarioId: string;
  request: string;
  area?: Ring;
  mission?: Mission;
  compiled?: CompiledMission;
  validation?: ValidationResult;
  /** The route no longer matches `spec`: it is compiling, or did not compile. */
  stale?: boolean;
  editError?: string;
  /** How the route was made; `spec` is set only for `source: "spec"`. */
  source?: Source;
  spec?: MissionSpec;
  diffs: RepairDiff[];
  round: 0 | 1 | 2;
  error?: FlowError;
};

type Fix = Route & { diff: RepairDiff };

export type FlowEvent =
  | { type: "SELECT_SCENARIO"; scenarioId: string }
  | { type: "SET_REQUEST"; request: string }
  | { type: "SET_AREA"; area: Ring | undefined }
  | { type: "PLAN_START" }
  | ({ type: "PLAN_OK" } & Route)
  | { type: "EDIT_SPEC"; spec: MissionSpec }
  | ({ type: "EDIT_OK"; spec: MissionSpec } & Route)
  | { type: "EDIT_FAIL"; spec: MissionSpec; message: string }
  | { type: "FAIL"; error: FlowError }
  | { type: "REPAIR_START" }
  | ({ type: "REPAIR_OK" } & Fix)
  | { type: "AUTOFIX_START" }
  | ({ type: "AUTOFIX_OK" } & Fix)
  | { type: "APPROVE" }
  | { type: "FLY_START" }
  | { type: "FLY_END" }
  | { type: "RESET" };

export const initialFlow = (scenarioId: string): FlowState => ({
  phase: "idle",
  scenarioId,
  request: "",
  diffs: [],
  round: 0,
});

export function canAutoFix(s: FlowState): boolean {
  if (s.phase !== "review" || !s.validation || s.validation.ok) return false;
  return s.round === 2 || s.error?.code === "replay_miss";
}

const APPROVED: readonly Phase[] = ["approved", "flying", "report"];

export const EXPORT_OFF_PLAN_ONLY =
  "Export is off: this route has not been flown in the simulator.";

/**
 * Why export is off; only an approved route may leave the app, and none from a
 * plan-only site: the files call themselves validated in simulation.
 */
export function exportBlocker(
  s: FlowState,
  planOnly = false,
): string | undefined {
  if (planOnly) return EXPORT_OFF_PLAN_ONLY;
  if (s.stale) return "the route does not match the parameters yet.";
  if (!s.validation?.ok)
    return `${s.validation?.violations.length} violation(s) must be fixed first.`;
  if (s.phase === "planning" || s.phase === "repairing")
    return "planning is still running.";
  if (!APPROVED.includes(s.phase)) return "approve the mission first.";
  return undefined;
}

export function reduce(s: FlowState, e: FlowEvent): FlowState {
  switch (e.type) {
    case "SELECT_SCENARIO":
      return initialFlow(e.scenarioId);
    case "RESET":
      return initialFlow(s.scenarioId);
    case "SET_REQUEST":
      return { ...s, request: e.request };
    // The route was made for this area, so it is fixed once planning starts.
    case "SET_AREA":
      if (s.phase !== "idle") return s;
      return { ...s, area: e.area };
    case "PLAN_START":
      if (s.phase !== "idle") return s;
      return { ...s, phase: "planning", error: undefined };
    case "PLAN_OK":
      if (s.phase !== "planning") return s;
      return {
        ...s,
        phase: "review",
        mission: e.mission,
        compiled: e.compiled,
        validation: e.validation,
        source: e.source,
        spec: e.spec,
        error: undefined,
      };
    case "EDIT_SPEC":
      if (s.phase !== "review" && !APPROVED.includes(s.phase)) return s;
      return {
        ...s,
        phase: "review",
        spec: e.spec,
        stale: true,
        editError: undefined,
        error: undefined,
        diffs: [],
      };
    // Results for anything but the newest spec are dropped.
    case "EDIT_OK":
      if (s.phase !== "review" || e.spec !== s.spec) return s;
      return {
        ...s,
        mission: e.mission,
        compiled: e.compiled,
        validation: e.validation,
        stale: false,
      };
    case "EDIT_FAIL":
      if (s.phase !== "review" || e.spec !== s.spec) return s;
      return { ...s, editError: e.message };
    case "FAIL":
      if (s.phase !== "planning" && s.phase !== "repairing") return s;
      return { ...s, phase: s.validation ? "review" : "idle", error: e.error };
    case "REPAIR_START":
      if (
        s.phase !== "review" ||
        !s.validation ||
        s.validation.ok ||
        s.round >= 2
      )
        return s;
      return {
        ...s,
        phase: "repairing",
        round: (s.round + 1) as 1 | 2,
        error: undefined,
      };
    case "REPAIR_OK":
      if (s.phase !== "repairing") return s;
      return applyFix(s, e);
    case "AUTOFIX_START":
      if (!canAutoFix(s)) return s;
      return { ...s, phase: "repairing", error: undefined };
    case "AUTOFIX_OK":
      if (s.phase !== "repairing") return s;
      return applyFix(s, e);
    case "APPROVE":
      if (
        s.phase !== "review" ||
        !(s.mission || s.compiled) ||
        s.stale ||
        !s.validation?.ok ||
        s.validation.violations.length > 0
      )
        return s;
      return { ...s, phase: "approved" };
    case "FLY_START":
      return s.phase === "approved" ? { ...s, phase: "flying" } : s;
    case "FLY_END":
      return s.phase === "flying" ? { ...s, phase: "report" } : s;
  }
}

function applyFix(s: FlowState, e: Fix): FlowState {
  return {
    ...s,
    phase: "review",
    mission: e.mission,
    compiled: e.compiled,
    validation: e.validation,
    source: e.source,
    spec: e.spec,
    stale: false,
    editError: undefined,
    diffs: [...s.diffs, e.diff],
    error: undefined,
  };
}
