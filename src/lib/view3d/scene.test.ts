import {
  InstancedMesh,
  Mesh,
  type MeshBasicMaterial,
  Sprite,
  Texture,
} from "three";
import { describe, expect, it, vi } from "vitest";
import type { LoadedSite } from "../sites";
import { viewFor } from "./camera";
import { HOME, RAMP } from "./fixtures.test-util";
import {
  attributionLines,
  buildObjects,
  describeScene,
  disposeObjects,
  openingView,
  placeDrones,
  poseAttribute,
} from "./scene";
import { TOKENS } from "./tokens";

const geofence = [
  { lat: 47, lon: 8 },
  { lat: 47, lon: 8.002 },
  { lat: 47.002, lon: 8.002 },
];
const layer = {
  id: "topo",
  kind: "scanned_topo" as const,
  file: "display/topo.jpg",
  bounds: { south: 47, west: 8, north: 47.002, east: 8.002 },
  attribution: "USGS topo",
};
const site: LoadedSite = {
  site: {
    id: "s",
    title: "S",
    home: HOME,
    geofence,
    no_fly: [],
    ceiling_m: 120,
    agl_band_m: [5, 120],
    attribution: ["terrain source"],
    display: [layer],
  },
  terrain: RAMP,
  buildings: [{ id: "b", footprint: geofence, base_m: 100, height_m: 5 }],
  surface: { ...RAMP, heights_m: new Array(9).fill(130) },
};
const input = {
  home: HOME,
  geofence,
  noFly: [{ id: "n", name: "N", ring: geofence }],
  area: geofence,
  waypoints: [
    { id: "w1", lat: 47, lon: 8, alt_m: 30 },
    { id: "w2", lat: 47, lon: 8.001, alt_m: 30 },
  ],
  violations: [{ code: "ceiling" as const, waypoint_id: "w1", detail: "d" }],
};

describe("describeScene", () => {
  it("builds every layer from a site pack", () => {
    const d = describeScene({ ...input, site, layerId: "topo" });
    expect(d.terrain.positions).toHaveLength(27);
    expect(d.buildings.indices.length).toBeGreaterThan(0);
    expect(d.canopy?.indices.length).toBeGreaterThan(0);
    expect(d.drape?.url).toBe("/sites/s/display/topo.jpg");
    expect(d.outlines.map((o) => o.kind)).toEqual(["fence", "nofly", "area"]);
    expect(d.route.markers).toHaveLength(2);
  });
  it("falls back to flat ground over the geofence without a pack", () => {
    const d = describeScene({ ...input, site: null });
    expect(d.terrain.positions).toHaveLength(12);
    expect(d.drape).toBeNull();
    expect(d.canopy).toBeNull();
    expect(d.buildings.indices).toHaveLength(0);
  });
});

describe("attributionLines", () => {
  it("adds the shown layer's line", () => {
    expect(attributionLines(site, "topo")).toEqual([
      "terrain source",
      "USGS topo",
    ]);
    expect(attributionLines(site)).toEqual(["terrain source"]);
    expect(attributionLines(null)).toEqual([]);
  });
});

describe("buildObjects", () => {
  it("creates named objects, labels bad markers, and disposes", () => {
    const makeLabel = vi.fn(() => new Sprite());
    const loadTexture = vi.fn(() => new Texture());
    const g = buildObjects(describeScene({ ...input, site, layerId: "topo" }), {
      makeLabel,
      loadTexture,
    });
    for (const name of ["terrain", "drape", "canopy", "buildings", "ribbon"]) {
      expect(g.getObjectByName(name)).toBeInstanceOf(Mesh);
    }
    expect(g.getObjectByName("markers")).toBeInstanceOf(InstancedMesh);
    expect(makeLabel).toHaveBeenCalledWith("w1: ceiling", expect.any(String));
    expect(loadTexture).toHaveBeenCalledWith("/sites/s/display/topo.jpg");
    const terrain = g.getObjectByName("terrain") as Mesh;
    const spy = vi.spyOn(terrain.geometry, "dispose");
    disposeObjects(g);
    expect(spy).toHaveBeenCalled();
  });
  it("dims the drape so the thin outlines stay readable on it", () => {
    const g = buildObjects(
      describeScene({ ...input, site, layerId: layer.id }),
      {
        loadTexture: () => new Texture(),
      },
    );
    const drape = g.getObjectByName("drape") as Mesh;
    expect((drape.material as MeshBasicMaterial).color.r).toBeLessThan(0.5);
  });

  it("skips empty layers", () => {
    const g = buildObjects(
      describeScene({ ...input, site: null, waypoints: [] }),
    );
    expect(g.getObjectByName("markers")).toBeUndefined();
    expect(g.getObjectByName("buildings")).toBeUndefined();
  });
});

