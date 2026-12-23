"use client";

import { useState } from "react";
import type { MissionSpec } from "@/lib/schema/spec";
import {
  applyField,
  badge,
  type Field,
  geometrySummary,
  specFields,
} from "@/lib/ui/spec-form";
import styles from "./SpecPanel.module.css";

export type SpecPanelProps = {
  source?: "spec" | "raw";
  spec?: MissionSpec;
  warnings: readonly string[];
  disabled: boolean;
  compiling: boolean;
  error?: string;
  onSpec: (spec: MissionSpec) => void;
};

function Input({
  id,
  field,
  disabled,
  onValue,
}: {
  id: string;
  field: Field;
  disabled: boolean;
  /** False when the value was refused. */
  onValue: (raw: string) => boolean;
}) {
  const [draft, setDraft] = useState(field.value);
  const [seen, setSeen] = useState(field.value);
  if (seen !== field.value) {
    setSeen(field.value);
    setDraft(field.value);
  }
  if (field.kind !== "number") {
    const options =
      field.kind === "boolean" ? ["true", "false"] : field.options;
    return (
      <select
        id={id}
        value={field.value}
        disabled={disabled}
        onChange={(e) => onValue(e.target.value)}
      >
        {options.map((o) => (
          <option key={o} value={o}>
            {field.kind === "boolean" ? (o === "true" ? "Yes" : "No") : o}
          </option>
        ))}
      </select>
    );
  }
  const commit = () => {
    if (draft !== field.value && !onValue(draft)) setDraft(field.value);
  };
  return (
    <input
      id={id}
      type="number"
      min={field.min}
      max={field.max}
      step={field.step}
      value={draft}
      placeholder="auto"
      disabled={disabled}
      onChange={(e) => setDraft(e.target.value)}
      onBlur={commit}
      onKeyDown={(e) => e.key === "Enter" && commit()}
    />
  );
}

export function SpecPanel(p: SpecPanelProps) {
  const [invalid, setInvalid] = useState<string | null>(null);
  const spec = p.spec;
  const error = invalid ?? p.error;
  return (
    <section className={styles.panel} aria-label="Mission spec">
      <p className={styles.badge}>{badge(p.source, spec)}</p>
      {spec && (
        <>
          <div className={styles.fields}>
            {specFields(spec).map((f) => (
              <label
                key={f.key}
                htmlFor={`spec-${f.key}`}
                className={styles.field}
              >
                {f.label}
                <Input
                  id={`spec-${f.key}`}
                  field={f}
                  disabled={p.disabled}
                  onValue={(raw) => {
                    const out = applyField(spec, f.key, raw);
                    setInvalid(out.ok ? null : out.error);
                    if (out.ok) p.onSpec(out.spec);
                    return out.ok;
                  }}
                />
              </label>
            ))}
          </div>
          <p className={styles.note}>{geometrySummary(spec).join("; ")}</p>
        </>
      )}
      {p.compiling && <p className={styles.note}>Recompiling route…</p>}
      {error && (
        <p role="alert" className={styles.error}>
          <span aria-hidden="true">✗</span> {error}
        </p>
      )}
      {p.warnings.length > 0 && (
        <ul className={styles.warnings} aria-label="Compiler warnings">
          {p.warnings.map((w) => (
            <li key={w}>
              <span aria-hidden="true">⚠</span> {w}
            </li>
          ))}
        </ul>
      )}
    </section>
  );
}
