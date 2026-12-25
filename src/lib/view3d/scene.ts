// Mission data -> scene description (pure) -> three objects. No renderer here:
// `Mission3D` owns that.
import {
  BufferAttribute,
  BufferGeometry,
  Color,
  ConeGeometry,
  DirectionalLight,
  DoubleSide,
  Group,
  HemisphereLight,
  InstancedMesh,
  LineBasicMaterial,
  LineSegments,
  type Material,
  Matrix4,
  Mesh,
  MeshBasicMaterial,
  MeshLambertMaterial,
  type Object3D,
  OctahedronGeometry,
  SRGBColorSpace,
  type Texture,
} from "three";
import type { LatLon, Ring } from "../schema/geo";
import type { Violation } from "../schema/validation";
import type { LoadedSite } from "../sites";
import type { WayHome } from "../ui/way-home";
import { buildBuildings } from "./buildings";
import { type View, viewFor } from "./camera";
import {
  buildOutline,
  buildRoute,
  type DronePose,
  type RouteData,
  type RouteWaypoint,
} from "./route";
import {
  type Bounds,
  buildCanopy,
  buildDrape,
  buildTerrainMesh,
  elevationAt,
  type Frame,
  flatGrid,
  type Grid,
  type MeshData,
  makeFrame,
} from "./terrain-mesh";
import { TOKENS } from "./tokens";

export type SceneInput = {
  site: LoadedSite | null;
  home: LatLon;
  geofence: Ring;
  noFly: readonly { name: string; ring: Ring }[];
  area?: Ring;
  waypoints: readonly RouteWaypoint[];
  violations: readonly Violation[];
  /** `display[].id` of the raster to drape. */
  layerId?: string;
  /** Draw the leg from the last waypoint home. */
  wayHome?: WayHome;
};
export type OutlineKind = "fence" | "nofly" | "area";
export type ZoneLabel = {
  kind: OutlineKind;
  text: string;
  position: [number, number, number];
};
export type SceneData = {
  frame: Frame;
  terrain: MeshData;
  drape: (MeshData & { url: string }) | null;
  canopy: MeshData | null;
  buildings: MeshData;
  route: RouteData;
  outlines: { kind: OutlineKind; positions: Float32Array }[];
  /** Text for each outline: a zone is never identified by colour alone. */
  zones: ZoneLabel[];
  droneScale: number;
};

const MAX_LABELS = 20;
// The drone is a 10 m cone: fine up to here, a speck on a larger site.
const SMALL_SITE_M = 1500;
const METRES_PER_DRONE_SCALE = 400;

function boundsAround(points: readonly LatLon[]): Bounds {
  const lats = points.map((p) => p.lat);
  const lons = points.map((p) => p.lon);
  return {
    south: Math.min(...lats),
    west: Math.min(...lons),
    north: Math.max(...lats),
    east: Math.max(...lons),
  };
}

function groundGrid(input: SceneInput): Grid {
  const t = input.site?.terrain;
  if (t?.kind === "grid") return t;
  return flatGrid(
    boundsAround([input.home, ...input.geofence, ...input.waypoints]),
    t ? elevationAt(t, input.home) : 0,
  );
}

/**
 * Label spots: the fence on its northern edge, the area on its southern edge,
 * a no-fly zone in its middle, so nested rings do not stack their text.
 */
function labelSpot(kind: OutlineKind, ring: Ring): LatLon {
  const mean = (points: readonly LatLon[]): LatLon => ({
    lat: points.reduce((sum, p) => sum + p.lat, 0) / points.length,
    lon: points.reduce((sum, p) => sum + p.lon, 0) / points.length,
  });
  if (kind === "nofly") return mean(ring);
  const edges = ring.map((a, i) => mean([a, ring[(i + 1) % ring.length] ?? a]));
  const north = kind === "fence" ? 1 : -1;
  return edges.reduce((best, p) => (north * (p.lat - best.lat) > 0 ? p : best));
}

