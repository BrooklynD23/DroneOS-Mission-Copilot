import { describe, expect, it } from "vitest";
import { HOME, RAMP } from "./fixtures.test-util";
import {
  buildCanopy,
  buildDrape,
  buildTerrainMesh,
  elevationAt,
  flatGrid,
  MAX_TERRAIN_VERTICES,
  makeFrame,
} from "./terrain-mesh";

const frame = makeFrame(HOME, RAMP);
const zs = (p: Float32Array) => Array.from(p).filter((_, i) => i % 3 === 2);

describe("frame and elevation", () => {
  it("is ENU metres, z relative to home ground", () => {
    const [x, y] = frame.xy({ lat: 47.001, lon: 8.001 });
    expect(y).toBeCloseTo(111.195, 1);
    expect(x).toBeCloseTo(111.195 * Math.cos((47 * Math.PI) / 180), 1);
    expect(frame.ground0).toBe(100);
  });
  it("is bilinear and clamped, like the engine", () => {
    expect(elevationAt(RAMP, { lat: 47.001, lon: 8.0005 })).toBeCloseTo(105);
    expect(elevationAt(RAMP, { lat: 46, lon: 7 })).toBe(100);
    expect(elevationAt({ kind: "flat", elev_m: 7 }, HOME)).toBe(7);
  });
});

describe("buildTerrainMesh", () => {
  it("has one vertex per node, two triangles per cell, right bounds", () => {
    const m = buildTerrainMesh(RAMP, frame);
    expect(m.positions).toHaveLength(9 * 3);
    expect(m.indices).toHaveLength(4 * 6);
    expect(Math.min(...zs(m.positions))).toBe(0);
    expect(Math.max(...zs(m.positions))).toBe(20);
  });
  it("faces up", () => {
    const { positions: p, indices: i } = buildTerrainMesh(RAMP, frame);
    const v = (k: number) => [p[3 * k] ?? 0, p[3 * k + 1] ?? 0] as const;
    const [a, b, c] = [v(i[0] ?? 0), v(i[1] ?? 0), v(i[2] ?? 0)];
    const cross = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
    expect(cross).toBeGreaterThan(0);
  });
  it("decimates to the cap and keeps the edges", () => {
    const big = {
      ...RAMP,
      dlat: 0.00001,
      dlon: 0.00001,
      rows: 500,
      cols: 400,
      heights_m: new Array(500 * 400).fill(100),
    };
    const m = buildTerrainMesh(big, frame);
    expect(m.positions.length / 3).toBeLessThanOrEqual(MAX_TERRAIN_VERTICES);
    const n = m.positions.length / 3;
    const [x, y] = frame.xy({ lat: 47 + 499e-5, lon: 8 + 399e-5 });
    expect(m.positions[3 * (n - 1)]).toBeCloseTo(x, 2);
    expect(m.positions[3 * (n - 1) + 1]).toBeCloseTo(y, 2);
  });
});

describe("buildDrape", () => {
  const bounds = { south: 47.0005, west: 8.0005, north: 47.0015, east: 8.0015 };
  it("maps the raster corners to the UV corners", () => {
    const m = buildDrape(RAMP, frame, bounds);
    if (!m?.uvs) throw new Error("no drape");
    const uvAt = (lat: number, lon: number) => {
      const [x, y] = frame.xy({ lat, lon });
      for (let k = 0; k < m.positions.length / 3; k++) {
        if (
          Math.abs((m.positions[3 * k] ?? 0) - x) < 0.01 &&
          Math.abs((m.positions[3 * k + 1] ?? 0) - y) < 0.01
        )
          return [m.uvs?.[2 * k], m.uvs?.[2 * k + 1]];
      }
    };
    expect(uvAt(bounds.south, bounds.west)).toEqual([0, 0]);
    expect(uvAt(bounds.south, bounds.east)).toEqual([1, 0]);
    expect(uvAt(bounds.north, bounds.west)).toEqual([0, 1]);
    expect(uvAt(bounds.north, bounds.east)).toEqual([1, 1]);
  });
  it("is clipped to the terrain and null without overlap", () => {
    const wide = { south: 46, west: 7, north: 48, east: 9 };
    const m = buildDrape(RAMP, frame, wide);
    expect(m?.positions).toHaveLength(9 * 3);
    expect(Math.min(...(m?.uvs ?? []))).toBeGreaterThan(0.4);
    expect(
      buildDrape(RAMP, frame, { south: 1, west: 1, north: 2, east: 2 }),
    ).toBeNull();
  });
});

describe("buildCanopy and flatGrid", () => {
  it("keeps only triangles that stand above the ground", () => {
    expect(buildCanopy(RAMP, RAMP, frame).indices).toHaveLength(0);
    const surface = {
      ...RAMP,
      heights_m: [130, 110, 120, 100, 110, 120, 100, 110, 120],
    };
    const n = buildCanopy(surface, RAMP, frame).indices.length;
    expect(n).toBeGreaterThan(0);
    expect(n).toBeLessThan(24);
  });
  it("makes a 2x2 grid over bounds", () => {
    const g = flatGrid({ south: 1, west: 2, north: 3, east: 5 }, 4);
    expect(g).toMatchObject({ rows: 2, cols: 2, dlat: 2, dlon: 3 });
    expect(elevationAt(g, { lat: 2, lon: 3 })).toBe(4);
  });
});
