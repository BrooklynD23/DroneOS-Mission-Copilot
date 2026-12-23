import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";
import { FaultRun } from "../schema/sim-run";
import {
  buildTimeline,
  faultIcon,
  faultLabel,
  RUNG_VIEW,
  rungAt,
  rungSpans,
} from "./faults";

const event = (
  kind: string,
  group: string,
  t_s: number,
  duration_s: number | null,
  params: Record<string, unknown> = {},
) => ({ kind, group, t_s, duration_s, params, drone_id: "d1" }) as never;

const change = (t_s: number, to: string, guard: string | null = null) => ({
  t_s,
  to: to as never,
  guard_override: guard as never,
});

const run = FaultRun.parse(
  JSON.parse(readFileSync("public/sim-runs/fault.json", "utf8")),
);

describe("fault labels", () => {
  it("names each fault in words with an icon", () => {
    expect(faultLabel(event("loss", "gnss", 0, null))).toBe("GNSS LOST");
    expect(faultLabel(event("link_loss", "comms", 0, null))).toBe("LINK LOST");
    expect(
      faultLabel(event("motor_out", "actuator", 0, null, { motor: 2 })),
    ).toBe("MOTOR 3 OUT");
    expect(faultIcon(event("loss", "gnss", 0, null))).not.toBe("");
  });

  it("never relies on colour: every rung has its own words and icon", () => {
    const views = Object.values(RUNG_VIEW);
    expect(new Set(views.map((v) => v.label)).size).toBe(7);
    expect(new Set(views.map((v) => v.icon)).size).toBe(7);
    for (const v of views)
      expect(`${v.icon}${v.label}`.length).toBeGreaterThan(2);
    expect(RUNG_VIEW.hold_for_link.label).toBe("HOLD FOR LINK");
  });
});

describe("buildTimeline", () => {
  it("merges overlapping and touching faults of the same kind", () => {
    const chips = buildTimeline(
      [
        event("loss", "gnss", 10, 10),
        event("loss", "gnss", 15, 10),
        event("loss", "gnss", 25, 5),
        event("loss", "gnss", 50, 5),
        event("link_loss", "comms", 12, null),
      ],
      100,
    );
    expect(chips.map((c) => [c.label, c.start_s, c.end_s])).toEqual([
      ["GNSS LOST", 10, 30],
      ["LINK LOST", 12, 100],
      ["GNSS LOST", 50, 55],
    ]);
    expect(new Set(chips.map((c) => c.id)).size).toBe(3);
  });

  it("clamps to the run and drops faults that never start in it", () => {
    const chips = buildTimeline(
      [event("loss", "gnss", 90, 30), event("link_loss", "comms", 200, null)],
      100,
    );
    expect(chips.map((c) => [c.start_s, c.end_s])).toEqual([[90, 100]]);
  });
});

describe("rung at time t", () => {
  const changes = [
    change(10, "hold_for_link"),
    change(20, "rth"),
    change(25, "rth", "land"),
  ];
  it("is continue before the first change, then the last change", () => {
    expect(rungAt(changes, 0).rung).toBe("continue");
    expect(rungAt(changes, 10).rung).toBe("hold_for_link");
    expect(rungAt(changes, 19.9).rung).toBe("hold_for_link");
    expect(rungAt(changes, 21)).toEqual({ rung: "rth", guard: null });
    expect(rungAt(changes, 99)).toEqual({ rung: "rth", guard: "land" });
  });

  it("spans cover the run without gaps", () => {
    expect(
      rungSpans(changes, 30).map((s) => [s.rung, s.start_s, s.end_s]),
    ).toEqual([
      ["continue", 0, 10],
      ["hold_for_link", 10, 20],
      ["rth", 20, 30],
    ]);
  });
});

describe("committed fault replay", () => {
  it("is TIER A SIM and walks up the ladder", () => {
    expect(run.label).toBe("TIER A SIM");
    const chips = buildTimeline(run.faults, run.duration_s);
    expect(chips.map((c) => c.label)).toEqual([
      "GNSS LOST",
      "LINK LOST",
      "MOTOR 3 OUT",
    ]);
    expect(rungAt(run.decisions, run.duration_s).rung).toBe("rth");
  });
});
