import { coverageView } from "../lib/view3d/coverage";

export type CoverageLegendProps = {
  pattern?: string;
  /** `CompiledMission.meta`. */
  meta?: Readonly<Record<string, number>>;
};

/** Text first: the swatch only repeats what the words say. */
export function CoverageLegend({ pattern, meta }: CoverageLegendProps) {
  const view = coverageView(pattern, meta);
  if (!view) return null;
  return (
    <section aria-label="Coverage">
      <p>Coverage {view.totalPct} %</p>
      <ul>
        {view.legend.map((l) => (
          <li key={l.label}>
            <span aria-hidden="true" style={{ color: l.color }}>
              ■
            </span>{" "}
            {l.label}: {l.count} of {view.faces.length} faces
          </li>
        ))}
      </ul>
      <ul aria-label="Coverage per face">
        {view.faces.map((f) => (
          <li key={f.label}>{f.label}</li>
        ))}
      </ul>
      <p>Computed from patch centres, not measured.</p>
    </section>
  );
}
