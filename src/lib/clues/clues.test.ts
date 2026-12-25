// WAVE-23 T23.3. The numbered tests are the scope rules, written as checks.
import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";
import { validate as engineValidate } from "../engine/server";
import { type FlowEvent, initialFlow, reduce } from "../flow";
import { getScenario } from "../scenarios";
import type { Scenario } from "../schema/scenario";
import { loadScenarioSite } from "../sites";
import { validate } from "../validator/validate";
import {
  checkLookAgain,
  LOOK_AGAIN_HEIGHT_M,
  lookAgainMission,
} from "./look-again";
import {
  alertText,
  demonstrationOnly,
  expireWaiting,
  loadDemo,
  markOf,
  NOTHING_MATCHED,
  REVIEW_WINDOW_MIN,
  review,
  STATUS_TEXT,
  searchSummary,
} from "./review";
import {
  Alert,
  Colour,
  DemoManifest,
  Description,
  Evaluation,
  Item,
} from "./schema";

const read = (path: string): unknown => JSON.parse(readFileSync(path, "utf8"));
const demo = DemoManifest.parse(read("public/clues/demo/alerts.json"));
const scenario = getScenario("baldy-south") as Scenario;
const site = await loadScenarioSite(scenario);
if (!site) throw new Error("baldy-south pack missing");

const description = {
  items: [{ item: "jacket", colour: "orange" }],
  last_known: {
    lat: 34.2645,
    lon: -117.629,
    radius_m: 300,
    time: "2026-01-01T08:00:00Z",
  },
  made_up: true,
};

const alert = (n: number, over: Partial<Alert> = {}): Alert => ({
  id: `x${n}`,
  item: "jacket",
  colour: "orange",
  confidence: 0.8,
  picture: "/clues/demo/a1.png",
  place: { lat: 34.2649, lon: -117.6293 },
  seen_at: "2026-01-01T09:10:00Z",
  status: "waiting",
  ...over,
});

describe("1. a description holds items, colours and a last known place only", () => {
  it("accepts the closed shape", () => {
    expect(Description.safeParse(description).success).toBe(true);
  });

  const fields = [
    "name",
    "face",
    "age",
    "height",
    "ethnicity",
    "notes",
    "anything",
  ];
  it.each(fields)("refuses %s, wherever it is put", (field) => {
    const extra = { [field]: "x" };
    for (const bad of [
      { ...description, ...extra },
      { ...description, items: [{ ...description.items[0], ...extra }] },
      { ...description, last_known: { ...description.last_known, ...extra } },
    ])
      expect(Description.safeParse(bad).success).toBe(false);
  });

  it("refuses other items, other colours and a description not marked made up", () => {
    for (const bad of [
      { ...description, items: [{ item: "person", colour: "red" }] },
      { ...description, items: [{ item: "hat", colour: "teal" }] },
      { ...description, items: [] },
      { ...description, made_up: false },
    ])
      expect(Description.safeParse(bad).success).toBe(false);
  });

  it("refuses words where the place and time belong", () => {
    for (const field of ["lat", "lon", "radius_m", "time"])
      for (const value of ["a sentence about somebody", { name: "x" }]) {
        const last_known = { ...description.last_known, [field]: value };
        expect(
          Description.safeParse({ ...description, last_known }).success,
        ).toBe(false);
      }
  });

  it("caps the digits of a time and the size of a radius", () => {
    const at = (change: object) =>
      Description.safeParse({
        ...description,
        last_known: { ...description.last_known, ...change },
      }).success;
    expect(at({ time: "2026-01-01T08:00:00.123456Z" })).toBe(true);
    expect(at({ time: "2026-01-01T08:00:00.1234567Z" })).toBe(false);
    expect(at({ time: "2026-01-01T08:00Z" })).toBe(false);
    expect(at({ radius_m: 100_000 })).toBe(true);
    expect(at({ radius_m: 100_001 })).toBe(false);
  });

  it("the item and colour lists are the lists the pictures are made from", () => {
    const catalogue = read(
      "sim/droneos_sim/clues/assets/catalogue.json",
    ) as Record<"items" | "colours", object>;
    expect(Item.options).toEqual(Object.keys(catalogue.items));
    expect(Colour.options).toEqual(Object.keys(catalogue.colours));
  });

  it("an alert is closed too", () => {
    expect(Alert.safeParse(alert(1)).success).toBe(true);
    expect(Alert.safeParse({ ...alert(1), name: "x" }).success).toBe(false);
  });

  it.each([
    ["id", "John Smith, male, 34"],
    ["id", "johnsmith"],
    ["item", "body"],
    ["colour", "teal"],
    ["picture", "/clues/demo/johnsmith.png"],
    ["picture", "/elsewhere/a1.png"],
    ["picture", "John Smith"],
  ])("an alert's %s is not %s", (field, value) => {
    expect(Alert.safeParse({ ...alert(1), [field]: value }).success).toBe(
      false,
    );
  });

  it("the demo file is closed all the way down", () => {
    const [search] = demo.searches;
    for (const bad of [
      { ...demo, name: "x" },
      { ...demo, searches: [{ ...search, name: "x" }] },
      { ...demo, searches: [{ ...search, id: "John Smith, male" }] },
      { ...demo, searches: [{ ...search, id: "johnsmith" }] },
      {
        ...demo,
        searches: [{ ...search, boxes: { "John Smith": [0, 0, 1, 1] } }],
      },
    ])
      expect(DemoManifest.safeParse(bad).success).toBe(false);
  });

  it("refuses inverted boxes, boxes without an alert and repeated ids", () => {
    const [search, other] = demo.searches;
    if (!search || !other) throw new Error("two searches expected");
    const [first] = search.alerts;
    if (!first) throw new Error("an alert expected");
    const withSearch = (change: object) =>
      DemoManifest.safeParse({
        ...demo,
        searches: [{ ...search, ...change }, other],
      }).success;
    const box = (b: number[]) => ({
      boxes: { ...search.boxes, [first.id]: b },
    });
    expect(withSearch({})).toBe(true);
    expect(withSearch(box([9, 1, 2, 5]))).toBe(false);
    expect(withSearch(box([1, 9, 5, 2]))).toBe(false);
    expect(withSearch(box([3, 1, 3, 5]))).toBe(false);
    expect(withSearch({ boxes: { ...search.boxes, z9: [0, 0, 1, 1] } })).toBe(
      false,
    );
    expect(withSearch({ alerts: [...search.alerts, first] })).toBe(false);
    // Nor the same id in two searches: it names the picture too.
    expect(
      DemoManifest.safeParse({
        ...demo,
        searches: [search, { ...other, alerts: [first] }],
      }).success,
    ).toBe(false);
  });
});

