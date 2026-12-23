import type { Grid } from "./terrain-mesh";

export const HOME = { lat: 47, lon: 8 };

/** 3x3 ramp rising 10 m per column to the east, home on the west edge. */
export const RAMP: Grid = {
  kind: "grid",
  lat0: 47,
  lon0: 8,
  dlat: 0.001,
  dlon: 0.001,
  rows: 3,
  cols: 3,
  heights_m: [100, 110, 120, 100, 110, 120, 100, 110, 120],
};
