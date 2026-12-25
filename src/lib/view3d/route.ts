// Route ribbon, AGL curtains, waypoint markers, ground outlines, drone poses.
import { Color } from "three";
import { sampleAt } from "../replay/player";
import type { Terrain } from "../schema/engine";
import type { LatLon } from "../schema/geo";
import type { Waypoint } from "../schema/mission";
import type { TelemetrySample } from "../schema/replay";
import type { Violation } from "../schema/validation";
import type { WayHome } from "../ui/way-home";
import { elevationAt, type Frame, type MeshData } from "./terrain-mesh";
import { TOKENS } from "./tokens";

export type Vec3 = [number, number, number];
export type RouteWaypoint = Pick<Waypoint, "id" | "lat" | "lon" | "alt_m">;
export type Marker = {
  id: string;
  position: Vec3;
  bad: boolean;
  color: string;
  label: string;
};
export type RouteData = {
  ribbon: MeshData & { colors: Float32Array };
  curtains: MeshData;
  /** Line segment pairs, one vertical drop per waypoint. */
  drops: Float32Array;
  markers: Marker[];
  /** The leg from the last waypoint down to home, when asked for. */
  wayHome?: HomeLeg;
};
export type HomeLeg = WayHome & {
  ribbon: MeshData;
  /** Line segment pairs: height above ground along the leg. */
  sticks: Float32Array;
  color: string;
  labelAt: Vec3;
};
export type Drone = {
  id: string;
  samples: readonly Pick<
    TelemetrySample,
    "t_s" | "lat" | "lon" | "alt_m" | "battery_pct"
  >[];
};
export type DronePose = {
  id: string;
  position: Vec3;
  /** Radians counter-clockwise from east. */
  heading: number;
};

const RIBBON_HALF_M = 1;
const CURTAIN_STEP_M = 10;
// The leg home is kilometres long on a mountain: wider than the route ribbon.
const HOME_HALF_M = 6;
const DASH_PERIOD_M = 120;
const DASH_SHARE = 0.6;
const STICK_STEP_M = 80;

const groundZ = (terrain: Terrain, frame: Frame, p: LatLon): number =>
  elevationAt(terrain, p) - frame.ground0;

const between = (a: LatLon, b: LatLon, f: number): LatLon => ({
  lat: a.lat + (b.lat - a.lat) * f,
  lon: a.lon + (b.lon - a.lon) * f,
});

const stepsFor = (frame: Frame, a: LatLon, b: LatLon, stepM: number) => {
  const [ax, ay] = frame.xy(a);
  const [bx, by] = frame.xy(b);
  return Math.max(1, Math.ceil(Math.hypot(bx - ax, by - ay) / stepM));
};

// Straight in position and altitude, as the validator checks it.
function buildHomeLeg(
  from: RouteWaypoint,
  { home, ...way }: WayHome & { home: LatLon },
  frame: Frame,
  terrain: Terrain,
): HomeLeg {
  const at = (f: number) => {
    const p = between(from, home, f);
    const z = from.alt_m * (1 - f);
    return { xy: frame.xy(p), z, ground: groundZ(terrain, frame, p) };
  };
  const [ax, ay] = frame.xy(from);
  const [bx, by] = frame.xy(home);
  const len = Math.hypot(bx - ax, by - ay) || 1;
  const nx = (-(by - ay) / len) * HOME_HALF_M;
  const ny = ((bx - ax) / len) * HOME_HALF_M;

  // Dashed when failing, so the state is not carried by colour alone.
  const dashes = way.failing ? Math.max(3, Math.round(len / DASH_PERIOD_M)) : 1;
  const share = way.failing ? DASH_SHARE : 1;
  const positions: number[] = [];
  const indices: number[] = [];
  for (let i = 0; i < dashes; i++) {
    const a = at(i / dashes);
    const b = at((i + share) / dashes);
    const v = positions.length / 3;
    positions.push(a.xy[0] - nx, a.xy[1] - ny, a.z);
    positions.push(b.xy[0] - nx, b.xy[1] - ny, b.z);
    positions.push(b.xy[0] + nx, b.xy[1] + ny, b.z);
    positions.push(a.xy[0] + nx, a.xy[1] + ny, a.z);
    indices.push(v, v + 1, v + 2, v, v + 2, v + 3);
  }

  const sticks: number[] = [];
  let labelAt: Vec3 = [ax, ay, from.alt_m];
  let highest = -Infinity;
  const n = Math.max(2, Math.ceil(len / STICK_STEP_M));
  for (let k = 1; k < n; k++) {
    const p = at(k / n);
    const clearance = p.z - p.ground;
    if (clearance <= 0) continue;
    sticks.push(p.xy[0], p.xy[1], p.z, p.xy[0], p.xy[1], p.ground);
    if (clearance > highest) {
      highest = clearance;
      labelAt = [p.xy[0], p.xy[1], p.z];
    }
  }
  return {
    ...way,
    ribbon: {
      positions: new Float32Array(positions),
      indices: new Uint32Array(indices),
    },
    sticks: new Float32Array(sticks),
    color: way.failing ? TOKENS.bad : TOKENS.route,
    labelAt,
  };
}

