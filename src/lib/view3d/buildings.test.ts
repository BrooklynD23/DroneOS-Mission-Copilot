import { describe, expect, it } from "vitest";
import { buildBuildings } from "./buildings";
import { HOME, RAMP } from "./fixtures.test-util";
import { makeFrame } from "./terrain-mesh";

const square = [
  { lat: 47, lon: 8 },
  { lat: 47, lon: 8.0001 },
  { lat: 47.0001, lon: 8.0001 },
  { lat: 47.0001, lon: 8 },
];

describe("buildBuildings", () => {
  const frame = makeFrame(HOME, RAMP);
  const one = { id: "b0", footprint: square, base_m: 105, height_m: 10 };
  it("extrudes walls and a roof from base to base + height", () => {
    const m = buildBuildings([one], frame);
    // 4 walls x 4 vertices + 4 roof vertices; 4 x 2 + 2 triangles
    expect(m.positions).toHaveLength(20 * 3);
    expect(m.indices).toHaveLength(10 * 3);
    const z = Array.from(m.positions).filter((_, i) => i % 3 === 2);
    expect([Math.min(...z), Math.max(...z)]).toEqual([5, 15]);
  });
  it("offsets indices per building and handles none", () => {
    const m = buildBuildings([one, { ...one, id: "b1" }], frame);
    expect(Math.max(...m.indices)).toBe(39);
    expect(buildBuildings([], frame).indices).toHaveLength(0);
  });
});
