// Per-face coverage of a `viewpoint_3d` route (engine meta `face_{i}_pct`).
// Percentages are rounded down, so a face is never shown as better than it is.
import { Color } from "three";
import type { Mesh } from "../schema/engine";

// `from` is exclusive for the second step: anything above 0 counts as seen.
export const RAMP = [
  { color: "#ff6b57", label: "not covered" },
  { color: "#ffb454", label: "under 50 %" },
  { color: "#e8e36b", label: "50 to under 90 %" },
  { color: "#3fbf7f", label: "90 to 100 %" },
] as const;

export const rampFor = (pct: number) =>
  RAMP[pct <= 0 ? 0 : pct < 50 ? 1 : pct < 90 ? 2 : 3];

export type CoverageView = {
  totalPct: number;
  faces: { pct: number; color: string; label: string }[];
  legend: { color: string; label: string; count: number }[];
};

/** Null (show nothing) unless the route is `viewpoint_3d` with face data. */
export function coverageView(
  pattern: string | undefined,
  meta: Readonly<Record<string, number>> = {},
): CoverageView | null {
  const count = meta.faces;
  if (pattern !== "viewpoint_3d" || !count) return null;
  const faces = Array.from({ length: count }, (_, i) => {
    const pct = meta[`face_${i}_pct`] ?? 0;
    const shown = pct > 0 && pct < 1 ? "under 1" : Math.floor(pct);
    return {
      pct,
      color: rampFor(pct).color,
      label: `face ${i + 1}: ${shown} % ${pct > 0 ? "covered" : "(not covered)"}`,
    };
  });
  return {
    totalPct: Math.floor(meta.coverage_pct ?? 0),
    faces,
    legend: RAMP.map((r) => ({
      ...r,
      count: faces.filter((f) => f.color === r.color).length,
    })),
  };
}

/** Unshared vertices, so each triangle takes its face's colour. */
export function coverageColors(
  mesh: {
    vertices: Readonly<Mesh["vertices"]> | readonly (readonly number[])[];
    triangles: readonly (readonly number[])[];
  },
  pcts: readonly number[],
): { positions: Float32Array; colors: Float32Array } {
  if (mesh.triangles.length !== pcts.length)
    throw new Error(
      `mesh has ${mesh.triangles.length} faces, coverage has ${pcts.length}`,
    );
  const positions: number[] = [];
  const colors: number[] = [];
  mesh.triangles.forEach((triangle, i) => {
    const c = new Color(rampFor(pcts[i] as number).color);
    for (const v of triangle) {
      positions.push(...(mesh.vertices[v] as readonly number[]));
      colors.push(c.r, c.g, c.b);
    }
  });
  return {
    positions: new Float32Array(positions),
    colors: new Float32Array(colors),
  };
}
