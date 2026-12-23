import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";
import { FaultRun } from "../schema/sim-run";
import { buildContingency, DecisionEntry } from "./contingency";

const run = FaultRun.parse(
  JSON.parse(readFileSync("public/sim-runs/fault.json", "utf8")),
);

describe("Decisions in flight", () => {
  const entries = buildContingency(run);

  it("has one entry per change, each with time, evidence and rule", () => {
    expect(entries).toHaveLength(run.decisions.length);
    for (const e of entries) {
      expect(DecisionEntry.safeParse(e).success).toBe(true);
      expect(e.evidence.length).toBeGreaterThanOrEqual(1);
      expect(e.evidence[0]).toContain(`t = ${e.t_s.toFixed(1)} s`);
      expect(e.rule).not.toBe("");
    }
  });

  it("cites the envelope limit that was crossed", () => {
    const rth = entries.find((e) => e.to === "rth");
    expect(rth?.rule).toContain("t_link_max_s = 60 s");
    expect(rth?.evidence.join(" ")).toMatch(/link silent 60\.\d s/);
    const hold = entries.find((e) => e.to === "hold_for_link");
    expect(hold?.rule).toContain("Link lost");
  });

  it("claims no site is reachable only when that is why it lands", () => {
    const first = run.decisions[0];
    if (!first) throw new Error("no decisions");
    const rule = (conditions: string[]) =>
      buildContingency({
        ...run,
        decisions: [
          { ...first, to: "land_now", conditions, guard_override: null },
        ],
      })[0]?.rule;
    expect(rule(["home_unreachable", "site_unreachable"])).toContain(
      "neither home nor",
    );
    for (const conditions of [
      ["position_lost", "home_unreachable"],
      ["position_lost", "home_unreachable", "site_unreachable"],
    ])
      expect(rule(conditions)).not.toMatch(/neither|landing site/);
    expect(rule(["unflyable", "home_unreachable"])).not.toContain("neither");
  });

  it("says when the guard replaced the command", () => {
    const first = run.decisions[0];
    if (!first) throw new Error("no decisions");
    const [e] = buildContingency({
      ...run,
      decisions: [{ ...first, guard_override: "land", conditions: [] }],
    });
    expect(e?.title).toContain("guard override: land");
    expect(e?.rule).toContain("guard");
  });

  it("has a rule for every rung", () => {
    const first = run.decisions[0];
    if (!first) throw new Error("no decisions");
    const cases = [
      ["land_now", "unflyable", "cannot keep flying"],
      ["land_now", "position_lost", "sigma_max_m = 10 m"],
      ["land_site", "home_unreachable", "Home out of reach"],
      ["rth", "sigma_near", "0.8"],
      ["rth", "battery_at_floor", "20 %"],
      ["rth", "cross_check_lost", "cross-check"],
      ["rth", "nothing_left", "Nothing left"],
      ["skip_segment", "must_skip", "segments"],
      ["continue_degraded", "degraded", "Degraded"],
      ["continue", "holding_cheaper", "No contingency"],
    ] as const;
    for (const [to, condition, words] of cases) {
      const [e] = buildContingency({
        ...run,
        decisions: [
          { ...first, to, conditions: [condition], guard_override: null },
        ],
      });
      expect(e?.rule).toContain(words);
    }
  });
});
