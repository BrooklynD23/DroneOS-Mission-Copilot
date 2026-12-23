import { readFile } from "node:fs/promises";
import { expect, type Page, test } from "@playwright/test";
import northRoof from "../src/data/scenarios/north-roof.json" with {
  type: "json",
};
import { setup } from "./helpers";

test.beforeEach(async ({ page }, testInfo) => setup(page, testInfo));

const waypoints = (page: Page) => page.getByText(/^Waypoints \(\d+\)$/);
const exportPlan = (page: Page) =>
  page.getByRole("button", { name: /Export QGroundControl \.plan/ });
const exportKmz = (page: Page) =>
  page.getByRole("button", { name: /Export DJI \.kmz/ });
const approve = (page: Page) => page.getByRole("button", { name: "Approve" });

async function planField(page: Page) {
  await page.goto("/");
  await page.getByLabel("Scenario").selectOption("north-roof");
  await page
    .getByRole("button", { name: "Map the field north of home at 2 cm" })
    .click();
  await page.getByRole("button", { name: "Plan", exact: true }).click();
  await expect(page.getByText("SPEC: area_survey")).toBeVisible();
}

test("spec preset: edit, recompile in the worker, export", async ({ page }) => {
  // The browser logs the loader's probe for the optional surface.json, which
  // this pack does not have. Any other 404 or console error still fails.
  const errors: string[] = [];
  const missing: string[] = [];
  page.on("console", (m) => {
    if (m.type() === "error" && !m.text().includes("status of 404"))
      errors.push(m.text());
  });
  page.on("pageerror", (e) => errors.push(e.message));
  page.on("response", (r) => {
    if (r.status() === 404) missing.push(new URL(r.url()).pathname);
  });
  const workers: string[] = [];
  page.on("worker", (w) => {
    // MapLibre runs its own tile worker; only the engine worker is counted.
    if (!w.url().includes("maplibre")) workers.push(w.url());
  });
  await planField(page);
  const before = await waypoints(page).textContent();

  const overlap = page.getByLabel("Side overlap (0 to 0.95)");
  await expect(overlap).toHaveAttribute("max", "0.95");
  await overlap.fill("0.8");
  await overlap.press("Enter");
  await expect(waypoints(page)).not.toHaveText(before ?? "");
  expect(workers.length).toBe(1);

  await expect(page.getByText(/not yet verified against/)).toBeVisible();
  await expect(exportPlan(page)).toBeDisabled();
  await expect(exportKmz(page)).toBeDisabled();
  await expect(
    page.getByText("Export disabled: approve the mission first."),
  ).toBeVisible();
  await approve(page).click();
  const [download] = await Promise.all([
    page.waitForEvent("download"),
    exportPlan(page).click(),
  ]);
  expect(download.suggestedFilename()).toBe("north-roof-area_survey.plan");
  const plan = JSON.parse(await readFile(await download.path(), "utf8"));
  expect(plan.fileType).toBe("Plan");
  expect(plan.notes).toContain("Not validated for flight.");

  const [kmz] = await Promise.all([
    page.waitForEvent("download"),
    page.getByRole("button", { name: /Export DJI \.kmz/ }).click(),
  ]);
  const zip = await readFile(await kmz.path());
  expect(zip.subarray(0, 2).toString()).toBe("PK");
  expect(zip.includes("Not validated for flight.")).toBe(true);
  expect(errors).toEqual([]);
  expect(missing).toEqual(["/sites/synthetic-campus/surface.json"]);
});

test("violations disable export and approve", async ({ page }) => {
  await planField(page);
  await expect(approve(page)).toBeEnabled();
  const gsd = page.getByLabel("Ground sample distance (cm)");
  await gsd.fill("5"); // about 91 m, over the 40 m ceiling
  await gsd.press("Enter");
  await expect(page.getByText(/Export disabled: \d+ violation/)).toBeVisible();
  await expect(exportPlan(page)).toBeDisabled();
  await expect(page.getByRole("button", { name: "Approve" })).toBeDisabled();
});

test("a route the replay cannot take is approved, exported, then revoked by an edit", async ({
  page,
}) => {
  await planField(page);
  const speed = page.getByLabel("Speed (m/s)");
  await speed.fill("20");
  await speed.press("Enter");
  await expect(page.getByText(/cannot be replayed here/)).toBeVisible();
  await expect(exportPlan(page)).toBeDisabled();
  await approve(page).click();
  await expect(page.getByText("Mission approved.")).toBeVisible();
  await expect(exportPlan(page)).toBeEnabled();
  await speed.fill("18");
  await speed.press("Enter");
  await expect(page.getByText("Mission approved.")).toBeHidden();
  await expect(exportPlan(page)).toBeDisabled();
  await expect(approve(page)).toBeEnabled();
});

