// The zod boundary around the WASM engine, shared by the server and the Web
// Worker: input is parsed going in and output is parsed coming back.
import { z } from "zod";
import type { Building, Terrain } from "@/lib/schema/engine";
import { CompileInput, ValidateInput } from "@/lib/schema/engine";
import type { LatLon } from "@/lib/schema/geo";
import type { Mission } from "@/lib/schema/mission";
import { CompiledMission } from "@/lib/schema/mission-v2";
import { ValidationResult, ViolationCode } from "@/lib/schema/validation";

export type { CompileInput, ValidateInput } from "@/lib/schema/engine";
export type { CompiledMission } from "@/lib/schema/mission-v2";

/** The WASM exports used here: JSON in, JSON out, errors thrown. */
export interface Binding {
  compileMission(json: string): string;
  validateMission(json: string): string;
  checkObstacles?(json: string): string;
  exportMission?(json: string, format: string): Uint8Array;
}

// The engine adds two 2.5D codes to the TS validator's.
const EngineValidationResult = ValidationResult.extend({
  violations: z.array(
    ValidationResult.shape.violations.element.extend({
      code: z.enum([
        ...ViolationCode.options,
        "terrain_clearance",
        "agl_ceiling",
      ]),
    }),
  ),
});
export type EngineValidationResult = z.infer<typeof EngineValidationResult>;

export function compileWith(
  binding: Binding,
  input: CompileInput,
): CompiledMission {
  const json = JSON.stringify(CompileInput.parse(input));
  return CompiledMission.parse(JSON.parse(binding.compileMission(json)));
}

export function validateWith(
  binding: Binding,
  input: ValidateInput,
): EngineValidationResult {
  const json = JSON.stringify(ValidateInput.parse(input));
  return EngineValidationResult.parse(
    JSON.parse(binding.validateMission(json)),
  );
}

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

export interface ObstacleInput {
  mission: Mission;
  home: LatLon;
  terrain: Terrain;
  buildings: Building[];
  surface?: Terrain;
  min_clearance_m: number;
}

/** Building and surface clearance of one flight. Throws if it cannot check. */
export function checkObstaclesWith(binding: Binding, input: ObstacleInput) {
  if (!binding.checkObstacles)
    throw new Error("engine build has no checkObstacles export");
  return Obstacles.parse(
    JSON.parse(binding.checkObstacles(JSON.stringify(input))),
  );
}

/** The three engine calls a verdict needs, bound to one WASM instance. */
export const engineOf = (binding: Binding) => ({
  compile: (input: CompileInput) => compileWith(binding, input),
  validate: (input: ValidateInput) => validateWith(binding, input),
  checkObstacles: (input: ObstacleInput) => checkObstaclesWith(binding, input),
});
export type Engine = ReturnType<typeof engineOf>;
