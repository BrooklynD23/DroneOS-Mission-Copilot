// Footprints extruded from base_m to base_m + height_m: walls and a flat roof.
import { ShapeUtils, Vector2 } from "three";
import type { Building } from "../schema/engine";
import type { Frame, MeshData } from "./terrain-mesh";

export function buildBuildings(
  buildings: readonly Building[],
  frame: Frame,
): MeshData {
  const positions: number[] = [];
  const indices: number[] = [];
  for (const b of buildings) {
    const ring = b.footprint.map((p) => new Vector2(...frame.xy(p)));
    // Counter-clockwise, so walls and roof face outwards.
    if (ShapeUtils.isClockWise(ring)) ring.reverse();
    const z0 = b.base_m - frame.ground0;
    const z1 = z0 + b.height_m;
    for (const [i, a] of ring.entries()) {
      const c = ring[(i + 1) % ring.length] ?? a;
      const v = positions.length / 3;
      positions.push(a.x, a.y, z0, c.x, c.y, z0, c.x, c.y, z1, a.x, a.y, z1);
      indices.push(v, v + 1, v + 2, v, v + 2, v + 3);
    }
    const roof = positions.length / 3;
    for (const p of ring) positions.push(p.x, p.y, z1);
    for (const tri of ShapeUtils.triangulateShape(ring, [])) {
      indices.push(...tri.map((i) => roof + i));
    }
  }
  return {
    positions: new Float32Array(positions),
    indices: new Uint32Array(indices),
  };
}
