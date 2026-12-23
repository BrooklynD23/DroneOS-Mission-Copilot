import { readdirSync, readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";
import { loadExperiments, parseDoc } from "./experiments";

const docs = readdirSync("docs")
  .filter((f) => /^EXP-\d\d-/.test(f))
  .map((file) => ({ file, text: readFileSync(`docs/${file}`, "utf8") }));
const e4 = {
  experiment: "E4",
  path: "experiments/e4/baseline/summary.json",
  data: JSON.parse(
    readFileSync("public/experiments/e4/baseline/summary.json", "utf8"),
  ),
};
const doc = (file: string, status: string) => ({
  file,
  text: `# EXP-0${file[5]} — Title (E${file[5]})\n\n${status}\n`,
});
const registered = doc(
  "EXP-02-x.md",
  "Status: written 2026-12-23, before any run. No results exist.",
);
const draft = doc("EXP-04-x.md", "**Status: DRAFT, NOT PREREGISTERED.**");
const result = (experiment: string, data: object) => ({
  experiment,
  path: `experiments/${experiment}/r.json`,
  data: { label: "TIER A SIM", ...data },
});

describe("status comes from the EXP document", () => {
  it("reads the committed documents", () => {
    const status = Object.fromEntries(
      docs.map((d) => {
        const p = parseDoc(d.file, d.text);
        return [p?.id, p?.preregistered];
      }),
    );
    expect(status).toEqual({
      "EXP-00": undefined,
      "EXP-01": true,
      "EXP-02": true,
      "EXP-03": true,
      "EXP-04": false,
      undefined: undefined,
    });
  });

  it("fails closed on a status it does not recognise", () => {
    expect(
      parseDoc("EXP-02-x.md", "# EXP-02 — T (E2)\n\nSoon.")?.preregistered,
    ).toBe(false);
  });
});

describe("loadExperiments", () => {
  it("lists the four experiments, no results yet, E4 only as exploratory", () => {
    const out = loadExperiments(docs, [e4]);
    expect(out.experiments.map((e) => e.code)).toEqual([
      "E1",
      "E2",
      "E3",
      "E4",
    ]);
    expect(out.experiments.every((e) => e.result === undefined)).toBe(true);
    expect(out.exploratory.map((e) => e.code)).toEqual(["E4"]);
    expect(out.exploratory[0]?.label).toBe("TIER A SIM");
    expect(out.exploratory[0]?.rows.length).toBe(7);
    expect(out.rejected).toEqual([]);
  });

  it("rejects a results file without a matching preregistration", () => {
    const out = loadExperiments(
      [registered, draft],
      [
        result("E9", {}),
        result("E4", {}),
        result("E4", { preregistered: true }),
      ],
    );
    expect(out.rejected.map((r) => r.reason)).toEqual([
      "no preregistration document for E9",
      "E4 is not preregistered",
      "E4 is not preregistered",
    ]);
    expect(out.experiments.every((e) => !e.result)).toBe(true);
    expect(out.exploratory).toEqual([]);
  });

  it("attaches a result to its preregistration", () => {
    const out = loadExperiments(
      [registered],
      [result("E2", { n: 720, origin: "computed" })],
    );
    expect(out.experiments[0]?.result).toMatchObject({
      label: "TIER A SIM",
      facts: ["origin: computed", "n = 720"],
    });
  });

  it("never accepts PX4 SITL: no such run exists", () => {
    const out = loadExperiments(
      [registered],
      [result("E2", { label: "PX4 SITL" })],
    );
    expect(out.rejected[0]?.reason).toContain("PX4 SITL");
  });

  it("rejects a result that is not an object", () => {
    const out = loadExperiments(
      [registered],
      [{ experiment: "E2", path: "p", data: 3 }],
    );
    expect(out.rejected[0]?.reason).toBe("not a results object");
  });
});
