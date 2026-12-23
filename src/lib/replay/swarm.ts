// Swarm replay at time t (WAVE-18): who owns each cell, who dropped out and
// which cells moved to whom. Ownership is shown by pattern and words.
import type { LatLon } from "../schema/geo";
import type { SwarmRun } from "../schema/sim-run";
import { faultLabel } from "./faults";

/** One per drone, in order; `SimMap` draws them. */
export const PATTERNS = [
  "diagonal stripes",
  "dots",
  "crosshatch",
  "horizontal lines",
] as const;
export type Pattern = (typeof PATTERNS)[number];
export const patternOf = (i: number): Pattern =>
  PATTERNS[i % PATTERNS.length] as Pattern;

export type CellState = {
  cell: number;
  at: LatLon;
  owner: string | null;
  passed: boolean;
};

export function cellStates(run: SwarmRun, t: number): CellState[] {
  const owner: (string | null)[] = run.cells.map(() => null);
  // The ledger is in time order.
  for (const e of run.ledger) {
    if (e.t_s > t) break;
    owner[e.cell] = e.event === "assigned" ? e.drone_id : null;
  }
  return run.cells.map((at, cell) => {
    const passed = run.covered_t_s[cell];
    return {
      cell,
      at,
      owner: owner[cell] ?? null,
      passed: passed != null && passed <= t,
    };
  });
}

/** Where drone `i` was at `t` (last one-second sample). */
export function positionAt(run: SwarmRun, i: number, t: number): LatLon {
  const track = run.tracks[i] ?? [];
  const p = track.findLast((s) => s.t_s <= t) ?? track[0];
  return p ? { lat: p.lat, lon: p.lon } : (run.drones[i]?.home as LatLon);
}

export type Dropout = {
  drone_id: string;
  fault: string;
  fault_t_s: number;
  position: LatLon;
  /** When the swarm gave up the drone's cells; `null` before that. */
  noticed_t_s: number | null;
  cells: number;
};

/** Drones whose fault has begun and which lose cells in this run. */
export function dropouts(run: SwarmRun, t: number): Dropout[] {
  return run.drones.flatMap(({ id }, i) => {
    const orphaned = run.ledger.filter(
      (e) => e.drone_id === id && e.event === "orphaned",
    );
    const fault = run.faults.find((f) => f.drone_id === id);
    if (!fault || fault.t_s > t || orphaned.length === 0) return [];
    const seen = orphaned.filter((e) => e.t_s <= t);
    return [
      {
        drone_id: id,
        fault: faultLabel(fault),
        fault_t_s: fault.t_s,
        position: positionAt(run, i, fault.t_s),
        noticed_t_s: seen[0]?.t_s ?? null,
        cells: seen.length,
      },
    ];
  });
}

export type Reassignment = {
  from: string;
  to: string;
  cells: number[];
  t_s: number;
  label: string;
  /** Middle of the moved cells, where the arrow points. */
  target: LatLon;
};

const plural = (n: number): string => `${n} cell${n === 1 ? "" : "s"}`;

export function reassignments(run: SwarmRun, t: number): Reassignment[] {
  const orphaned = new Map<number, string>();
  const groups = new Map<string, Omit<Reassignment, "label" | "target">>();
  for (const e of run.ledger) {
    if (e.t_s > t) break;
    if (e.event === "orphaned") orphaned.set(e.cell, e.drone_id);
    else {
      const from = orphaned.get(e.cell);
      if (from === undefined) continue;
      orphaned.delete(e.cell);
      const key = `${from}>${e.drone_id}`;
      const g = groups.get(key) ?? {
        from,
        to: e.drone_id,
        cells: [],
        t_s: e.t_s,
      };
      g.cells.push(e.cell);
      groups.set(key, g);
    }
  }
  return [...groups.values()].map((g) => {
    const at = g.cells.map((c) => run.cells[c] as LatLon);
    const mean = (k: "lat" | "lon") =>
      at.reduce((sum, p) => sum + p[k], 0) / at.length;
    return {
      ...g,
      label: `${g.from} → ${g.to}: ${plural(g.cells.length)}`,
      target: { lat: mean("lat"), lon: mean("lon") },
    };
  });
}

export type LegendEntry = {
  drone_id: string;
  pattern: Pattern;
  dropped: boolean;
  text: string;
};

export function legend(run: SwarmRun, t: number): LegendEntry[] {
  const cells = cellStates(run, t);
  const down = new Map(dropouts(run, t).map((d) => [d.drone_id, d]));
  return run.drones.map(({ id }, i) => {
    const own = cells.filter((c) => c.owner === id);
    const passed = own.filter((c) => c.passed).length;
    const d = down.get(id);
    const status = d
      ? `✖ dropped out (${d.fault} at t=${d.fault_t_s} s)`
      : "✔ no dropout";
    return {
      drone_id: id,
      pattern: patternOf(i),
      dropped: d !== undefined,
      text: `${id} · ${patternOf(i)} · ${status} · ${plural(own.length)}, ${passed} passed`,
    };
  });
}

/**
 * Cells nobody passed and the swarm never gave up: a drone's position estimate
 * counted them, so they were never reassigned. For a finished run.
 */
export function claimedButMissed(run: SwarmRun): number[] {
  const orphaned = new Set(
    run.ledger.filter((e) => e.event === "orphaned").map((e) => e.cell),
  );
  return run.covered_t_s.flatMap((t, cell) =>
    t === null && !orphaned.has(cell) ? [cell] : [],
  );
}

/** Tracks in the shape the 3D view takes. */
export function droneSamples(run: SwarmRun) {
  return run.drones.map(({ id }, i) => ({
    id,
    samples: (run.tracks[i] ?? []).map((p) => ({
      t_s: p.t_s,
      lat: p.lat,
      lon: p.lon,
      alt_m: p.alt_m,
      battery_pct: 100,
    })),
  }));
}
