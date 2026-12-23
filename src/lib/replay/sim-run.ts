import { FaultRun, type SimRun, SwarmRun } from "../schema/sim-run";

type FetchFn = (url: string) => Promise<Response>;
const SCHEMAS = { fault: FaultRun, swarm: SwarmRun };

export async function loadSimRun<K extends keyof typeof SCHEMAS>(
  kind: K,
  fetchFn: FetchFn = (u) => fetch(u),
): Promise<Extract<SimRun, { kind: K }>> {
  const res = await fetchFn(`/sim-runs/${kind}.json`);
  if (!res.ok) throw new Error(`${kind}.json: HTTP ${res.status}`);
  return SCHEMAS[kind].parse(await res.json()) as Extract<SimRun, { kind: K }>;
}

/** A loader whose superseded calls resolve to `null`, whatever their outcome. */
export function latestOnly<A, R>(
  load: (arg: A) => Promise<R>,
): (arg: A) => Promise<R | null> {
  let newest = 0;
  return async (arg) => {
    const mine = ++newest;
    try {
      const out = await load(arg);
      return mine === newest ? out : null;
    } catch (e) {
      if (mine !== newest) return null;
      throw e;
    }
  };
}
