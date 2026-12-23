import { expect, test } from "@playwright/test";
import { expectNoConsoleErrors, pixelSpread, setup } from "./helpers";

test.beforeEach(async ({ page }, testInfo) => setup(page, testInfo));

test("swarm replay: dropout, reassignment and per-drone ribbons", async ({
  page,
}) => {
  const assertClean = expectNoConsoleErrors(page);
  await page.goto("/");
  await page.getByRole("button", { name: "Swarm replay" }).click();
  const player = page.getByRole("region", { name: "Simulator run player" });
  const legend = player.getByRole("region", { name: "Swarm legend" });
  await expect(legend.getByText(/d1 · diagonal stripes/)).toBeVisible();
  await expect(legend.getByText(/✖/)).toHaveCount(0);

  const slider = player.getByRole("slider", { name: /Run time/ });
  await slider.fill("40");
  await expect(legend.getByText(/✖ d2 dropout: MOTOR 1 OUT/)).toBeVisible();
  await expect(legend.getByText(/reassigned d2 → d1: 4 cells/)).toBeVisible();
  await expect(legend.getByText(/reassigned d2 → d3: 5 cells/)).toBeVisible();
  await expect(
    player.getByText(/never learns this.*cell 19 here/),
  ).toBeVisible();
  const plan = page.getByRole("img", { name: /2D plan of the swarm replay/ });
  await expect(plan.getByText("✖ d2 dropout")).toBeVisible();
  await expect(plan.getByText("d2 → d3: 5 cells")).toBeVisible();

  await page.getByLabel("3D", { exact: true }).check();
  const view = page.getByTestId("mission-3d");
  await expect(view).toHaveAttribute("data-ready", "true");
  await expect(view).toHaveAttribute("data-tracks", "d1 d2 d3 d4");
  await expect(view).toHaveAttribute("data-drones", /drone|d1:/);
  await expect.poll(() => pixelSpread(view)).toBeGreaterThan(4);
  assertClean();
});

test("a slow replay load never replaces the one picked after it", async ({
  page,
}) => {
  let release = () => {};
  const held = new Promise<void>((resolve) => {
    release = resolve;
  });
  await page.route("**/sim-runs/fault.json", async (route) => {
    await held;
    await route.continue();
  });
  await page.goto("/");
  await page.getByRole("button", { name: "Fault replay" }).click();
  await page.getByRole("button", { name: "Swarm replay" }).click();
  const player = page.getByRole("region", { name: "Simulator run player" });
  await expect(player.getByText(/TIER A SIM · e4-square/)).toBeVisible();
  const late = page.waitForResponse(/sim-runs\/fault\.json/);
  release();
  await (await late).finished();
  // give a stale load time to render before looking
  await page.waitForTimeout(500);
  await expect(player.getByText(/TIER A SIM · e4-square/)).toBeVisible();
});
