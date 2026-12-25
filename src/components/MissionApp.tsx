"use client";

import dynamic from "next/dynamic";
import {
  useCallback,
  useEffect,
  useMemo,
  useReducer,
  useRef,
  useState,
} from "react";
import { getHealth, postPlan } from "@/lib/api-client";
import { checkLookAgain, lookAgainMission } from "@/lib/clues/look-again";
import type { Alert } from "@/lib/clues/schema";
import { startEngine } from "@/lib/engine/client";
import type { ExportFormat } from "@/lib/engine/worker-handler";
import {
  canAutoFix,
  exportBlocker,
  type FlowEvent,
  type FlowState,
  initialFlow,
  reduce,
} from "@/lib/flow";
import { buildRepairDiff } from "@/lib/repair";
import { loadReplay, type Replay, replayFromSynth } from "@/lib/replay/load";
import {
  advance,
  pickSource,
  type Speed,
  sampleAt,
  timeOfFrame,
} from "@/lib/replay/player";
import { synthReplay } from "@/lib/replay/synth";
import { buildReport } from "@/lib/report/report";
import type { Scenario } from "@/lib/schema/scenario";
import type { MissionSpec } from "@/lib/schema/spec";
import { type LoadedSite, loadScenarioSite } from "@/lib/sites";
import {
  exportFileName,
  exportInput,
  replayBlocker,
  routeOf,
} from "@/lib/ui/spec-form";
import { wayHomeOf } from "@/lib/ui/way-home";
import { ClueReview } from "./ClueReview";
import { ExportBar } from "./ExportBar";
import styles from "./MissionApp.module.css";
import { ModeBanner } from "./ModeBanner";
import { PlanPanel } from "./PlanPanel";
import { ReplayPlayer } from "./ReplayPlayer";
import { ReportPanel } from "./ReportPanel";
import { ReviewPanel } from "./ReviewPanel";
import { SimRuns } from "./SimRuns";
import { SpecPanel } from "./SpecPanel";

const MapView = dynamic(() => import("./MapView").then((m) => m.MapView), {
  ssr: false,
  loading: () => <p className={styles.mapLoading}>Loading map…</p>,
});

// three.js is only fetched when the operator opens the 3D view.
const Mission3D = dynamic(
  () => import("./Mission3D").then((m) => m.Mission3D),
  {
    ssr: false,
    loading: () => <p className={styles.mapLoading}>Loading 3D view…</p>,
  },
);

// This site's route has not been flown in the simulator (WAVE-21), and the
// replay, which only moves the drone along it, reads the battery too kindly.
const PLAN_ONLY_SITE = "baldy-south";
const PLAN_ONLY_TEXT =
  "Plan only. Not flown in the physics simulator. Calm air assumed.";

// The only scenario with demo pictures of possible matches.
const CLUE_SCENARIO = "baldy-south";

// Stable empties: a new array would rebuild the 3D scene on every replay tick.
const NONE: never[] = [];

// ponytail: playback state updates at 10 Hz; the drone marker has its own effect
// in MapView, so this can rise if the panels stay cheap enough.
const UI_TICK_MS = 100;

export type MissionAppProps = {
  scenarios: readonly Scenario[];
  tileUrl: string;
};

const PLACEHOLDER = {
  review:
    "Validator findings and the approval diff appear here before anything flies.",
  fly: "Replayed telemetry and map playback appear here once a mission is approved.",
  report: "The evidence-linked mission report appears here after playback.",
} as const;

function errorText(s: FlowState, notice: string | null): string | null {
  if (s.error?.code === "replay_miss")
    return `${s.error.message} Replay mode only knows the preset requests: use one of the preset buttons.`;
  return s.error?.message ?? notice;
}

