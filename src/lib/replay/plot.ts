import type { LatLon } from "../schema/geo";

/** Equirectangular fit of `points` into a box: north up, one scale. */
export function projector(
  points: readonly LatLon[],
  width: number,
  height: number,
  pad: number,
): (p: LatLon) => [number, number] {
  const lats = points.map((p) => p.lat);
  const lons = points.map((p) => p.lon);
  const south = Math.min(...lats);
  const north = Math.max(...lats);
  const west = Math.min(...lons);
  const east = Math.max(...lons);
  const k = Math.cos((((south + north) / 2) * Math.PI) / 180);
  const w = (east - west) * k;
  const h = north - south;
  const fit = Math.min(
    (width - 2 * pad) / (w || 1),
    (height - 2 * pad) / (h || 1),
  );
  const scale = w || h ? fit : 1;
  const left = (width - w * scale) / 2;
  const top = (height - h * scale) / 2;
  const round = (v: number) => Math.round(v * 10) / 10;
  return (p) => [
    round(left + (p.lon - west) * k * scale),
    round(top + (north - p.lat) * scale),
  ];
}
