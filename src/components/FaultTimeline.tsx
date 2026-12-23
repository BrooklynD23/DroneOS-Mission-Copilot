import { type FaultChip, RUNG_VIEW, type RungSpan } from "../lib/replay/faults";
import type { Rung } from "../lib/schema/sim-run";
import styles from "./FaultTimeline.module.css";

export type FaultTimelineProps = {
  chips: readonly FaultChip[];
  spans: readonly RungSpan[];
  duration: number;
  /** Response in force now, and the command the guard forced, if any. */
  rung: Rung;
  guard: string | null;
  onSeek: (t: number) => void;
};

export function FaultTimeline(p: FaultTimelineProps) {
  const bar = (start: number, end: number) => ({
    left: `${(start / p.duration) * 100}%`,
    width: `${((end - start) / p.duration) * 100}%`,
  });
  const now = RUNG_VIEW[p.rung];
  return (
    <section className={styles.timeline} aria-label="Fault timeline">
      <p className={styles.now} role="status">
        Onboard response: {now.icon} {now.label}
        {p.guard && ` · guard override: ${p.guard}`}
      </p>
      <h4 className={styles.head}>Injected faults</h4>
      <ul className={styles.rows}>
        {p.chips.map((c) => (
          <li key={c.id}>
            <span className={styles.track} aria-hidden="true">
              <span style={bar(c.start_s, c.end_s)} />
            </span>
            <button type="button" onClick={() => p.onSeek(c.start_s)}>
              {c.icon} {c.label} · t={c.start_s}–{Math.round(c.end_s)} s
            </button>
          </li>
        ))}
      </ul>
      <h4 className={styles.head}>Response ladder</h4>
      <ol className={styles.rungs}>
        {p.spans.map((s) => (
          <li key={s.start_s}>
            <button type="button" onClick={() => p.onSeek(s.start_s)}>
              {RUNG_VIEW[s.rung].icon} {RUNG_VIEW[s.rung].label} · from t=
              {s.start_s} s
            </button>
          </li>
        ))}
      </ol>
    </section>
  );
}
