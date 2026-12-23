import { describe, expect, it } from "vitest";
import { projector } from "./plot";

describe("projector", () => {
  it("fits the points in the box, north up, same scale on both axes", () => {
    const p = projector(
      [
        { lat: 0, lon: 0 },
        { lat: 0.001, lon: 0.002 },
      ],
      220,
      220,
      10,
    );
    expect(p({ lat: 0, lon: 0 })).toEqual([10, 160]);
    expect(p({ lat: 0.001, lon: 0.002 })).toEqual([210, 60]);
  });

  it("copes with a single point", () => {
    expect(
      projector([{ lat: 1, lon: 1 }], 100, 100, 0)({ lat: 1, lon: 1 }),
    ).toEqual([50, 50]);
  });
});
