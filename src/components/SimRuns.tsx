"use client";

import dynamic from "next/dynamic";
import { useEffect, useMemo, useRef, useState } from "react";
import { buildTimeline, rungAt, rungSpans } from "../lib/replay/faults";
import { advance, type Speed } from "../lib/replay/player";
import { latestOnly, loadSimRun } from "../lib/replay/sim-run";
import {
  claimedButMissed,
  droneSamples,
  dropouts,
  legend,
  reassignments,
} from "../lib/replay/swarm";
import { buildContingency } from "../lib/report/contingency";
import type { SimRun, SwarmRun } from "../lib/schema/sim-run";
import { formatTime } from "../lib/ui/telemetry-format";
import { ContingencyReport } from "./ContingencyReport";
import { FaultTimeline } from "./FaultTimeline";
import { SimMap } from "./SimMap";
import styles from "./SimRuns.module.css";
import { SwarmLegend } from "./SwarmLegend";

const Mission3D = dynamic(
  () => import("./Mission3D").then((m) => m.Mission3D),
  { ssr: false, loading: () => <p>Loading 3D view…</p> },
);

const SPEEDS: readonly Speed[] = [1, 2, 4];
const NONE: never[] = [];
const KINDS = [
  ["fault", "Fault replay"],
  ["swarm", "Swarm replay"],
] as const;

/** What the 3D view needs; stable per run, so the scene is built once. */
function sceneOf(run: SimRun) {
  const common = {
    geofence: run.envelope.hard_fence,
    noFly: run.envelope.no_fly,
  };
  if (run.kind === "swarm") {
    return {
      ...common,
      home: (run.drones[0] as (typeof run.drones)[number]).home,
      waypoints: NONE,
      drones: droneSamples(run),
      tracks: run.drones.map((d, i) => ({
        id: d.id,
        track: run.tracks[i] ?? NONE,
      })),
    };
  }
  return {
    ...common,
    home: run.home,
    waypoints: run.route.map((w) => ({ ...w, alt_m: w.alt_agl_m })),
    drones: [
      {
        id: "d1",
        samples: run.samples.map((s) => ({ ...s, alt_m: s.agl_m })),
      },
    ],
    tracks: undefined,
  };
}

function missedHere(run: SwarmRun): string {
  const cells = claimedButMissed(run);
  if (cells.length === 0) return "";
  return ` (cell${cells.length > 1 ? "s" : ""} ${cells.join(", ")} here)`;
}

