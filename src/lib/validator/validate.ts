// A thin call to the engine; the rules live in engine/crates/droneos-engine.
// Server and scripts only: the browser gets its verdicts from /api/plan.
import * as engine from "../engine/server";
import type { Mission } from "../schema/mission";
import type { Scenario } from "../schema/scenario";
import type { ValidationResult } from "../schema/validation";
import type { LoadedSite } from "../sites";

/** Distance a route must keep from buildings and the surface (engine default). */
export const MIN_CLEARANCE_M = 5;

/**
 * With a site pack, its terrain, AGL band, buildings and surface are checked
 * on top of the scenario's constraints.
 */
export function validate(
  mission: Parameters<typeof engine.validate>[0]["mission"],
  scenario: Scenario,
  site?: LoadedSite | null,
): ValidationResult {
  const { home, constraints } = scenario;
  const result = engine.validate({
    mission,
    site: { home, constraints },
    ...(site && {
      terrain: site.terrain,
      agl: {
        min_agl_m: site.site.agl_band_m[0],
        max_agl_m: site.site.agl_band_m[1],
      },
    }),
  });
  if (!site || (site.buildings.length === 0 && !site.surface)) return result;
  const obstacles = engine.checkObstacles({
    mission: mission as Mission,
    home,
    terrain: site.terrain,
    buildings: site.buildings,
    surface: site.surface,
    min_clearance_m: MIN_CLEARANCE_M,
  });
  const violations = [
    ...result.violations,
    ...obstacles.map(({ building_id: _, ...v }) => v),
  ];
  return { ...result, ok: violations.length === 0, violations };
}
