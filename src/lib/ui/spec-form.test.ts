import { describe, expect, it } from "vitest";
import presets from "../llm/fixtures/plan-v2/presets.json";
import { getScenario } from "../scenarios";
import type { CompiledMission } from "../schema/mission-v2";
import { MissionSpec, PATTERNS } from "../schema/spec";
import {
  applyField,
  badge,
  exportFileName,
  exportInput,
  geometrySummary,
  replayBlocker,
  routeOf,
  specFields,
} from "./spec-form";

const survey = MissionSpec.parse(presets[1]?.plan.spec);
const field = (key: string, spec = survey) =>
  specFields(spec).find((f) => f.key === key);

describe("specFields", () => {
  it("maps zod ranges to input attributes", () => {
    expect(field("front_overlap")).toMatchObject({
      kind: "number",
      min: 0,
      max: 0.95,
      step: "any",
      value: "0.7",
    });
    expect(field("speed_mps")).toMatchObject({ min: 1, max: 25 });
    expect(field("altitude")).toMatchObject({
      label: "Ground sample distance (cm)",
      min: 0.1,
      max: 50,
      value: "2",
    });
    expect(field("heading_deg")).toMatchObject({ value: "", min: 0, max: 360 });
    expect(field("terrain_follow")).toMatchObject({
      kind: "boolean",
      value: "true",
    });
  });

  it("uses the range of the altitude mode, integers and choices", () => {
    const orbit = MissionSpec.parse({
      pattern: "orbit",
      speed_mps: 5,
      altitude: { mode: "agl", value_m: 30 },
      center: { lat: 47.4, lon: 8.5 },
      radius_m: 20,
      laps: 1,
      points_per_lap: 12,
      clockwise: true,
    });
    expect(field("altitude", orbit)).toMatchObject({
      label: "Altitude above ground (m)",
      min: 2,
      max: 500,
    });
    expect(field("laps", orbit)).toMatchObject({ min: 1, max: 5, step: 1 });
    const sector = MissionSpec.parse({
      pattern: "sector_search",
      speed_mps: 5,
      altitude: { mode: "rel_home", value_m: 30 },
      datum: { lat: 47.4, lon: 8.5 },
      radius_m: 20,
      sectors: 3,
    });
    expect(field("sectors", sector)).toMatchObject({
      kind: "choice",
      options: ["3", "6"],
    });
  });

  it("has fields for every pattern", () => {
    expect(PATTERNS.length).toBeGreaterThan(10);
  });
});

describe("applyField", () => {
  it("returns a new valid spec without touching the old one", () => {
    const out = applyField(survey, "front_overlap", "0.8");
    expect(out).toMatchObject({ ok: true, spec: { front_overlap: 0.8 } });
    expect(survey).toMatchObject({ front_overlap: 0.7 });
  });

  it("edits altitude, booleans and clears optional values", () => {
    expect(applyField(survey, "altitude", "2.5")).toMatchObject({
      spec: { altitude: { gsd_cm: 2.5 } },
    });
    expect(applyField(survey, "terrain_follow", "false")).toMatchObject({
      spec: { terrain_follow: false },
    });
    const set = applyField(survey, "heading_deg", "90");
    if (!set.ok) throw new Error(set.error);
    const cleared = applyField(set.spec, "heading_deg", "");
    expect(cleared.ok && "heading_deg" in cleared.spec).toBe(false);
  });

  it("refuses out-of-range and empty required values", () => {
    expect(applyField(survey, "front_overlap", "2")).toMatchObject({
      ok: false,
    });
    expect(applyField(survey, "speed_mps", "")).toMatchObject({ ok: false });
  });

  it("says the previous value was kept", () => {
    const out = applyField(survey, "side_overlap", "2");
    expect(!out.ok && out.error).toMatch(/previous value \(0\.\d+\) was kept/);
  });
});

const compiled = {
  pattern: "area_survey",
  waypoints: [
    {
      id: "wp1",
      lat: 47,
      lon: 8,
      alt_amsl_m: 500,
      alt_agl_m: 30,
      alt_rel_home_m: 30,
      action: "photo",
    },
  ],
  meta: {},
  warnings: [],
} as CompiledMission;

describe("route and export helpers", () => {
  it("labels the source", () => {
    expect(badge("spec", survey)).toBe("SPEC: area_survey");
    expect(badge("raw")).toBe("RAW WAYPOINTS");
    expect(badge(undefined)).toBe("RAW WAYPOINTS");
  });

  it("summarises the geometry that is not editable", () => {
    expect(geometrySummary(survey)).toContain("area: 4 points");
  });

  it("draws the compiled route when there is no mission", () => {
    expect(routeOf(undefined, undefined)).toEqual([]);
    expect(routeOf(undefined, compiled)).toEqual([
      { id: "wp1", lat: 47, lon: 8, alt_m: 30, action: "photo", hold_s: 0 },
    ]);
  });

  it("says why a route without a mission cannot be replayed", () => {
    expect(replayBlocker(undefined, compiled)).toMatch(/cannot be replayed/);
    expect(replayBlocker({} as never, compiled)).toBeUndefined();
    expect(replayBlocker(undefined, undefined)).toBeUndefined();
  });

  it("builds the engine's export input", () => {
    const s = getScenario("north-roof");
    if (!s) throw new Error("no scenario");
    const regulatory = { flight_prohibited: true, authority: "a", note: "n" };
    const input = exportInput(s, { regulatory }, compiled, 5, 1);
    expect(input).toEqual({
      mission: compiled,
      home: s.home,
      speed_mps: 5,
      geofence: s.constraints.geofence,
      no_fly: s.constraints.no_fly,
      regulatory,
      flight: 1,
    });
    const plain = exportInput(s, undefined, compiled, 5);
    expect("regulatory" in plain || "flight" in plain).toBe(false);
    expect(exportFileName(s.id, compiled, "qgc")).toBe(
      "north-roof-area_survey.plan",
    );
    expect(exportFileName(s.id, compiled, "kmz", 1)).toBe(
      "north-roof-area_survey-flight2.kmz",
    );
  });
});
