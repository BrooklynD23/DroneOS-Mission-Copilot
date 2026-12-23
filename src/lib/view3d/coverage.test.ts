import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import compiled from "../../../engine/fixtures/compiled/viewpoint_3d.json";
import box from "../../../engine/fixtures/meshes/box.json";
import { CoverageLegend } from "../../components/CoverageLegend";
import { coverageColors, coverageView, RAMP, rampFor } from "./coverage";

const meta = {
  coverage_pct: 62.5,
  faces: 4,
  face_0_pct: 100,
  face_1_pct: 0,
  face_2_pct: 49.9,
  face_3_pct: 50,
};

describe("colour ramp", () => {
  it.each([
    [0, "not covered"],
    [0.1, "under 50 %"],
    [49.9, "under 50 %"],
    [50, "50 to under 90 %"],
    [89.9, "50 to under 90 %"],
    [90, "90 to 100 %"],
    [100, "90 to 100 %"],
  ])("%s %% is %s", (pct, label) => expect(rampFor(pct).label).toBe(label));

  it("has one colour and label per step", () => {
    expect(new Set(RAMP.map((r) => r.color)).size).toBe(RAMP.length);
    expect(new Set(RAMP.map((r) => r.label)).size).toBe(RAMP.length);
  });
});

describe("coverageView", () => {
  it("labels every face in order, zero coverage included", () => {
    const view = coverageView("viewpoint_3d", meta);
    expect(view?.faces.map((f) => f.label)).toEqual([
      "face 1: 100 % covered",
      "face 2: 0 % (not covered)",
      "face 3: 49 % covered",
      "face 4: 50 % covered",
    ]);
    expect(view?.totalPct).toBe(62);
    expect(view?.legend.map((l) => l.count)).toEqual([1, 1, 1, 1]);
  });

  it("is hidden for other patterns, and without per-face data", () => {
    expect(coverageView("orbit", meta)).toBeNull();
    expect(coverageView(undefined, meta)).toBeNull();
    expect(coverageView("viewpoint_3d", { coverage_pct: 10 })).toBeNull();
  });

  it("reads what the engine writes", () => {
    const view = coverageView(compiled.pattern, compiled.meta);
    expect(view?.faces).toHaveLength(box.triangles.length);
  });
});

describe("coverageColors", () => {
  it("gives each face its own three vertices in its ramp colour", () => {
    const mesh = {
      vertices: [
        [0, 0, 0],
        [1, 0, 0],
        [0, 1, 0],
      ],
      triangles: [
        [0, 1, 2],
        [2, 1, 0],
      ],
    } as const;
    const { positions, colors } = coverageColors(mesh, [0, 100]);
    expect([...positions.slice(9, 12)]).toEqual([0, 1, 0]);
    expect(colors).toHaveLength(18);
    expect(colors.slice(0, 3)).not.toEqual(colors.slice(9, 12));
    expect(colors.slice(0, 3)).toEqual(colors.slice(3, 6));
  });

  it("refuses a mesh that does not match the coverage", () => {
    const mesh = { vertices: [], triangles: [[0, 1, 2]] } as const;
    expect(() => coverageColors(mesh, [])).toThrow(/1 faces/);
  });
});

describe("CoverageLegend", () => {
  const html = (pattern: string) =>
    renderToStaticMarkup(createElement(CoverageLegend, { pattern, meta }));

  it("writes the total, the ramp and the uncovered faces as text", () => {
    const out = html("viewpoint_3d");
    expect(out).toContain("Coverage 62 %");
    for (const r of RAMP) expect(out).toContain(r.label);
    expect(out).toContain("face 2: 0 % (not covered)");
    expect(out).toContain("not measured");
  });

  it("renders nothing for another pattern", () => {
    expect(html("orbit")).toBe("");
  });
});
