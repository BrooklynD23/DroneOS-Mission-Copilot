import { readdirSync, readFileSync } from "node:fs";
import { describe, expect, it, vi } from "vitest";
import demo from "@/data/scenarios/north-roof.json";
import { compileSpec } from "@/lib/repair/compile";
import { getScenario } from "@/lib/scenarios";
import { CompiledMission } from "@/lib/schema/mission-v2";
import { MissionSpec, PATTERNS } from "@/lib/schema/spec";
import { loadScenarioSite } from "@/lib/sites";
import { exportInput } from "@/lib/ui/spec-form";
import { createClient, type WorkerLike } from "./client";
import { type CompileInput, checkObstaclesWith } from "./index";
import { compile, validate } from "./server";
import { handleRequest, type WorkerResponse } from "./worker-handler";

const json = (path: string) => JSON.parse(readFileSync(path, "utf8"));
const specs = readdirSync("engine/fixtures/specs").map((file) => ({
  name: file.replace(".json", ""),
  raw: json(`engine/fixtures/specs/${file}`),
}));
const UNIMPLEMENTED = ["waypoints"];
const implemented = specs.filter((s) => !UNIMPLEMENTED.includes(s.name));
const site = (name: string) =>
  json(`engine/fixtures/compiled/sites/${name}.json`);
const input = (raw: unknown, on = "flat"): CompileInput => {
  const spec = raw as CompileInput["spec"];
  const mesh = spec.pattern === "viewpoint_3d" && {
    mesh: json("engine/fixtures/meshes/box.json"),
  };
  return { ...site(on), spec, ...mesh };
};

describe("Rust <-> zod drift", () => {
  it("covers every pattern", () => {
    expect(specs.map((s) => s.name).sort()).toEqual([...PATTERNS].sort());
  });

  it.each(implemented)("$name compiles and matches zod", ({ name, raw }) => {
    const out = compile(input(MissionSpec.parse(raw)));
    expect(CompiledMission.parse(out).pattern).toBe(name);
  });

  // A spec Rust could not read would fail with "invalid input" instead.
  it.each(specs.filter((s) => UNIMPLEMENTED.includes(s.name)))(
    "$name is read by Rust but has no compiler yet",
    ({ name, raw }) => {
      expect(() => compile(input(MissionSpec.parse(raw)))).toThrow(
        `pattern ${name} not implemented yet`,
      );
    },
  );

  it.each(
    implemented.flatMap((s) => [
      { ...s, on: "flat", file: s.name },
      { ...s, on: "hill", file: `${s.name}.hill` },
    ]),
  )("committed compiled/$file.json is current", ({ raw, on, file }) => {
    expect(compile(input(raw, on))).toEqual(
      json(`engine/fixtures/compiled/${file}.json`),
    );
  });
});

describe("server", () => {
  const orbit = specs.find((s) => s.name === "orbit")?.raw;
  const mission = {
    mission_id: "m",
    speed_mps: 5,
    waypoints: [
      {
        id: "wp1",
        lat: demo.home.lat,
        lon: demo.home.lon,
        alt_m: 500,
        action: "none" as const,
        hold_s: 0,
      },
    ],
    notes: [],
  };
  const where = { home: demo.home, constraints: demo.constraints };

  it("splits by battery into flights that zod accepts", () => {
    const out = compile({
      ...input({ ...orbit, laps: 5, modifiers: { split_by_battery: true } }),
      limits: {
        battery: { battery_wh: 15, cruise_power_w: 350, reserve_pct: 25 },
      },
    });
    expect(out.flights?.length).toBeGreaterThan(1);
  });

  it("warns about legs over limits.max_leg_m", () => {
    const out = compile({ ...input(orbit), limits: { max_leg_m: 1 } });
    expect(out.warnings).toContainEqual(
      expect.stringContaining("route breaks max_leg "),
    );
  });

  it("warns when a route breaks obstacle and surface clearance", () => {
    const base = input(orbit);
    const { home } = base;
    const d = 0.01;
    const out = compile({
      ...base,
      buildings: [
        {
          id: "tower",
          base_m: 400,
          height_m: 500,
          footprint: [
            { lat: home.lat - d, lon: home.lon - d },
            { lat: home.lat - d, lon: home.lon + d },
            { lat: home.lat + d, lon: home.lon + d },
            { lat: home.lat + d, lon: home.lon - d },
          ],
        },
      ],
      surface: { kind: "flat", elev_m: 900 },
      min_clearance_m: 5,
    });
    for (const code of ["obstacle_clearance", "surface_clearance"]) {
      expect(out.warnings).toContainEqual(
        expect.stringContaining(`route breaks ${code} `),
      );
    }
    expect(() => compile({ ...base, min_clearance_m: 0 })).toThrow(
      /min_clearance_m/,
    );
  });

  it("passes a camera yaw through where it is known", () => {
    const out = compile(input(orbit));
    expect(out.waypoints[0]?.yaw_deg).toBeGreaterThanOrEqual(0);
  });

  it("validates a mission", () => {
    const out = validate({ mission, site: where });
    expect(out.violations.map((v) => v.code)).toContain("ceiling");
  });

  it("returns the terrain codes of a 2.5D validation", () => {
    const out = validate({
      mission,
      site: where,
      terrain: { kind: "flat", elev_m: 0 },
      agl: { min_agl_m: 10, max_agl_m: 120 },
    });
    expect(out.violations.map((v) => v.code)).toContain("agl_ceiling");
  });

  it("rejects input that breaks the contract before the engine sees it", () => {
    expect(() => compile({ ...input(orbit), extra: 1 } as never)).toThrow(
      /extra/,
    );
    expect(() => validate({ mission } as never)).toThrow(/site/);
  });
});

