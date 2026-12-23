// Deterministic repair of a spec: change its parameters, then recompile.
// ponytail: shrinks the whole shape, not just the violating cell, and never
// moves it; cut the offending cell when users lose too much coverage.
import type { LatLon } from "../schema/geo";
import type { Scenario } from "../schema/scenario";
import { MissionSpec } from "../schema/spec";
import type { ValidationResult } from "../schema/validation";
import type { LoadedSite } from "../sites";
import { type Compiled, compileSpec } from "./compile";

const PASSES = 8;
const SHRINK = 0.8;
const CLIMB_M = 5;

type Json = Record<string, unknown>;

const scale = (ring: LatLon[]) => {
  const mean = (k: "lat" | "lon") =>
    ring.reduce((a, p) => a + p[k], 0) / ring.length;
  const [lat, lon] = [mean("lat"), mean("lon")];
  return ring.map((p) => ({
    lat: lat + (p.lat - lat) * SHRINK,
    lon: lon + (p.lon - lon) * SHRINK,
  }));
};

function edit(
  spec: Json,
  { violations }: ValidationResult,
  scenario: Scenario,
): Json {
  const { ceiling_m, min_alt_m } = scenario.constraints;
  const has = (...codes: string[]) =>
    violations.some((v) => codes.includes(v.code));
  const next: Json = { ...spec };
  const altitude = spec.altitude as { value_m?: number; gsd_cm?: number };

  let target: ((h: number) => number) | undefined;
  if (has("ceiling", "agl_ceiling"))
    target = (h) => Math.min(h * SHRINK, ceiling_m);
  else if (has("min_alt")) target = (h) => Math.max(h, min_alt_m);
  else if (has("terrain_clearance", "obstacle_clearance", "surface_clearance"))
    target = (h) => Math.min(h + CLIMB_M, ceiling_m);
  if (target) {
    if (altitude.value_m !== undefined)
      next.altitude = { ...altitude, value_m: target(altitude.value_m) };
    else if (has("ceiling", "agl_ceiling"))
      next.altitude = { gsd_cm: (altitude.gsd_cm as number) * SHRINK };
    if (typeof spec.height_above_line_m === "number")
      next.height_above_line_m = target(spec.height_above_line_m);
  }

  if (has("geofence", "no_fly", "battery", "max_waypoints", "max_leg")) {
    for (const k of ["area", "field"])
      if (spec[k]) next[k] = scale(spec[k] as LatLon[]);
    if (typeof spec.radius_m === "number")
      next.radius_m = spec.radius_m * SHRINK;
    for (const k of ["pois", "line", "route"])
      if (spec[k]) next[k] = (spec[k] as unknown[]).slice(0, -1);
  }
  return next;
}

/** The best spec found and its verdict, which may still have violations. */
export function fixSpec(
  spec: MissionSpec,
  scenario: Scenario,
  site: LoadedSite | null,
): { spec: MissionSpec; validation: ValidationResult } {
  let best = spec;
  let result: Compiled = compileSpec(best, scenario, site);
  for (let pass = 0; pass < PASSES && !result.validation.ok; pass++) {
    const next = MissionSpec.safeParse(
      edit(best as Json, result.validation, scenario),
    );
    if (!next.success) break;
    try {
      result = compileSpec(next.data, scenario, site);
    } catch {
      break; // shrunk past what the compiler accepts
    }
    best = next.data;
  }
  return { spec: best, validation: result.validation };
}
