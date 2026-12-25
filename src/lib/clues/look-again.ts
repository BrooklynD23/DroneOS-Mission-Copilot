// "Look again": a new route of one point over the place of an alert. It is only a
// proposal: the same validator checks it and only Approve lets it be replayed.
import type { EngineValidationResult } from "../engine";
import type { ValidateInput } from "../schema/engine";
import { Mission } from "../schema/mission";
import type { Scenario } from "../schema/scenario";
import type { ValidationResult } from "../schema/validation";
import type { LoadedSite } from "../sites";
import { elevationAt } from "../view3d/terrain-mesh";
import type { Alert } from "./schema";

/** Above the ground at the place; the height the demo pictures are made for. */
export const LOOK_AGAIN_HEIGHT_M = 30;
const SPEED_MPS = 10;
const HOLD_S = 10;

export function lookAgainMission(
  alert: Alert,
  scenario: Scenario,
  terrain: LoadedSite["terrain"],
): Mission {
  const rise =
    elevationAt(terrain, alert.place) - elevationAt(terrain, scenario.home);
  return Mission.parse({
    mission_id: `look-again-${alert.id}`,
    speed_mps: SPEED_MPS,
    waypoints: [
      {
        id: "wp1",
        ...alert.place,
        // Route heights are above home.
        alt_m: Math.round((rise + LOOK_AGAIN_HEIGHT_M) * 10) / 10,
        action: "photo",
        hold_s: HOLD_S,
      },
    ],
    notes: ["One point, to look again at a possible match."],
  });
}

/** The engine's verdict, asked for with the same input as `validateRoute` sends. */
export async function checkLookAgain(
  mission: Mission,
  scenario: Scenario,
  site: LoadedSite,
  validate: (input: ValidateInput) => Promise<EngineValidationResult>,
): Promise<ValidationResult> {
  // ponytail: the worker has no obstacle call; add one before a site with
  // buildings or a surface gets demo pictures.
  if (site.buildings.length > 0 || site.surface)
    throw new Error("this site has buildings, which cannot check here");
  const [min_agl_m, max_agl_m] = site.site.agl_band_m;
  const { home, constraints } = scenario;
  // Typed as the other routes are: the engine adds the height-above-ground code.
  return (await validate({
    mission,
    site: { home, constraints },
    terrain: site.terrain,
    agl: { min_agl_m, max_agl_m },
  })) as ValidationResult;
}
