import { describe, expect, it } from "vitest";
import type { Violation } from "../schema/validation";
import { wayHomeOf } from "./way-home";

const high: Violation = {
  code: "agl_ceiling",
  leg: 3,
  measured: 219.4,
  limit: 120,
  detail: "d",
};

describe("wayHomeOf", () => {
  it("is the leg after the last waypoint, failing when flagged", () => {
    expect(wayHomeOf(3, [high])).toEqual({
      failing: true,
      label: "✗ Way home: 219 m above ground",
    });
  });
  it("ignores violations on other legs and waypoints", () => {
    const others: Violation[] = [
      { ...high, leg: 2 },
      { code: "battery", detail: "b" },
    ];
    expect(wayHomeOf(3, others)).toEqual({
      failing: false,
      label: "Way home",
    });
  });
  it("names other breaches by their code", () => {
    const fence: Violation = { code: "geofence", leg: 3, detail: "d" };
    expect(wayHomeOf(3, [fence])?.label).toBe("✗ Way home: geofence");
  });
  it("is absent for a split route: leg numbers are per flight", () => {
    expect(wayHomeOf(3, [high], 2)).toBeUndefined();
    expect(wayHomeOf(3, [high], 1)).toBeDefined();
  });
  it("is absent without a route", () => {
    expect(wayHomeOf(0, [])).toBeUndefined();
  });
});
