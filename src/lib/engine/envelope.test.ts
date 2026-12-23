import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";
import { Envelope } from "@/lib/schema/envelope";
import { MissionSpec } from "@/lib/schema/spec";
import orbit from "../../../engine/fixtures/specs/orbit.json";
import { compile } from "./server";

describe("default envelope", () => {
  it("parses the engine's committed fixture", () => {
    const raw = JSON.parse(
      readFileSync("engine/fixtures/envelope/orbit.json", "utf8"),
    );
    expect(Envelope.parse(raw)).toEqual(raw);
  });

  it("comes out of compile when a site fence is given", () => {
    const home = { lat: 47.397742, lon: 8.545594 };
    const geofence = [
      { lat: 47.39, lon: 8.54 },
      { lat: 47.39, lon: 8.55 },
      { lat: 47.41, lon: 8.55 },
    ];
    const out = compile({
      spec: MissionSpec.parse(orbit),
      home,
      envelope_site: { geofence, no_fly: [], agl_band_m: [5, 120] },
    });
    expect(out.envelope?.hard_fence).toEqual(geofence);
  });
});
