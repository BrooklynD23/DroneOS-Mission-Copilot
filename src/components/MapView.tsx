"use client";

import type {
  GeoJSONSource,
  LayerSpecification,
  Marker,
  Map as MlMap,
} from "maplibre-gl";
import { useEffect, useRef, useState } from "react";
import type { TerraDraw } from "terra-draw";
import type { LatLon, Ring } from "../lib/schema/geo";
import type { Waypoint } from "../lib/schema/mission";
import type { Poi } from "../lib/schema/scenario";
import { SiteBuildings, SitePack, SiteTerrain } from "../lib/schema/site";
import { fetchSiteFile } from "../lib/sites";
import { boundsOf } from "../lib/ui/geo";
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
} from "../lib/ui/map-layers";
import type { WayHome } from "../lib/ui/way-home";
import styles from "./MapView.module.css";

type NoFly = { id: string; name: string; ring: Ring };
type MapLibre = typeof import("maplibre-gl");

export type MapViewProps = {
  tileUrl: string;
  /** Site pack whose terrain and buildings are drawn, if the scenario has one. */
  siteId?: string;
  home: LatLon;
  geofence: Ring;
  noFly: readonly NoFly[];
  area: Ring;
  editableArea: boolean;
  onAreaChange: (ring: Ring) => void;
  path: readonly Waypoint[];
  badWaypointIds: readonly string[];
  drone?: LatLon;
  pois: readonly Poi[];
  /** Draw the leg from the last waypoint home. */
  wayHome?: WayHome;
};

const AREA_ID = "00000000-0000-4000-8000-000000000001";

function markerElement(className: string | undefined, text: string, t: string) {
  const el = document.createElement("div");
  el.className = className ?? "";
  el.textContent = text;
  el.title = t;
  el.setAttribute("aria-label", t);
  return el;
}

/** Adds the sources and layers, or only updates data already on the map. */
function draw(
  map: MlMap,
  data: Record<string, GeoJSON.FeatureCollection>,
  layers: LayerSpecification[],
  attribution?: string,
) {
  for (const [id, value] of Object.entries(data)) {
    const source = map.getSource<GeoJSONSource>(id);
    if (source) source.setData(value);
    else map.addSource(id, { type: "geojson", data: value, attribution });
  }
  for (const layer of layers) {
    if (!map.getLayer(layer.id)) map.addLayer(layer);
  }
}

