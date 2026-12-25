"use client";

import { useEffect, useMemo, useRef, useState } from "react";
import {
  CanvasTexture,
  Color,
  PerspectiveCamera,
  Scene,
  Sprite,
  SpriteMaterial,
  TextureLoader,
} from "three";
import { OrbitControls } from "three/addons/controls/OrbitControls.js";
import { WebGPURenderer } from "three/webgpu";
import { fovFor, type View, viewFor } from "../lib/view3d/camera";
import { type Drone, dronePoses } from "../lib/view3d/route";
import {
  attributionLines,
  buildObjects,
  describeScene,
  disposeObjects,
  openingView,
  placeDrones,
  poseAttribute,
  type SceneInput,
} from "../lib/view3d/scene";
import { ribbonObjects, swarmRibbons, type Track } from "../lib/view3d/swarm";
import { TOKENS } from "../lib/view3d/tokens";
import styles from "./Mission3D.module.css";

export type Mission3DProps = Omit<SceneInput, "layerId"> & {
  /** Replay tracks, one per drone; empty without a replay. */
  drones: readonly Drone[];
  /** Flown tracks drawn as one labelled ribbon per drone (swarm replay). */
  tracks?: readonly Track[];
  /** Replay time, seconds. */
  t: number;
};

// Text drawn to a canvas; constant size on screen.
function makeLabel(text: string, color: string): Sprite {
  const canvas = document.createElement("canvas");
  canvas.width = 512;
  canvas.height = 64;
  const g = canvas.getContext("2d");
  if (g) {
    g.font = "600 32px system-ui, sans-serif";
    g.textAlign = "center";
    g.textBaseline = "middle";
    g.lineWidth = 6;
    g.strokeStyle = TOKENS.bg;
    g.strokeText(text, 256, 32, 500);
    g.fillStyle = color;
    g.fillText(text, 256, 32, 500);
  }
  const sprite = new Sprite(
    new SpriteMaterial({
      map: new CanvasTexture(canvas),
      depthTest: false,
      sizeAttenuation: false,
    }),
  );
  sprite.scale.set(0.4, 0.05, 1);
  return sprite;
}

// At viewFor's distance the nearest tracks are cut off.
const backedOff = (view: View): View => ({
  ...view,
  position: view.target.map(
    (t, i) => t + 1.5 * ((view.position[i] ?? t) - t),
  ) as View["position"],
});

type Stage = {
  scene: Scene;
  camera: PerspectiveCamera;
  controls: OrbitControls;
};

