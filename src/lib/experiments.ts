// Preregistrations (docs/EXP-*) and committed results. A result is shown under
// a preregistration only if the EXP document says it is preregistered; the
// results file never decides its own status.

export type Doc = { file: string; text: string };
export type ResultFile = { experiment: string; path: string; data: unknown };

export type Row = Record<string, string | number>;
export type Result = {
  path: string;
  label: "TIER A SIM" | null;
  facts: string[];
  note: string | null;
  rows: Row[];
};

export type Experiment = {
  id: string;
  code: string;
  title: string;
  file: string;
  preregistered: boolean;
  /** Values still to be committed by amendment before the first run. */
  openItems: boolean;
  /** Held-out conditions were exposed and have no replacement yet. */
  heldOutPending: boolean;
  /** The document says its held-out schedules have been seen. */
  heldOutSeen: boolean;
  result?: Result;
};

export type Experiments = {
  experiments: Experiment[];
  /** Runs without a preregistration, declared as such by their results file. */
  exploratory: (Result & { code: string; heldOutSeen: boolean })[];
  rejected: { path: string; reason: string }[];
};

const TITLE = /^# (EXP-(\d\d)) — (.+?)(?: \((E\d+)\))?\s*$/m;
const WRITTEN_BEFORE =
  /^(?:Status: written|Preregistration, written) \d{4}-\d{2}-\d{2}, before any run/m;

const AMENDMENT_DUE = /an amendment[^.]*before the first (?:run|evaluation)/i;
const HELD_OUT_PENDING = /replacement held-out conditions are PENDING/i;
// The text is append-only, so only this later line closes what it left open.
const CLOSED = /^Open items: closed \d{4}-\d{2}-\d{2}/m;

/** `undefined` for the template and anything that is not an experiment doc. */
export function parseDoc(file: string, text: string): Experiment | undefined {
  const m = TITLE.exec(text);
  if (!m || m[2] === "00") return undefined;
  const closed = CLOSED.test(text);
  const heldOutPending = !closed && HELD_OUT_PENDING.test(text);
  return {
    id: m[1] as string,
    code: m[4] ?? `E${Number(m[2])}`,
    title: m[3] as string,
    file,
    // Fails closed: any other wording counts as not preregistered.
    preregistered:
      WRITTEN_BEFORE.test(text) && !/NOT PREREGISTERED|\bDRAFT\b/.test(text),
    openItems: !closed && (heldOutPending || AMENDMENT_DUE.test(text)),
    heldOutPending,
    heldOutSeen: /held-out schedules[^.]*have been seen/i.test(text),
  };
}

const isObject = (v: unknown): v is Record<string, unknown> =>
  typeof v === "object" && v !== null && !Array.isArray(v);

const COLUMNS = [
  "held_out",
  "runs",
  "mean_P_pre",
  "mean_P_dmg",
  "mean_P",
  "no_gain_over_floor",
  "records_with_breaches",
] as const;

function summaryRows(schedules: unknown): Row[] {
  if (!isObject(schedules)) return [];
  return Object.entries(schedules).map(([schedule, s]) => {
    const row: Row = { schedule };
    for (const k of COLUMNS) {
      const v = isObject(s) ? s[k] : undefined;
      if (typeof v === "number") row[k] = Math.round(v * 1000) / 1000;
      else if (typeof v === "boolean") row[k] = v ? "yes" : "no";
    }
    return row;
  });
}

function toResult(path: string, data: Record<string, unknown>): Result {
  const facts = [
    ["origin", "origin: "],
    ["arm", "arm: "],
    ["model", "model: "],
    ["n", "n = "],
    ["runs", "runs = "],
    ["records_with_breaches", "records with breaches = "],
  ].flatMap(([key, prefix]) => {
    const v = data[key as string];
    return typeof v === "string" || typeof v === "number"
      ? [`${prefix}${v}`]
      : [];
  });
  return {
    path,
    label: data.label === "TIER A SIM" ? "TIER A SIM" : null,
    facts,
    note: typeof data.note === "string" ? data.note : null,
    rows: summaryRows(data.schedules),
  };
}

export function loadExperiments(
  docs: readonly Doc[],
  results: readonly ResultFile[],
): Experiments {
  const experiments = docs
    .flatMap((d) => parseDoc(d.file, d.text) ?? [])
    .sort((a, b) => a.id.localeCompare(b.id));
  const out: Experiments = { experiments, exploratory: [], rejected: [] };
  for (const { experiment, path, data } of results) {
    const reject = (reason: string) => out.rejected.push({ path, reason });
    if (!isObject(data)) {
      reject("not a results object");
      continue;
    }
    const found = experiments.find((e) => e.code === experiment);
    if (!found) reject(`no preregistration document for ${experiment}`);
    else if (/px4[\s_-]*sitl/i.test(String(data.label)))
      // WAVE-17 is not built; accept this label only once it is.
      reject("labelled PX4 SITL, but no PX4 SITL run exists");
    else if (results.filter((r) => r.experiment === experiment).length > 1)
      reject(`more than one results file for ${experiment}`);
    // E1 is an LLM evaluation; the others come from the simulator.
    else if (experiment !== "E1" && data.label !== "TIER A SIM")
      reject(`${experiment} results must say TIER A SIM`);
    else if (data.preregistered === false)
      out.exploratory.push({
        code: experiment,
        heldOutSeen: found.heldOutSeen,
        ...toResult(path, data),
      });
    else if (!found.preregistered) reject(`${experiment} is not preregistered`);
    else if (found.openItems) reject(`${experiment} still has open items`);
    else found.result = toResult(path, data);
  }
  return out;
}
