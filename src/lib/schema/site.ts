// Site packs under public/sites/<id>/ (PLAN-11 §5), written by sim/droneos_sim/world.
import { z } from "zod";
import { Terrain } from "./engine";
import { LatLon, Ring } from "./geo";
import { NoFlyZone, SiteId } from "./scenario";

const text = z.string().min(1).max(500);
const lat = LatLon.shape.lat;
const lon = LatLon.shape.lon;

export const Regulatory = z
  .object({ flight_prohibited: z.boolean(), authority: text, note: text })
  .strict();
export type Regulatory = z.infer<typeof Regulatory>;

export const DisplayLayer = z
  .object({
    id: SiteId,
    kind: z.enum(["orthoimagery", "scanned_topo"]),
    file: z.string().regex(/^display\/[a-z0-9][a-z0-9-]*\.jpg$/),
    bounds: z
      .object({ south: lat, west: lon, north: lat, east: lon })
      .strict()
      .refine((b) => b.south < b.north && b.west < b.east),
    attribution: text,
  })
  .strict();
export type DisplayLayer = z.infer<typeof DisplayLayer>;

/** `site.json`. */
export const SitePack = z
  .object({
    id: SiteId,
    title: text,
    home: LatLon,
    geofence: Ring,
    no_fly: z.array(NoFlyZone).max(10),
    /** Above home, like `Constraints.ceiling_m`. */
    ceiling_m: z.number().positive(),
    /** `[min, max]` height above the ground under the aircraft. */
    agl_band_m: z
      .tuple([z.number().nonnegative(), z.number().positive()])
      .refine(([min, max]) => min < max),
    attribution: z.array(text).min(1),
    regulatory: Regulatory.optional(),
    display: z.array(DisplayLayer).max(10).optional(),
  })
  .strict();
export type SitePack = z.infer<typeof SitePack>;

/** `terrain.json` and `surface.json`. */
export const SiteTerrain = Terrain.refine(
  (t) => t.kind === "flat" || t.heights_m.length === t.rows * t.cols,
  { message: "heights_m must hold rows x cols values" },
);

/** `buildings.json`. */
export const SiteBuildings = z.array(
  z
    .object({
      id: z.string().min(1),
      // Not a `Ring`: real footprints can exceed its 100 vertices.
      footprint: z.array(LatLon).min(3),
      base_m: z.number(),
      height_m: z.number().positive(),
    })
    .strict(),
);
export type SiteBuildings = z.infer<typeof SiteBuildings>;
