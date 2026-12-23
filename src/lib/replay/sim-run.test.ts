import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";
import { loadSimRun } from "./sim-run";

const file = async (url: string) =>
  new Response(readFileSync(`public${url}`, "utf8"));

describe("loadSimRun", () => {
  it("parses both committed runs", async () => {
    expect((await loadSimRun("fault", file)).kind).toBe("fault");
    expect((await loadSimRun("swarm", file)).kind).toBe("swarm");
  });

  it("rejects an HTTP error, a wrong label and a wrong kind", async () => {
    await expect(
      loadSimRun("fault", async () => new Response("", { status: 404 })),
    ).rejects.toThrow("HTTP 404");
    const relabelled = async (url: string) =>
      new Response(
        (await (await file(url)).text()).replace("TIER A SIM", "PX4 SITL"),
      );
    await expect(loadSimRun("fault", relabelled)).rejects.toThrow();
    await expect(
      loadSimRun("fault", () => file("/sim-runs/swarm.json")),
    ).rejects.toThrow();
  });
});