describe("zone labels", () => {
  const two = {
    ...input,
    site: null,
    noFly: [
      { name: "Parking lot", ring: geofence },
      { name: "Crane", ring: geofence },
    ],
  };
  it("names the fence, every no-fly zone and the area at a place each", () => {
    const { zones } = describeScene(two);
    expect(zones.map((z) => z.text)).toEqual([
      "FENCE",
      "NO-FLY: Parking lot",
      "NO-FLY: Crane",
      "AREA",
    ]);
    // Fence north, area south: coincident rings must not stack their labels.
    const y = (text: string) =>
      zones.find((z) => z.text === text)?.position[1] ?? Number.NaN;
    expect(y("FENCE")).toBeGreaterThan(y("NO-FLY: Crane"));
    expect(y("AREA")).toBeLessThan(y("NO-FLY: Crane"));
  });
  it("draws them with makeLabel in the zone's colour", () => {
    const makeLabel = vi.fn(() => new Sprite());
    buildObjects(describeScene({ ...two, waypoints: [] }), { makeLabel });
    expect(makeLabel.mock.calls).toEqual([
      ["FENCE", TOKENS.fence],
      ["NO-FLY: Parking lot", TOKENS.nofly],
      ["NO-FLY: Crane", TOKENS.nofly],
      ["AREA", TOKENS.area],
    ]);
  });
});

describe("openingView", () => {
  it("frames the geofence, still reaching the far edge of the terrain", () => {
    const data = describeScene({ ...input, site });
    const view = openingView(data);
    const fence = viewFor(data.outlines[0]?.positions ?? new Float32Array());
    // Backed off, so the whole fence fits the 50 degree view.
    const distance = (p: number[], q: number[]) =>
      Math.hypot(...p.map((v, i) => v - (q[i] ?? 0)));
    expect(distance(view.position, view.target)).toBeCloseTo(
      1.4 * distance(fence.position, fence.target),
    );
    expect(view.target).toEqual(fence.target);
    expect(view.far).toBe(
      Math.max(fence.far, viewFor(data.terrain.positions).far),
    );
  });
});

describe("drones", () => {
  const pose = (id: string, x: number) => ({
    id,
    position: [x, 2, 3] as [number, number, number],
    heading: 1,
  });
  it("adds, moves and removes one mesh per drone", () => {
    const g = buildObjects(describeScene({ ...input, site: null }));
    placeDrones(g, [pose("a", 1), pose("b", 5)]);
    placeDrones(g, [pose("a", 9)]);
    expect(g.getObjectByName("drone:a")?.position.x).toBe(9);
    expect(g.getObjectByName("drone:a")?.rotation.z).toBe(1);
    expect(g.getObjectByName("drone:b")).toBeUndefined();
  });
  it("exposes positions as a string for e2e", () => {
    expect(poseAttribute([pose("a", 1.26)])).toBe("a:1.3,2.0,3.0");
  });
});

describe("large sites and the way home", () => {
  const wide = [
    { lat: 47, lon: 8 },
    { lat: 47, lon: 8.026 },
    { lat: 47.018, lon: 8.026 },
  ];
  const wayHome = { failing: true, label: "✗ Way home: high" };

  it("enlarges the drone only where the site is 2 km across", () => {
    expect(describeScene({ ...input, site: null }).droneScale).toBe(1);
    const big = describeScene({ ...input, site: null, geofence: wide });
    expect(big.droneScale).toBeGreaterThan(5);
    const g = buildObjects(big);
    placeDrones(g, [{ id: "a", position: [0, 0, 0], heading: 0 }], 7);
    expect(g.getObjectByName("drone:a")?.scale.x).toBe(7);
  });

  it("adds the way home and its label only when asked", () => {
    const makeLabel = vi.fn(() => new Sprite());
    const without = buildObjects(describeScene({ ...input, site: null }), {
      makeLabel,
    });
    expect(without.getObjectByName("way-home")).toBeUndefined();
    const g = buildObjects(describeScene({ ...input, site: null, wayHome }), {
      makeLabel,
    });
    expect(g.getObjectByName("way-home")).toBeDefined();
    expect(g.getObjectByName("way-home-heights")).toBeDefined();
    expect(makeLabel).toHaveBeenCalledWith(wayHome.label, TOKENS.bad);
  });
});
