// MissionSpec -> route -> verdict, for whichever engine is passed in.
import type { Engine } from "../engine";
import { Mission } from "../schema/mission";
import type { CompiledMission, EngineWaypoint } from "../schema/mission-v2";
import type { Scenario } from "../schema/scenario";
import type { MissionSpec } from "../schema/spec";
import type { ValidationResult } from "../schema/validation";
import type { LoadedSite } from "../sites";
import { MIN_CLEARANCE_M, validateRoute } from "../validator/validate-core";

/** The engine refused the spec. The message is the engine's own. */
export class CompileError extends Error {
  constructor(cause: unknown) {
    super(
      `The mission spec does not compile: ${cause instanceof Error ? cause.message : cause}`,
      { cause },
    );
    this.name = "CompileError";
  }
}

const toWaypoints = (list: EngineWaypoint[]) =>
  list.map((w) => ({
    id: w.id,
    lat: w.lat,
    lon: w.lon,
    alt_m: w.alt_rel_home_m,
    action: w.action,
    hold_s: w.hold_s ?? 0,
  }));

export interface Compiled {
  compiled: CompiledMission;
  /** Absent when the route does not fit the MVP contract (split, or too long). */
  mission?: Mission;
  validation: ValidationResult;
}

export function compileSpecWith(
  engine: Engine,
  spec: MissionSpec,
  scenario: Scenario,
  site: LoadedSite | null,
): Compiled {
  const { home, constraints: c } = scenario;
  let compiled: CompiledMission;
  try {
    compiled = engine.compile({
      spec,
      home,
      terrain: site?.terrain ?? { kind: "flat", elev_m: 0 },
      max_waypoints: 999,
      limits: {
        min_agl_m: site?.site.agl_band_m[0] ?? c.min_alt_m,
        max_agl_m: site?.site.agl_band_m[1] ?? c.ceiling_m,
        ceiling_m: c.ceiling_m,
        max_leg_m: c.max_leg_m,
        battery: {
          battery_wh: c.battery_wh,
          cruise_power_w: c.cruise_power_w,
          reserve_pct: c.reserve_pct,
        },
      },
      // the fence the verdict below checks, and the AGL band of the limits
      envelope_site: {
        geofence: c.geofence,
        no_fly: c.no_fly,
        agl_band_m: [
          site?.site.agl_band_m[0] ?? c.min_alt_m,
          Math.min(site?.site.agl_band_m[1] ?? c.ceiling_m, 500),
        ],
      },
      ...(site && {
        buildings: site.buildings,
        surface: site.surface,
        min_clearance_m: MIN_CLEARANCE_M,
      }),
    });
  } catch (cause) {
    throw new CompileError(cause);
  }

  // Each flight starts and ends at home, so each is validated on its own.
  const flights = compiled.flights?.map((f) =>
    compiled.waypoints.slice(f.first, f.first + f.count),
  ) ?? [compiled.waypoints];
  const results = flights.map((f) =>
    validateRoute(
      engine,
      {
        mission_id: "compiled",
        speed_mps: spec.speed_mps,
        notes: [],
        waypoints: toWaypoints(f),
      },
      scenario,
      site,
    ),
  );
  const sum = (k: "route_m" | "flight_s" | "energy_wh") =>
    results.reduce((a, r) => a + r.stats[k], 0);
  // `warnings` are advice; `breaches` block Approve and Export.
  const violations = [
    ...results.flatMap((r, i) =>
      r.violations.map((v) =>
        results.length === 1
          ? v
          : { ...v, detail: `flight ${i + 1}: ${v.detail}` },
      ),
    ),
    ...(compiled.breaches ?? []),
  ];
  const mission = Mission.safeParse({
    mission_id: `${scenario.id}-${compiled.pattern}`,
    speed_mps: spec.speed_mps,
    notes: [],
    waypoints: toWaypoints(compiled.waypoints),
  });
  return {
    compiled,
    mission: mission.success && flights.length === 1 ? mission.data : undefined,
    validation: {
      ok: violations.length === 0,
      violations,
      stats: {
        route_m: sum("route_m"),
        flight_s: sum("flight_s"),
        energy_wh: sum("energy_wh"),
        reserve_left_pct: Math.min(
          ...results.map((r) => r.stats.reserve_left_pct),
        ),
      },
    },
  };
}
