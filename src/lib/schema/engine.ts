// What goes into the engine (Rust: `patterns::CompileInput`, `api::ValidateInput`).
import { z } from "zod";
import { LatLon } from "./geo";
import { Mission } from "./mission";
import { Constraints } from "./scenario";
import { MissionSpec } from "./spec";

export const Terrain = z.discriminatedUnion("kind", [
  z.object({ kind: z.literal("flat"), elev_m: z.number() }).strict(),
  z
    .object({
      kind: z.literal("grid"),
      lat0: z.number(),
      lon0: z.number(),
      dlat: z.number().positive(),
      dlon: z.number().positive(),
      rows: z.number().int().min(2),
      cols: z.number().int().min(2),
      heights_m: z.array(z.number()),
    })
    .strict(),
]);
export type Terrain = z.infer<typeof Terrain>;

const agl = z.number().min(0).max(9000);

export const Limits = z
  .object({
    min_agl_m: agl.optional(),
    max_agl_m: agl.optional(),
    ceiling_m: agl.optional(),
    max_leg_m: z.number().positive().max(100_000).optional(),
    battery: z
      .object({
        battery_wh: z.number().positive().max(100_000),
        cruise_power_w: z.number().positive().max(100_000),
        reserve_pct: z.number().min(0).max(99),
      })
      .strict()
      .optional(),
  })
  .strict();
export type Limits = z.infer<typeof Limits>;

export const CompileInput = z
  .object({
    spec: MissionSpec,
    home: LatLon,
    terrain: Terrain.optional(),
    max_waypoints: z.number().int().min(1).max(999).optional(),
    limits: Limits.optional(),
  })
  .strict();
export type CompileInput = z.input<typeof CompileInput>;

// A compiled route is longer and may be faster than an LLM-written `Mission`.
const EngineMission = Mission.extend({
  speed_mps: z.number().min(1).max(25),
  waypoints: Mission.shape.waypoints.element.array().max(999),
});

export const ValidateInput = z
  .object({
    mission: EngineMission,
    site: z.object({ home: LatLon, constraints: Constraints }).strict(),
    terrain: Terrain.optional(),
    agl: z
      .object({ min_agl_m: z.number(), max_agl_m: z.number() })
      .strict()
      .optional(),
  })
  .strict();
export type ValidateInput = z.input<typeof ValidateInput>;
