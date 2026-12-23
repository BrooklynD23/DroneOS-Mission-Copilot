// The committed TIER A SIM replays in public/sim-runs/, written by the Rust
// simulator (`scripts/build-sim-runs.sh`). Never written by hand. The only label
// accepted is TIER A SIM: no PX4 SITL run exists.
import { z } from "zod";
import { Envelope } from "./envelope";
import { LatLon } from "./geo";
import { FaultEvent } from "./interface01";

const t = z.number().min(0);
const count = z.number().int().min(0);
const id = z.string().min(1).max(64);

export const RUNGS = [
  "continue",
  "continue_degraded",
  "skip_segment",
  "hold_for_link",
  "rth",
  "land_site",
  "land_now",
] as const;
export const Rung = z.enum(RUNGS);
export type Rung = z.infer<typeof Rung>;

const Command = z.enum(["setpoint", "hold", "rth", "land"]);

const common = {
  label: z.literal("TIER A SIM"),
  engine_version: z.string().min(1),
  interface_version: z.string().min(1),
  scenario_id: id,
  schedule_id: id,
  seed: count,
  envelope: Envelope,
  duration_s: z.number().positive(),
  faults: z.array(FaultEvent),
};

export const Decision = z
  .object({
    t_s: t,
    from: Rung,
    to: Rung,
    command: Command,
    guard_override: Command.nullable(),
    conditions: z.array(z.string()),
    evidence: z
      .object({
        sigma_m: z.number(),
        link_age_s: t,
        battery_pct: z.number(),
        home_pct: z.number(),
        gnss: z.enum(["good", "degraded", "lost", "spoofed"]),
        link: z.enum(["ok", "intermittent", "lost"]),
        motors_out: count,
        thrust_frac: z.number(),
        imu_bad: z.boolean(),
        cross_check_lost: z.boolean(),
      })
      .strict(),
  })
  .strict();
export type Decision = z.infer<typeof Decision>;

export const FaultRun = z
  .object({
    ...common,
    kind: z.literal("fault"),
    home: LatLon,
    route: z.array(
      z
        .object({ id, lat: z.number(), lon: z.number(), alt_agl_m: z.number() })
        .strict(),
    ),
    samples: z
      .array(
        z
          .object({
            t_s: t,
            lat: z.number(),
            lon: z.number(),
            agl_m: z.number(),
            battery_pct: z.number(),
          })
          .strict(),
      )
      .min(1),
    decisions: z.array(Decision),
    breaches: z.array(z.object({ kind: z.string(), t_s: t }).strict()),
    end: z.enum(["landed_home", "landed_site", "landed_elsewhere", "airborne"]),
    P: z.number().min(0).max(1),
  })
  .strict();
export type FaultRun = z.infer<typeof FaultRun>;

export const SwarmRun = z
  .object({
    ...common,
    kind: z.literal("swarm"),
    layout_id: id,
    arm: z.literal("baseline"),
    drones: z.array(z.object({ id, home: LatLon }).strict()).min(1),
    cells: z.array(LatLon).min(1),
    // One track per drone, in `drones` order.
    tracks: z.array(
      z
        .array(
          z
            .object({
              t_s: t,
              lat: z.number(),
              lon: z.number(),
              alt_m: z.number(),
              flying: z.boolean(),
            })
            .strict(),
        )
        .min(1),
    ),
    covered_t_s: z.array(t.nullable()),
    ledger: z.array(
      z
        .object({
          t_s: t,
          cell: count,
          drone_id: id,
          event: z.enum(["assigned", "orphaned"]),
        })
        .strict(),
    ),
    P: z.number().min(0).max(1),
    baseline_record_p: z.number().min(0).max(1),
    breaches: count,
    collisions: count,
  })
  .strict();
export type SwarmRun = z.infer<typeof SwarmRun>;

export type SimRun = FaultRun | SwarmRun;
