// Mission v2: what the engine compiles a MissionSpec into (PLAN-11 §2).
import { z } from "zod";
import { Envelope } from "./envelope";
import { LatLon } from "./geo";
import { Waypoint } from "./mission";
import { Gimbal, PATTERNS } from "./spec";

export const EngineWaypoint = z
  .object({
    id: Waypoint.shape.id,
    lat: LatLon.shape.lat,
    lon: LatLon.shape.lon,
    alt_amsl_m: z.number(),
    alt_agl_m: z.number(),
    alt_rel_home_m: z.number(),
    action: Waypoint.shape.action,
    gimbal: Gimbal.optional(),
    hold_s: Waypoint.shape.hold_s.optional(),
  })
  .strict();
export type EngineWaypoint = z.infer<typeof EngineWaypoint>;

export const CompiledMission = z
  .object({
    pattern: z.enum(PATTERNS),
    waypoints: z.array(EngineWaypoint).min(1).max(999),
    // Per-pattern numbers (passes, route_m, ...).
    meta: z.record(z.string(), z.number()),
    warnings: z.array(z.string()),
    envelope: Envelope.optional(),
  })
  .strict();
export type CompiledMission = z.infer<typeof CompiledMission>;
