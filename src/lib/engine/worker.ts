// Web Worker entry: load the WASM once, then answer requests.
import init, * as wasm from "./pkg/droneos_engine_wasm";
import { handleRequest, type WorkerRequest } from "./worker-handler";

const ready = init();

self.onmessage = async ({ data }: MessageEvent<WorkerRequest>) => {
  try {
    await ready;
  } catch (e) {
    self.postMessage({ id: data.id, ok: false, error: String(e) });
    return;
  }
  self.postMessage(handleRequest(wasm, data));
};
