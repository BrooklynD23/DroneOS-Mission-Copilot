// 2D plan of a committed TIER A SIM run. Every mark has text or a pattern.
import { projector } from "../lib/replay/plot";
import {
  cellStates,
  dropouts,
  patternOf,
  positionAt,
  reassignments,
} from "../lib/replay/swarm";
import type { LatLon, Ring } from "../lib/schema/geo";
import type { SimRun } from "../lib/schema/sim-run";
import styles from "./SimRuns.module.css";
import { PatternDefs, patternId } from "./SwarmLegend";

const W = 640;
const H = 440;
const CELL = 18;

export function SimMap({ run, t }: { run: SimRun; t: number }) {
  const { hard_fence, no_fly, landing_sites } = run.envelope;
  // A swarm plan is zoomed to the cells, or they are too small to read.
  const xy =
    run.kind === "swarm"
      ? projector([...run.cells, ...run.drones.map((d) => d.home)], W, H, 48)
      : projector(hard_fence, W, H, 24);
  const line = (points: readonly LatLon[]) =>
    points.map((p) => xy(p).join(",")).join(" ");
  const middle = (ring: Ring): [number, number] => {
    const at = ring.map(xy);
    return [
      at.reduce((s, p) => s + p[0], 0) / at.length,
      at.reduce((s, p) => s + p[1], 0) / at.length,
    ];
  };
  const marker = (at: LatLon, label: string) => {
    const [x, y] = xy(at);
    return (
      <g key={label}>
        <circle className={styles.drone} cx={x} cy={y} r="6" />
        <text x={x + 9} y={y - 7}>
          {label}
        </text>
      </g>
    );
  };
  const ids = run.kind === "swarm" ? run.drones.map((d) => d.id) : [];
  return (
    <svg
      className={styles.plan}
      viewBox={`0 0 ${W} ${H}`}
      role="img"
      aria-label={`2D plan of the ${run.kind} replay at t=${Math.floor(t)} s: fence, no-fly zones and drones`}
    >
      <PatternDefs prefix="plan" />
      <defs>
        <marker
          id="arrow"
          viewBox="0 0 10 10"
          refX="9"
          refY="5"
          markerWidth="7"
          markerHeight="7"
          orient="auto"
        >
          <path d="M0,0 L10,5 L0,10 z" fill="currentColor" />
        </marker>
      </defs>
      <polygon className={styles.fence} points={line(hard_fence)} />
      <text x="8" y="18">
        {run.kind === "swarm"
          ? "Zoomed to the search cells; the fence may lie outside"
          : "FENCE"}
      </text>
      {no_fly.map((z) => (
        <g key={z.id}>
          <polygon className={styles.nofly} points={line(z.ring)} />
          <text x={middle(z.ring)[0]} y={middle(z.ring)[1]} textAnchor="middle">
            NO-FLY: {z.name}
          </text>
        </g>
      ))}
      {run.kind === "fault" ? (
        <>
          <polyline className={styles.route} points={line(run.route)} />
          {landing_sites.map((s) => (
            <text key={line([s])} x={xy(s)[0]} y={xy(s)[1]} textAnchor="middle">
              H
            </text>
          ))}
          <polyline
            className={styles.flown}
            points={line(run.samples.filter((s) => s.t_s <= t))}
          />
          {marker(run.samples.findLast((s) => s.t_s <= t) ?? run.home, "d1")}
        </>
      ) : (
        <>
          {cellStates(run, t).map((c) => {
            const [x, y] = xy(c.at);
            const i = c.owner === null ? -1 : ids.indexOf(c.owner);
            return (
              <g key={c.cell} transform={`translate(${x} ${y})`}>
                <rect
                  className={styles.cell}
                  x={-CELL / 2}
                  y={-CELL / 2}
                  width={CELL}
                  height={CELL}
                  fill={
                    i < 0 ? "none" : `url(#${patternId("plan", patternOf(i))})`
                  }
                />
                <text className={styles.cellText} textAnchor="middle" y="4">
                  {c.owner ?? "?"}
                  {c.passed ? "✓" : ""}
                </text>
              </g>
            );
          })}
          {reassignments(run, t).map((r, i) => {
            const d = dropouts(run, t).find((x) => x.drone_id === r.from);
            if (!d) return null;
            const [x1, y1] = xy(d.position);
            const [x2, y2] = xy(r.target);
            return (
              <g key={`${r.from}-${r.to}`}>
                <line
                  className={styles.arrow}
                  x1={x1}
                  y1={y1}
                  x2={x2}
                  y2={y2}
                  markerEnd="url(#arrow)"
                />
                <text x={x2} y={y2 - 16 - 16 * i} textAnchor="middle">
                  {r.label}
                </text>
              </g>
            );
          })}
          {dropouts(run, t).map((d) => {
            const [x, y] = xy(d.position);
            return (
              <text
                key={d.drone_id}
                className={styles.dropout}
                x={x}
                y={y + 26}
                textAnchor="middle"
              >
                ✖ {d.drone_id} dropout
              </text>
            );
          })}
          {run.drones.map((d, i) => marker(positionAt(run, i, t), d.id))}
        </>
      )}
    </svg>
  );
}
