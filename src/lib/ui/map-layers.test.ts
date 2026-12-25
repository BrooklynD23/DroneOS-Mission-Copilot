import { describe, expect, it } from "vitest";
import type { Terrain } from "../schema/engine";
import {
  areaDrawFeature,
  baseStyle,
  buildingsData,
  COLORS,
  hillshadeData,
  homeLegLayers,
  markerSpecs,
  overlayData,
  overlayLayers,
  ringFromGeoJSON,
  SELECT_FLAGS,
  siteLayers,
} from "./map-layers";

const ring = [
  { lat: 1, lon: 10 },
  { lat: 1, lon: 11 },
  { lat: 2, lon: 11 },
];
const wp = (id: string, lat: number, lon: number) => ({
  id,
  lat,
  lon,
  alt_m: 30,
  action: "none" as const,
  hold_s: 0,
});
const input = {
  home: { lat: 1, lon: 10 },
  geofence: ring,
  noFly: [{ id: "p", name: "Parking", ring }],
  area: ring,
  editableArea: false,
  path: [wp("wp1", 1, 10), wp("wp2", 1.5, 10.5), wp("wp3", 2, 11)],
  badWaypointIds: ["wp3"],
  pois: [{ id: "h", label: "HVAC", lat: 1.2, lon: 10.2, radius_m: 100 }],
};

describe("baseStyle", () => {
  it("is a raster style with visible OSM attribution and no glyphs or sprites", () => {
    const style = baseStyle("https://tile.example/{z}/{x}/{y}.png");
    expect(style).toMatchSnapshot();
    expect(style.glyphs).toBeUndefined();
    expect(style.sprite).toBeUndefined();
  });

  it("expands Leaflet-style {s} and {r} placeholders", () => {
    const source = baseStyle("https://{s}.t.example/{z}/{x}/{y}{r}.png").sources
      .basemap;
    expect(source && "tiles" in source ? source.tiles : []).toEqual([
      "https://a.t.example/{z}/{x}/{y}.png",
      "https://b.t.example/{z}/{x}/{y}.png",
      "https://c.t.example/{z}/{x}/{y}.png",
    ]);
  });
});

describe("overlay", () => {
  it("matches the layer specs", () => {
    expect(overlayLayers()).toMatchSnapshot();
  });

  it("closes rings in [lon, lat] order", () => {
    const fence = overlayData(input).geofence.features[0]?.geometry;
    expect(fence).toEqual({
      type: "Polygon",
      coordinates: [
        [
          [10, 1],
          [11, 1],
          [11, 2],
          [10, 1],
        ],
      ],
    });
  });

  it("flags only the legs that touch a violating waypoint", () => {
    const legs = overlayData(input).route.features;
    expect(legs.map((f) => f.properties?.violation)).toEqual([false, true]);
  });

  it("dashes violating legs in a different colour, not colour alone", () => {
    const layers = overlayLayers();
    const ok = layers.find((l) => l.id === "route");
    const bad = layers.find((l) => l.id === "route-violation");
    expect(ok?.type === "line" && ok.paint?.["line-dasharray"]).toBeFalsy();
    expect(bad?.type === "line" && bad.paint?.["line-dasharray"]).toBeTruthy();
  });

  it("leaves the area to the draw tool while it is editable", () => {
    expect(overlayData(input).area.features).toHaveLength(1);
    const editable = overlayData({ ...input, editableArea: true });
    expect(editable.area.features).toHaveLength(0);
  });

  it("draws a POI radius as a ring of that size", () => {
    const g = overlayData(input).pois.features[0]?.geometry;
    const north = g?.type === "Polygon" ? g.coordinates[0]?.[0] : undefined;
    // 100 m is about 0.0009 degrees of latitude
    expect((north?.[1] ?? 0) - 1.2).toBeCloseTo(0.0009, 5);
  });

  it("gives every violating waypoint a text label", () => {
    const marks = markerSpecs(input);
    expect(marks.find((m) => m.variant === "violation")).toMatchObject({
      text: "✗ 3",
      title: "Waypoint 3 violates a constraint",
      lngLat: [11, 2],
    });
    expect(marks.map((m) => m.text)).toEqual(
      expect.arrayContaining(["No-fly: Parking", "1", "2"]),
    );
    expect(marks.every((m) => m.title.length > 0)).toBe(true);
  });
});

