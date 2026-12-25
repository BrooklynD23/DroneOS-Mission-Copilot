// Every MapLibre source and layer spec of the editor, as pure functions.
import type {
  Feature,
  FeatureCollection,
  LineString,
  Polygon,
  Position,
} from "geojson";
import type { LayerSpecification, StyleSpecification } from "maplibre-gl";
import type { Building, Terrain } from "../schema/engine";
import { type LatLon, Ring } from "../schema/geo";
import type { Waypoint } from "../schema/mission";
import type { Poi } from "../schema/scenario";
import type { WayHome } from "./way-home";

export const COLORS = {
  fence: "#79b8ff",
  noFly: "#ff7b72",
  area: "#56d364",
  poi: "#e3b341",
  route: "#79b8ff",
  violation: "#ff7b72",
  building: "#8b949e",
} as const;

export type OverlayInput = {
  home: LatLon;
  geofence: readonly LatLon[];
  noFly: readonly { id: string; name: string; ring: readonly LatLon[] }[];
  area: readonly LatLon[];
  editableArea: boolean;
  path: readonly Waypoint[];
  badWaypointIds: readonly string[];
  pois: readonly Poi[];
  /** The leg from the last waypoint home; drawn only while it fails. */
  wayHome?: WayHome;
};

export type MarkerSpec = {
  lngLat: [number, number];
  text: string;
  title: string;
  variant: "home" | "nofly" | "poi" | "waypoint" | "violation";
  /** Pixels from `lngLat`, x right and y down. */
  offset?: [number, number];
};

const lngLat = (p: LatLon): [number, number] => [p.lon, p.lat];

const closed = (ring: readonly LatLon[]): Position[] => {
  const pts = ring.map(lngLat);
  return pts[0] ? [...pts, pts[0]] : pts;
};

const collection = <G extends Polygon | LineString>(
  features: Feature<G>[],
): FeatureCollection<G> => ({ type: "FeatureCollection", features });

const polygon = (
  coordinates: Position[],
  properties: Record<string, unknown> = {},
): Feature<Polygon> => ({
  type: "Feature",
  properties,
  geometry: { type: "Polygon", coordinates: [coordinates] },
});

/** A raster basemap only: no glyphs, sprites or external vector tiles. */
export function baseStyle(tileUrl: string): StyleSpecification {
  const url = tileUrl.replace("{r}", "");
  return {
    version: 8,
    sources: {
      basemap: {
        type: "raster",
        tiles: url.includes("{s}")
          ? ["a", "b", "c"].map((s) => url.replace("{s}", s))
          : [url],
        tileSize: 256,
        maxzoom: 19,
        attribution: "© OpenStreetMap contributors",
      },
    },
    layers: [{ id: "basemap", type: "raster", source: "basemap" }],
  };
}

const METRES_PER_DEGREE = 111_320;

function circle(c: LatLon, radiusM: number, steps = 32): Position[] {
  const dLat = radiusM / METRES_PER_DEGREE;
  const dLon = dLat / Math.cos((c.lat * Math.PI) / 180);
  const pts = Array.from({ length: steps }, (_, i): Position => {
    const a = (i / steps) * 2 * Math.PI;
    return [c.lon + dLon * Math.sin(a), c.lat + dLat * Math.cos(a)];
  });
  return [...pts, pts[0] as Position];
}

/**
 * `[[last waypoint, home]]` while the leg fails, else nothing: a passing one
 * beside the way out would only be a stub next to home.
 */
function homeLeg(input: OverlayInput): [number, number][][] {
  const last = input.path.at(-1);
  return input.wayHome?.failing && last
    ? [[lngLat(last), lngLat(input.home)]]
    : [];
}

// Beside the way out, which can lie on the same ground track, and clear of its
// waypoint markers.
const HOME_LEG_OFFSET_PX = 32;
// Half the label's width and a gap, so it sits beside the line, not on it.
const HOME_LABEL_PX = 140;

/** To the right of the leg's direction, where `line-offset` draws it. */
function homeLabelOffset([from, to]: [number, number][]): [number, number] {
  const [x0, y0] = from as [number, number];
  const [x1, y1] = to as [number, number];
  // screen axes: x east, y south
  const dx = (x1 - x0) * Math.cos((y0 * Math.PI) / 180);
  const dy = y0 - y1;
  const len = Math.hypot(dx, dy) || 1;
  const [nx, ny] = [-dy / len, dx / len];
  return [
    Math.round(Math.sign(nx || 1) * HOME_LABEL_PX),
    Math.round(ny * HOME_LEG_OFFSET_PX),
  ];
}

