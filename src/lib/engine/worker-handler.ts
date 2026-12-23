// The worker's message handling, kept pure so it can be tested without a Worker.
import { compileSpecWith } from "@/lib/repair/compile-core";
import type { Scenario } from "@/lib/schema/scenario";
import type { MissionSpec } from "@/lib/schema/spec";
import type { LoadedSite } from "@/lib/sites";
import {
  type Binding,
  type CompileInput,
  compileWith,
  engineOf,
  type ValidateInput,
  validateWith,
} from "./index";

export type WorkerRequest =
  | { id: number; op: "compile"; input: CompileInput }
  | { id: number; op: "validate"; input: ValidateInput }
  | { id: number; op: "spec"; input: SpecInput }
  | { id: number; op: "export"; input: unknown; format: ExportFormat };

export type ExportFormat = "qgc" | "kmz";
export type SpecInput = {
  spec: MissionSpec;
  scenario: Scenario;
  site: LoadedSite | null;
};

export type WorkerResponse =
  | { id: number; ok: true; result: unknown }
  | { id: number; ok: false; error: string };

function run(binding: Binding, request: WorkerRequest): unknown {
  switch (request.op) {
    case "compile":
      return compileWith(binding, request.input);
    case "validate":
      return validateWith(binding, request.input);
    case "spec": {
      const { spec, scenario, site } = request.input;
      return compileSpecWith(engineOf(binding), spec, scenario, site);
    }
    case "export":
      if (!binding.exportMission)
        throw new Error("engine build has no exportMission export");
      return binding.exportMission(
        JSON.stringify(request.input),
        request.format,
      );
  }
}

export function handleRequest(
  binding: Binding,
  request: WorkerRequest,
): WorkerResponse {
  const { id } = request;
  try {
    return { id, ok: true, result: run(binding, request) };
  } catch (e) {
    return { id, ok: false, error: e instanceof Error ? e.message : String(e) };
  }
}
