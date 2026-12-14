// WASM smoke + parity + benchmark. Run from the repo root:
//   pnpm exec tsx engine/spike/smoke.ts
import { readFileSync } from "node:fs";
import { createRequire } from "node:module";
import { performance } from "node:perf_hooks";
import type { Mission } from "../../src/lib/schema/mission";
import type { Scenario } from "../../src/lib/schema/scenario";
import { validate } from "../../src/lib/validator/validate";
import { benchInput } from "./bench-input";

type Case = {
  mission: Mission;
  scenario: Scenario;
  expected: { violations: { detail: string }[]; stats: { route_m: number } };
};

const require = createRequire(import.meta.url);
const eng = require("./pkg-nodejs/droneos_engine_wasm.js");

const cases: Case[] = JSON.parse(
  readFileSync("engine/fixtures/validator-cases.json", "utf8"),
);
let mismatch = 0;
for (const c of cases) {
  const out = JSON.parse(
    eng.validateMission(
      JSON.stringify({
        mission: c.mission,
        site: { home: c.scenario.home, constraints: c.scenario.constraints },
      }),
    ),
  );
  const a = out.violations.map((v: { detail: string }) => v.detail).join("|");
  const b = c.expected.violations
    .map((v: { detail: string }) => v.detail)
    .join("|");
  if (a !== b || Math.abs(out.stats.route_m - c.expected.stats.route_m) > 1e-6)
    mismatch++;
}
console.log(
  `engine ${eng.engineVersion()}: WASM vs TS parity ${cases.length - mismatch}/${cases.length}`,
);

const median = (f: () => void, n: number) => {
  const t: number[] = [];
  for (let i = 0; i < n; i++) {
    const s = performance.now();
    f();
    t.push(performance.now() - s);
  }
  return t.sort((x, y) => x - y)[Math.floor(n / 2)] ?? 0;
};
const vIn = cases.map((c) =>
  JSON.stringify({
    mission: c.mission,
    site: { home: c.scenario.home, constraints: c.scenario.constraints },
  }),
);
const tsMs = median(() => {
  for (const c of cases) validate(c.mission, c.scenario);
}, 30);
const wasmMs = median(() => {
  for (const s of vIn) eng.validateMission(s);
}, 30);
console.log(
  `validate 100 fixtures: TS/turf ${tsMs.toFixed(2)} ms, WASM ${wasmMs.toFixed(2)} ms (incl. JSON)`,
);

const input = JSON.stringify(benchInput());
const compiled = JSON.parse(eng.compileMission(input));
const cMs = median(() => eng.compileMission(input), 20);
console.log(
  `compile 1 km² survey (DEM 201x201, ${(input.length / 1024).toFixed(0)} KB in): ${compiled.waypoints.length} wps, ${compiled.meta.passes} passes, AGL ${compiled.meta.agl_m.toFixed(1)} m, route ${(compiled.meta.route_m / 1000).toFixed(2)} km, ~${compiled.meta.photo_estimate} photos -> ${cMs.toFixed(2)} ms median`,
);
if (mismatch) process.exit(1);
