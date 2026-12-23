import type { DecisionEntry } from "../lib/report/contingency";
import styles from "./SimRuns.module.css";

export type ContingencyReportProps = {
  entries: readonly DecisionEntry[];
  onSeek: (t: number) => void;
};

export function ContingencyReport({ entries, onSeek }: ContingencyReportProps) {
  return (
    <section aria-label="Decisions in flight">
      <h3>Decisions in flight</h3>
      <ol className={styles.decisions}>
        {entries.map((e) => (
          <li key={`${e.t_s}-${e.title}`}>
            <button type="button" onClick={() => onSeek(e.t_s)}>
              t = {e.t_s.toFixed(1)} s
            </button>{" "}
            <strong>{e.title}</strong>
            <p>Rule: {e.rule}</p>
            <ul>
              {e.evidence.map((x) => (
                <li key={x}>{x}</li>
              ))}
            </ul>
          </li>
        ))}
      </ol>
    </section>
  );
}
