import { readFile } from "node:fs/promises";
import { expect, type Page, test } from "@playwright/test";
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
  page.on("worker", (w) => workers.push(w.url()));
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

test("the area cannot be redrawn once a route exists", async ({ page }) => {
  const handles = page.locator(".leaflet-marker-draggable");
  await page.goto("/");
  await expect(handles.first()).toBeVisible();
  await planField(page);
  await expect(handles).toHaveCount(0);
});
