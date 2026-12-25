// The closed shapes of WAVE-23. Gear and colours only: every object is strict,
// so a name, a face or anything else about a person is refused, not ignored.
import { z } from "zod";
import { LatLon } from "../schema/geo";

export const Item = z.enum([
  "jacket",
  "trousers",
  "hat",
  "helmet",
  "boots",
  "pack",
  "tent",
  "blanket",
]);

export const Colour = z.enum([
  "black",
  "white",
  "red",
  "green",
  "yellow",
  "blue",
  "brown",
  "orange",
  "pink",
  "purple",
  "grey",
]);

// The same limits as the finder's own check in find.py.
const UtcTime = z.iso.datetime().regex(/T\d\d:\d\d:\d\d(\.\d{1,6})?Z$/);
const MAX_RADIUS_M = 100_000;

export const Description = z
  .object({
    items: z
      .array(z.object({ item: Item, colour: Colour }).strict())
      .min(1)
      .max(8),
    last_known: z
      .object({
        ...LatLon.shape,
        radius_m: z.number().positive().max(MAX_RADIUS_M),
        time: UtcTime,
      })
      .strict(),
    made_up: z.literal(true),
  })
  .strict();
export type Description = z.infer<typeof Description>;

// Ids and file names are a letter and a number: no room for a name or a sentence.
const AlertId = z.string().regex(/^[a-z]\d{1,3}$/);
const Box = z
  .tuple([z.int(), z.int(), z.int(), z.int()])
  .refine(([x0, y0, x1, y1]) => x0 < x1 && y0 < y1, "an inverted box");

export const AlertStatus = z.enum([
  "waiting",
  "confirmed",
  "dismissed",
  "not_reviewed",
]);
export type AlertStatus = z.infer<typeof AlertStatus>;

export const Alert = z
  .object({
    id: AlertId,
    item: Item,
    colour: Colour,
    confidence: z.number().min(0).max(1),
    picture: z.string().regex(/^\/clues\/demo\/[a-z]\d{1,3}\.png$/),
    place: LatLon,
    seen_at: UtcTime,
    status: AlertStatus,
  })
  .strict();
export type Alert = z.infer<typeof Alert>;

const Search = z
  .object({
    id: z.string().regex(/^[a-z]$/),
    description: Description,
    alerts: z.array(Alert).max(200),
    /** The finder's box of each alert, in pixels of its picture. */
    boxes: z.record(AlertId, Box),
  })
  .strict()
  .refine(
    (s) =>
      Object.keys(s.boxes).every((id) => s.alerts.some((a) => a.id === id)),
    "a box without an alert",
  );
export type Search = z.infer<typeof Search>;

export const DemoManifest = z
  .object({
    made_up: z.literal(true),
    finder: z.enum(["baseline", "standout"]),
    height_m: z.number().positive(),
    picture_px: z.tuple([z.number(), z.number()]),
    searches: z.array(Search).min(1),
  })
  .strict()
  // Across searches too: an id names the alert's picture.
  .refine((d) => {
    const ids = d.searches.flatMap((s) => s.alerts.map((a) => a.id));
    return new Set(ids).size === ids.length;
  }, "a repeated alert id");
export type DemoManifest = z.infer<typeof DemoManifest>;

const Score = z.object({
  found_share: z.number().min(0).max(1),
  false_alerts_per_100_pictures: z.number().min(0),
});

/** The part of public/experiments/clues.json the screen quotes. */
export const Evaluation = z.object({
  made_up_pictures: z.literal(true),
  set: z.string(),
  seeds: z.tuple([z.number(), z.number()]),
  pictures: z.number().int().positive(),
  default_finder: z.enum(["baseline", "standout"]),
  demonstration_only: z.boolean(),
  finders: z.object({ baseline: Score, standout: Score }),
});
export type Evaluation = z.infer<typeof Evaluation>;
