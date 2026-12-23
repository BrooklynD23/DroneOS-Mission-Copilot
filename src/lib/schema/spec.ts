// MissionSpec: one variant per pattern (WAVE-08 parameter table). The Rust structs
// in engine/ mirror these names and ranges.
import { z } from "zod";
import { LatLon, Ring } from "./geo";
import { Mission } from "./mission";

export const Camera = z
  .object({
    sensor_w_mm: z.number().positive(),
    sensor_h_mm: z.number().positive(),
    focal_mm: z.number().positive(),
    image_w_px: z.number().int().min(1).max(100_000),
    image_h_px: z.number().int().min(1).max(100_000),
  })
  .strict();
export type Camera = z.infer<typeof Camera>;

export const Gimbal = z
  .object({
    pitch_deg: z.number().min(-90).max(30),
    mode: z.enum(["fixed", "poi"]),
  })
  .strict();
export type Gimbal = z.infer<typeof Gimbal>;

export const Altitude = z.union([
  z
    .object({ mode: z.literal("agl"), value_m: z.number().min(2).max(500) })
    .strict(),
  z
    .object({
      mode: z.literal("amsl"),
      value_m: z.number().min(-500).max(9000),
    })
    .strict(),
  z
    .object({
      mode: z.literal("rel_home"),
      value_m: z.number().min(-500).max(500),
    })
    .strict(),
  z.object({ gsd_cm: z.number().min(0.1).max(50) }).strict(),
]);
export type Altitude = z.infer<typeof Altitude>;

const Trigger = z
  .object({
    kind: z.enum(["distance", "time", "per_waypoint"]),
    value: z.number().positive().max(1000),
  })
  .strict();

const Modifiers = z
  .object({
    split_by_battery: z.boolean().optional(),
    partition: z
      .object({ drones: z.number().int().min(1).max(16) })
      .strict()
      .optional(),
  })
  .strict();

const common = {
  speed_mps: z.number().min(1).max(25),
  terrain_follow: z.boolean().default(true),
  altitude: Altitude,
  camera: Camera.optional(),
  gimbal: Gimbal.optional(),
  trigger: Trigger.optional(),
  modifiers: Modifiers.optional(),
};

const spec = <N extends string, S extends z.ZodRawShape>(name: N, shape: S) =>
  z.object({ pattern: z.literal(name), ...common, ...shape }).strict();

const overlap = z.number().min(0).max(0.95);
const heading = z.number().min(0).max(360).optional();
const standoff = z.number().min(2).max(100);
const height = z.number().min(2).max(500);
const offset = z.number().min(-100).max(100);
const spacing = z.number().min(5).max(500);
const radius = z.number().min(5).max(500);
const hold = z.number().min(0).max(60);
const line = z.array(LatLon).min(2).max(200);

const survey = {
  area: Ring,
  front_overlap: overlap,
  side_overlap: overlap,
  heading_deg: heading,
  terrain_step_m: z.number().min(5).max(500).default(25),
  turnaround_m: z.number().min(0).max(100).default(0),
};

const variants = [
  spec("area_survey", survey),
  spec("double_grid", survey),
  spec("oblique", {
    ...survey,
    tilt_deg: z.number().min(20).max(60),
    directions: z.literal(4).default(4),
  }),
  spec("orbit", {
    center: LatLon,
    radius_m: radius,
    laps: z.number().int().min(1).max(5),
    points_per_lap: z.number().int().min(8).max(72),
    clockwise: z.boolean(),
  }),
  spec("structure_scan", {
    footprint: Ring,
    standoff_m: standoff,
    layer_step_m: z.number().min(1).max(50),
    top_m: height.optional(),
  }),
  spec("facade_scan", {
    face: z.tuple([LatLon, LatLon]),
    base_m: z.number().min(0).max(500),
    top_m: height,
    standoff_m: standoff,
    vertical_overlap: overlap,
    horizontal_overlap: overlap,
  }),
  spec("perimeter", {
    boundary: Ring,
    offset_m: offset,
    camera_inward: z.boolean(),
  }),
  spec("panorama", {
    point: LatLon,
    yaw_steps: z.number().int().min(4).max(36),
    pitch_steps: z.array(Gimbal.shape.pitch_deg).min(1).max(10),
  }),
  spec("viewpoint_3d", {
    mesh_id: z.string().min(1).max(64),
    standoff_m: standoff,
    max_incidence_deg: z.number().min(1).max(90),
    target_coverage: z.number().min(0.5).max(0.99),
  }),
  spec("poi_inspection", {
    pois: z
      .array(
        z
          .object({
            id: z.string().min(1).max(64),
            lat: LatLon.shape.lat,
            lon: LatLon.shape.lon,
            standoff_m: standoff,
            hold_s: hold,
          })
          .strict(),
      )
      .min(1)
      .max(50),
  }),
  spec("corridor_scan", {
    line,
    width_m: z.number().min(1).max(1000),
    side_overlap: overlap,
    front_overlap: overlap,
  }),
  spec("line_follow", {
    line,
    offset_m: offset,
    height_above_line_m: height,
  }),
  spec("expanding_square", {
    datum: LatLon,
    track_spacing_m: spacing,
    legs: z.number().int().min(4).max(60),
  }),
  spec("sector_search", {
    datum: LatLon,
    radius_m: radius,
    sectors: z.union([z.literal(3), z.literal(6)]),
  }),
  spec("parallel_track", {
    area: Ring,
    track_spacing_m: spacing,
    heading_deg: heading,
  }),
  spec("creeping_line", {
    area: Ring,
    track_spacing_m: spacing,
    along_major_axis: z.boolean(),
  }),
  spec("spray_swath", {
    field: Ring,
    swath_m: z.number().min(1).max(50),
    headland_m: z.number().min(0).max(50),
    heading_deg: heading,
  }),
  spec("patrol_loop", {
    route: z.array(LatLon).min(3).max(200),
    loops: z.number().int().min(1).max(20),
    dwell: z
      .array(
        z
          .object({ index: z.number().int().min(0).max(199), hold_s: hold })
          .strict(),
      )
      .max(200),
  }),
  spec("waypoints", { mission: Mission }),
] as const;

export const PATTERNS: Pattern[] = variants.map((v) => v.shape.pattern.value);
export type Pattern = (typeof variants)[number]["shape"]["pattern"]["value"];

export const MissionSpec = z
  .discriminatedUnion("pattern", variants)
  .refine((s) => !("gsd_cm" in s.altitude) || s.camera !== undefined, {
    message: "altitude.gsd_cm requires a camera",
    path: ["camera"],
  });
export type MissionSpec = z.infer<typeof MissionSpec>;

export const LlmPlanOutput = z.discriminatedUnion("kind", [
  z.object({ kind: z.literal("spec"), spec: MissionSpec }).strict(),
  z.object({ kind: z.literal("raw"), mission: Mission }).strict(),
]);
export type LlmPlanOutput = z.infer<typeof LlmPlanOutput>;