/** The layer for `overlayData().homeLeg`: dashed as well as red. */
export function homeLegLayers(): LayerSpecification[] {
  return [
    {
      id: "home-leg-failing",
      type: "line",
      source: "homeLeg",
      paint: {
        "line-color": COLORS.violation,
        "line-width": 4,
        "line-offset": HOME_LEG_OFFSET_PX,
        "line-dasharray": [2, 1],
      },
    },
  ];
}

export function overlayData(input: OverlayInput) {
  const bad = new Set(input.badWaypointIds);
  const legs = input.path.slice(1).map((to, i): Feature<LineString> => {
    const from = input.path[i] as Waypoint;
    return {
      type: "Feature",
      properties: { violation: bad.has(from.id) || bad.has(to.id) },
      geometry: {
        type: "LineString",
        coordinates: [lngLat(from), lngLat(to)],
      },
    };
  });
  return {
    geofence: collection([polygon(closed(input.geofence))]),
    nofly: collection(input.noFly.map((z) => polygon(closed(z.ring)))),
    // While editable, the draw tool renders the area and its handles.
    area: collection(input.editableArea ? [] : [polygon(closed(input.area))]),
    pois: collection(input.pois.map((p) => polygon(circle(p, p.radius_m)))),
    route: collection(legs),
    homeLeg: collection(
      homeLeg(input).map(
        (coordinates): Feature<LineString> => ({
          type: "Feature",
          properties: {},
          geometry: { type: "LineString", coordinates },
        }),
      ),
    ),
  };
}

export function overlayLayers(): LayerSpecification[] {
  const line = (
    id: string,
    source: string,
    color: string,
    width: number,
    dash?: number[],
  ): LayerSpecification => ({
    id,
    type: "line",
    source,
    paint: {
      "line-color": color,
      "line-width": width,
      ...(dash ? { "line-dasharray": dash } : {}),
    },
  });
  const fill = (
    id: string,
    source: string,
    color: string,
    opacity: number,
  ): LayerSpecification => ({
    id,
    type: "fill",
    source,
    paint: { "fill-color": color, "fill-opacity": opacity },
  });
  return [
    fill("nofly-fill", "nofly", COLORS.noFly, 0.2),
    line("nofly-line", "nofly", COLORS.noFly, 2, [3, 2]),
    line("geofence", "geofence", COLORS.fence, 2),
    fill("area-fill", "area", COLORS.area, 0.1),
    line("area-line", "area", COLORS.area, 2),
    line("pois", "pois", COLORS.poi, 1),
    {
      ...line("route", "route", COLORS.route, 3),
      filter: ["!", ["get", "violation"]],
    } as LayerSpecification,
    {
      ...line("route-violation", "route", COLORS.violation, 4, [2, 1]),
      filter: ["get", "violation"],
    } as LayerSpecification,
  ];
}

/** HTML labels: map text without a font server, and never colour alone. */
export function markerSpecs(input: OverlayInput): MarkerSpec[] {
  const bad = new Set(input.badWaypointIds);
  const centre = (ring: readonly LatLon[]): [number, number] => {
    const mean = (f: (p: LatLon) => number) =>
      ring.reduce((sum, p) => sum + f(p), 0) / ring.length;
    return [mean((p) => p.lon), mean((p) => p.lat)];
  };
  return [
    ...homeLeg(input).map((ends): MarkerSpec => {
      const [from, to] = ends;
      const label = input.wayHome?.label ?? "";
      const beside = "(drawn beside the way out)";
      const [a, b] = [from as [number, number], to as [number, number]];
      return {
        lngLat: [(a[0] + b[0]) / 2, (a[1] + b[1]) / 2],
        text: `${label}\n${beside}`,
        title: `${label} ${beside}`,
        variant: "violation",
        offset: homeLabelOffset(ends),
      };
    }),
    { lngLat: lngLat(input.home), text: "🏠", title: "Home", variant: "home" },
    ...input.noFly.map((z): MarkerSpec => {
      const label = `No-fly: ${z.name}`;
      return {
        lngLat: centre(z.ring),
        text: label,
        title: label,
        variant: "nofly",
      };
    }),
    ...input.pois.map(
      (p): MarkerSpec => ({
        lngLat: lngLat(p),
        text: "•",
        title: p.label,
        variant: "poi",
      }),
    ),
    ...input.path.map((w, i): MarkerSpec => {
      const violates = bad.has(w.id);
      return {
        lngLat: lngLat(w),
        text: violates ? `✗ ${i + 1}` : `${i + 1}`,
        title: violates
          ? `Waypoint ${i + 1} violates a constraint`
          : `Waypoint ${i + 1}`,
        variant: violates ? "violation" : "waypoint",
      };
    }),
  ];
}

