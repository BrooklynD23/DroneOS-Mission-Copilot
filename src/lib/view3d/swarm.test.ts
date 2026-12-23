import { Object3D } from "three";
import { describe, expect, it } from "vitest";
import { ribbonObjects, swarmRibbons } from "./swarm";
import { flatGrid, makeFrame } from "./terrain-mesh";

const home = { lat: 47, lon: 8 };
const frame = makeFrame(
  home,
  flatGrid({ south: 46.99, west: 7.99, north: 47.01, east: 8.01 }, 0),
);
const point = (t_s: number, lat: number, flying: boolean) => ({
  t_s,
  lat,
  lon: 8,
  alt_m: 30,
  flying,
});

describe("swarm ribbons", () => {
  const ribbons = swarmRibbons(
    [
      {
        id: "d1",
        track: [
          point(0, 47, false),
          point(1, 47, true),
          point(2, 47.001, true),
        ],
      },
      { id: "d2", track: [point(0, 47, false)] },
    ],
    frame,
  );

  it("builds one labelled ribbon per drone that flew", () => {
    expect(ribbons.map((r) => r.id)).toEqual(["d1"]);
    expect(ribbons[0]?.label).toBe("d1 track");
    // one moving segment: a quad
    expect(ribbons[0]?.positions).toHaveLength(12);
    expect(ribbons[0]?.indices).toHaveLength(6);
    expect(ribbons[0]?.labelAt[2]).toBeCloseTo(36);
  });

  it("turns ribbons into named meshes with text labels", () => {
    const texts: string[] = [];
    const group = ribbonObjects(ribbons, (text) => {
      texts.push(text);
      return new Object3D();
    });
    expect(group.getObjectByName("track:d1")).toBeDefined();
    expect(texts).toEqual(["d1 track"]);
  });
});
