import { readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { describe, expect, it } from "vitest";
import { z } from "zod";
import {
  FaultEvent,
  FaultSchedule,
  RunRecord,
  SwarmScenario,
} from "./interface01";

const home = { lat: 37.7, lon: -119.6 };
const ring = [home, { lat: 37.71, lon: -119.6 }, { lat: 37.71, lon: -119.59 }];

const scenario = {
  id: "s1",
  version: "1",
  synthetic: { seed: 1, size_m: 500, relief_m: 20 },
  drones: [{ id: "d1", airframe: "quad", battery_wh: 100, home }],
  objective: {
    pattern: "expanding_square",
    spec: {
      pattern: "expanding_square",
      speed_mps: 8,
      altitude: { mode: "agl", value_m: 40 },
      datum: home,
      track_spacing_m: 30,
      legs: 8,
    },
  },
  comms: {
    model: "gilbert_elliott",
    p_gb: 0.02,
    p_bg: 0.3,
    loss_good: 0.01,
    loss_bad: 0.9,
    latency_ms: 80,
    range_m: 2000,
  },
  envelope: {
    hard_fence: ring,
    no_fly: [],
    agl_band_m: [10, 60],
    battery_floor: { mode: "dynamic_rth", margin_pct: 20 },
    t_link_max_s: 60,
    sigma_max_m: 5,
    landing_sites: [home],
    allowed: ["continue", "rth", "land_now"],
    objective_priority: [],
  },
  obs_spec: { fields: ["pos"], length: 3 },
  action_spec: { kind: "waypoint_proposal", length: 3 },
  budget: { t_max_s: 600 },
};

const event = {
  t_s: 5,
  drone_id: "d1",
  group: "gnss",
  kind: "spoofing",
  params: {},
  duration_s: null,
};

const record = {
  scenario_id: "s1",
  schedule_id: "f1",
  seed: 7,
  layout_id: "a",
  arm: "baseline",
  engine_version: "0.1.0",
  interface_version: "0.4.0-draft",
  P: 0.8,
  P_pre: 0.9,
  P_dmg: 0.5,
  P_t: { dt_s: 1, pre: [0.9], dmg: [0.5], rec: [0.8] },
  P_minus_i: { d1: 0.6 },
  breaches: 0,
  per_drone: [],
  telemetry_path: "t.jsonl",
};

describe("SwarmScenario", () => {
  const ok = (v: unknown) => SwarmScenario.safeParse(v).success;

  it("accepts a synthetic or a site pack scenario, not both or neither", () => {
    const { synthetic, ...rest } = scenario;
    expect(ok(scenario)).toBe(true);
    expect(ok({ ...rest, site_pack_id: "yosemite" })).toBe(true);
    expect(ok({ ...scenario, site_pack_id: "yosemite" })).toBe(false);
    expect(ok(rest)).toBe(false);
  });

  it("takes 1 to 16 drones and matching objective patterns", () => {
    const d = scenario.drones[0];
    expect(ok({ ...scenario, drones: [] })).toBe(false);
    expect(ok({ ...scenario, drones: Array(17).fill(d) })).toBe(false);
    expect(
      ok({
        ...scenario,
        objective: { ...scenario.objective, pattern: "area_survey" },
      }),
    ).toBe(false);
  });
});

describe("fault schedule", () => {
  it("checks that the kind belongs to the group", () => {
    expect(FaultEvent.safeParse(event).success).toBe(true);
    expect(FaultEvent.safeParse({ ...event, group: "comms" }).success).toBe(
      false,
    );
    const schedule = { id: "f1", held_out: true, events: [event] };
    expect(FaultSchedule.safeParse(schedule).success).toBe(true);
  });
});

describe("RunRecord", () => {
  it("accepts raw data and both arm forms", () => {
    expect(RunRecord.safeParse(record).success).toBe(true);
    const arm = `learned:${"a".repeat(64)}`;
    expect(RunRecord.safeParse({ ...record, arm }).success).toBe(true);
    expect(RunRecord.safeParse({ ...record, arm: "external" }).success).toBe(
      true,
    );
    expect(RunRecord.safeParse({ ...record, arm: "other" }).success).toBe(
      false,
    );
  });

  it("requires the INTERFACE-01 version", () => {
    const { interface_version, ...rest } = record;
    expect(RunRecord.safeParse(rest).success).toBe(false);
  });

  it("has no D_H or G fields", () => {
    const keys = Object.keys(RunRecord.shape);
    expect(keys).not.toContain("D_H");
    expect(keys).not.toContain("G");
    expect(RunRecord.safeParse({ ...record, G: 0 }).success).toBe(false);
    expect(RunRecord.safeParse({ ...record, D_H: 0 }).success).toBe(false);
  });
});

describe("schemas/interface-01", () => {
  const dir = join(process.cwd(), "schemas", "interface-01");
  const exported = {
    "fault-event.schema.json": FaultEvent,
    "fault-schedule.schema.json": FaultSchedule,
    "run-record.schema.json": RunRecord,
    "swarm-scenario.schema.json": SwarmScenario,
  };

  it("equal a fresh export (drift check)", () => {
    expect(readdirSync(dir).sort()).toEqual(Object.keys(exported).sort());
    for (const [file, schema] of Object.entries(exported)) {
      const json = z.toJSONSchema(schema, {
        target: "draft-2020-12",
        io: "input",
      });
      expect(readFileSync(join(dir, file), "utf8")).toBe(
        `${JSON.stringify(json, null, 2)}\n`,
      );
    }
  });
});