describe("worker handler", () => {
  const binding = {
    compileMission: vi.fn(() => "{}"),
    validateMission: () => {
      throw new Error("boom");
    },
  };
  const orbit = specs.find((s) => s.name === "orbit")?.raw;

  it("re-parses the engine output", () => {
    const res = handleRequest(binding, {
      id: 1,
      op: "compile",
      input: input(orbit),
    });
    expect(res).toMatchObject({ id: 1, ok: false });
    expect(binding.compileMission).toHaveBeenCalledOnce();
  });

  it("turns a thrown error into a reply", () => {
    const res = handleRequest(binding, {
      id: 2,
      op: "validate",
      input: { mission: {}, site: {} } as never,
    });
    expect(res).toMatchObject({ id: 2, ok: false });
  });

  it("replies with the result", () => {
    const out = compile(input(orbit));
    const res = handleRequest(
      { ...binding, compileMission: () => JSON.stringify(out) },
      { id: 3, op: "compile", input: input(orbit) },
    );
    expect(res).toEqual({ id: 3, ok: true, result: out });
  });
});

describe("worker handler: spec and export", () => {
  const load = async () => {
    const { engineOf } = await import("./index");
    const wasm = await import("./pkg/droneos_engine_wasm");
    wasm.initSync({
      module: readFileSync("src/lib/engine/pkg/droneos_engine_wasm_bg.wasm"),
    });
    return { engineOf, wasm };
  };
  const spec = MissionSpec.parse(specs.find((s) => s.name === "orbit")?.raw);

  it("judges a spec exactly as the server does, site pack included", async () => {
    const { wasm } = await load();
    const scenario = getScenario("north-roof");
    if (!scenario) throw new Error("no scenario");
    const pack = await loadScenarioSite(scenario);
    const res = handleRequest(wasm, {
      id: 1,
      op: "spec",
      input: { spec, scenario, site: pack },
    });
    expect(res).toEqual({
      id: 1,
      ok: true,
      result: compileSpec(spec, scenario, pack),
    });
  });

  it("exports a file, and says so when the build cannot", async () => {
    const { wasm } = await load();
    const scenario = getScenario("north-roof");
    if (!scenario) throw new Error("no scenario");
    const compiled = compile(input(spec));
    const request = {
      id: 2,
      op: "export" as const,
      format: "qgc" as const,
      input: exportInput(scenario, undefined, compiled, spec.speed_mps),
    };
    const res = handleRequest(wasm, request);
    if (!res.ok) throw new Error(res.error);
    const text = new TextDecoder().decode(res.result as Uint8Array);
    expect(JSON.parse(text).notes).toContain("Not validated for flight.");
    expect(
      handleRequest(
        { compileMission: String, validateMission: String },
        request,
      ),
    ).toMatchObject({ ok: false });
  });

  it("refuses to check obstacles without the export", () => {
    expect(() =>
      checkObstaclesWith(
        { compileMission: String, validateMission: String },
        {} as never,
      ),
    ).toThrow("checkObstacles");
  });
});

describe("client", () => {
  function fake() {
    const sent: { id: number }[] = [];
    const worker: WorkerLike = {
      postMessage: (m) => sent.push(m as { id: number }),
      onmessage: null,
      onerror: null,
      terminate: vi.fn(),
    };
    const reply = (data: WorkerResponse) =>
      worker.onmessage?.({ data } as MessageEvent<WorkerResponse>);
    return { worker, sent, reply };
  }
  const some = input(specs[0]?.raw);

  it("matches replies to requests by id, in any order", async () => {
    const { worker, sent, reply } = fake();
    const client = createClient(worker);
    const a = client.compile(some);
    const b = client.validate({} as never);
    expect(new Set(sent.map((m) => m.id)).size).toBe(2);
    reply({ id: sent[1]?.id as number, ok: false, error: "bad" });
    reply({ id: sent[0]?.id as number, ok: true, result: "A" });
    reply({ id: 999, ok: true, result: "stray" });
    await expect(a).resolves.toBe("A");
    await expect(b).rejects.toThrow("bad");
  });

  it("rejects everything pending when the worker fails or is closed", async () => {
    const { worker } = fake();
    const client = createClient(worker);
    const a = client.compile(some);
    worker.onerror?.({ message: "no wasm" } as ErrorEvent);
    await expect(a).rejects.toThrow("no wasm");
    const b = client.compile(some);
    client.close();
    await expect(b).rejects.toThrow("closed");
    await expect(client.compile(some)).rejects.toThrow("closed");
    expect(worker.terminate).toHaveBeenCalled();
  });
});
