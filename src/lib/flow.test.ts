import { describe, expect, it } from "vitest";
import {
  canAutoFix,
  exportBlocker,
  type FlowState,
  initialFlow,
  reduce,
} from "./flow";
import type { Mission } from "./schema/mission";
import type { RepairDiff, ValidationResult } from "./schema/validation";

const mission = { waypoints: [] } as unknown as Mission;
const good = { ok: true, violations: [] } as unknown as ValidationResult;
const bad = {
  ok: false,
  violations: [{ code: "x" }],
} as unknown as ValidationResult;
const diff = { source: "llm", round: 1, changes: [] } as unknown as RepairDiff;

const s0 = initialFlow("north-roof");
const planning = reduce(s0, { type: "PLAN_START" });
const reviewBad = reduce(planning, {
  type: "PLAN_OK",
  mission,
  validation: bad,
});
const reviewGood = reduce(planning, {
  type: "PLAN_OK",
  mission,
  validation: good,
});
const repairing = reduce(reviewBad, { type: "REPAIR_START" });

describe("flow legal transitions", () => {
  it("edits inputs", () => {
    expect(reduce(s0, { type: "SET_REQUEST", request: "hi" }).request).toBe(
      "hi",
    );
    const area = [[0, 0]] as never;
    expect(reduce(s0, { type: "SET_AREA", area }).area).toBe(area);
  });
  it("plans", () => {
    expect(planning.phase).toBe("planning");
    expect(reviewBad.phase).toBe("review");
    expect(reviewBad.mission).toBe(mission);
  });
  it("repairs", () => {
    expect(repairing.phase).toBe("repairing");
    expect(repairing.round).toBe(1);
    const ok = reduce(repairing, {
      type: "REPAIR_OK",
      mission,
      validation: good,
      diff,
    });
    expect(ok.phase).toBe("review");
    expect(ok.diffs).toEqual([diff]);
  });
  it("keeps source and spec", () => {
    const spec = { pattern: "orbit" } as never;
    const s = reduce(planning, {
      type: "PLAN_OK",
      mission,
      validation: bad,
      source: "spec",
      spec,
    });
    expect(s).toMatchObject({ source: "spec", spec });
    const fixed = reduce(reduce(s, { type: "REPAIR_START" }), {
      type: "REPAIR_OK",
      mission,
      validation: good,
      diff,
      source: "raw",
    });
    expect(fixed.source).toBe("raw");
    expect(fixed.spec).toBeUndefined();
  });
  it("autofix", () => {
    const ev = { type: "AUTOFIX_OK", mission, validation: good, diff } as const;
    expect(reduce(reviewBad, ev)).toBe(reviewBad);
    const miss = reduce(repairing, {
      type: "FAIL",
      error: { code: "replay_miss", message: "m" },
    });
    const fixing = reduce(miss, { type: "AUTOFIX_START" });
    expect(fixing).toMatchObject({ phase: "repairing", round: 1 });
    expect(reduce(reviewGood, { type: "AUTOFIX_START" })).toBe(reviewGood);
    const ok = reduce(fixing, {
      type: "AUTOFIX_OK",
      mission,
      validation: good,
      diff,
    });
    expect(ok.phase).toBe("review");
    expect(ok.diffs).toEqual([diff]);
  });
  it("approve, fly, report, reset", () => {
    const a = reduce(reviewGood, { type: "APPROVE" });
    expect(a.phase).toBe("approved");
    const f = reduce(a, { type: "FLY_START" });
    expect(f.phase).toBe("flying");
    expect(reduce(f, { type: "FLY_END" }).phase).toBe("report");
    expect(reduce(f, { type: "RESET" })).toEqual(s0);
  });
  it("FAIL records error and returns to review or idle", () => {
    const e = { code: "upstream" as const, message: "m" };
    expect(reduce(planning, { type: "FAIL", error: e })).toMatchObject({
      phase: "idle",
      error: e,
    });
    expect(reduce(repairing, { type: "FAIL", error: e })).toMatchObject({
      phase: "review",
      error: e,
    });
  });
  it("SELECT_SCENARIO resets all but scenario", () => {
    expect(
      reduce(reviewBad, { type: "SELECT_SCENARIO", scenarioId: "solar-east" }),
    ).toEqual(initialFlow("solar-east"));
  });
});

