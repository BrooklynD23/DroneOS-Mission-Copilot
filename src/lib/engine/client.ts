// The engine in the browser: the same API as server.ts, run in a Web Worker.

import type { Compiled } from "@/lib/repair/compile-core";
import type {
  CompiledMission,
  CompileInput,
  EngineValidationResult,
  ValidateInput,
} from "./index";
import type {
  ExportFormat,
  SpecInput,
  WorkerRequest,
  WorkerResponse,
} from "./worker-handler";

/** The part of `Worker` the client uses, so tests can fake it. */
export interface WorkerLike {
  postMessage(message: unknown): void;
  onmessage: ((e: MessageEvent<WorkerResponse>) => void) | null;
  onerror: ((e: ErrorEvent) => void) | null;
  terminate(): void;
}

interface Pending {
  resolve: (result: unknown) => void;
  reject: (error: Error) => void;
}

export function createClient(worker: WorkerLike) {
  const pending = new Map<number, Pending>();
  let lastId = 0;
  let closed = false;

  const failAll = (reason: string) => {
    for (const p of pending.values()) p.reject(new Error(reason));
    pending.clear();
  };

  worker.onmessage = ({ data }: MessageEvent<WorkerResponse>) => {
    const p = pending.get(data.id);
    if (!p) return;
    pending.delete(data.id);
    if (data.ok) p.resolve(data.result);
    else p.reject(new Error(data.error));
  };
  worker.onerror = (e: ErrorEvent) =>
    failAll(e.message || "engine worker died");

  // The worker has already zod-parsed compile and validate results.
  type Body = WorkerRequest extends infer R
    ? R extends WorkerRequest
      ? Omit<R, "id">
      : never
    : never;
  const call = <T>(request: Body) =>
    new Promise<T>((resolve, reject) => {
      if (closed) return reject(new Error("engine worker is closed"));
      const id = ++lastId;
      pending.set(id, { resolve: resolve as Pending["resolve"], reject });
      worker.postMessage({ ...request, id });
    });

  return {
    compile: (input: CompileInput) =>
      call<CompiledMission>({ op: "compile", input }),
    validate: (input: ValidateInput) =>
      call<EngineValidationResult>({ op: "validate", input }),
    /** Compile a spec and check it as the server does, site pack included. */
    spec: (input: SpecInput) => call<Compiled>({ op: "spec", input }),
    exportFile: (input: unknown, format: ExportFormat) =>
      call<Uint8Array<ArrayBuffer>>({ op: "export", input, format }),
    close() {
      closed = true;
      worker.terminate();
      failAll("engine worker is closed");
    },
  };
}

/** A client backed by a real worker. Call it in the browser only. */
export const startEngine = () =>
  createClient(
    new Worker(new URL("./worker.ts", import.meta.url), {
      type: "module",
    }) as WorkerLike,
  );
