import { readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { describe, expect, it } from "vitest";
import { z } from "zod";
import { Envelope } from "./envelope";
import { CompiledMission, EngineWaypoint } from "./mission-v2";
import { LlmPlanOutput, MissionSpec, PATTERNS } from "./spec";

const FIXTURES = join(process.cwd(), "engine", "fixtures", "specs");

type Json = Record<string, unknown>;
const load = (pattern: string): Json =>
  JSON.parse(readFileSync(join(FIXTURES, `${pattern}.json`), "utf8"));

const OUT_OF_RANGE: Record<(typeof PATTERNS)[number], Json> = {
  area_survey: { front_overlap: 0.96 },
  double_grid: { side_overlap: -0.1 },
  oblique: { tilt_deg: 61 },
  orbit: { radius_m: 501 },
  structure_scan: { standoff_m: 1 },
  facade_scan: { vertical_overlap: 0.96 },
  perimeter: { offset_m: 101 },
  panorama: { yaw_steps: 37 },
  viewpoint_3d: { target_coverage: 0.4 },
  poi_inspection: { pois: [] },
  corridor_scan: { width_m: 0 },
  line_follow: { height_above_line_m: 1 },
  expanding_square: { legs: 61 },
  sector_search: { sectors: 4 },
  parallel_track: { track_spacing_m: 4 },
  creeping_line: { speed_mps: 26 },
  spray_swath: { headland_m: -1 },
  patrol_loop: { loops: 21 },
  waypoints: { speed_mps: 0.5 },
};

describe("MissionSpec", () => {
  it("has exactly one fixture per pattern", () => {
    expect(readdirSync(FIXTURES).sort()).toEqual(
      PATTERNS.map((p) => `${p}.json`).sort(),
    );
  });

  describe.each(PATTERNS)("%s", (pattern) => {
    it("parses its fixture", () => {
      expect(MissionSpec.parse(load(pattern)).pattern).toBe(pattern);
    });
    it("rejects an unknown field", () => {
      const bad = { ...load(pattern), ignore_geofence: true };
      expect(MissionSpec.safeParse(bad).success).toBe(false);
    });
    it("rejects an out-of-range number", () => {
      const bad = { ...load(pattern), ...OUT_OF_RANGE[pattern] };
      expect(MissionSpec.safeParse(bad).success).toBe(false);
    });
  });

  it("applies the defaults", () => {
    const { terrain_follow, terrain_step_m, turnaround_m, ...bare } =
      load("area_survey");
    expect(MissionSpec.parse(bare)).toMatchObject({
      terrain_follow: true,
      terrain_step_m: 25,
      turnaround_m: 0,
    });
  });

  it("requires a camera when altitude is given as gsd_cm", () => {
    const { camera, ...bad } = load("area_survey");
    expect(MissionSpec.safeParse(bad).success).toBe(false);
  });

  it.each(PATTERNS)(
    "%s: gsd_cm needs a camera, other altitudes do not",
    (pattern) => {
      const { camera: _, ...bare } = load(pattern);
      const gsd = { ...bare, altitude: { gsd_cm: 2 } };
      expect(MissionSpec.safeParse(gsd).success).toBe(false);
      const agl = { ...bare, altitude: { mode: "agl", value_m: 30 } };
      expect(MissionSpec.safeParse(agl).success).toBe(true);
    },
  );

  it("rejects an altitude that mixes both forms", () => {
    const bad = {
      ...load("orbit"),
      altitude: { mode: "agl", value_m: 30, gsd_cm: 1 },
    };
    expect(MissionSpec.safeParse(bad).success).toBe(false);
  });
});

describe("LlmPlanOutput", () => {
  it("accepts a spec and a raw mission", () => {
    const spec = load("area_survey");
    const { mission } = load("waypoints");
    expect(LlmPlanOutput.safeParse({ kind: "spec", spec }).success).toBe(true);
    expect(LlmPlanOutput.safeParse({ kind: "raw", mission }).success).toBe(
      true,
    );
  });

  it("rejects coordinates smuggled into a pattern spec", () => {
    const spec = {
      ...load("area_survey"),
      waypoints: [{ lat: 47.39, lon: 8.54 }],
    };
    expect(LlmPlanOutput.safeParse({ kind: "spec", spec }).success).toBe(false);
  });
});

const envelope = {
  hard_fence: [
    { lat: 47.397, lon: 8.544 },
    { lat: 47.397, lon: 8.547 },
    { lat: 47.399, lon: 8.547 },
  ],
  no_fly: [],
  agl_band_m: [5, 40],
  battery_floor: { mode: "dynamic_rth", margin_pct: 25 },
  t_link_max_s: 60,
  sigma_max_m: 5,
  landing_sites: [{ lat: 47.397742, lon: 8.545594 }],
  allowed: ["continue", "rth", "land_now"],
  objective_priority: ["pass-1"],
};

describe("Envelope", () => {
  it("parses a valid envelope", () => {
    expect(Envelope.parse(envelope)).toEqual(envelope);
  });
  it.each([
    { extra: 1 },
    { agl_band_m: [40, 5] },
    { sigma_max_m: 0 },
    { allowed: ["self_destruct"] },
  ])("rejects %j", (patch) => {
    expect(Envelope.safeParse({ ...envelope, ...patch }).success).toBe(false);
  });
});

const waypoint = {
  id: "wp1",
  lat: 47.398,
  lon: 8.545,
  alt_amsl_m: 520,
  alt_agl_m: 30,
  alt_rel_home_m: 30,
  action: "none",
};
const compiled = {
  pattern: "area_survey",
  waypoints: [waypoint],
  meta: { agl_m: 30, passes: 1 },
  warnings: [],
};

describe("CompiledMission", () => {
  it("parses with and without the optional fields", () => {
    expect(CompiledMission.safeParse(compiled).success).toBe(true);
    const full = {
      ...compiled,
      envelope,
      waypoints: [
        { ...waypoint, gimbal: { pitch_deg: -90, mode: "fixed" }, hold_s: 2 },
      ],
    };
    expect(CompiledMission.safeParse(full).success).toBe(true);
  });
  it("rejects an empty route and unknown waypoint fields", () => {
    const empty = { ...compiled, waypoints: [] };
    expect(CompiledMission.safeParse(empty).success).toBe(false);
    expect(EngineWaypoint.safeParse({ ...waypoint, x: 1 }).success).toBe(false);
  });
});

describe("engine contract JSON Schemas", () => {
  it.each([
    ["spec", MissionSpec],
    ["envelope", Envelope],
    ["compiled-mission", CompiledMission],
  ] as const)(
    "schemas/%s.schema.json equals a fresh export",
    (name, schema) => {
      const json = z.toJSONSchema(schema, {
        target: "draft-2020-12",
        io: "input",
      });
      const disk = readFileSync(
        join(process.cwd(), "schemas", `${name}.schema.json`),
        "utf8",
      );
      expect(disk).toBe(`${JSON.stringify(json, null, 2)}\n`);
    },
  );
});
