"use client";

import { useState } from "react";
import type { ExportFormat } from "@/lib/engine/worker-handler";
import { EXPORT_OFF_PLAN_ONLY } from "@/lib/flow";
import styles from "./ExportBar.module.css";

export type ExportBarProps = {
  /** Number of battery flights; each needs its own file. */
  flights: number;
  /** Why export is off; undefined when it is allowed. */
  blocked?: string;
  error?: string | null;
  onExport: (format: ExportFormat, flight?: number) => void;
};

const BUTTONS: [ExportFormat, string][] = [
  ["qgc", "Export QGroundControl .plan"],
  ["kmz", "Export DJI .kmz"],
];

export function ExportBar(p: ExportBarProps) {
  const [chosen, setChosen] = useState(0);
  const split = p.flights > 1;
  const flight = Math.min(chosen, p.flights - 1);
  return (
    <section className={styles.bar} aria-label="Export">
      {split && (
        <label>
          Flight to export{" "}
          <select
            value={flight}
            onChange={(e) => setChosen(Number(e.target.value))}
          >
            {Array.from({ length: p.flights }, (_, i) => i).map((i) => (
              <option key={i} value={i}>
                {i + 1} of {p.flights}
              </option>
            ))}
          </select>
        </label>
      )}
      <div className={styles.buttons}>
        {BUTTONS.map(([format, text]) => (
          <button
            key={format}
            type="button"
            disabled={!!p.blocked}
            onClick={() => p.onExport(format, split ? flight : undefined)}
          >
            {text} (not validated for flight)
          </button>
        ))}
      </div>
      <p className={styles.note}>
        Every file is for simulation only and not validated for flight. The file
        formats are not yet verified against QGroundControl or DJI software.
      </p>
      {p.blocked && (
        <p className={styles.note}>
          {/* that one is already a whole sentence */}
          {p.blocked === EXPORT_OFF_PLAN_ONLY ? "" : "Export disabled: "}
          {p.blocked}
        </p>
      )}
      {p.error && (
        <p role="alert" className={styles.error}>
          <span aria-hidden="true">✗</span> {p.error}
        </p>
      )}
    </section>
  );
}
