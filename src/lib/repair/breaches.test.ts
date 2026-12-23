// A route that comes too close to a structure the operator drew must block
// Approve and Export, in the server verdict and in the worker's.
import { describe, expect, it } from "vitest";
import * as wasm from "../engine/pkg/droneos_engine_wasm";
import { handleRequest } from "../engine/worker-handler";
import { exportBlocker, initialFlow, reduce } from "../flow";
import { getScenario } from "../scenarios";
import { MissionSpec } from "../schema/spec";
import { type Compiled, compileSpec } from "./compile";

const scenario = getScenario("north-roof");
if (!scenario) throw new Error("no north-roof scenario");

const camera = {
  sensor_w_mm: 13.2,
  sensor_h_mm: 8.8,
  focal_mm: 8.8,
  image_w_px: 5472,
  image_h_px: 3648,
};
const facade = (standoff_m: number) =>
  MissionSpec.parse({
    pattern: "facade_scan",
    speed_mps: 2,
    altitude: { mode: "agl", value_m: 15 },
    face: [
      { lat: 47.3981, lon: 8.5455 },
      { lat: 47.3981, lon: 8.5457 },
    ],
    base_m: 6,
    top_m: 12,
    standoff_m,
    vertical_overlap: 0.2,
    horizontal_overlap: 0.2,
    camera,
  });
const structure = MissionSpec.parse({
  pattern: "structure_scan",
  speed_mps: 3,
  altitude: { mode: "agl", value_m: 15 },
  footprint: [
    { lat: 47.3981, lon: 8.5454 },
    { lat: 47.3981, lon: 8.5458 },
    { lat: 47.3983, lon: 8.5458 },
    { lat: 47.3983, lon: 8.5454 },
  ],
  standoff_m: 3,
  layer_step_m: 8,
  top_m: 15,
});

const codes = (out: Compiled) =>
  new Set(out.validation.violations.map((v) => v.code));

const review = (out: Compiled) =>
  reduce(reduce(initialFlow("north-roof"), { type: "PLAN_START" }), {
    type: "PLAN_OK",
    ...out,
    source: "spec",
  });

describe("clearance breaches block the verdict", () => {
  it.each([
    ["facade_scan", facade(3)],
    ["structure_scan", structure],
  ])("%s too close to the drawn structure", (_, spec) => {
    const out = compileSpec(spec, scenario, null);
    expect(codes(out)).toContain("obstacle_clearance");
    expect(out.validation.ok).toBe(false);
    const s = review(out);
    expect(reduce(s, { type: "APPROVE" }).phase).toBe("review");
    expect(exportBlocker(s)).toMatch(/violation/);
  });

  it("gives the same verdict in the worker", () => {
    const spec = facade(3);
    const res = handleRequest(wasm, {
      id: 1,
      op: "spec",
      input: { spec, scenario, site: null },
    });
    if (!res.ok) throw new Error(res.error);
    expect((res.result as Compiled).validation).toEqual(
      compileSpec(spec, scenario, null).validation,
    );
  });

  it("does not block on warnings that are not clearance breaches", () => {
    const out = compileSpec(facade(8), scenario, null);
    expect(out.compiled.warnings.length).toBeGreaterThan(0);
    expect(codes(out)).not.toContain("obstacle_clearance");
  });
});
