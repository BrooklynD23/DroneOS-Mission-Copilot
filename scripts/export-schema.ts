import { mkdirSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { z } from "zod";
import { Envelope } from "@/lib/schema/envelope";
import {
  FaultEvent,
  FaultSchedule,
  RunRecord,
  SwarmScenario,
} from "@/lib/schema/interface01";
import { Mission } from "@/lib/schema/mission";
import { CompiledMission } from "@/lib/schema/mission-v2";
import { ReplayManifest, TelemetrySample } from "@/lib/schema/replay";
import { Report } from "@/lib/schema/report";
import { Scenario } from "@/lib/schema/scenario";
import { FaultRun, SwarmRun } from "@/lib/schema/sim-run";
import { MissionSpec } from "@/lib/schema/spec";

const OUT_DIR = join(dirname(fileURLToPath(import.meta.url)), "..", "schemas");

const TARGETS = [
  ["mission", Mission],
  ["scenario", Scenario],
  ["telemetry-sample", TelemetrySample],
  ["replay-manifest", ReplayManifest],
  ["report", Report],
  ["spec", MissionSpec],
  ["envelope", Envelope],
  ["compiled-mission", CompiledMission],
  ["sim-fault-run", FaultRun],
  ["sim-swarm-run", SwarmRun],
  ["interface-01/swarm-scenario", SwarmScenario],
  ["interface-01/fault-event", FaultEvent],
  ["interface-01/fault-schedule", FaultSchedule],
  ["interface-01/run-record", RunRecord],
] as const;

for (const [name, schema] of TARGETS) {
  // io: "input" keeps fields with defaults optional.
  const jsonSchema = z.toJSONSchema(schema, {
    target: "draft-2020-12",
    io: "input",
  });
  const file = join(OUT_DIR, `${name}.schema.json`);
  mkdirSync(dirname(file), { recursive: true });
  writeFileSync(file, `${JSON.stringify(jsonSchema, null, 2)}\n`, "utf8");
}
console.log(`export-schema: wrote ${TARGETS.length} files to ${OUT_DIR}`);
