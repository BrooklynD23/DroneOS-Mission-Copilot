import type { Experiments, Result } from "../lib/experiments";
import styles from "./ExperimentTable.module.css";

function ResultFacts({ result }: { result: Result }) {
  return (
    <>
      {result.label && <span className={styles.label}>◇ {result.label}</span>}
      <ul>
        {result.facts.map((f) => (
          <li key={f}>{f}</li>
        ))}
      </ul>
      {result.note && <p>{result.note}</p>}
      <p className={styles.path}>public/{result.path}</p>
    </>
  );
}

function SummaryTable({ result, name }: { result: Result; name: string }) {
  const [first] = result.rows;
  if (!first) return null;
  const columns = Object.keys(first);
  return (
    <div className={styles.scroll}>
      <table>
        <caption>{name}: per fault schedule, computed from the records</caption>
        <thead>
          <tr>
            {columns.map((c) => (
              <th key={c} scope="col">
                {c.replaceAll("_", " ")}
              </th>
            ))}
          </tr>
        </thead>
        <tbody>
          {result.rows.map((r) => (
            <tr key={r.schedule}>
              {columns.map((c) => (
                <td key={c}>{r[c]}</td>
              ))}
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  );
}

export function ExperimentTable(p: Experiments) {
  return (
    <>
      <section aria-labelledby="prereg-heading">
        <h2 id="prereg-heading">Preregistrations</h2>
        <div className={styles.scroll}>
          <table>
            <thead>
              <tr>
                <th scope="col">Experiment</th>
                <th scope="col">Status</th>
                <th scope="col">Results</th>
              </tr>
            </thead>
            <tbody>
              {p.experiments.map((e) => (
                <tr key={e.id}>
                  <th scope="row">
                    {e.code}: {e.title}
                    <span className={styles.path}>docs/{e.file}</span>
                  </th>
                  <td>
                    {e.preregistered ? (
                      <span className={styles.label}>✔ PREREGISTERED</span>
                    ) : (
                      <span className={styles.label}>
                        ✖ Draft, not preregistered
                      </span>
                    )}
                    {e.preregistered && e.openItems && (
                      <p>
                        Some values still have to be committed by amendment
                        before the first run.
                      </p>
                    )}
                    {e.heldOutPending && (
                      <p>
                        ⚠ Held-out conditions were exposed after
                        preregistration. Replacements are pending the owner's
                        decision and must be committed before the first run (see
                        Amendments in the document).
                      </p>
                    )}
                  </td>
                  <td>
                    {e.result ? (
                      <ResultFacts result={e.result} />
                    ) : (
                      "○ no results yet"
                    )}
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      </section>
      <section aria-labelledby="exploratory-heading">
        <h2 id="exploratory-heading">Exploratory runs, not preregistered</h2>
        {p.exploratory.length === 0 && <p>○ None.</p>}
        {p.exploratory.map((r) => (
          <article key={r.path} className={styles.exploratory}>
            <h3>⚠ {r.code}: not preregistered, exploratory</h3>
            <p>
              These runs support no claim. They are not results of a
              preregistered experiment.
            </p>
            {r.heldOutSeen && (
              <p>
                ⚠ Its held-out schedules have already been seen, so they are no
                longer held out.
              </p>
            )}
            <ResultFacts result={r} />
            <SummaryTable result={r} name={r.code} />
          </article>
        ))}
      </section>
      {p.rejected.length > 0 && (
        <section aria-labelledby="rejected-heading">
          <h2 id="rejected-heading">Rejected results files</h2>
          <ul>
            {p.rejected.map((r) => (
              <li key={r.path}>
                ✖ public/{r.path}: {r.reason}
              </li>
            ))}
          </ul>
        </section>
      )}
    </>
  );
}
