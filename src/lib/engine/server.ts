// The engine in Node (API routes and scripts).
import { readFileSync } from "node:fs";
import { join } from "node:path";
import {
  type CompileInput,
  checkObstaclesWith,
  compileWith,
  type ObstacleInput,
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

export const checkObstacles = (input: ObstacleInput) =>
  checkObstaclesWith(engine(), input);
