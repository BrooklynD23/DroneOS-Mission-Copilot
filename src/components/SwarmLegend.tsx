import type {
  Dropout,
  LegendEntry,
  Pattern,
  Reassignment,
} from "../lib/replay/swarm";
import styles from "./SwarmLegend.module.css";

const PATHS: Record<Pattern, string> = {
  "diagonal stripes": "M-2,2 L2,-2 M0,8 L8,0 M6,10 L10,6",
  dots: "M2,2 h2 v2 h-2 z M6,6 h2 v2 h-2 z",
  crosshatch: "M0,0 L8,8 M8,0 L0,8",
  "horizontal lines": "M0,2 h8 M0,6 h8",
};

export const patternId = (prefix: string, p: Pattern): string =>
  `${prefix}-${p.replace(" ", "-")}`;

/** SVG `<pattern>` for each ownership pattern, ids starting with `prefix`. */
export function PatternDefs({ prefix }: { prefix: string }) {
  return (
    <defs>
      {Object.entries(PATHS).map(([name, d]) => (
        <pattern
          key={name}
          id={patternId(prefix, name as Pattern)}
          width="8"
          height="8"
          patternUnits="userSpaceOnUse"
        >
          <path d={d} stroke="currentColor" strokeWidth="1.5" fill="none" />
        </pattern>
      ))}
    </defs>
  );
}

export type SwarmLegendProps = {
  entries: readonly LegendEntry[];
  dropouts: readonly Dropout[];
  reassignments: readonly Reassignment[];
};

export function SwarmLegend(p: SwarmLegendProps) {
  return (
    <section className={styles.legend} aria-label="Swarm legend">
      <ul className={styles.list}>
        {p.entries.map((e) => (
          <li key={e.drone_id}>
            <svg width="20" height="20" aria-hidden="true">
              <PatternDefs prefix={`legend-${e.drone_id}`} />
              <rect
                width="20"
                height="20"
                stroke="currentColor"
                fill={`url(#${patternId(`legend-${e.drone_id}`, e.pattern)})`}
              />
            </svg>
            <span>{e.text}</span>
          </li>
        ))}
      </ul>
      <p className={styles.key}>✓ passed · ? no drone</p>
      <ul className={styles.events} aria-label="Dropouts and reassignments">
        {p.dropouts.map((d) => (
          <li key={d.drone_id}>
            ✖ {d.drone_id} dropout: {d.fault} at t={d.fault_t_s} s
            {d.noticed_t_s === null
              ? " · swarm has not noticed yet"
              : ` · noticed at t=${d.noticed_t_s} s, ${d.cells} cells left without a drone`}
          </li>
        ))}
        {p.reassignments.map((r) => (
          <li key={`${r.from}-${r.to}`}>
            ↷ reassigned {r.label} at t={r.t_s} s
          </li>
        ))}
      </ul>
    </section>
  );
}