export function SimRuns() {
  const [run, setRun] = useState<SimRun | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [view, setView] = useState<"2d" | "3d">("2d");
  const [t, setT] = useState(0);
  const [playing, setPlaying] = useState(false);
  const [speed, setSpeed] = useState<Speed>(1);
  const tRef = useRef(0);
  const loader = useRef(
    latestOnly((kind: "fault" | "swarm") => loadSimRun(kind)),
  );
  const duration = run?.duration_s ?? 0;

  const seek = (next: number) => {
    tRef.current = next;
    setT(next);
  };
  const jump = (next: number) => {
    setPlaying(false);
    seek(next);
  };

  // Never starts by itself, so reduced motion needs no special case.
  useEffect(() => {
    if (!playing) return;
    let raf = 0;
    let last = performance.now();
    const frame = (now: number) => {
      const next = advance(tRef.current, now - last, speed, duration);
      last = now;
      tRef.current = next;
      setT(next);
      if (next >= duration) setPlaying(false);
      else raf = requestAnimationFrame(frame);
    };
    raf = requestAnimationFrame(frame);
    return () => cancelAnimationFrame(raf);
  }, [playing, speed, duration]);

  const load = async (kind: "fault" | "swarm") => {
    setError(null);
    setPlaying(false);
    try {
      const next = await loader.current(kind);
      // A later click has taken over.
      if (!next) return;
      seek(0);
      setRun(next);
    } catch (e) {
      console.warn("Simulator run unavailable", e);
      setRun(null);
      setError("Could not load this run. Reload the page and try again.");
    }
  };

  const scene = useMemo(() => (run ? sceneOf(run) : null), [run]);
  const fault = useMemo(() => {
    if (run?.kind !== "fault") return null;
    return {
      chips: buildTimeline(run.faults, run.duration_s),
      spans: rungSpans(run.decisions, run.duration_s),
      entries: buildContingency(run),
    };
  }, [run]);

  return (
    <section className={styles.runs} aria-labelledby="runs-heading">
      <h2 id="runs-heading">Recorded simulator runs</h2>
      <p>
        TIER A SIM: output of this project's own simulator, committed with the
        app. Simulation only, nothing measured on hardware. One run each, shown
        to explain behaviour; not evidence that it is better than anything.
      </p>
      <div className={styles.buttons}>
        {KINDS.map(([kind, name]) => (
          <button
            key={kind}
            type="button"
            aria-pressed={run?.kind === kind}
            onClick={() => load(kind)}
          >
            {name}
          </button>
        ))}
      </div>
      {error && <p role="alert">✖ {error}</p>}
      {run && scene && (
        <div className={styles.body}>
          <div>
            <fieldset className={styles.views}>
              <legend>Run view</legend>
              {(["2d", "3d"] as const).map((v) => (
                <label key={v}>
                  <input
                    type="radio"
                    name="run-view"
                    checked={view === v}
                    onChange={() => setView(v)}
                  />
                  {v === "2d" ? "2D plan" : "3D"}
                </label>
              ))}
            </fieldset>
            {view === "2d" ? (
              <SimMap run={run} t={t} />
            ) : (
              <div className={styles.view3d}>
                <Mission3D
                  key={run.kind}
                  site={null}
                  violations={NONE}
                  t={t}
                  {...scene}
                />
              </div>
            )}
          </div>
          <section className={styles.side} aria-label="Simulator run player">
            <p className={styles.badge} role="status">
              TIER A SIM · {run.scenario_id} · {run.schedule_id} · seed{" "}
              {run.seed} · {speed}×
            </p>
            <div className={styles.buttons}>
              <button
                type="button"
                onClick={() => {
                  if (t >= duration) seek(0);
                  setPlaying((p) => !p);
                }}
              >
                {playing ? "Pause" : "Play"}
              </button>
              {SPEEDS.map((s) => (
                <button
                  key={s}
                  type="button"
                  aria-pressed={s === speed}
                  onClick={() => setSpeed(s)}
                >
                  {s}×
                </button>
              ))}
            </div>
            <label>
              Run time: {formatTime(t)}
              <input
                className={styles.scrub}
                type="range"
                min={0}
                max={duration}
                step={0.1}
                value={t}
                aria-valuetext={`t = ${formatTime(t)}`}
                onChange={(e) => jump(Number(e.target.value))}
              />
            </label>
            {run.kind === "fault" && fault && (
              <>
                <FaultTimeline
                  chips={fault.chips}
                  spans={fault.spans}
                  duration={run.duration_s}
                  {...rungAt(run.decisions, t)}
                  onSeek={jump}
                />
                <p>
                  Result: {run.breaches.length} envelope breaches on the true
                  state, {run.end.replaceAll("_", " ")},{" "}
                  {Math.round(run.P * 100)} % of waypoints passed.
                </p>
                <p className={styles.note}>
                  Known limit: waypoint proposals combined with GNSS faults can
                  still breach the envelope in this simulator; this run has no
                  proposals. Motor health is assumed known and take-off is not
                  modelled.
                </p>
                <ContingencyReport entries={fault.entries} onSeek={jump} />
              </>
            )}
            {run.kind === "swarm" && (
              <>
                <SwarmLegend
                  entries={legend(run, t)}
                  dropouts={dropouts(run, t)}
                  reassignments={reassignments(run, t)}
                />
                <p>
                  Whole run: {Math.round(run.P * 100)} % of cells passed,{" "}
                  {run.breaches} envelope breaches, {run.collisions} collisions.
                  Arm: CBBA-lite baseline (E4 is not preregistered;
                  exploratory). The breach count covers fence, no-fly, ceiling,
                  empty battery and low flight outside a descent; a descent is
                  allowed wherever it happens.
                </p>
                <p className={styles.note}>
                  Known limits: a drone's position estimate can count a cell as
                  passed when it was not; the swarm never learns this, so it is
                  not reassigned{missedHere(run)}. A dropout is noticed when the
                  drone's sortie ends; waypoint proposals combined with GNSS
                  faults can still breach the envelope (none in this run).
                </p>
              </>
            )}
          </section>
        </div>
      )}
    </section>
  );
}