export function MapView(props: MapViewProps) {
  const el = useRef<HTMLDivElement>(null);
  const [ready, setReady] = useState<{
    ml: MapLibre;
    map: MlMap;
    terra: TerraDraw;
  } | null>(null);
  const onAreaChange = useRef(props.onAreaChange);
  onAreaChange.current = props.onAreaChange;
  const area = useRef(props.area);
  area.current = props.area;

  // Create the map once; MapLibre touches `window`, so import lazily.
  // biome-ignore lint/correctness/useExhaustiveDependencies: map is created once
  useEffect(() => {
    let cancelled = false;
    let map: MlMap | undefined;
    let terra: TerraDraw | undefined;
    (async () => {
      const ml = await import("maplibre-gl");
      const td = await import("terra-draw");
      const { TerraDrawMapLibreGLAdapter } = await import(
        "terra-draw-maplibre-gl-adapter"
      );
      if (cancelled || !el.current) return;
      // Served from our own origin, so the CSP needs no `blob:` worker.
      ml.setWorkerUrl(
        new URL(
          "maplibre-gl/dist/maplibre-gl-worker.mjs",
          import.meta.url,
        ).toString(),
      );
      const bounds = boundsOf([props.geofence, props.area]);
      const created = new ml.Map({
        container: el.current,
        style: baseStyle(props.tileUrl),
        center: [props.home.lon, props.home.lat],
        zoom: 15,
        ...(bounds
          ? {
              bounds: [
                [bounds[0][1], bounds[0][0]],
                [bounds[1][1], bounds[1][0]],
              ],
              fitBoundsOptions: { padding: 16 },
            }
          : {}),
        maxPitch: 60,
        attributionControl: { compact: false },
      });
      map = created;
      // Tilting (right-drag) shows the extruded buildings.
      created.addControl(new ml.NavigationControl({ visualizePitch: true }));
      created.once("style.load", () => {
        const editing = { color: COLORS.area, width: 2 } as const;
        terra = new td.TerraDraw({
          adapter: new TerraDrawMapLibreGLAdapter({ map: created }),
          modes: [
            new td.TerraDrawPolygonMode({
              styles: {
                fillColor: editing.color,
                fillOpacity: 0.1,
                outlineColor: editing.color,
                outlineWidth: editing.width,
              },
            }),
            new td.TerraDrawSelectMode({
              flags: SELECT_FLAGS,
              allowManualDeselection: false,
              styles: {
                selectedPolygonColor: editing.color,
                selectedPolygonFillOpacity: 0.1,
                selectedPolygonOutlineColor: editing.color,
                selectedPolygonOutlineWidth: editing.width,
                selectionPointWidth: 6,
                midPointWidth: 4,
              },
            }),
          ],
        });
        terra.start();
        setReady({ ml, map: created, terra });
      });
    })().catch((e) => console.error("MapView init failed", e));
    return () => {
      cancelled = true;
      terra?.stop();
      map?.remove();
      setReady(null);
    };
  }, []);

  // Terrain hillshade and buildings, under the mission overlays.
  useEffect(() => {
    if (!ready) return;
    const { map } = ready;
    // The previous site goes first; removing a source drops its attribution.
    for (const layer of siteLayers()) {
      if (map.getLayer(layer.id)) map.removeLayer(layer.id);
      if (map.getSource(layer.id)) map.removeSource(layer.id);
    }
    const id = props.siteId;
    if (!id) return;
    let cancelled = false;
    (async () => {
      const read = fetchSiteFile();
      const [site, terrain, buildings] = await Promise.all(
        ["site.json", "terrain.json", "buildings.json"].map(async (name) =>
          JSON.parse((await read(id, name)) ?? "null"),
        ),
      );
      if (cancelled) return;
      draw(
        map,
        {
          hillshade: hillshadeData(SiteTerrain.parse(terrain)),
          buildings: buildingsData(SiteBuildings.parse(buildings)),
        },
        [],
        SitePack.parse(site).attribution.join("; "),
      );
      const above = map.getLayer("nofly-fill") ? "nofly-fill" : undefined;
      for (const layer of siteLayers()) {
        if (!map.getLayer(layer.id)) map.addLayer(layer, above);
      }
    })().catch((e) => console.warn("Site layers unavailable", e));
    return () => {
      cancelled = true;
    };
  }, [ready, props.siteId]);

  const {
    home,
    geofence,
    noFly,
    editableArea,
    path,
    badWaypointIds,
    pois,
    drone,
    wayHome,
  } = props;
  const bad = badWaypointIds.join();

  // Redraw overlays on prop change without recreating the map.
  // biome-ignore lint/correctness/useExhaustiveDependencies: `bad` stands for badWaypointIds
  useEffect(() => {
    if (!ready) return;
    const { ml, map } = ready;
    const input = {
      home,
      geofence,
      noFly,
      area: props.area,
      editableArea,
      path,
      badWaypointIds,
      pois,
      wayHome,
    };
    draw(map, overlayData(input), [...overlayLayers(), ...homeLegLayers()]);
    const markers: Marker[] = markerSpecs(input).map((m) =>
      new ml.Marker({
        element: markerElement(styles[m.variant], m.text, m.title),
        offset: m.offset,
      })
        .setLngLat(m.lngLat)
        .addTo(map),
    );
    return () => {
      for (const m of markers) m.remove();
    };
  }, [
    ready,
    home,
    geofence,
    noFly,
    props.area,
    editableArea,
    path,
    bad,
    pois,
    wayHome?.failing,
    wayHome?.label,
  ]);

  // Keep the whole route in view: a violating waypoint can leave the geofence.
  useEffect(() => {
    if (!ready) return;
    const bounds = boundsOf([geofence, area.current, path]);
    if (!bounds) return;
    const [[south, west], [north, east]] = bounds;
    ready.map.fitBounds(
      [
        [west, south],
        [east, north],
      ],
      { padding: 24, animate: false },
    );
  }, [ready, geofence, path]);

  const droneMarker = useRef<Marker | null>(null);
  useEffect(() => {
    if (!ready || !drone) {
      droneMarker.current?.remove();
      droneMarker.current = null;
      return;
    }
    const at: [number, number] = [drone.lon, drone.lat];
    if (droneMarker.current) droneMarker.current.setLngLat(at);
    else {
      droneMarker.current = new ready.ml.Marker({
        element: markerElement(styles.drone, "🛸", "Drone"),
      })
        .setLngLat(at)
        .addTo(ready.map);
    }
  }, [ready, drone]);

  // Area editing: the draw tool owns the polygon while `editableArea`.
  const shown = useRef("");
  const syncArea = useRef<(ring: Ring) => void>(() => {});
  useEffect(() => {
    if (!ready || !editableArea) return;
    const { map, terra } = ready;
    const container = map.getContainer();
    // Vertex positions in pixels, for keyboard-free end-to-end tests.
    const report = () => {
      container.dataset.handles = terra
        .getSnapshot()
        .filter((f) => f.properties.selectionPoint)
        .map((f) => {
          const [lon, lat] = f.geometry.coordinates as [number, number];
          const p = map.project([lon, lat]);
          return `${Math.round(p.x)},${Math.round(p.y)}`;
        })
        .join(" ");
    };
    const load = (ring: Ring) => {
      shown.current = JSON.stringify(ring);
      terra.setMode("select");
      if (terra.hasFeature(AREA_ID)) terra.removeFeatures([AREA_ID]);
      const [result] = terra.addFeatures([areaDrawFeature(AREA_ID, ring)]);
      if (result?.valid) terra.selectFeature(AREA_ID);
      else console.warn("Area cannot be edited", result?.reason);
      report();
    };
    syncArea.current = (ring) => {
      if (JSON.stringify(ring) !== shown.current) load(ring);
    };
    // Drags, midpoint inserts and deletions all end with one of these events.
    let timer = 0;
    const commit = () => {
      clearTimeout(timer);
      timer = window.setTimeout(() => {
        const geometry = terra.getSnapshotFeature(AREA_ID)?.geometry;
        if (geometry?.type !== "Polygon") return;
        const ring = ringFromGeoJSON(geometry.coordinates[0] ?? []);
        report();
        // A ring the schema rejects (too many vertices) is undone.
        if (!ring) load(area.current);
        else if (JSON.stringify(ring) !== shown.current) {
          shown.current = JSON.stringify(ring);
          onAreaChange.current(ring);
        }
      });
    };
    const events = ["pointerup", "keyup", "contextmenu"] as const;
    for (const e of events) window.addEventListener(e, commit);
    map.on("move", report);
    load(area.current);
    return () => {
      clearTimeout(timer);
      for (const e of events) window.removeEventListener(e, commit);
      map.off("move", report);
      syncArea.current = () => {};
      delete container.dataset.handles;
      // The map may already be gone on unmount.
      if (terra.enabled) terra.clear();
    };
  }, [ready, editableArea]);

  // An area changed from outside (another scenario) replaces the drawn one.
  useEffect(() => syncArea.current(props.area), [props.area]);

  return (
    <div
      ref={el}
      className={styles.map}
      role="application"
      aria-label="Mission map: geofence, no-fly zones, area, path and drone"
    />
  );
}
