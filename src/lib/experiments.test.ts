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
    const reasons = (results: ReturnType<typeof result>[]) => {
      const out = loadExperiments([registered, draft], results);
      expect(out.experiments.every((e) => !e.result)).toBe(true);
      expect(out.exploratory).toEqual([]);
      return out.rejected.map((r) => r.reason);
    };
    expect(reasons([result("E9", {})])).toEqual([
      "no preregistration document for E9",
    ]);
    expect(reasons([result("E4", {})])).toEqual(["E4 is not preregistered"]);
    expect(reasons([result("E4", { preregistered: true })])).toEqual([
      "E4 is not preregistered",
    ]);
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

  it("never accepts PX4 SITL in any spelling: no such run exists", () => {
    for (const label of ["PX4 SITL", "px4 sitl", "Px4-SITL", "PX4_SITL"]) {
      const out = loadExperiments([registered], [result("E2", { label })]);
      expect(out.rejected[0]?.reason).toContain("PX4 SITL");
      expect(out.experiments[0]?.result).toBeUndefined();
    }
  });

  it("requires the TIER A SIM label for E2 to E4", () => {
    for (const label of [undefined, "tier a sim", "SYNTHETIC"]) {
      const out = loadExperiments([registered], [result("E2", { label })]);
      expect(out.rejected[0]?.reason).toBe("E2 results must say TIER A SIM");
      const e4Out = loadExperiments(
        [draft],
        [result("E4", { label, preregistered: false })],
      );
      expect(e4Out.exploratory).toEqual([]);
    }
    const llm = doc(
      "EXP-01-x.md",
      "Preregistration, written 2026-12-23, before any run.",
    );
    const out = loadExperiments(
      [llm],
      [result("E1", { label: undefined, n: 60 })],
    );
    expect(out.experiments[0]?.result?.facts).toEqual(["n = 60"]);
  });

  it("rejects every file when an experiment has more than one", () => {
    const out = loadExperiments(
      [registered],
      [
        result("E2", { n: 1 }),
        { ...result("E2", { n: 2 }), path: "experiments/e2/b/summary.json" },
      ],
    );
    expect(out.experiments[0]?.result).toBeUndefined();
    expect(out.rejected.map((r) => r.reason)).toEqual([
      "more than one results file for E2",
      "more than one results file for E2",
    ]);
  });

  it("rejects results while open items remain", () => {
    const texts = [
      `${registered.text}\nValues are committed as an amendment before the first run.\n`,
      `${registered.text}\n## Amendments\n\nReplacement held-out conditions are PENDING the owner's decision.\n`,
    ];
    for (const text of texts) {
      const out = loadExperiments(
        [{ ...registered, text }],
        [result("E2", {})],
      );
      expect(out.experiments[0]?.result).toBeUndefined();
      expect(out.rejected[0]?.reason).toBe("E2 still has open items");
      const closed = loadExperiments(
        [{ ...registered, text: `${text}\nOpen items: closed 2027-01-02.\n` }],
        [result("E2", {})],
      );
      expect(closed.experiments[0]?.result).toBeDefined();
    }
  });

  it("marks exposed held-out conditions, in E2 only", () => {
    const out = loadExperiments(docs, []);
    expect(
      out.experiments.filter((e) => e.heldOutPending).map((e) => e.code),
    ).toEqual(["E2"]);
  });

  it("says the E4 held-out schedules have been seen", () => {
    expect(loadExperiments(docs, [e4]).exploratory[0]?.heldOutSeen).toBe(true);
  });

  it("rejects a result that is not an object", () => {
    const out = loadExperiments(
      [registered],
      [{ experiment: "E2", path: "p", data: 3 }],
    );
    expect(out.rejected[0]?.reason).toBe("not a results object");
  });
});
