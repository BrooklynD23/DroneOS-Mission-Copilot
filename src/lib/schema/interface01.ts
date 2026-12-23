// INTERFACE-01 §5 data shapes (version 0.4.0-draft). Exported to schemas/interface-01/.
import { z } from "zod";
import { Envelope } from "./envelope";
import { LatLon } from "./geo";
import { MissionSpec, PATTERNS } from "./spec";

const id = z.string().min(1).max(64);
const count = z.number().int().min(0);
const positive = z.number().positive();
const probability = z.number().min(0).max(1);

const scenarioCommon = {
  id,
  version: z.string().min(1).max(64),
  drones: z
    .array(
      z
        .object({
          id,
          airframe: z.enum(["quad", "hex"]),
          battery_wh: positive,
          home: LatLon,
        })
        .strict(),
    )
    .min(1)
    .max(16),
  objective: z
    .object({
      pattern: z.enum(PATTERNS as [string, ...string[]]),
      spec: MissionSpec,
    })
    .strict()
    .refine((o) => o.pattern === o.spec.pattern, {
      message: "pattern must equal spec.pattern",
      path: ["pattern"],
    }),
  comms: z
    .object({
      model: z.literal("gilbert_elliott"),
      p_gb: probability,
      p_bg: probability,
      loss_good: probability,
      loss_bad: probability,
      latency_ms: z.number().min(0),
      range_m: positive,
    })
    .strict(),
  envelope: Envelope,
  obs_spec: z
    .object({ fields: z.array(z.string().min(1)), length: count })
    .strict(),
  action_spec: z
    .object({ kind: z.literal("waypoint_proposal"), length: count })
    .strict(),
  budget: z.object({ t_max_s: positive }).strict(),
};

export const SwarmScenario = z.union([
  z.object({ ...scenarioCommon, site_pack_id: id }).strict(),
  z
    .object({
      ...scenarioCommon,
      synthetic: z
        .object({
          seed: count,
          size_m: positive,
          relief_m: z.number().min(0),
        })
        .strict(),
    })
    .strict(),
]);
export type SwarmScenario = z.infer<typeof SwarmScenario>;

// Kind names per group mirror `FaultKind` in engine/crates/droneos-sim.
const faultKinds = {
  comms: ["link_loss", "burst_loss", "latency", "corruption", "d2d_loss"],
  gnss: ["degraded", "loss", "spoofing"],
  actuator: ["partial_thrust", "motor_out", "payload_shift"],
  sensor: ["compass", "baro", "imu", "camera"],
  power: ["faster_sag"],
} as const;

const fault = <G extends keyof typeof faultKinds>(group: G) =>
  z
    .object({
      t_s: z.number().min(0),
      drone_id: id,
      group: z.literal(group),
      kind: z.enum(faultKinds[group]),
      // The engine reads a missing or null `params` as empty.
      params: z.record(z.string(), z.unknown()).nullable().optional(),
      duration_s: z.number().min(0).nullable(),
    })
    .strict();

export const FaultEvent = z.discriminatedUnion("group", [
  fault("comms"),
  fault("gnss"),
  fault("actuator"),
  fault("sensor"),
  fault("power"),
]);
export type FaultEvent = z.infer<typeof FaultEvent>;

export const FaultSchedule = z
  .object({ id, held_out: z.boolean(), events: z.array(FaultEvent) })
  .strict();
export type FaultSchedule = z.infer<typeof FaultSchedule>;

const curve = z.array(probability);

// Raw data only: D_H and G are derived by droneos-metrics.
export const RunRecord = z
  .object({
    scenario_id: id,
    schedule_id: id,
    seed: count,
    layout_id: id,
    // external: proposals from an API caller without a pinned policy file
    arm: z.string().regex(/^(baseline|external|learned:[0-9a-f]{64})$/),
    engine_version: z.string().min(1),
    interface_version: z.string().min(1),
    P: probability,
    P_pre: probability,
    P_dmg: probability,
    P_t: z
      .object({ dt_s: positive, pre: curve, dmg: curve, rec: curve })
      .strict(),
    P_minus_i: z.record(id, z.number()),
    breaches: count,
    // INTERFACE-01 leaves the entry shape open ("[...]").
    per_drone: z.array(z.unknown()),
    telemetry_path: z.string(),
  })
  .strict();
export type RunRecord = z.infer<typeof RunRecord>;
