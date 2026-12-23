import { gzipSync } from "node:zlib";
import { expect, test } from "@playwright/test";
import {
  approveRoofMission,
  expectNoConsoleErrors,
  pixelSpread,
  planRoofMission,
  setup,
} from "./helpers";

test.beforeEach(async ({ page }, testInfo) => setup(page, testInfo));

test("3D view: site renders, replay time moves the drone, 2D comes back", async ({
  page,
}) => {
  // ponytail: surface.json is optional and the loader learns that from a 404,
  // which Chromium logs. Listing pack files in site.json would remove it.
  const assertClean = expectNoConsoleErrors(page, /\/surface\.json$/);
  await page.goto("/");
  await planRoofMission(page);

  // Everything fetched from here on by opening 3D counts against the budget.
  await page.waitForLoadState("networkidle");
  const chunks: Promise<number>[] = [];
  page.on("response", (r) => {
    if (new URL(r.url()).pathname.endsWith(".js"))
      chunks.push(r.body().then((b) => gzipSync(b).length));
  });
  await page.getByRole("button", { name: "3D view" }).click();

  const view = page.getByTestId("mission-3d");
  await expect(view).toHaveAttribute("data-ready", "true");
  await expect(view.getByText("3D PREVIEW")).toBeVisible();
  await expect(view.getByText(/Synthetic terrain/)).toBeVisible();
  await expect(view.getByText(/⚠ wp\w+: geofence/).first()).toBeVisible();
  await expect.poll(() => pixelSpread(view)).toBeGreaterThan(8);

  const sizes = await Promise.all(chunks);
  const total = sizes.reduce((a, b) => a + b, 0);
  console.log(`3D chunks: ${sizes.length} files, ${total} bytes gzip`);
  expect(total).toBeGreaterThan(0);
  expect(total).toBeLessThanOrEqual(900 * 1024);

  // Approval gating is the same in 3D.
  await approveRoofMission(page);
  const player = page.getByRole("region", { name: "Replay player" });
  const toggle = player.getByRole("button", { name: /^(Play|Pause)$/ });
  if ((await toggle.textContent()) === "Pause") await toggle.click();
  const slider = player.getByRole("slider");
  const at = async (fraction: number) => {
    const max = Number(await slider.getAttribute("max"));
    await slider.fill(String(Math.round(max * fraction)));
  };
  await at(0.25);
  await expect(view).toHaveAttribute("data-drones", /^drone:-?[\d.]+,/);
  const before = await view.getAttribute("data-drones");
  await at(0.6);
  await expect(view).not.toHaveAttribute("data-drones", before ?? "");
  await expect(view.getByText(/⚠/)).toHaveCount(0);

  await page.getByRole("button", { name: "2D map" }).click();
  await expect(view).toHaveCount(0);
  await expect(page.getByRole("application")).toBeVisible();
  await expect(page.getByTitle("Drone")).toBeVisible();
  assertClean();
});