export function buildRoute(
  waypoints: readonly RouteWaypoint[],
  violations: readonly Violation[],
  frame: Frame,
  terrain: Terrain,
  wayHome?: WayHome & { home: LatLon },
): RouteData {
  // Leg i runs from waypoint i-1 to waypoint i, as in `Violation.leg`.
  const codes = waypoints.map((w, i) => [
    ...new Set(
      violations
        .filter((v) => v.waypoint_id === w.id || v.leg === i)
        .map((v) => v.code),
    ),
  ]);
  const markers = waypoints.map((w, i): Marker => {
    const found = codes[i] ?? [];
    return {
      id: w.id,
      position: [...frame.xy(w), w.alt_m],
      bad: found.length > 0,
      color: found.length > 0 ? TOKENS.bad : TOKENS.waypoint,
      label: found.length > 0 ? `${w.id}: ${found.join(", ")}` : w.id,
    };
  });

  const ribbon: number[] = [];
  const colors: number[] = [];
  const ribbonIdx: number[] = [];
  const curtain: number[] = [];
  const curtainIdx: number[] = [];
  const good = new Color(TOKENS.route);
  const bad = new Color(TOKENS.bad);
  for (let i = 1; i < waypoints.length; i++) {
    const from = waypoints[i - 1] as RouteWaypoint;
    const to = waypoints[i] as RouteWaypoint;
    const [ax, ay] = frame.xy(from);
    const [bx, by] = frame.xy(to);
    const len = Math.hypot(bx - ax, by - ay) || 1;
    const nx = (-(by - ay) / len) * RIBBON_HALF_M;
    const ny = ((bx - ax) / len) * RIBBON_HALF_M;
    const v = ribbon.length / 3;
    ribbon.push(ax - nx, ay - ny, from.alt_m, bx - nx, by - ny, to.alt_m);
    ribbon.push(bx + nx, by + ny, to.alt_m, ax + nx, ay + ny, from.alt_m);
    ribbonIdx.push(v, v + 1, v + 2, v, v + 2, v + 3);
    const c = violations.some((x) => x.leg === i) ? bad : good;
    for (let k = 0; k < 4; k++) colors.push(c.r, c.g, c.b);

    // The curtain's lower edge follows the ground along the leg.
    const n = stepsFor(frame, from, to, CURTAIN_STEP_M);
    for (let k = 0; k <= n; k++) {
      const p = between(from, to, k / n);
      const [x, y] = frame.xy(p);
      const top = from.alt_m + (to.alt_m - from.alt_m) * (k / n);
      const u = curtain.length / 3;
      curtain.push(x, y, top, x, y, groundZ(terrain, frame, p));
      if (k < n) curtainIdx.push(u, u + 1, u + 3, u, u + 3, u + 2);
    }
  }

  return {
    ribbon: {
      positions: new Float32Array(ribbon),
      indices: new Uint32Array(ribbonIdx),
      colors: new Float32Array(colors),
    },
    curtains: {
      positions: new Float32Array(curtain),
      indices: new Uint32Array(curtainIdx),
    },
    drops: new Float32Array(
      waypoints.flatMap((w) => {
        const [x, y] = frame.xy(w);
        return [x, y, w.alt_m, x, y, groundZ(terrain, frame, w)];
      }),
    ),
    markers,
    ...(wayHome && waypoints.length > 0
      ? {
          wayHome: buildHomeLeg(
            waypoints.at(-1) as RouteWaypoint,
            wayHome,
            frame,
            terrain,
          ),
        }
      : {}),
  };
}

/** A closed ring on the ground, as line segment pairs. */
export function buildOutline(
  ring: readonly LatLon[],
  frame: Frame,
  terrain: Terrain,
  stepM = 10,
): Float32Array {
  const out: number[] = [];
  const at = (p: LatLon) => [
    ...frame.xy(p),
    groundZ(terrain, frame, p) + 1, // above the drape
  ];
  for (const [i, a] of ring.entries()) {
    const b = ring[(i + 1) % ring.length] ?? a;
    const n = stepsFor(frame, a, b, stepM);
    for (let k = 0; k < n; k++) {
      out.push(...at(between(a, b, k / n)), ...at(between(a, b, (k + 1) / n)));
    }
  }
  return new Float32Array(out);
}

export function dronePoses(
  drones: readonly Drone[],
  t: number,
  frame: Frame,
): DronePose[] {
  return drones.flatMap(({ id, samples }) => {
    const now = sampleAt(samples, t);
    if (!now) return [];
    const position: Vec3 = [...frame.xy(now), now.alt_m];
    // Look ahead 1 s; when hovering or at the end, look back.
    let heading = 0;
    for (const [from, to] of [
      [t, t + 1],
      [t - 1, t],
    ] as const) {
      const [ax, ay] = frame.xy(sampleAt(samples, from) ?? now);
      const [bx, by] = frame.xy(sampleAt(samples, to) ?? now);
      if (Math.hypot(bx - ax, by - ay) > 0.01) {
        heading = Math.atan2(by - ay, bx - ax);
        break;
      }
    }
    return [{ id, position, heading }];
  });
}