export function Mission3D(props: Mission3DProps) {
  const host = useRef<HTMLDivElement>(null);
  const [stage, setStage] = useState<Stage | null>(null);
  const [failed, setFailed] = useState(false);
  const [layerId, setLayerId] = useState<string | undefined>();
  const [group, setGroup] = useState<ReturnType<typeof buildObjects> | null>(
    null,
  );
  const framed = useRef("");
  const { site, home, geofence, noFly, area, waypoints, violations, tracks } =
    props;
  const { wayHome } = props;

  // Renderer lifecycle. WebGPURenderer falls back to WebGL 2 by itself.
  useEffect(() => {
    const el = host.current;
    if (!el) return;
    let cancelled = false;
    let cleanup = () => {};
    (async () => {
      const renderer = new WebGPURenderer({ antialias: true });
      await renderer.init();
      if (cancelled) return renderer.dispose();
      renderer.setPixelRatio(Math.min(window.devicePixelRatio, 2));
      el.append(renderer.domElement);
      const scene = new Scene();
      scene.background = new Color(TOKENS.bg);
      const camera = new PerspectiveCamera(50, 1, 1, 10_000);
      camera.up.set(0, 0, 1); // before the controls: they read it once
      const controls = new OrbitControls(camera, renderer.domElement);
      const motion = window.matchMedia("(prefers-reduced-motion: reduce)");
      const applyMotion = () => {
        controls.enableDamping = !motion.matches;
      };
      applyMotion();
      motion.addEventListener("change", applyMotion);
      const resize = new ResizeObserver(() => {
        const { clientWidth: w, clientHeight: h } = el;
        if (!w || !h) return;
        renderer.setSize(w, h, false);
        camera.aspect = w / h;
        camera.fov = fovFor(camera.aspect);
        camera.updateProjectionMatrix();
      });
      resize.observe(el);
      renderer.setAnimationLoop(() => {
        controls.update();
        renderer.render(scene, camera);
      });
      cleanup = () => {
        renderer.setAnimationLoop(null);
        resize.disconnect();
        motion.removeEventListener("change", applyMotion);
        controls.dispose();
        renderer.dispose();
        renderer.domElement.remove();
      };
      setStage({ scene, camera, controls });
    })().catch((e) => {
      console.error("Mission3D init failed", e);
      setFailed(true);
    });
    return () => {
      cancelled = true;
      cleanup();
      framed.current = "";
      setStage(null);
    };
  }, []);

  const data = useMemo(
    () =>
      describeScene({
        site,
        home,
        geofence,
        noFly,
        area,
        waypoints,
        violations,
        layerId,
        wayHome,
      }),
    [
      site,
      home,
      geofence,
      noFly,
      area,
      waypoints,
      violations,
      layerId,
      wayHome,
    ],
  );

  const ribbons = useMemo(
    () => swarmRibbons(tracks ?? [], data.frame),
    [tracks, data.frame],
  );

  useEffect(() => {
    if (!stage) return;
    const loader = new TextureLoader();
    const next = buildObjects(data, {
      makeLabel,
      loadTexture: (url) => loader.load(url),
    });
    next.add(ribbonObjects(ribbons, makeLabel));
    stage.scene.add(next);
    setGroup(next);
    // Frame the geofence once; later edits keep the operator's viewpoint.
    const key = `${site?.site.id}:${home.lat},${home.lon}`;
    if (framed.current !== key) {
      framed.current = key;
      // Flown tracks are far smaller than the fence, so frame them if given.
      const view = ribbons.length
        ? backedOff(
            viewFor(new Float32Array(ribbons.flatMap((r) => [...r.positions]))),
          )
        : openingView(data);
      stage.camera.position.set(...view.position);
      stage.camera.near = view.near;
      stage.camera.far = view.far;
      stage.camera.updateProjectionMatrix();
      stage.controls.target.set(...view.target);
    }
    return () => {
      stage.scene.remove(next);
      disposeObjects(next);
    };
  }, [stage, data, ribbons, site, home]);

  const poses = dronePoses(props.drones, props.t, data.frame);
  useEffect(() => {
    if (group) placeDrones(group, poses, data.droneScale);
  });

  const layers = site?.site.display ?? [];
  const attribution = attributionLines(site, layerId);
  const bad = data.route.markers.filter((m) => m.bad);
  const way = data.route.wayHome;

  return (
    <section
      className={styles.view}
      aria-label="3D preview"
      data-testid="mission-3d"
      data-ready={group !== null}
      data-drones={poseAttribute(poses)}
      data-tracks={ribbons.map((r) => r.id).join(" ")}
      data-way-home={way && (way.failing ? "failing" : "ok")}
    >
      <div ref={host} className={styles.canvas} />
      <p className={styles.badge}>3D PREVIEW</p>
      {failed && (
        <p className={styles.error} role="alert">
          ✖ 3D view is not available in this browser. Use the 2D map.
        </p>
      )}
      {layers.length > 0 && (
        <fieldset className={styles.layers}>
          <legend>Map layer</legend>
          {[undefined, ...layers].map((l) => (
            <label key={l?.id ?? ""}>
              <input
                type="radio"
                name="mission-3d-layer"
                checked={layerId === l?.id}
                onChange={() => setLayerId(l?.id)}
              />
              {l ? l.kind.replace("_", " ") : "none"}
            </label>
          ))}
        </fieldset>
      )}
      {(bad.length > 0 || way?.failing) && (
        <ul className={styles.violations}>
          {way?.failing && <li>{way.label}</li>}
          {bad.map((m) => (
            <li key={m.id}>⚠ {m.label}</li>
          ))}
        </ul>
      )}
      {attribution.length > 0 && (
        <p className={styles.attribution}>{attribution.join(" · ")}</p>
      )}
    </section>
  );
}