export function MissionApp({ scenarios, tileUrl }: MissionAppProps) {
  const first = scenarios[0];
  if (!first) throw new Error("MissionApp requires at least one scenario");
  const [flow, dispatch] = useReducer(
    (s: FlowState, e: FlowEvent) => reduce(s, e),
    first.id,
    initialFlow,
  );
  const [liveAvailable, setLiveAvailable] = useState(false);
  const [accessCode, setAccessCode] = useState("");
  const [mode, setMode] = useState<"live" | "replay">("replay");
  const [model, setModel] = useState<string | undefined>();
  const [notice, setNotice] = useState<string | null>(null);
  const [replay, setReplay] = useState<Replay | null>(null);
  const [report, setReport] = useState<Replay["report"] | null>(null);
  const [t, setT] = useState(0);
  const [playing, setPlaying] = useState(false);
  const [speed, setSpeed] = useState<Speed>(1);
  const tRef = useRef(0);
  const [view, setView] = useState<"2d" | "3d">("2d");
  // The pack for the 3D view; `value` is absent when it failed to load.
  const [pack, setPack] = useState<{
    id: string;
    value?: LoadedSite | null;
  }>();

  // The alert whose look-again route is the planned one; the counter drops a
  // route that is still being checked when something else has been asked for.
  const [lookingAt, setLookingAt] = useState<string>();
  const lookRef = useRef(0);
  // Anything asked for later wins over a look-again still being checked.
  const cancelLook = () => {
    lookRef.current++;
  };
  const forgetLook = () => {
    cancelLook();
    setLookingAt(undefined);
  };
  // The panel stays once shown, hidden elsewhere, so decisions and the review
  // clock last as long as the page.
  const [cluesShown, setCluesShown] = useState(false);
  const [exportError, setExportError] = useState<string | null>(null);
  const engineRef = useRef<ReturnType<typeof startEngine> | null>(null);
  useEffect(() => () => engineRef.current?.close(), []);
  const engine = () => {
    engineRef.current ??= startEngine();
    return engineRef.current;
  };
  // A pack that fails to load is retried, never skipped.
  const siteRef = useRef(new Map<string, Promise<LoadedSite | null>>());
  const siteOf = (s: Scenario) => {
    let site = siteRef.current.get(s.id);
    if (!site) {
      site = loadScenarioSite(s);
      site.catch(() => siteRef.current.delete(s.id));
      siteRef.current.set(s.id, site);
    }
    return site;
  };

  const scenario = scenarios.find((s) => s.id === flow.scenarioId) ?? first;
  const planOnly = scenario.site_pack_id === PLAN_ONLY_SITE;
  const stats = flow.validation?.stats;
  // Replay mode plays a fixture, and this site's is written by make-baldy.ts.
  const planOnlyText =
    mode === "replay" && !lookingAt
      ? `${PLAN_ONLY_TEXT} Route made by a script.`
      : PLAN_ONLY_TEXT;
  const code = accessCode || undefined;
  const busy = flow.phase === "planning" || flow.phase === "repairing";

  useEffect(() => {
    getHealth().then((h) => setLiveAvailable(h.live_available));
  }, []);

  // biome-ignore lint/correctness/useExhaustiveDependencies: siteOf is cached per scenario
  useEffect(() => {
    if (view !== "3d") return;
    let cancelled = false;
    const done = (value?: LoadedSite | null) => {
      if (!cancelled) setPack({ id: scenario.id, value });
    };
    siteOf(scenario).then(done, (e) => {
      console.warn("Site pack unavailable", e);
      done();
    });
    return () => {
      cancelled = true;
    };
  }, [view, scenario]);

  const seek = useCallback((next: number) => {
    tRef.current = next;
    setT(next);
  }, []);

  const clearFlight = useCallback(() => {
    setReplay(null);
    setReport(null);
    setExportError(null);
    setPlaying(false);
    seek(0);
  }, [seek]);

  // Playback loop: rAF + advance(); React state updates throttled to UI_TICK_MS.
  const duration = replay?.manifest.duration_s ?? 0;
  useEffect(() => {
    if (!playing) return;
    let raf = 0;
    let last = performance.now();
    let shown = last;
    const frame = (now: number) => {
      const next = advance(tRef.current, now - last, speed, duration);
      last = now;
      tRef.current = next;
      if (next >= duration) {
        setT(next);
        setPlaying(false);
        dispatch({ type: "FLY_END" });
        return;
      }
      if (now - shown >= UI_TICK_MS) {
        shown = now;
        setT(next);
      }
      raf = requestAnimationFrame(frame);
    };
    raf = requestAnimationFrame(frame);
    return () => cancelAnimationFrame(raf);
  }, [playing, speed, duration]);

  const accept = (res: { mode: "live" | "replay"; model?: string }) => {
    setMode(res.mode);
    setModel(res.model);
  };

  const onPlan = async () => {
    if (flow.phase !== "idle") return;
    forgetLook();
    setNotice(null);
    dispatch({ type: "PLAN_START" });
    const res = await postPlan({
      op: "plan",
      scenario_id: scenario.id,
      request: flow.request.trim(),
      area: flow.area,
      access_code: code,
    });
    if (res.ok && res.validation && (res.mission || res.compiled)) {
      accept(res);
      dispatch({
        type: "PLAN_OK",
        compiled: res.compiled,
        mission: res.mission,
        validation: res.validation,
        source: res.source,
        spec: res.spec,
      });
    } else {
      dispatch({
        type: "FAIL",
        error: res.ok
          ? { code: "upstream", message: "Incomplete plan response" }
          : res.error,
      });
    }
  };

  // Both repairs run on the server: only it has the site pack to check against.
  const fix = async (method: "llm" | "deterministic") => {
    const before = routeOf(flow.mission, flow.compiled);
    const validation = flow.validation;
    if (before.length === 0 || !validation) return;
    if (method === "llm" && flow.round >= 2) return;
    cancelLook();
    const round = Math.min(flow.round + 1, 2) as 1 | 2;
    dispatch({
      type: method === "llm" ? "REPAIR_START" : "AUTOFIX_START",
    });
    const res = await postPlan({
      op: "repair",
      scenario_id: scenario.id,
      request: flow.request.trim(),
      ...(flow.spec ? { spec: flow.spec } : { mission: flow.mission }),
      method,
      round,
      access_code: code,
    });
    if (res.ok && res.validation && (res.mission || res.compiled)) {
      accept(res);
      dispatch({
        compiled: res.compiled,
        type: method === "llm" ? "REPAIR_OK" : "AUTOFIX_OK",
        mission: res.mission,
        validation: res.validation,
        source: res.source,
        spec: res.spec,
        diff: buildRepairDiff(
          method,
          method === "llm" ? round : 0,
          { waypoints: before },
          { waypoints: routeOf(res.mission, res.compiled) },
          validation,
          res.validation,
        ),
      });
    } else {
      dispatch({
        type: "FAIL",
        error: res.ok
          ? { code: "upstream", message: "Incomplete repair response" }
          : res.error,
      });
    }
  };
  const onRepair = () => fix("llm");
  const onAutoFix = () => fix("deterministic");

  const onSpec = async (spec: MissionSpec) => {
    cancelLook();
    dispatch({ type: "EDIT_SPEC", spec });
    clearFlight();
    try {
      const site = await siteOf(scenario);
      const out = await engine().spec({ spec, scenario, site });
      dispatch({ type: "EDIT_OK", spec, ...out });
    } catch (e) {
      const message = e instanceof Error ? e.message : String(e);
      dispatch({ type: "EDIT_FAIL", spec, message });
    }
  };

  const onExport = async (format: ExportFormat, flight?: number) => {
    const { compiled, spec } = flow;
    if (!compiled || !spec || exportBlocker(flow, planOnly)) return;
    setExportError(null);
    try {
      const site = await siteOf(scenario);
      const bytes = await engine().exportFile(
        exportInput(scenario, site?.site, compiled, spec.speed_mps, flight),
        format,
      );
      const link = document.createElement("a");
      link.href = URL.createObjectURL(new Blob([bytes]));
      link.download = exportFileName(scenario.id, compiled, format, flight);
      link.click();
      // Revoking at once can cancel the download in some browsers.
      setTimeout(() => URL.revokeObjectURL(link.href), 60_000);
    } catch (e) {
      setExportError(
        `Export failed: ${e instanceof Error ? e.message : String(e)}`,
      );
    }
  };

  const onApprove = async () => {
    const mission = flow.mission;
    if (flow.stale || !flow.validation?.ok) return;
    cancelLook();
    dispatch({ type: "APPROVE" });
    setNotice(null);
    // Split, long or fast routes have no mission: approved, but not replayed.
    if (!mission) return;
    try {
      const recorded = await loadReplay(scenario.id);
      let next: Replay;
      if (recorded && pickSource(mission, recorded.mission) === "recorded") {
        next = recorded;
      } else {
        const out = synthReplay({
          scenario,
          mission,
          created: new Date().toISOString(),
        });
        next = replayFromSynth(
          out,
          buildReport(scenario, mission.mission_id, out.telemetry),
        );
      }
      setReplay(next);
      setReport(next.report);
      seek(0);
      setSpeed(1);
      setPlaying(
        !window.matchMedia("(prefers-reduced-motion: reduce)").matches,
      );
      dispatch({ type: "FLY_START" });
      if (mode === "live") {
        const res = await postPlan({
          op: "report",
          scenario_id: scenario.id,
          mission,
          evidence: next.report.findings,
          access_code: code,
        });
        if (res.ok && res.report) setReport(res.report); // failure keeps template
      }
    } catch {
      setNotice("Could not load the replay. Reload the page and try again.");
    }
  };

  // A look-again route replaces the planned one. It goes to Review and stops
  // there: only Approve flies it.
  const onLookAgain = async (alert: Alert) => {
    const token = ++lookRef.current;
    try {
      const site = await siteOf(scenario);
      if (!site) throw new Error("no site pack");
      const mission = lookAgainMission(alert, scenario, site.terrain);
      const validation = await checkLookAgain(
        mission,
        scenario,
        site,
        engine().validate,
      );
      if (token !== lookRef.current) return;
      clearFlight();
      setNotice(null);
      dispatch({ type: "RESET" });
      dispatch({ type: "PLAN_START" });
      dispatch({ type: "PLAN_OK", mission, validation });
      setLookingAt(alert.id);
      document.getElementById("review")?.focus();
    } catch (e) {
      console.warn("Look-again route not checked", e);
      setNotice("The look-again route could not be checked. Nothing changed.");
    }
  };

  const onSeekFrame = (id: string) => {
    const at = replay && timeOfFrame(replay.frames, id);
    if (at === undefined || at === null) return;
    setPlaying(false);
    seek(at);
  };

  const flown = replay?.mission ?? flow.mission;
  const route = useMemo(
    () => routeOf(flown, flow.compiled),
    [flown, flow.compiled],
  );
  const drones = useMemo(
    () => (replay ? [{ id: "drone", samples: replay.samples }] : NONE),
    [replay],
  );
  const site = pack?.id === scenario.id ? pack : undefined;
  const violations = flow.validation?.violations;
  const flights = flow.compiled?.flights?.length;
  // Stable between replay ticks, so the 3D scene is not rebuilt.
  const wayHome = useMemo(
    () =>
      planOnly
        ? wayHomeOf(route.length, violations ?? NONE, flights)
        : undefined,
    [planOnly, route, violations, flights],
  );
  const badIds = (flow.validation?.violations ?? []).flatMap((v) =>
    v.waypoint_id ? [v.waypoint_id] : [],
  );
  const drone = replay ? sampleAt(replay.samples, t) : undefined;
  const idle = flow.phase === "idle";
  const reviewing = flow.phase === "review" && flow.validation;

  return (
    <div className={styles.layout}>
      <div className={styles.banner}>
        <ModeBanner mode={mode} model={model} />
        {planOnly && (
          <p className={styles.panel}>
            <span aria-hidden="true">⚠</span> <strong>{planOnlyText}</strong>
          </p>
        )}
      </div>
      <div className={styles.map}>
        <fieldset className={styles.views}>
          <legend className={styles.hidden}>Map view</legend>
          {(["2d", "3d"] as const).map((v) => (
            <button
              key={v}
              type="button"
              aria-pressed={view === v}
              onClick={() => setView(v)}
            >
              {v === "2d" ? "2D map" : "3D view"}
            </button>
          ))}
        </fieldset>
        {view === "2d" ? (
          <MapView
            tileUrl={tileUrl}
            siteId={scenario.site_pack_id}
            home={scenario.home}
            geofence={scenario.constraints.geofence}
            noFly={scenario.constraints.no_fly}
            area={flow.area ?? scenario.area}
            editableArea={idle}
            onAreaChange={(area) => dispatch({ type: "SET_AREA", area })}
            path={route}
            badWaypointIds={replay ? NONE : badIds}
            drone={drone}
            pois={scenario.pois}
            wayHome={wayHome}
          />
        ) : (
          <div className={styles.view3d}>
            {!site ? (
              <p className={styles.mapLoading}>Loading site…</p>
            ) : (
              <>
                {site.value === undefined && (
                  <p className={styles.mapLoading} role="alert">
                    ✖ Site pack could not be loaded: flat ground, no buildings.
                  </p>
                )}
                <Mission3D
                  key={scenario.id}
                  site={site.value ?? null}
                  home={scenario.home}
                  geofence={scenario.constraints.geofence}
                  noFly={scenario.constraints.no_fly}
                  area={flow.area ?? scenario.area}
                  waypoints={route}
                  violations={
                    replay ? NONE : (flow.validation?.violations ?? NONE)
                  }
                  drones={drones}
                  t={t}
                  wayHome={wayHome}
                />
              </>
            )}
          </div>
        )}
      </div>
      <div className={styles.panels}>
        <section
          id="plan"
          className={styles.panel}
          aria-labelledby="plan-heading"
        >
          <h2 id="plan-heading" className={styles.title}>
            Plan
          </h2>
          <PlanPanel
            scenarios={scenarios}
            scenarioId={scenario.id}
            request={flow.request}
            presets={scenario.preset_requests}
            liveAvailable={liveAvailable}
            accessCode={accessCode}
            busy={busy || !idle}
            error={errorText(flow, notice)}
            onScenario={(id) => {
              if (scenario.id === CLUE_SCENARIO) setCluesShown(true);
              forgetLook();
              clearFlight();
              setNotice(null);
              dispatch({ type: "SELECT_SCENARIO", scenarioId: id });
            }}
            onRequest={(request) => {
              // Or the look-again would arrive and wipe what was typed.
              cancelLook();
              dispatch({ type: "SET_REQUEST", request });
            }}
            onAccessCode={setAccessCode}
            onPlan={onPlan}
          />
          {!idle && !busy && (
            <button
              type="button"
              onClick={() => {
                forgetLook();
                clearFlight();
                setNotice(null);
                dispatch({ type: "RESET" });
              }}
            >
              Start over
            </button>
          )}
        </section>
        {(cluesShown || scenario.id === CLUE_SCENARIO) && (
          <section
            hidden={scenario.id !== CLUE_SCENARIO}
            className={styles.panel}
            aria-labelledby="matches-heading"
            id="matches"
          >
            <h2 id="matches-heading" className={styles.title}>
              Possible matches
            </h2>
            <ClueReview
              onLookAgain={onLookAgain}
              lookingAt={lookingAt}
              blocker={
                busy || flow.phase === "flying" || flow.phase === "approved"
                  ? "Look again is off until the planning or replay has finished."
                  : undefined
              }
            />
          </section>
        )}
        <section
          id="review"
          className={styles.panel}
          aria-labelledby="review-heading"
          tabIndex={-1}
        >
          <h2 id="review-heading" className={styles.title}>
            Review
          </h2>
          {lookingAt && (
            <p>
              Made-up demonstration: this route looks at a match on a made-up
              picture. One point over it, 30 m above the ground, then home.
              Nothing flies until you approve.
            </p>
          )}
          {flow.validation && flow.source && (
            <SpecPanel
              source={flow.source}
              spec={flow.spec}
              warnings={flow.compiled?.warnings ?? []}
              // With no replay running, an approved route stays editable.
              disabled={
                flow.phase !== "review" &&
                !(flow.phase === "approved" && !flow.mission)
              }
              compiling={!!flow.stale && !flow.editError}
              error={flow.editError}
              onSpec={onSpec}
            />
          )}
          {flow.validation ? (
            <ReviewPanel
              waypoints={routeOf(flow.mission, flow.compiled)}
              blocker={
                flow.stale
                  ? "the route does not match the parameters yet."
                  : undefined
              }
              note={replayBlocker(flow.mission, flow.compiled)}
              approved={["approved", "flying", "report"].includes(flow.phase)}
              validation={flow.validation}
              heightChecked={!!scenario.site_pack_id}
              recordedRepair={mode === "replay"}
              diffs={flow.diffs}
              round={flow.round}
              canRepair={
                !!reviewing &&
                !lookingAt &&
                !flow.stale &&
                !flow.validation.ok &&
                flow.round < 2 &&
                flow.error?.code !== "replay_miss"
              }
              canAutoFix={!lookingAt && !flow.stale && canAutoFix(flow)}
              busy={busy || flow.phase !== "review"}
              onRepair={onRepair}
              onAutoFix={onAutoFix}
              onApprove={onApprove}
            />
          ) : (
            <p className={styles.body}>{PLACEHOLDER.review}</p>
          )}
          {flow.compiled && flow.source === "spec" && (
            <ExportBar
              flights={flow.compiled.flights?.length ?? 1}
              blocked={exportBlocker(flow, planOnly)}
              error={exportError}
              onExport={onExport}
            />
          )}
        </section>
        <section
          id="fly"
          className={styles.panel}
          aria-labelledby="fly-heading"
        >
          <h2 id="fly-heading" className={styles.title}>
            Fly
          </h2>
          {replay ? (
            <ReplayPlayer
              replay={replay}
              t={t}
              playing={playing}
              speed={speed}
              onSeek={(next) => {
                setPlaying(false);
                seek(next);
              }}
              onPlayPause={() => setPlaying((p) => !p)}
              onSpeed={setSpeed}
              validatorBattery={
                planOnly && stats
                  ? `${Math.round(stats.reserve_left_pct)}% left after ${Math.round(stats.flight_s)} s of flight (the replay clock is shorter)`
                  : undefined
              }
            />
          ) : (
            <p className={styles.body}>{PLACEHOLDER.fly}</p>
          )}
        </section>
        <section
          id="report"
          className={styles.panel}
          aria-labelledby="report-heading"
        >
          <h2 id="report-heading" className={styles.title}>
            Report
          </h2>
          {planOnly && <p>{planOnlyText}</p>}
          {replay && report ? (
            <ReportPanel
              report={report}
              frames={replay.frames}
              onSeekFrame={onSeekFrame}
            />
          ) : (
            <p className={styles.body}>{PLACEHOLDER.report}</p>
          )}
        </section>
      </div>
      <SimRuns />
    </div>
  );
}
