// Contingency envelope (PLAN-12 §4): approved with the route, enforced onboard.
import { z } from "zod";
import { LatLon, Ring } from "./geo";
import { NoFlyZone } from "./scenario";

const agl = z.number().min(0).max(500);

export const Envelope = z
  .object({
    hard_fence: Ring,
    no_fly: z.array(NoFlyZone).max(10),
    agl_band_m: z
      .tuple([agl, agl])
      .refine(([min, max]) => min < max, { message: "min must be below max" }),
    battery_floor: z
      .object({
        mode: z.literal("dynamic_rth"),
        margin_pct: z.number().min(0).max(90),
      })
      .strict(),
    t_link_max_s: z.number().positive().max(3600),
    sigma_max_m: z.number().positive().max(100),
    landing_sites: z.array(LatLon).max(20),
    allowed: z
      .array(
        z.enum([
          "continue",
          "continue_degraded",
          "skip_segment",
          "hold_for_link",
          "rth",
          "land_site",
          "land_now",
        ]),
      )
      .min(1)
      .max(7),
    objective_priority: z.array(z.string().min(1).max(64)).max(999),
  })
  .strict();
export type Envelope = z.infer<typeof Envelope>;