const HILLSHADE_CELLS = 50;
const SUN_AZIMUTH = (315 * Math.PI) / 180;
const SUN_ALTITUDE = (45 * Math.PI) / 180;
// Display only: gentle sites would otherwise look flat.
const EXAGGERATION = 3;

/**
 * Lambertian shade of a terrain grid as polygons, so no raster-dem tiles.
 * ponytail: at most 50 x 50 cells; serve raster-dem tiles if sites get large.
 */
export function hillshadeData(terrain: Terrain): FeatureCollection<Polygon> {
  if (terrain.kind === "flat") return collection<Polygon>([]);
  const { lat0, lon0, dlat, dlon, rows, cols, heights_m } = terrain;
  const step = Math.max(
    1,
    Math.ceil((Math.max(rows, cols) - 1) / HILLSHADE_CELLS),
  );
  const h = (r: number, c: number) => heights_m[r * cols + c] as number;
  const metresLon = METRES_PER_DEGREE * Math.cos((lat0 * Math.PI) / 180);
  const sun = [
    Math.sin(SUN_AZIMUTH) * Math.cos(SUN_ALTITUDE),
    Math.cos(SUN_AZIMUTH) * Math.cos(SUN_ALTITUDE),
    Math.sin(SUN_ALTITUDE),
  ] as const;
  const cells: Feature<Polygon>[] = [];
  for (let r = 0; r < rows - 1; r += step) {
    const r1 = Math.min(r + step, rows - 1);
    for (let c = 0; c < cols - 1; c += step) {
      const c1 = Math.min(c + step, cols - 1);
      const east =
        ((h(r, c1) + h(r1, c1) - h(r, c) - h(r1, c)) * EXAGGERATION) /
        (2 * (c1 - c) * dlon * metresLon);
      const north =
        ((h(r1, c) + h(r1, c1) - h(r, c) - h(r, c1)) * EXAGGERATION) /
        (2 * (r1 - r) * dlat * METRES_PER_DEGREE);
      const shade =
        (sun[2] - east * sun[0] - north * sun[1]) / Math.hypot(east, north, 1);
      const diff = shade - sun[2];
      const [w, e] = [lon0 + c * dlon, lon0 + c1 * dlon];
      const [s, n] = [lat0 + r * dlat, lat0 + r1 * dlat];
      cells.push(
        polygon(
          [
            [w, s],
            [e, s],
            [e, n],
            [w, n],
            [w, s],
          ],
          { light: diff > 0, opacity: Math.min(Math.abs(diff), 0.5) },
        ),
      );
    }
  }
  return collection(cells);
}

export function buildingsData(
  buildings: readonly Building[],
): FeatureCollection<Polygon> {
  return collection(
    buildings.map((b) =>
      polygon(closed(b.footprint), { height_m: b.height_m }),
    ),
  );
}

export function siteLayers(): LayerSpecification[] {
  return [
    {
      id: "hillshade",
      type: "fill",
      source: "hillshade",
      paint: {
        "fill-color": ["case", ["get", "light"], "#ffffff", "#000000"],
        "fill-opacity": ["get", "opacity"],
        "fill-antialias": false,
      },
    },
    {
      id: "buildings",
      type: "fill-extrusion",
      source: "buildings",
      paint: {
        "fill-extrusion-color": COLORS.building,
        "fill-extrusion-height": ["get", "height_m"],
        "fill-extrusion-opacity": 0.7,
      },
    },
  ];
}

/** Vertex editing only: the area cannot be dragged whole or made to cross. */
export const SELECT_FLAGS = {
  polygon: {
    feature: {
      draggable: false,
      selfIntersectable: false,
      coordinates: { draggable: true, midpoints: true, deletable: true },
    },
  },
};

export function areaDrawFeature(id: string, ring: readonly LatLon[]) {
  return {
    id,
    type: "Feature" as const,
    properties: { mode: "polygon" },
    geometry: { type: "Polygon" as const, coordinates: [closed(ring)] },
  };
}

/** Closed [lon, lat] ring -> schema Ring; null if the schema rejects it. */
export function ringFromGeoJSON(coords: readonly Position[]): Ring | null {
  const parsed = Ring.safeParse(
    coords.slice(0, -1).map(([lon, lat]) => ({ lat, lon })),
  );
  return parsed.success ? parsed.data : null;
}
