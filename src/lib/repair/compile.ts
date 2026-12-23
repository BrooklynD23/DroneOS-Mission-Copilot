// Server side of compile-core: the server's own scenario and site pack.
import * as engine from "../engine/server";
import type { Scenario } from "../schema/scenario";
import type { MissionSpec } from "../schema/spec";
import type { LoadedSite } from "../sites";
import { type Compiled, compileSpecWith } from "./compile-core";

export { type Compiled, CompileError } from "./compile-core";

export const compileSpec = (
  spec: MissionSpec,
  scenario: Scenario,
  site: LoadedSite | null,
): Compiled => compileSpecWith(engine, spec, scenario, site);
