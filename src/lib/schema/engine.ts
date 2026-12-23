// What goes into the engine (Rust: `patterns::CompileInput`, `api::ValidateInput`).
import { z } from "zod";
import { Envelope } from "./envelope";
import { LatLon, Ring } from "./geo";
import { Mission } from "./mission";
import { Constraints, NoFlyZone } from "./scenario";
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

/** One entry of a site pack's `buildings.json`. */
export const Building = z
  .object({
    id: z.string().min(1),
    // Not a `Ring`: real footprints can exceed its 100 vertices.
    footprint: z.array(LatLon).min(3),
    base_m: z.number(),
    height_m: z.number().positive(),
  })
  .strict();
export type Building = z.infer<typeof Building>;

const vertex = z.number().min(-5000).max(5000);
const corner = z.number().int().min(0);

/**
 * A structure for `viewpoint_3d`. Vertices are `[east, north, up]` metres from
 * the mission's home (the site pack's `home`), up from the ground there.
 * Triangles are counterclockwise seen from outside.
 */
export const Mesh = z
  .object({
    vertices: z.array(z.tuple([vertex, vertex, vertex])).max(150_000),
    triangles: z
      .array(z.tuple([corner, corner, corner]))
      .min(1)
      .max(50_000),
  })
  .strict();
export type Mesh = z.infer<typeof Mesh>;

/** What the default contingency envelope takes from the site. */
export const EnvelopeSite = z
  .object({
    geofence: Ring,
    no_fly: z.array(NoFlyZone).max(10),
    agl_band_m: Envelope.shape.agl_band_m,
    // Pre-approved landing points; home when absent.
    landing_sites: Envelope.shape.landing_sites.optional(),
  })
  .strict();
export type EnvelopeSite = z.infer<typeof EnvelopeSite>;

export const CompileInput = z
  .object({
    spec: MissionSpec,
    home: LatLon,
    terrain: Terrain.optional(),
    max_waypoints: z.number().int().min(1).max(999).optional(),
    limits: Limits.optional(),
    // A route closer than `min_clearance_m` (default 5) to a building or the
    // surface gets a warning; it is not rerouted (transit climbs over terrain
    // only). The whole input is capped at 8 MiB by the engine.
    buildings: z.array(Building).max(20_000).optional(),
    surface: Terrain.optional(),
    min_clearance_m: z.number().min(0.1).max(100).optional(),
    mesh: Mesh.optional(),
    // With it, the output carries the default contingency envelope.
    envelope_site: EnvelopeSite.optional(),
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
