import { describe, expect, it } from "vitest";
import { getScenario } from "../scenarios";
import { MissionSpec } from "../schema/spec";
import { loadScenarioSite } from "../sites";
import { compileSpec } from "./compile";
import { fixSpec } from "./spec-fix";

const north = getScenario("north-roof");
if (!north) throw new Error("north-roof missing");
const site = await loadScenarioSite(north);
const base = { speed_mps: 5, altitude: { mode: "agl", value_m: 30 } };
const run = (spec: object) =>
  fixSpec(MissionSpec.parse({ ...base, ...spec }), north, site);

describe("fixSpec", () => {
  it("lowers a route above the ceiling", () => {
    const r = run({
      pattern: "orbit",
      altitude: { mode: "agl", value_m: 100 },
      center: { lat: 47.3988, lon: 8.5455 },
      radius_m: 20,
      laps: 1,
      points_per_lap: 8,
      clockwise: true,
    });
    expect(r.validation.violations).toEqual([]);
  });

  it("shrinks an area that leaves the geofence", () => {
    const r = run({
      pattern: "parallel_track",
      area: [
        { lat: 47.3982, lon: 8.545 },
        { lat: 47.3982, lon: 8.546 },
        { lat: 47.3992, lon: 8.546 },
        { lat: 47.3992, lon: 8.545 },
      ],
      track_spacing_m: 30,
      heading_deg: 90,
    });
    expect(r.validation.violations).toEqual([]);
  });

  it("returns what it cannot fix, never claiming ok", () => {
    const r = run({
      pattern: "expanding_square",
      datum: { lat: 47.3972, lon: 8.547 },
      track_spacing_m: 10,
      legs: 4,
    });
    expect(r.validation.ok).toBe(false);
    expect(compileSpec(r.spec, north, site).validation).toEqual(r.validation);
  });
});