export function describeScene(input: SceneInput): SceneData {
  const { site } = input;
  const grid = groundGrid(input);
  const frame = makeFrame(input.home, grid);
  const layer = site?.site.display?.find((l) => l.id === input.layerId);
  const drape = layer ? buildDrape(grid, frame, layer.bounds) : null;
  const corners = input.geofence.map(frame.xy);
  const span = (i: 0 | 1) =>
    Math.max(...corners.map((c) => c[i])) -
    Math.min(...corners.map((c) => c[i]));
  const across = Math.hypot(span(0), span(1));
  const rings: { kind: OutlineKind; text: string; ring: Ring }[] = [
    { kind: "fence", text: "FENCE", ring: input.geofence },
    ...input.noFly.map((z) => ({
      kind: "nofly" as const,
      text: `NO-FLY: ${z.name}`,
      ring: z.ring,
    })),
    ...(input.area
      ? [{ kind: "area" as const, text: "AREA", ring: input.area }]
      : []),
  ];
  return {
    frame,
    terrain: buildTerrainMesh(grid, frame),
    drape:
      drape && site && layer
        ? { ...drape, url: `/sites/${site.site.id}/${layer.file}` }
        : null,
    canopy:
      site?.surface?.kind === "grid"
        ? buildCanopy(site.surface, grid, frame)
        : null,
    buildings: buildBuildings(site?.buildings ?? [], frame),
    route: buildRoute(
      input.waypoints,
      input.violations,
      frame,
      grid,
      input.wayHome && { ...input.wayHome, home: input.home },
    ),
    droneScale: across > SMALL_SITE_M ? across / METRES_PER_DRONE_SCALE : 1,
    outlines: rings.map(({ kind, ring }) => ({
      kind,
      positions: buildOutline(ring, frame, grid),
    })),
    zones: rings.map(({ kind, text, ring }) => {
      const at = labelSpot(kind, ring);
      const z = elevationAt(grid, at) - frame.ground0 + 6;
      return { kind, text, position: [...frame.xy(at), z] };
    }),
  };
}

/** Frames the geofence, not the whole (much larger) terrain around it. */
export function openingView(data: SceneData): View {
  const terrain = viewFor(data.terrain.positions);
  const fence = data.outlines.find((o) => o.kind === "fence");
  if (!fence) return terrain;
  const view = viewFor(fence.positions);
  // Backed off: at viewFor's distance the near fence edge is cut off.
  const position = view.target.map(
    (t, i) => t + 1.4 * ((view.position[i] ?? t) - t),
  ) as View["position"];
  return { ...view, position, far: Math.max(view.far, terrain.far) };
}

export const attributionLines = (
  site: LoadedSite | null,
  layerId?: string,
): string[] => [
  ...(site?.site.attribution ?? []),
  ...(site?.site.display ?? [])
    .filter((l) => l.id === layerId)
    .map((l) => l.attribution),
];

function geometry(data: MeshData): BufferGeometry {
  const g = new BufferGeometry();
  g.setAttribute("position", new BufferAttribute(data.positions, 3));
  if (data.uvs) g.setAttribute("uv", new BufferAttribute(data.uvs, 2));
  g.setIndex(new BufferAttribute(data.indices, 1));
  g.computeVertexNormals();
  return g;
}

// Height ramp, so relief reads without a raster.
function shadeByHeight(g: BufferGeometry): void {
  const p = g.getAttribute("position");
  let min = Infinity;
  let max = -Infinity;
  for (let i = 0; i < p.count; i++) {
    min = Math.min(min, p.getZ(i));
    max = Math.max(max, p.getZ(i));
  }
  const low = new Color(TOKENS.terrainLow);
  const high = new Color(TOKENS.terrainHigh);
  const colors = new Float32Array(p.count * 3);
  const c = new Color();
  for (let i = 0; i < p.count; i++) {
    c.lerpColors(low, high, (p.getZ(i) - min) / (max - min || 1));
    colors.set([c.r, c.g, c.b], i * 3);
  }
  g.setAttribute("color", new BufferAttribute(colors, 3));
}

function mesh(name: string, data: MeshData, material: Material): Mesh {
  const m = new Mesh(geometry(data), material);
  m.name = name;
  return m;
}

function lines(name: string, positions: Float32Array, color: string) {
  const g = new BufferGeometry();
  g.setAttribute("position", new BufferAttribute(positions, 3));
  const l = new LineSegments(g, new LineBasicMaterial({ color }));
  l.name = name;
  return l;
}

export type BuildOptions = {
  makeLabel?: (text: string, color: string) => Object3D;
  loadTexture?: (url: string) => Texture;
};

