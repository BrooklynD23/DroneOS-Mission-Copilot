import { describe, expect, it } from "vitest";
import { diffLabel } from "./diff-label";

describe("diffLabel", () => {
  it("credits the LLM or the deterministic fix", () => {
    expect(diffLabel({ source: "llm", round: 2 })).toBe("LLM repair round 2");
    expect(diffLabel({ source: "deterministic", round: 0 })).toBe(
      "DETERMINISTIC FIX",
    );
  });
  it("credits no LLM for a recorded repair (replay mode)", () => {
    expect(diffLabel({ source: "llm", round: 1 }, true)).toBe(
      "Recorded repair, round 1",
    );
    expect(diffLabel({ source: "deterministic", round: 0 }, true)).toBe(
      "DETERMINISTIC FIX",
    );
  });
});
