import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";
import { getScenario, listScenarios } from "./scenarios";
import { SitePack } from "./schema/site";
import {
  fetchSiteFile,
  loadScenarioSite,
  loadSite,
  readSiteFile,
  SiteError,
  type SiteReader,
} from "./sites";

const PACKS = ["synthetic-hill", "synthetic-campus"];

const raw = (name: string): string =>
  readFileSync(`public/sites/synthetic-hill/${name}`, "utf8");

/** A reader over the hill pack with some files replaced (null = absent). */
const patched =
  (files: Record<string, string | null>): SiteReader =>
  async (_id, name) =>
    name in files ? (files[name] ?? null) : readSiteFile(_id, name);

const code = async (p: Promise<unknown>) => {
  const error = await p.then(
    () => undefined,
    (e: unknown) => e,
  );
  expect(error).toBeInstanceOf(SiteError);
  return (error as SiteError).code;
};

describe("committed site packs", () => {
  it.each(PACKS)("%s parses, with attribution and terrain", async (id) => {
    const pack = await loadSite(id);
    expect(SitePack.parse(pack.site).id).toBe(id);
    expect(pack.site).toMatchObject({
      ceiling_m: 120,
      agl_band_m: [5, 120],
      no_fly: [],
    });
    expect(pack.site.attribution.length).toBeGreaterThan(0);
    expect(pack.terrain.kind).toBe("grid");
    expect(pack.buildings.length).toBeGreaterThan(0);
    expect(pack.surface).toBeUndefined();
  });
});

describe("loadSite", () => {
  it("gives a typed error for an unknown id", async () => {
    expect(await code(loadSite("no-such-site"))).toBe("not_found");
  });

  it.each(["../replays", "A", "a/b", ""])("rejects the id %j", async (id) => {
    expect(await code(loadSite(id))).toBe("invalid_id");
  });

  it.each([
    ["site.json", "not json"],
    ["site.json", "{}"],
    ["terrain.json", null],
    ["buildings.json", "[{}]"],
    ["surface.json", "{}"],
  ])("rejects a pack with a bad %s", async (name, text) => {
    const read = patched({ [name]: text });
    expect(await code(loadSite("synthetic-hill", read))).toBe("invalid_pack");
  });

  it("rejects a site.json that names another pack", async () => {
    const read = patched({
      "site.json": raw("site.json").replace("synthetic-hill", "other"),
    });
    expect(await code(loadSite("synthetic-hill", read))).toBe("invalid_pack");
  });

  it("rejects a terrain grid with missing heights", async () => {
    const terrain = JSON.parse(raw("terrain.json"));
    terrain.heights_m.pop();
    const read = patched({ "terrain.json": JSON.stringify(terrain) });
    expect(await code(loadSite("synthetic-hill", read))).toBe("invalid_pack");
  });

  it("loads the optional surface grid", async () => {
    const read = patched({ "surface.json": raw("terrain.json") });
    const pack = await loadSite("synthetic-hill", read);
    expect(pack.surface).toEqual(pack.terrain);
  });
});

describe("readers", () => {
  it("fetches from /sites and maps 404 to absent", async () => {
    const urls: string[] = [];
    const read = fetchSiteFile(async (url) => {
      urls.push(url);
      return url.endsWith("surface.json")
        ? new Response(null, { status: 404 })
        : new Response(raw(url.split("/").at(-1) as string));
    });
    const pack = await loadSite("synthetic-hill", read);
    expect(pack.surface).toBeUndefined();
    expect(urls).toContain("/sites/synthetic-hill/site.json");
  });

  it("throws on other HTTP and file system failures", async () => {
    const read = fetchSiteFile(async () => new Response(null, { status: 500 }));
    await expect(loadSite("synthetic-hill", read)).rejects.toThrow("HTTP 500");
    await expect(readSiteFile("synthetic-hill", ".")).rejects.toThrow("EISDIR");
  });
});

describe("scenarios and packs", () => {
  it("loads terrain for a scenario with site_pack_id", async () => {
    const scenario = getScenario("north-roof");
    expect(scenario?.site_pack_id).toBe("synthetic-campus");
    const pack = scenario && (await loadScenarioSite(scenario));
    expect(pack?.terrain.kind).toBe("grid");
    expect(pack?.site.home).toEqual(scenario?.home);
  });

  it("leaves a scenario without a pack alone", async () => {
    const plain = listScenarios().filter((s) => !s.site_pack_id);
    expect(plain.length).toBeGreaterThan(0);
    for (const s of plain) {
      expect(await loadScenarioSite(s)).toBeNull();
    }
  });
});

describe("SitePack", () => {
  const site = () => JSON.parse(raw("site.json"));
  const layer = {
    id: "naip",
    kind: "orthoimagery",
    file: "display/naip.jpg",
    bounds: { south: 37.7, west: -119.6, north: 37.8, east: -119.5 },
    attribution: "USDA NAIP (public domain)",
  };
  const regulatory = {
    flight_prohibited: true,
    authority: "NPS RM-60 ch. 12; 36 CFR 1.5",
    note: "Simulation only.",
  };

  it("accepts the optional regulatory and display blocks", () => {
    const value = { ...site(), regulatory, display: [layer] };
    expect(SitePack.parse(value)).toEqual(value);
  });

  it.each([
    { agl_band_m: [120, 5] },
    { ceiling_m: 0 },
    { attribution: [] },
    { extra: 1 },
    { regulatory: { flight_prohibited: true } },
    { display: [{ ...layer, file: "../secret.jpg" }] },
  ])("rejects %j", (change) => {
    expect(SitePack.safeParse({ ...site(), ...change }).success).toBe(false);
  });
});