describe("flow guards", () => {
  it("illegal events keep same reference", () => {
    for (const ev of [
      { type: "FLY_START" },
      { type: "FLY_END" },
      { type: "APPROVE" },
      { type: "REPAIR_START" },
      { type: "PLAN_OK", mission, validation: good },
    ] as const) {
      expect(reduce(s0, ev)).toBe(s0);
    }
    expect(reduce(planning, { type: "PLAN_START" })).toBe(planning);
  });
  it("approve blocked while violations", () => {
    expect(reduce(reviewBad, { type: "APPROVE" })).toBe(reviewBad);
  });
  it("approve blocked by any violation, whatever ok says", () => {
    const lying = { ok: true, violations: [{ code: "x" }] } as never;
    const s = reduce(planning, {
      type: "PLAN_OK",
      mission,
      validation: lying,
    });
    expect(reduce(s, { type: "APPROVE" })).toBe(s);
  });
  it("repair start blocked when valid", () => {
    expect(reduce(reviewGood, { type: "REPAIR_START" })).toBe(reviewGood);
  });
  it("round cap at 2", () => {
    let s: FlowState = reviewBad;
    for (let i = 0; i < 2; i++) {
      s = reduce(s, { type: "REPAIR_START" });
      s = reduce(s, { type: "REPAIR_OK", mission, validation: bad, diff });
    }
    expect(s.round).toBe(2);
    expect(reduce(s, { type: "REPAIR_START" })).toBe(s);
    expect(canAutoFix(s)).toBe(true);
  });
  it("canAutoFix", () => {
    expect(canAutoFix(reviewBad)).toBe(false);
    expect(canAutoFix(reviewGood)).toBe(false);
    const miss = reduce(repairing, {
      type: "FAIL",
      error: { code: "replay_miss", message: "m" },
    });
    expect(canAutoFix(miss)).toBe(true);
  });
});

describe("flow spec edits", () => {
  const spec = { pattern: "orbit" } as never;
  const next = { pattern: "orbit" } as never;
  const compiled = { pattern: "orbit" } as never;
  const base = reduce(planning, {
    type: "PLAN_OK",
    compiled,
    validation: good,
    source: "spec",
    spec,
  });
  const editing = reduce(base, { type: "EDIT_SPEC", spec: next });

  it("keeps a compiled route that has no mission, and can approve it", () => {
    expect(base.phase).toBe("review");
    expect(base.compiled).toBe(compiled);
    expect(reduce(base, { type: "APPROVE" }).phase).toBe("approved");
    const repairing = reduce(
      { ...base, validation: bad },
      { type: "REPAIR_START" },
    );
    const failed = reduce(repairing, {
      type: "FAIL",
      error: { code: "x", message: "y" },
    });
    expect(failed.phase).toBe("review");
  });

  it("is stale until the newest spec is compiled", () => {
    expect(editing.stale).toBe(true);
    expect(editing.spec).toBe(next);
    const approved = reduce({ ...editing, mission }, { type: "APPROVE" });
    expect(approved.phase).toBe("review");
    const late = reduce(editing, {
      type: "EDIT_OK",
      spec,
      compiled,
      validation: good,
    });
    expect(late).toBe(editing);
    const done = reduce(editing, {
      type: "EDIT_OK",
      spec: next,
      compiled,
      mission,
      validation: good,
    });
    expect(done.stale).toBe(false);
    expect(reduce(done, { type: "APPROVE" }).phase).toBe("approved");
  });

  it("stays stale with a reason when the edit does not compile", () => {
    const failed = reduce(editing, {
      type: "EDIT_FAIL",
      spec: next,
      message: "nope",
    });
    expect(failed.stale).toBe(true);
    expect(failed.editError).toBe("nope");
    expect(reduce(editing, { type: "EDIT_FAIL", spec, message: "old" })).toBe(
      editing,
    );
  });

  it("blocks approval of a route with violations and no mission", () => {
    const s = { ...base, validation: bad };
    expect(reduce(s, { type: "APPROVE" })).toBe(s);
  });

  it("blocks export until approved, with the reason", () => {
    expect(exportBlocker(base)).toBe("approve the mission first.");
    expect(exportBlocker({ ...base, validation: bad })).toMatch(/violation/);
    expect(exportBlocker(editing)).toMatch(/does not match/);
    expect(exportBlocker({ ...base, phase: "repairing" })).toMatch(/planning/);
    for (const phase of ["approved", "flying", "report"] as const)
      expect(exportBlocker({ ...base, phase })).toBeUndefined();
  });

  it("never lets a plan-only route out of the app", () => {
    for (const phase of ["approved", "flying", "report"] as const)
      expect(exportBlocker({ ...base, phase }, true)).toBe(
        "Export is off: this route has not been flown in the simulator.",
      );
    expect(
      exportBlocker({ ...base, phase: "approved" }, false),
    ).toBeUndefined();
  });

  it("revokes approval when the route is edited", () => {
    for (const phase of ["approved", "flying", "report"] as const) {
      const s = reduce({ ...base, phase }, { type: "EDIT_SPEC", spec: next });
      expect(s).toMatchObject({ phase: "review", stale: true });
      expect(exportBlocker(s)).toBeDefined();
    }
  });

  it("does not take a redrawn area once a route exists", () => {
    const area = [[0, 0]] as never;
    for (const phase of ["review", "approved", "report"] as const) {
      const s = { ...base, phase };
      expect(reduce(s, { type: "SET_AREA", area })).toBe(s);
    }
  });

  it("ignores edits outside review", () => {
    expect(reduce(s0, { type: "EDIT_SPEC", spec })).toBe(s0);
  });
});
