import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";
import { RunRecord } from "../schema/interface01";
import { SwarmRun } from "../schema/sim-run";
import {
  cellStates,
  claimedButMissed,
  droneSamples,
  dropouts,
  legend,
  reassignments,
} from "./swarm";

const run = SwarmRun.parse(
  JSON.parse(readFileSync("public/sim-runs/swarm.json", "utf8")),
);

const at = (t_s: number, lat: number) => ({
  t_s,
  lat,
  lon: 8,
  alt_m: 30,
  flying: true,
});

const toy: SwarmRun = {
  ...run,
  drones: [
    { id: "d1", home: { lat: 1, lon: 8 } },
    { id: "d2", home: { lat: 2, lon: 8 } },
  ],
  cells: [
    { lat: 1, lon: 8.001 },
    { lat: 2, lon: 8.001 },
    { lat: 2, lon: 8.003 },
  ],
  faults: [
    {
      t_s: 5,
      drone_id: "d2",
      group: "actuator",
      kind: "motor_out",
      params: { motor: 0 },
      duration_s: null,
    },
  ],
  duration_s: 30,
  tracks: [
    [at(0, 1), at(30, 1.3)],
    [at(0, 2), at(5, 2.5), at(10, 2.9)],
  ],
  covered_t_s: [8, 3, null],
  ledger: [
    { t_s: 0, cell: 0, drone_id: "d1", event: "assigned" },
    { t_s: 0, cell: 1, drone_id: "d2", event: "assigned" },
    { t_s: 0, cell: 2, drone_id: "d2", event: "assigned" },
    { t_s: 10, cell: 2, drone_id: "d2", event: "orphaned" },
    { t_s: 12, cell: 2, drone_id: "d1", event: "assigned" },
  ],
};

describe("ownership at time t", () => {
  it("follows the ledger and marks passed cells", () => {
    expect(cellStates(toy, 0).map((c) => [c.owner, c.passed])).toEqual([
      ["d1", false],
      ["d2", false],
      ["d2", false],
    ]);
    expect(cellStates(toy, 11).map((c) => [c.owner, c.passed])).toEqual([
      ["d1", true],
      ["d2", true],
      [null, false],
    ]);
    expect(cellStates(toy, 12)[2]?.owner).toBe("d1");
  });
});

describe("dropouts and reassignment", () => {
  it("marks the drone where it was when the fault began", () => {
    expect(dropouts(toy, 4)).toEqual([]);
    expect(dropouts(toy, 9)[0]).toMatchObject({
      drone_id: "d2",
      fault: "MOTOR 1 OUT",
      fault_t_s: 5,
      position: { lat: 2.5, lon: 8 },
      noticed_t_s: null,
    });
    expect(dropouts(toy, 10)[0]).toMatchObject({
      noticed_t_s: 10,
      cells: 1,
    });
  });

  it("groups reassigned cells by old and new owner", () => {
    expect(reassignments(toy, 11)).toEqual([]);
    expect(reassignments(toy, 12)).toEqual([
      {
        from: "d2",
        to: "d1",
        cells: [2],
        t_s: 12,
        label: "d2 → d1: 1 cell",
        target: { lat: 2, lon: 8.003 },
      },
    ]);
  });
});

describe("legend", () => {
  it("states pattern, counts and status in words", () => {
    const entries = legend(toy, 12);
    expect(entries[0]?.text).toBe(
      "d1 · diagonal stripes · ✔ no dropout · 2 cells, 1 passed",
    );
    expect(entries[1]?.text).toBe(
      "d2 · dots · ✖ dropped out (MOTOR 1 OUT at t=5 s) · 1 cell, 1 passed",
    );
    expect(new Set(entries.map((e) => e.pattern)).size).toBe(2);
  });

  it("credits a passed cell only to the drone that owns it now", () => {
    // d1 takes over cell 2 from d2 at t=12 and passes it at t=20
    const passedByOther = { ...toy, covered_t_s: [8, 3, 20] };
    const [d1, d2] = legend(passedByOther, 25);
    expect(d1?.text).toContain("2 cells, 2 passed");
    expect(d2?.text).toContain("1 cell, 1 passed");
  });

  it("never counts more passed than owned in the committed run", () => {
    for (let t = 0; t <= run.duration_s; t++) {
      const counts = legend(run, t).map((e) =>
        /(\d+) cells?, (\d+) passed/.exec(e.text)?.slice(1).map(Number),
      );
      for (const c of counts) expect(c?.[1]).toBeLessThanOrEqual(c?.[0] ?? -1);
      expect(counts.reduce((n, c) => n + (c?.[1] ?? 0), 0)).toBe(
        cellStates(run, t).filter((s) => s.passed && s.owner).length,
      );
    }
  });

  it("names the cells that stayed claimed but were never passed", () => {
    expect(claimedButMissed(run)).toEqual([19]);
    expect(claimedButMissed(toy)).toEqual([]);
  });

  it("gives position samples for the 3D view", () => {
    expect(droneSamples(toy)).toHaveLength(2);
    expect(droneSamples(toy)[1]?.samples[1]).toMatchObject({
      t_s: 5,
      lat: 2.5,
      alt_m: 30,
    });
  });
});

describe("committed swarm replay", () => {
  it("shows a dropout and a reassignment from a stored baseline run", () => {
    expect(run.label).toBe("TIER A SIM");
    const end = run.duration_s;
    expect(dropouts(run, end).map((d) => d.drone_id)).toEqual(["d2"]);
    expect(reassignments(run, end).map((r) => r.from)).toEqual(["d2", "d2"]);
    const record = readFileSync(
      "public/experiments/e4/baseline/records.jsonl",
      "utf8",
    )
      .trim()
      .split("\n")
      .map((l) => RunRecord.parse(JSON.parse(l)))
      .find(
        (r) =>
          r.schedule_id === run.schedule_id &&
          r.layout_id === run.layout_id &&
          r.seed === run.seed,
      );
    expect(record?.P).toBe(run.P);
  });
});