// That alerts move nothing is tested in the browser (e2e/clues.spec.ts), where the
// panel and the planner are both running. Here: what the review code can reach.
describe("2 and 3. reviewing only marks an alert", () => {
  it("confirming changes that alert's status and nothing else", () => {
    const alerts = [alert(1), alert(2)];
    const after = review(alerts, "x1", "confirmed");
    expect(after).toEqual([{ ...alerts[0], status: "confirmed" }, alerts[1]]);
    expect(alerts[0]?.status).toBe("waiting");
  });

  const imports = (file: string) =>
    [
      ...readFileSync(file, "utf8").matchAll(
        /(?:\bfrom\s+|\bimport\s*\(?\s*)["']([^"']+)["']/g,
      ),
    ]
      .map((m) => m[1])
      .sort();

  it("the review logic and the panel import nothing that can fly", () => {
    // Exact lists: a new import of flow, replay or the engine fails here.
    expect(imports("src/lib/clues/review.ts")).toEqual(["./schema"]);
    expect(imports("src/components/ClueReview.tsx")).toEqual([
      "./ClueReview.module.css",
      "@/lib/clues/review",
      "@/lib/clues/schema",
      "react",
    ]);
  });
});

describe("4. look again is one new point, checked like any route", () => {
  const check = (a: Alert, s: Scenario = scenario) => {
    const mission = lookAgainMission(a, s, site.terrain);
    return checkLookAgain(mission, s, site, async (input) =>
      engineValidate(input),
    );
  };

  it("is one point over the place, at a fixed height above the ground", async () => {
    const mission = lookAgainMission(alert(1), scenario, site.terrain);
    expect(mission.waypoints).toHaveLength(1);
    expect(mission.waypoints[0]).toMatchObject(alert(1).place);
    expect(LOOK_AGAIN_HEIGHT_M).toBe(30);
    const result = await check(alert(1));
    expect(result.violations).toEqual([]);
    // The same verdict as the server's validator gives.
    expect(result).toEqual(validate(mission, scenario, site));
  });

  it("is refused outside the fence, and Approve then does nothing", async () => {
    const result = await check(
      alert(1, { place: { lat: 34.29, lon: -117.63 } }),
    );
    expect(result.ok).toBe(false);
    expect(result.violations.map((v) => v.code)).toContain("geofence");
    const mission = lookAgainMission(alert(1), scenario, site.terrain);
    const flow = (
      [
        { type: "PLAN_START" },
        { type: "PLAN_OK", mission, validation: result },
        { type: "APPROVE" },
      ] as FlowEvent[]
    ).reduce(reduce, initialFlow(scenario.id));
    expect(flow.phase).toBe("review");
  });

  it("is refused below the battery floor", async () => {
    const low = {
      ...scenario,
      constraints: { ...scenario.constraints, battery_wh: 2 },
    };
    const result = await check(alert(1), low);
    expect(result.ok).toBe(false);
    expect(result.violations.map((v) => v.code)).toContain("battery");
  });

  it("refuses a site it cannot check in the browser", async () => {
    const built = { ...site, buildings: [{}] } as unknown as typeof site;
    await expect(
      checkLookAgain(
        lookAgainMission(alert(1), scenario, site.terrain),
        scenario,
        built,
        async (input) => engineValidate(input),
      ),
    ).rejects.toThrow(/cannot check/);
  });
});

describe("5. words", () => {
  it("says that no match is not an empty hillside", () => {
    expect(NOTHING_MATCHED).toBe(
      "Nothing matched here. That does not mean nothing is here.",
    );
  });

  it("an alert reads exactly 'possible match: <colour> <item>'", () => {
    expect(alertText(alert(1))).toBe("possible match: orange jacket");
  });

  it("every status has a word and a sign, not a colour", () => {
    for (const text of Object.values(STATUS_TEXT))
      expect(text).toMatch(/^\S \w/);
  });
});

describe("review", () => {
  it("an alert nobody looks at becomes not reviewed; a reviewed one stays", () => {
    const alerts = [alert(1), alert(2, { status: "dismissed" })];
    expect(expireWaiting(alerts).map((a) => a.status)).toEqual([
      "not_reviewed",
      "dismissed",
    ]);
    expect(REVIEW_WINDOW_MIN).toBe(10);
    // It can still be looked at afterwards.
    expect(review(expireWaiting(alerts), "x1", "confirmed")[0]?.status).toBe(
      "confirmed",
    );
  });

  it("sums up a search without claiming more than it knows", () => {
    expect(searchSummary([alert(1), alert(2, { status: "confirmed" })])).toBe(
      "2 possible matches, 1 waiting for you.",
    );
    expect(searchSummary([alert(1, { status: "dismissed" })])).toBe(
      "1 possible match, 0 waiting for you.",
    );
  });

  it("loads the demo pictures and the measured summary", async () => {
    const files: Record<string, string> = {
      "/clues/demo/alerts.json": "public/clues/demo/alerts.json",
      "/experiments/clues.json": "public/experiments/clues.json",
    };
    const loaded = await loadDemo(async (url) =>
      files[url]
        ? new Response(readFileSync(files[url]))
        : new Response("", { status: 404 }),
    );
    expect(loaded.searches).toEqual(demo.searches);
    expect(loaded.evaluation?.pictures).toBe(200);
  });

  it("says demonstration only unless a result clearly says otherwise", async () => {
    expect(demonstrationOnly(null)).toBe(true);
    expect(demonstrationOnly({ demonstration_only: true })).toBe(true);
    expect(demonstrationOnly({ demonstration_only: false })).toBe(false);
    // A result that cannot be read or fetched leaves the pictures usable.
    for (const result of [
      async () => new Response("not json"),
      async () => new Response("{}"),
      async () => new Response("", { status: 500 }),
      () => Promise.reject(new Error("offline")),
    ]) {
      const loaded = await loadDemo((url) =>
        url.startsWith("/clues/")
          ? Promise.resolve(
              new Response(readFileSync("public/clues/demo/alerts.json")),
            )
          : result(),
      );
      expect(loaded.evaluation).toBeNull();
    }
  });

  it("marks the finder's box, never smaller than can be seen", () => {
    // A tent: its box and a little around it.
    expect(markOf([40, 30, 120, 90], [160, 120])).toEqual({
      left: "22.5%",
      top: "21.666666666666668%",
      width: "55%",
      height: "56.666666666666664%",
    });
    // A tiny match gets the smallest mark, centred on it.
    expect(markOf([78, 58, 82, 62], [160, 120])).toEqual({
      left: "42.5%",
      top: "40%",
      width: "15%",
      height: "20%",
    });
    // Never outside the picture.
    expect(markOf([0, 0, 4, 4], [160, 120])).toMatchObject({
      left: "0%",
      top: "0%",
    });
  });

  it("without a measured result it claims nothing", async () => {
    const loaded = await loadDemo(async (url) =>
      url.startsWith("/clues/")
        ? new Response(readFileSync("public/clues/demo/alerts.json"))
        : new Response("", { status: 404 }),
    );
    expect(loaded.evaluation).toBeNull();
    await expect(
      loadDemo(async () => new Response("", { status: 500 })),
    ).rejects.toThrow(/500/);
  });
});

describe("the committed demo and result", () => {
  const evaluation = Evaluation.parse(read("public/experiments/clues.json"));

  it("the result is from the held-back pictures, and the app's finder follows the rule", () => {
    expect(evaluation.set).toBe("held_back");
    expect(evaluation.seeds).toEqual([1000, 1199]);
    expect(evaluation.made_up_pictures).toBe(true);
    expect(demo.finder).toBe(evaluation.default_finder);
  });

  it("one search has matches, the other none", () => {
    expect(demo.searches.map((s) => s.alerts.length > 0)).toEqual([
      true,
      false,
    ]);
  });

  it("every demo alert matches its description and can be looked at again", async () => {
    for (const search of demo.searches)
      for (const a of search.alerts) {
        expect(search.description.items).toContainEqual({
          item: a.item,
          colour: a.colour,
        });
        expect(readFileSync(`public${a.picture}`).length).toBeGreaterThan(100);
        expect(search.boxes[a.id]).toHaveLength(4);
        const mission = lookAgainMission(a, scenario, site.terrain);
        expect(validate(mission, scenario, site).violations).toEqual([]);
      }
  });
});