export function buildObjects(
  data: SceneData,
  options: BuildOptions = {},
): Group {
  const group = new Group();
  const sun = new DirectionalLight(0xffffff, 1.6);
  sun.position.set(-1, -1, 2);
  group.add(new HemisphereLight(TOKENS.ink, TOKENS.bg, 1.4), sun);

  const terrain = mesh(
    "terrain",
    data.terrain,
    new MeshLambertMaterial({ vertexColors: true }),
  );
  shadeByHeight(terrain.geometry);
  group.add(terrain);
  if (data.drape && options.loadTexture) {
    const map = options.loadTexture(data.drape.url);
    map.colorSpace = SRGBColorSpace;
    // Dimmed: the 1 px fence and no-fly lines vanish on a light raster.
    const material = new MeshBasicMaterial({ map, color: TOKENS.drapeTint });
    group.add(mesh("drape", data.drape, material));
  }
  const translucent = (color: string, opacity: number) =>
    new MeshBasicMaterial({
      color,
      opacity,
      transparent: true,
      depthWrite: false,
      side: DoubleSide,
    });
  if (data.canopy?.indices.length) {
    group.add(mesh("canopy", data.canopy, translucent(TOKENS.canopy, 0.45)));
  }
  if (data.buildings.indices.length) {
    group.add(
      mesh(
        "buildings",
        data.buildings,
        new MeshLambertMaterial({
          color: TOKENS.building,
          flatShading: true,
          side: DoubleSide,
        }),
      ),
    );
  }
  for (const o of data.outlines) {
    group.add(lines(`outline:${o.kind}`, o.positions, TOKENS[o.kind]));
  }
  for (const zone of data.zones) {
    const label = options.makeLabel?.(zone.text, TOKENS[zone.kind]);
    if (!label) continue;
    label.position.set(...zone.position);
    group.add(label);
  }

  const { ribbon, curtains, drops, markers } = data.route;
  if (ribbon.indices.length) {
    const m = mesh(
      "ribbon",
      ribbon,
      new MeshBasicMaterial({ vertexColors: true, side: DoubleSide }),
    );
    m.geometry.setAttribute("color", new BufferAttribute(ribbon.colors, 3));
    group.add(m, mesh("curtains", curtains, translucent(TOKENS.route, 0.15)));
  }
  const way = data.route.wayHome;
  if (way) {
    const material = new MeshBasicMaterial({
      color: way.color,
      side: DoubleSide,
    });
    group.add(
      mesh("way-home", way.ribbon, material),
      lines("way-home-heights", way.sticks, way.color),
    );
    const label = way.failing && options.makeLabel?.(way.label, way.color);
    if (label) {
      label.position.set(way.labelAt[0], way.labelAt[1], way.labelAt[2] + 40);
      group.add(label);
    }
  }
  if (markers.length) {
    group.add(lines("drops", drops, TOKENS.mute));
    const dots = new InstancedMesh(
      new OctahedronGeometry(2.5),
      new MeshBasicMaterial(),
      markers.length,
    );
    dots.name = "markers";
    const at = new Matrix4();
    const color = new Color();
    for (const [i, m] of markers.entries()) {
      // Violations are bigger as well as red and labelled.
      const s = m.bad ? 1.8 : 1;
      at.makeScale(s, s, s).setPosition(...m.position);
      dots.setMatrixAt(i, at);
      dots.setColorAt(i, color.set(m.color));
    }
    group.add(dots);
    for (const m of markers.filter((x) => x.bad).slice(0, MAX_LABELS)) {
      const label = options.makeLabel?.(m.label, m.color);
      if (!label) continue;
      label.position.set(m.position[0], m.position[1], m.position[2] + 8);
      group.add(label);
    }
  }
  return group;
}

/** One cone per pose, added, moved and removed by id. */
export function placeDrones(
  group: Group,
  poses: readonly DronePose[],
  scale = 1,
): void {
  const wanted = new Set(poses.map((p) => `drone:${p.id}`));
  for (const child of [...group.children]) {
    if (child.name.startsWith("drone:") && !wanted.has(child.name)) {
      disposeObjects(child);
      group.remove(child);
    }
  }
  for (const pose of poses) {
    const name = `drone:${pose.id}`;
    let drone = group.getObjectByName(name);
    if (!drone) {
      drone = new Mesh(
        new ConeGeometry(3, 10, 8).rotateZ(-Math.PI / 2), // nose along +x
        new MeshBasicMaterial({ color: TOKENS.drone }),
      );
      drone.name = name;
      group.add(drone);
    }
    drone.position.set(...pose.position);
    drone.scale.setScalar(scale);
    drone.rotation.z = pose.heading;
  }
}

export const poseAttribute = (poses: readonly DronePose[]): string =>
  poses
    .map((p) => `${p.id}:${p.position.map((v) => v.toFixed(1)).join(",")}`)
    .join(";");

export function disposeObjects(root: Object3D): void {
  root.traverse((o) => {
    const { geometry: g, material } = o as Mesh;
    // Sprites share one geometry inside three.
    if (!(o as { isSprite?: boolean }).isSprite) g?.dispose();
    for (const m of [material ?? []].flat()) {
      (m as MeshBasicMaterial).map?.dispose();
      m.dispose();
    }
  });
}