describe("site layers", () => {
  const terrain: Terrain = {
    kind: "grid",
    lat0: 1,
    lon0: 10,
    dlat: 0.001,
    dlon: 0.001,
    rows: 101,
    cols: 101,
    // rises to the south-east, so it faces the north-west sun
    heights_m: Array.from(
      { length: 101 * 101 },
      (_, i) => (i % 101) * 20 - Math.floor(i / 101) * 20,
    ),
  };

  it("matches the layer specs", () => {
    expect(siteLayers()).toMatchSnapshot();
  });

  it("shades a decimated grid; a slope facing the sun is lit", () => {
    const cells = hillshadeData(terrain).features;
    expect(cells.length).toBe(50 * 50);
    expect(cells[0]?.properties?.light).toBe(true);
    expect(cells[0]?.properties?.opacity).toBeGreaterThan(0);
  });

  it("has no hillshade for flat terrain", () => {
    expect(hillshadeData({ kind: "flat", elev_m: 5 }).features).toEqual([]);
  });

  it("carries building heights for extrusion", () => {
    const data = buildingsData([
      { id: "b0", footprint: ring, base_m: 400, height_m: 9 },
    ]);
    expect(data.features[0]?.properties).toEqual({ height_m: 9 });
  });
});

describe("area drawing", () => {
  it("builds an open ring into a draw feature and reads it back", () => {
    const feature = areaDrawFeature("a", ring);
    expect(feature.properties.mode).toBe("polygon");
    expect(ringFromGeoJSON(feature.geometry.coordinates[0] ?? [])).toEqual(
      ring,
    );
  });

  it("rejects rings the schema rejects", () => {
    expect(
      ringFromGeoJSON([
        [10, 1],
        [11, 1],
        [10, 1],
      ]),
    ).toBeNull();
  });

  it("allows vertex editing but no self-intersection or whole-shape drag", () => {
    expect(SELECT_FLAGS.polygon.feature).toMatchObject({
      draggable: false,
      selfIntersectable: false,
      coordinates: { draggable: true, midpoints: true, deletable: true },
    });
  });
});

describe("way home", () => {
  const failing = { failing: true, label: "✗ Way home: 219 m above ground" };

  it("draws nothing extra unless asked", () => {
    expect(overlayData(input).homeLeg.features).toEqual([]);
    expect(markerSpecs(input)).toEqual(
      markerSpecs({ ...input, wayHome: undefined }),
    );
    expect(overlayLayers().map((l) => l.id)).not.toContain("home-leg-failing");
  });

  it("runs from the last waypoint to home", () => {
    const [leg] = overlayData({ ...input, wayHome: failing }).homeLeg.features;
    expect(leg?.geometry.coordinates).toEqual([
      [11, 2],
      [10, 1],
    ]);
  });

  it("is dashed as well as red when failing, and labelled", () => {
    const layers = homeLegLayers();
    const paint = (id: string) =>
      layers.find((l) => l.id === id)?.paint as Record<string, unknown>;
    expect(paint("home-leg-failing")["line-dasharray"]).toBeDefined();
    expect(paint("home-leg-failing")["line-color"]).toBe(COLORS.violation);
    // Offset: the leg home lies on the same ground track as the way out.
    // Clear of the 24 px waypoint markers.
    expect(paint("home-leg-failing")["line-offset"]).toBeGreaterThan(24);
    expect(markerSpecs({ ...input, wayHome: failing })).toContainEqual(
      expect.objectContaining({
        lngLat: [10.5, 1.5],
        text: `${failing.label}\n(drawn beside the way out)`,
        title: `${failing.label} (drawn beside the way out)`,
        variant: "violation",
      }),
    );
  });

  it("sets the label beside the line, on the side the line is offset to", () => {
    const label = markerSpecs({ ...input, wayHome: failing }).find((m) =>
      m.text.startsWith(failing.label),
    );
    // Heading south-west to home: the right-hand side is north-west.
    expect(label?.offset?.[0]).toBeLessThan(-100);
    expect(label?.offset?.[1]).toBeLessThan(0);
    const south = markerSpecs({
      ...input,
      home: { lat: 3, lon: 10 },
      wayHome: failing,
    }).find((m) => m.text.startsWith(failing.label));
    expect(south?.offset?.[0]).toBeGreaterThan(100);
  });

  it("is not drawn at all once it passes", () => {
    const ok = { failing: false, label: "Way home" };
    expect(markerSpecs({ ...input, wayHome: ok })).toEqual(markerSpecs(input));
    expect(overlayData({ ...input, wayHome: ok }).homeLeg.features).toEqual([]);
  });
});
