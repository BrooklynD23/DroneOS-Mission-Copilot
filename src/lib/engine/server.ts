// The engine in Node (API routes and scripts).
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { z } from "zod";
import type { Building, Terrain } from "@/lib/schema/engine";
import type { LatLon } from "@/lib/schema/geo";
import type { Mission } from "@/lib/schema/mission";
import {
  type CompileInput,
  compileWith,
  type ValidateInput,
  validateWith,
} from "./index";
import * as wasm from "./pkg/droneos_engine_wasm";

// Relative to the project root; next.config.ts traces the file into /api/plan.
const WASM = "src/lib/engine/pkg/droneos_engine_wasm_bg.wasm";
let loaded = false;

function engine() {
  if (!loaded) {
    wasm.initSync({ module: readFileSync(join(process.cwd(), WASM)) });
    loaded = true;
  }
  return wasm;
}

export const compile = (input: CompileInput) => compileWith(engine(), input);
export const validate = (input: ValidateInput) => validateWith(engine(), input);

const Obstacles = z.array(
  z.object({
    code: z.enum(["obstacle_clearance", "surface_clearance"]),
    leg: z.number().int(),
    building_id: z.string().optional(),
    measured: z.number(),
    limit: z.number(),
    detail: z.string(),
  }),
);

/** Building and surface clearance of one flight. Throws if it cannot check. */
export function checkObstacles(input: {
  mission: Mission;
  home: LatLon;
  terrain: Terrain;
  buildings: Building[];
  surface?: Terrain;
  min_clearance_m: number;
}) {
  const { checkObstacles: check } = engine() as {
    checkObstacles?: (json: string) => string;
  };
  if (!check) throw new Error("engine build has no checkObstacles export");
  return Obstacles.parse(JSON.parse(check(JSON.stringify(input))));
}
