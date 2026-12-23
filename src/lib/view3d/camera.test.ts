import { describe, expect, it } from "vitest";
import { viewFor } from "./camera";

describe("viewFor", () => {
  it("looks at the centre from the south and above, far plane beyond", () => {
    const v = viewFor(new Float32Array([-100, -50, 0, 100, 50, 20]));
    expect(v.target).toEqual([0, 0, 10]);
    expect(v.position[1]).toBeLessThan(0);
    expect(v.position[2]).toBeGreaterThan(20);
    expect(v.far).toBeGreaterThan(Math.hypot(...v.position));
    expect(v.near).toBeGreaterThan(0);
  });
  it("copes with no points", () => {
    const v = viewFor(new Float32Array());
    expect(v.target).toEqual([0, 0, 0]);
    expect(v.position.every(Number.isFinite)).toBe(true);
  });
});
