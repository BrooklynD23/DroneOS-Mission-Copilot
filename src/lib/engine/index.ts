// The zod boundary around the WASM engine, shared by the server and the Web
// Worker: input is parsed going in and output is parsed coming back.
import { z } from "zod";
import { CompileInput, ValidateInput } from "@/lib/schema/engine";
import { CompiledMission } from "@/lib/schema/mission-v2";
import { ValidationResult, ViolationCode } from "@/lib/schema/validation";

export type { CompileInput, ValidateInput } from "@/lib/schema/engine";
export type { CompiledMission } from "@/lib/schema/mission-v2";

/** The two WASM exports used here: JSON in, JSON out, errors thrown. */
export interface Binding {
  compileMission(json: string): string;
  validateMission(json: string): string;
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
