// Scene frame (ENU metres, Z up, as engine `geo::Enu`) and grid surfaces.
// z is metres above the ground at home, the datum of waypoint and replay alt_m.
import type { Terrain } from "../schema/engine";
import type { LatLon } from "../schema/geo";

export type Grid = Extract<Terrain, { kind: "grid" }>;
export type Bounds = {
  south: number;
  west: number;
  north: number;
  east: number;
};
export type MeshData = {
  positions: Float32Array;
  indices: Uint32Array;
  uvs?: Float32Array;
};
export type Frame = {
  ground0: number;
  xy: (p: LatLon) => [number, number];
};

export const MAX_TERRAIN_VERTICES = 65_000;
const M_PER_DEG = (6_371_008.8 * Math.PI) / 180;
const DRAPE_LIFT_M = 0.5;
const CANOPY_MIN_M = 0.5;

/** Ground elevation (AMSL), bilinear and clamped: engine `Terrain::elevation`. */
export function elevationAt(t: Terrain, p: LatLon): number {
  if (t.kind === "flat") return t.elev_m;
  const clamp = (v: number, n: number) => Math.min(Math.max(v, 0), n - 1);
  const fr = clamp((p.lat - t.lat0) / t.dlat, t.rows);
  const fc = clamp((p.lon - t.lon0) / t.dlon, t.cols);
  const r0 = Math.floor(fr);
  const c0 = Math.floor(fc);
  const r1 = Math.min(r0 + 1, t.rows - 1);
  const c1 = Math.min(c0 + 1, t.cols - 1);
  const h = (r: number, c: number) => t.heights_m[r * t.cols + c] ?? 0;
  const south = h(r0, c0) * (1 - (fc - c0)) + h(r0, c1) * (fc - c0);
  const north = h(r1, c0) * (1 - (fc - c0)) + h(r1, c1) * (fc - c0);
  return south * (1 - (fr - r0)) + north * (fr - r0);
}

export function makeFrame(home: LatLon, terrain: Terrain): Frame {
  const mPerLon = M_PER_DEG * Math.cos((home.lat * Math.PI) / 180);
  return {
    ground0: elevationAt(terrain, home),
    xy: (p) => [(p.lon - home.lon) * mPerLon, (p.lat - home.lat) * M_PER_DEG],
  };
}

export const flatGrid = (b: Bounds, elev_m: number): Grid => ({
  kind: "grid",
  lat0: b.south,
  lon0: b.west,
  dlat: b.north - b.south,
  dlon: b.east - b.west,
  rows: 2,
  cols: 2,
  heights_m: [elev_m, elev_m, elev_m, elev_m],
});

// Every `step`-th node, always keeping the last one.
function axis(origin: number, d: number, n: number, step: number): number[] {
  const out: number[] = [];
  for (let i = 0; i < n - 1; i += step) out.push(origin + i * d);
  out.push(origin + (n - 1) * d);
  return out;
}

function axes(g: Grid): { lats: number[]; lons: number[] } {
  const size = (step: number) =>
    (Math.ceil((g.rows - 1) / step) + 1) * (Math.ceil((g.cols - 1) / step) + 1);
  let step = 1;
  while (size(step) > MAX_TERRAIN_VERTICES) step++;
  return {
    lats: axis(g.lat0, g.dlat, g.rows, step),
    lons: axis(g.lon0, g.dlon, g.cols, step),
  };
}

// Rows run south to north, so these triangles are counter-clockwise from above.
function gridMesh(
  lats: readonly number[],
  lons: readonly number[],
  frame: Frame,
  z: (p: LatLon) => number,
): MeshData {
  const cols = lons.length;
  const positions = new Float32Array(lats.length * cols * 3);
  const indices = new Uint32Array((lats.length - 1) * (cols - 1) * 6);
  let v = 0;
  let i = 0;
  for (const [r, lat] of lats.entries()) {
    for (const [c, lon] of lons.entries()) {
      positions.set([...frame.xy({ lat, lon }), z({ lat, lon })], v);
      v += 3;
      if (r === lats.length - 1 || c === cols - 1) continue;
      const a = r * cols + c;
      indices.set([a, a + 1, a + cols + 1, a, a + cols + 1, a + cols], i);
      i += 6;
    }
  }
  return { positions, indices };
}

export function buildTerrainMesh(grid: Grid, frame: Frame): MeshData {
  const { lats, lons } = axes(grid);
  return gridMesh(
    lats,
    lons,
    frame,
    (p) => elevationAt(grid, p) - frame.ground0,
  );
}

/** The part of the terrain under a raster, UVs 0..1 over the raster bounds. */
export function buildDrape(
  grid: Grid,
  frame: Frame,
  bounds: Bounds,
): MeshData | null {
  const { lats, lons } = axes(grid);
  const clip = (nodes: number[], lo: number, hi: number): number[] => {
    const from = Math.max(lo, nodes[0] ?? lo);
    const to = Math.min(hi, nodes.at(-1) ?? hi);
    return from < to
      ? [from, ...nodes.filter((n) => n > from && n < to), to]
      : [];
  };
  const rows = clip(lats, bounds.south, bounds.north);
  const cols = clip(lons, bounds.west, bounds.east);
  if (rows.length === 0 || cols.length === 0) return null;
  const uvs = new Float32Array(rows.length * cols.length * 2);
  let k = 0;
  for (const lat of rows) {
    for (const lon of cols) {
      uvs[k++] = (lon - bounds.west) / (bounds.east - bounds.west);
      uvs[k++] = (lat - bounds.south) / (bounds.north - bounds.south);
    }
  }
  const mesh = gridMesh(
    rows,
    cols,
    frame,
    (p) => elevationAt(grid, p) - frame.ground0 + DRAPE_LIFT_M,
  );
  return { ...mesh, uvs };
}

/** Canopy top surface; triangles lying on the ground are dropped. */
export function buildCanopy(
  surface: Grid,
  ground: Terrain,
  frame: Frame,
): MeshData {
  const { lats, lons } = axes(surface);
  const above: boolean[] = [];
  const mesh = gridMesh(lats, lons, frame, (p) => {
    const top = elevationAt(surface, p);
    above.push(top - elevationAt(ground, p) >= CANOPY_MIN_M);
    return top - frame.ground0;
  });
  const kept: number[] = [];
  for (let i = 0; i < mesh.indices.length; i += 3) {
    const tri = [...mesh.indices.subarray(i, i + 3)];
    if (tri.some((v) => above[v])) kept.push(...tri);
  }
  return { positions: mesh.positions, indices: new Uint32Array(kept) };
}
