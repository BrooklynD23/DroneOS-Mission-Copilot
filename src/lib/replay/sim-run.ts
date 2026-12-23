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
