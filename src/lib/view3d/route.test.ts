import { describe, expect, it } from "vitest";
import type { TelemetrySample } from "../schema/replay";
import type { Violation } from "../schema/validation";
import { HOME, RAMP } from "./fixtures.test-util";
import { buildOutline, buildRoute, dronePoses } from "./route";
import { makeFrame } from "./terrain-mesh";
import { TOKENS } from "./tokens";

const frame = makeFrame(HOME, RAMP);
const wp = (id: string, lat: number, lon: number) => ({
  id,
  lat,
  lon,
  alt_m: 30,
});
const waypoints = [
  wp("w1", 47, 8),
  wp("w2", 47, 8.001),
  wp("w3", 47.001, 8.001),
];
const violations: Violation[] = [
  { code: "no_fly", leg: 2, detail: "x" },
  { code: "ceiling", waypoint_id: "w1", detail: "y" },
  { code: "battery", detail: "z" },
];

describe("buildRoute", () => {
  const r = buildRoute(waypoints, violations, frame, RAMP);
  it("makes one ribbon quad per leg at waypoint altitude", () => {
    expect(r.ribbon.positions).toHaveLength(2 * 4 * 3);
    expect(r.ribbon.indices).toHaveLength(2 * 6);
    expect(r.ribbon.positions[2]).toBe(30);
  });
  it("colours the violating leg", () => {
    const colorOf = (quad: number) =>
      Array.from(r.ribbon.colors.slice(quad * 12, quad * 12 + 3));
    expect(colorOf(0)).not.toEqual(colorOf(1));
  });
  it("drops a curtain from every waypoint to the ground", () => {
    expect(r.drops).toHaveLength(waypoints.length * 6);
    for (let i = 0; i < waypoints.length; i++) {
      expect(r.drops[6 * i + 2]).toBe(30);
    }
    // w2 is one column east: ground is 10 m above home
    expect(r.drops[6 + 5]).toBeCloseTo(10);
    expect(r.curtains.indices.length).toBeGreaterThanOrEqual(2 * 6);
  });
  it("labels and colours violating markers", () => {
    expect(r.markers.map((m) => m.bad)).toEqual([true, false, true]);
    expect(r.markers.map((m) => m.label)).toEqual([
      "w1: ceiling",
      "w2",
      "w3: no_fly",
    ]);
    expect(r.markers[0]?.color).toBe(TOKENS.bad);
    expect(r.markers[1]?.color).toBe(TOKENS.waypoint);
  });
  it("handles an empty and a single-waypoint route", () => {
    expect(buildRoute([], [], frame, RAMP).ribbon.indices).toHaveLength(0);
    const one = buildRoute([waypoints[0] ?? wp("a", 47, 8)], [], frame, RAMP);
    expect(one.markers).toHaveLength(1);
    expect(one.drops).toHaveLength(6);
  });
});

describe("buildOutline", () => {
  it("closes the ring and follows the ground", () => {
    const ring = [
      { lat: 47, lon: 8 },
      { lat: 47, lon: 8.001 },
      { lat: 47.001, lon: 8 },
    ];
    const p = buildOutline(ring, frame, RAMP, 1000);
    expect(p).toHaveLength(3 * 6);
    expect(buildOutline(ring, frame, RAMP, 10).length).toBeGreaterThan(
      p.length,
    );
  });
});

describe("dronePoses", () => {
  const sample = (t_s: number, lon: number): TelemetrySample => ({
    t_s,
    ts: "2026-01-01T00:00:00.000Z",
    lat: 47,
    lon,
    alt_m: 20,
    battery_pct: 90,
    mode: "MISSION",
  });
  const samples = [sample(0, 8), sample(10, 8.001)];
  it("interpolates N drones at t with a heading", () => {
    const poses = dronePoses(
      [
        { id: "a", samples },
        { id: "b", samples: [sample(0, 8)] },
        { id: "c", samples: [] },
      ],
      5,
      frame,
    );
    expect(poses.map((p) => p.id)).toEqual(["a", "b"]);
    expect(poses[0]?.position[0]).toBeCloseTo(
      frame.xy(samples[1] ?? HOME)[0] / 2,
    );
    expect(poses[0]?.position[2]).toBe(20);
    expect(poses[0]?.heading).toBeCloseTo(0); // east, radians from +x
  });
});

describe("buildRoute, way home", () => {
  const home = { lat: 47, lon: 8 };
  const far = [wp("w1", 47, 8.01)];
  const failing = { home, failing: true, label: "✗ Way home: high" };
  const build = (wayHome?: typeof failing) =>
    buildRoute(far, [], frame, RAMP, wayHome);

  it("is absent unless asked", () => {
    expect(build().wayHome).toBeUndefined();
  });

  it("goes from the last waypoint down to home, in dashes when failing", () => {
    const leg = build(failing).wayHome;
    if (!leg) throw new Error("no leg");
    const z = Array.from(leg.ribbon.positions).filter((_, i) => i % 3 === 2);
    expect(Math.max(...z)).toBeCloseTo(30);
    expect(Math.min(...z)).toBeGreaterThanOrEqual(0);
    // several separate quads: a dash, not colour alone
    expect(leg.ribbon.indices.length / 6).toBeGreaterThan(2);
    expect(leg.label).toBe(failing.label);
    expect(leg.color).toBe(TOKENS.bad);
  });

  it("drops height lines to the ground and labels the highest point", () => {
    // The leg falls faster than this ground is high near home.
    const leg = build(failing).wayHome;
    if (!leg) throw new Error("no leg");
    expect(leg.sticks.length % 6).toBe(0);
    expect(leg.sticks.length).toBeGreaterThan(0);
    for (let i = 0; i < leg.sticks.length; i += 6) {
      expect(leg.sticks[i + 2]).toBeGreaterThan(leg.sticks[i + 5] as number);
    }
    expect(leg.labelAt[2]).toBeGreaterThan(0);
  });

  it("is one solid ribbon in the route colour once it passes", () => {
    const leg = build({ ...failing, failing: false }).wayHome;
    expect(leg?.ribbon.indices).toHaveLength(6);
    expect(leg?.color).toBe(TOKENS.route);
  });
});