test("an invalid edit restores the field and says so", async ({ page }) => {
  await planField(page);
  const overlap = page.getByLabel("Side overlap (0 to 0.95)");
  const before = await overlap.inputValue();
  await overlap.fill("2");
  await overlap.press("Enter");
  await expect(page.getByText(/previous value .* was kept/)).toBeVisible();
  await expect(overlap).toHaveValue(before);
});

test("a dragged vertex changes the area sent to the planner", async ({
  page,
}) => {
  await page.goto("/");
  const map = page.getByRole("application", { name: /^Mission map/ });
  await expect(map).toHaveAttribute("data-handles", /\d+,\d+/);
  await map.scrollIntoViewIfNeeded();
  const before = (await map.getAttribute("data-handles")) ?? "";
  const [x = 0, y = 0] = (before.split(" ")[0] ?? "").split(",").map(Number);
  const box = await map.boundingBox();
  if (!box) throw new Error("map has no box");
  await page.mouse.move(box.x + x, box.y + y);
  await page.mouse.down();
  await page.mouse.move(box.x + x + 20, box.y + y + 20, { steps: 8 });
  await page.mouse.up();
  await expect(map).not.toHaveAttribute("data-handles", before);

  await page
    .getByRole("button", { name: "Map the field north of home at 2 cm" })
    .click();
  const sent = page.waitForRequest("**/api/plan");
  await page.getByRole("button", { name: "Plan", exact: true }).click();
  const area = (await sent).postDataJSON().area;
  expect(area).toHaveLength(northRoof.area.length);
  expect(area).not.toEqual(northRoof.area);
});

test("the area cannot be redrawn once a route exists", async ({ page }) => {
  await page.goto("/");
  const map = page.getByRole("application", { name: /^Mission map/ });
  await expect(map).toHaveAttribute("data-handles", /\d+,\d+/);
  await planField(page);
  await expect(map).not.toHaveAttribute("data-handles", /.*/);
});

// No preset draws a structure, so the plan request is swapped for one that
// carries a facade spec. The verdicts are the real server's, then the worker's.
test("a clearance breach on a drawn structure blocks approve and export", async ({
  page,
}) => {
  const face = [
    { lat: 47.3981, lon: 8.5455 },
    { lat: 47.3981, lon: 8.5457 },
  ];
  await page.route("**/api/plan", async (route) => {
    if (route.request().method() !== "POST") return route.continue();
    const { scenario_id, request } = route.request().postDataJSON();
    const spec = {
      pattern: "facade_scan",
      speed_mps: 2,
      altitude: { mode: "agl", value_m: 15 },
      face,
      base_m: 6,
      top_m: 12,
      standoff_m: 3, // under the 5 m minimum clearance
      vertical_overlap: 0.2,
      horizontal_overlap: 0.2,
      camera: {
        sensor_w_mm: 13.2,
        sensor_h_mm: 8.8,
        focal_mm: 8.8,
        image_w_px: 5472,
        image_h_px: 3648,
      },
    };
    const data = {
      op: "repair",
      scenario_id,
      request,
      spec,
      method: "deterministic",
      round: 1,
    };
    await route.fulfill({ response: await route.fetch({ postData: data }) });
  });
  await page.goto("/");
  await page.getByLabel("Scenario").selectOption("north-roof");
  await page
    .getByRole("button", { name: "Map the field north of home at 2 cm" })
    .click();
  await page.getByRole("button", { name: "Plan", exact: true }).click();
  await expect(page.getByText("SPEC: facade_scan")).toBeVisible();

  const blocked = async () => {
    await expect(page.getByText(/✗ BUILDINGS/)).toBeVisible();
    await expect(
      page.getByText(/Export disabled: \d+ violation/),
    ).toBeVisible();
    await expect(approve(page)).toBeDisabled();
    await expect(exportPlan(page)).toBeDisabled();
    await expect(exportKmz(page)).toBeDisabled();
  };
  await blocked(); // server verdict
  const speed = page.getByLabel("Speed (m/s)");
  await speed.fill("3");
  await speed.press("Enter");
  await expect(page.getByText("Recompiling route…")).toBeHidden();
  await blocked(); // worker verdict

  // the same route at a safe standoff is approvable: nothing else blocks it
  const standoff = page.getByLabel("Standoff (m)");
  await standoff.fill("8");
  await standoff.press("Enter");
  await expect(approve(page)).toBeEnabled();
});
