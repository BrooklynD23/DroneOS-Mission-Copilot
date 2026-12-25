import { existsSync, readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";
import type { Metadata } from "next";
import Link from "next/link";
import { ExperimentTable } from "@/components/ExperimentTable";
import { loadExperiments, type ResultFile } from "@/lib/experiments";

export const metadata: Metadata = {
  title: "Experiments · DroneOS Mission Copilot",
};

// Read at build time; the page is static.
function read() {
  const docsDir = join(process.cwd(), "docs");
  const docs = readdirSync(docsDir)
    .filter((f) => /^EXP-\d\d-.*\.md$/.test(f))
    .map((file) => ({ file, text: readFileSync(join(docsDir, file), "utf8") }));
  // Every committed results or summary file under public/experiments/<id>/.
  const root = join(process.cwd(), "public", "experiments");
  const files = existsSync(root)
    ? readdirSync(root, { recursive: true, encoding: "utf8" })
    : [];
  const results: ResultFile[] = files
    .filter((f) => /(?:^|\/)(?:results|summary)\.json$/.test(f))
    .sort()
    .map((f) => ({
      experiment: (f.split("/")[0] as string).toUpperCase(),
      path: `experiments/${f}`,
      data: JSON.parse(readFileSync(join(root, f), "utf8")),
    }));
  return loadExperiments(docs, results);
}

export default function ExperimentsPage() {
  return (
    <main style={{ padding: "var(--space-md) var(--space-lg)" }}>
      <p>
        <Link href="/">← Mission planner</Link>
      </p>
      <h1>Experiments</h1>
      <p>
        Preregistrations and committed results. Status is taken from each
        experiment document, never from a results file. Simulation only: there
        are no hardware measurements and no PX4 software-in-the-loop runs.
      </p>
      <p>
        Note, 2026-12-25: a count of zero breaches here means no fence, no-fly,
        ceiling or empty-battery breach, and no low flight outside a descent; a
        descent is allowed wherever it happens.
      </p>
      <ExperimentTable {...read()} />
    </main>
  );
}
