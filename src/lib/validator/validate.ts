// A thin call to the engine; the rules live in engine/crates/droneos-engine.
// Server and scripts only: the browser runs validate-core in its worker.
import * as engine from "../engine/server";
import type { Mission } from "../schema/mission";
import type { Scenario } from "../schema/scenario";
import type { ValidationResult } from "../schema/validation";
import type { LoadedSite } from "../sites";
import { validateRoute } from "./validate-core";

export { MIN_CLEARANCE_M } from "./validate-core";

export const validate = (
  mission: Mission | Parameters<typeof engine.validate>[0]["mission"],
  scenario: Scenario,
  site?: LoadedSite | null,
): ValidationResult => validateRoute(engine, mission, scenario, site);
