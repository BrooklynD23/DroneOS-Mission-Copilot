import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";
import { latestOnly, loadSimRun } from "./sim-run";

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

describe("latestOnly", () => {
  const deferred = () => {
    let resolve: (v: string) => void = () => {};
    let reject: (e: Error) => void = () => {};
    const promise = new Promise<string>((a, b) => {
      resolve = a;
      reject = b;
    });
    return { promise, resolve, reject };
  };

  it("drops an older load that finishes after a newer one", async () => {
    const slow = deferred();
    const fast = deferred();
    const load = latestOnly((k: "slow" | "fast") =>
      k === "slow" ? slow.promise : fast.promise,
    );
    const first = load("slow");
    const second = load("fast");
    fast.resolve("b");
    slow.resolve("a");
    expect(await second).toBe("b");
    expect(await first).toBeNull();
  });

  it("swallows the failure of a superseded load, not of the latest", async () => {
    const old = deferred();
    const now = deferred();
    const load = latestOnly((k: number) => (k ? now.promise : old.promise));
    const first = load(0);
    const second = load(1);
    old.reject(new Error("old"));
    now.reject(new Error("now"));
    await expect(first).resolves.toBeNull();
    await expect(second).rejects.toThrow("now");
  });
});
