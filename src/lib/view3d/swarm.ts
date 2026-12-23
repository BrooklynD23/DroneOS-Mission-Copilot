// One ribbon per drone for the 3D view, each with a text label so drones are
// told apart without colour.
import {
  BufferAttribute,
  BufferGeometry,
  DoubleSide,
  Group,
  Mesh,
  MeshBasicMaterial,
  type Object3D,
} from "three";
import type { LatLon } from "../schema/geo";
import type { Vec3 } from "./route";
import type { Frame } from "./terrain-mesh";

export type Track = {
  id: string;
  track: readonly (LatLon & { alt_m: number; flying: boolean })[];
};

export type Ribbon = {
  id: string;
  label: string;
  color: string;
  positions: Float32Array;
  indices: Uint32Array;
  labelAt: Vec3;
};

const HALF_M = 1;
const COLORS = ["#7d88ff", "#5fd3c6", "#ffb454", "#7ed957"];

export function swarmRibbons(tracks: readonly Track[], frame: Frame): Ribbon[] {
  return tracks.flatMap(({ id, track }, i) => {
    const positions: number[] = [];
    const indices: number[] = [];
    const path: Vec3[] = [];
    for (let k = 1; k < track.length; k++) {
      const from = track[k - 1] as Track["track"][number];
      const to = track[k] as Track["track"][number];
      const [ax, ay] = frame.xy(from);
      const [bx, by] = frame.xy(to);
      const len = Math.hypot(bx - ax, by - ay);
      // Ground time and hovering draw nothing.
      if (!to.flying || len < 0.01) continue;
      const nx = (-(by - ay) / len) * HALF_M;
      const ny = ((bx - ax) / len) * HALF_M;
      const v = positions.length / 3;
      positions.push(ax - nx, ay - ny, from.alt_m, bx - nx, by - ny, to.alt_m);
      positions.push(bx + nx, by + ny, to.alt_m, ax + nx, ay + ny, from.alt_m);
      indices.push(v, v + 1, v + 2, v, v + 2, v + 3);
      path.push([bx, by, to.alt_m]);
    }
    // Labelled at the point farthest from the start, where tracks differ most.
    const start = frame.xy(track[0] as Track["track"][number]);
    const far = (p: Vec3) => Math.hypot(p[0] - start[0], p[1] - start[1]);
    const [first, ...rest] = path;
    if (!first) return [];
    const mid = rest.reduce((a, b) => (far(b) > far(a) ? b : a), first);
    return [
      {
        id,
        label: `${id} track`,
        color: COLORS[i % COLORS.length] as string,
        positions: new Float32Array(positions),
        indices: new Uint32Array(indices),
        labelAt: [mid[0], mid[1], mid[2] + 6] as Vec3,
      },
    ];
  });
}

export function ribbonObjects(
  ribbons: readonly Ribbon[],
  makeLabel?: (text: string, color: string) => Object3D | null,
): Group {
  const group = new Group();
  for (const r of ribbons) {
    const geometry = new BufferGeometry();
    geometry.setAttribute("position", new BufferAttribute(r.positions, 3));
    geometry.setIndex(new BufferAttribute(r.indices, 1));
    const mesh = new Mesh(
      geometry,
      new MeshBasicMaterial({ color: r.color, side: DoubleSide }),
    );
    mesh.name = `track:${r.id}`;
    group.add(mesh);
    const label = makeLabel?.(r.label, r.color);
    if (label) {
      label.position.set(...r.labelAt);
      group.add(label);
    }
  }
  return group;
}
