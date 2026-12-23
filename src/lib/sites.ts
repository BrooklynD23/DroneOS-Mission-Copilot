// Site-pack loader: from public/sites on disk in Node, over HTTP in the browser.
import type { z } from "zod";
import type { Terrain } from "./schema/engine";
import type { Scenario } from "./schema/scenario";
import { SiteId } from "./schema/scenario";
import { SiteBuildings, SitePack, SiteTerrain } from "./schema/site";

export type LoadedSite = {
  site: SitePack;
  terrain: Terrain;
  buildings: SiteBuildings;
  /** Top surface including canopy, when the pack has one. */
  surface?: Terrain;
};

export class SiteError extends Error {
  constructor(
    readonly code: "invalid_id" | "not_found" | "invalid_pack",
    message: string,
    options?: ErrorOptions,
  ) {
    super(message, options);
    this.name = "SiteError";
  }
}

/** The text of one pack file, or null when it does not exist. */
export type SiteReader = (id: string, name: string) => Promise<string | null>;

export const readSiteFile: SiteReader = async (id, name) => {
  // Not an import: the browser bundle must not see node:fs.
  const fs = process.getBuiltinModule("node:fs/promises");
  try {
    return await fs.readFile(
      `${process.cwd()}/public/sites/${id}/${name}`,
      "utf8",
    );
  } catch (e) {
    if ((e as NodeJS.ErrnoException).code === "ENOENT") return null;
    throw e;
  }
};

export const fetchSiteFile =
  (fetchFn: (url: string) => Promise<Response> = (u) => fetch(u)): SiteReader =>
  async (id, name) => {
    const res = await fetchFn(`/sites/${id}/${name}`);
    if (res.status === 404) return null;
    if (!res.ok) throw new Error(`${name}: HTTP ${res.status}`);
    return res.text();
  };

const defaultReader = (): SiteReader =>
  typeof window === "undefined" &&
  typeof process?.getBuiltinModule === "function"
    ? readSiteFile
    : fetchSiteFile();

function parse<T>(schema: z.ZodType<T>, name: string, text: string | null): T {
  if (text === null) throw new SiteError("invalid_pack", `${name} is missing`);
  try {
    return schema.parse(JSON.parse(text));
  } catch (cause) {
    throw new SiteError("invalid_pack", `${name} is invalid`, { cause });
  }
}

export async function loadSite(
  id: string,
  read: SiteReader = defaultReader(),
): Promise<LoadedSite> {
  if (!SiteId.safeParse(id).success) {
    throw new SiteError("invalid_id", "invalid site id");
  }
  const first = await read(id, "site.json");
  if (first === null) throw new SiteError("not_found", `unknown site: ${id}`);
  const site = parse(SitePack, "site.json", first);
  if (site.id !== id) {
    throw new SiteError("invalid_pack", `site.json is for ${site.id}`);
  }
  const [terrain, buildings, surface] = await Promise.all(
    ["terrain.json", "buildings.json", "surface.json"].map((n) => read(id, n)),
  );
  return {
    site,
    terrain: parse(SiteTerrain, "terrain.json", terrain ?? null),
    buildings: parse(SiteBuildings, "buildings.json", buildings ?? null),
    ...(surface == null
      ? {}
      : { surface: parse(SiteTerrain, "surface.json", surface) }),
  };
}

/** The pack a scenario names, or null: scenarios work without one. */
export async function loadScenarioSite(
  scenario: Scenario,
  read?: SiteReader,
): Promise<LoadedSite | null> {
  return scenario.site_pack_id ? loadSite(scenario.site_pack_id, read) : null;
}
