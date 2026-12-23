// Shared benchmark input: a 1 km x 1 km survey at 2 cm GSD over a 60 m hill on a 201x201 DEM.
export const HOME = { lat: 47.397742, lon: 8.545594 };
const M = (6_371_008.8 * Math.PI) / 180;
const at = (e: number, n: number) => ({
  lat: HOME.lat + n / M,
  lon: HOME.lon + e / (M * Math.cos((HOME.lat * Math.PI) / 180)),
});

export function benchInput() {
  const rows = 201,
    cols = 201,
    dlat = 0.00008,
    dlon = 0.00012;
  const lat0 = HOME.lat - 0.002,
    lon0 = HOME.lon - 0.003;
  const heights_m: number[] = [];
  for (let r = 0; r < rows; r++)
    for (let c = 0; c < cols; c++) {
      const n = (lat0 + r * dlat - HOME.lat) * M - 500;
      const e =
        (lon0 + c * dlon - HOME.lon) *
          M *
          Math.cos((HOME.lat * Math.PI) / 180) -
        500;
      heights_m.push(400 + 60 * Math.exp(-(e * e + n * n) / (2 * 200 * 200)));
    }
  return {
    spec: {
      pattern: "area_survey",
      area: [at(0, 0), at(1000, 0), at(1000, 1000), at(0, 1000)],
      camera: {
        sensor_w_mm: 13.2,
        sensor_h_mm: 8.8,
        focal_mm: 8.8,
        image_w_px: 5472,
        image_h_px: 3648,
      },
      altitude: { gsd_cm: 2.5 },
      front_overlap: 0.75,
      side_overlap: 0.65,
      heading_deg: 0,
      speed_mps: 12,
      terrain_follow: true,
      terrain_step_m: 50,
    },
    home: HOME,
    terrain: { kind: "grid", lat0, lon0, dlat, dlon, rows, cols, heights_m },
    max_waypoints: 999,
  };
}
