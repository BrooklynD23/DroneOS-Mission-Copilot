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
    // Camera heading, degrees clockwise from north; absent when unknown.
    yaw_deg: z.number().min(0).max(360).optional(),
  })
  .strict();
export type EngineWaypoint = z.infer<typeof EngineWaypoint>;

// One battery's worth of `waypoints`; each flight starts and ends at home.
export const Flight = z
  .object({
    first: z.number().int().min(0),
    count: z.number().int().min(1),
    // Transit waypoints at the start and end of the flight.
    transit_out: z.number().int().min(0),
    transit_back: z.number().int().min(0),
    // Where the flight picks up the unsplit, transit-free route (0-based).
    resume_index: z.number().int().min(0),
  })
  .strict();
export type Flight = z.infer<typeof Flight>;

export const CompiledMission = z
  .object({
    pattern: z.enum(PATTERNS),
    waypoints: z.array(EngineWaypoint).min(1).max(999),
    // Per-pattern numbers (passes, route_m, ...).
    meta: z.record(z.string(), z.number()),
    warnings: z.array(z.string()),
    // Clearance breaches only the compiler can see (the drawn structure, the
    // mesh). Each one is a violation in the verdict.
    breaches: z
      .array(
        z
          .object({
            code: z.enum(["obstacle_clearance", "surface_clearance"]),
            detail: z.string(),
          })
          .strict(),
      )
      .optional(),
    envelope: Envelope.optional(),
    // Set only when the route is split: `waypoints` then holds the flights in
    // order. Absent means one flight.
    flights: z.array(Flight).min(1).max(999).optional(),
  })
  .strict();
export type CompiledMission = z.infer<typeof CompiledMission>;
