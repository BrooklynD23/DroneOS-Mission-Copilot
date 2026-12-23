// The worker's message handling, kept pure so it can be tested without a Worker.
import {
  type Binding,
  type CompileInput,
  compileWith,
  type ValidateInput,
  validateWith,
} from "./index";

export type WorkerRequest =
  | { id: number; op: "compile"; input: CompileInput }
  | { id: number; op: "validate"; input: ValidateInput };

export type WorkerResponse =
  | { id: number; ok: true; result: unknown }
  | { id: number; ok: false; error: string };

export function handleRequest(
  binding: Binding,
  request: WorkerRequest,
): WorkerResponse {
  const { id } = request;
  try {
    const result =
      request.op === "compile"
        ? compileWith(binding, request.input)
        : validateWith(binding, request.input);
    return { id, ok: true, result };
  } catch (e) {
    return { id, ok: false, error: e instanceof Error ? e.message : String(e) };
  }
}
