import type { Vec3 } from "./route";

export type View = {
  position: Vec3;
  target: Vec3;
  near: number;
  far: number;
};

/** Opening view: from the south and above, framing the xyz triples. */
export function viewFor(positions: Float32Array): View {
  const min = [Infinity, Infinity, Infinity];
  const max = [-Infinity, -Infinity, -Infinity];
  for (const [i, v] of positions.entries()) {
    const k = i % 3;
    min[k] = Math.min(min[k] as number, v);
    max[k] = Math.max(max[k] as number, v);
  }
  const empty = positions.length < 3;
  const target = [0, 1, 2].map((k) =>
    empty ? 0 : ((min[k] as number) + (max[k] as number)) / 2,
  ) as Vec3;
  const radius = empty
    ? 100
    : Math.max(
        Math.hypot(
          ...[0, 1, 2].map((k) => (max[k] as number) - (min[k] ?? 0)),
        ) / 2,
        50,
      );
  return {
    position: [target[0], target[1] - 1.4 * radius, target[2] + radius],
    target,
    near: Math.max(radius / 1000, 0.5),
    far: radius * 20,
  };
}

/** Vertical field of view, widened on portrait canvases so the sides stay in. */
export const fovFor = (aspect: number): number =>
  (360 / Math.PI) *
  Math.atan(Math.tan((25 * Math.PI) / 180) / Math.min(aspect, 1));
