import type { RepairDiff } from "../schema/validation";

/** `recorded`: the repair was replayed from a fixture: no LLM is credited. */
export function diffLabel(
  d: Pick<RepairDiff, "source" | "round">,
  recorded = false,
): string {
  if (d.source !== "llm") return "DETERMINISTIC FIX";
  return recorded
    ? `Recorded repair, round ${d.round}`
    : `LLM repair round ${d.round}`;
}
