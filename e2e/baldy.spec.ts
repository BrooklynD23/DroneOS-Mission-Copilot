import { expect, test } from "@playwright/test";
import { expectNoConsoleErrors, pixelSpread, setup } from "./helpers";

test.beforeEach(async ({ page }, testInfo) => setup(page, testInfo));

const NOTICE =
  "Plan only. Not flown in the physics simulator. Calm air assumed.";

test("Mt. Baldy: straight home breaks the height limit, back the same way does not", async ({
  page,
}) => {
  test.setTimeout(120_000);
  // Two files are optional and their loaders learn that from a 404, which
  // Chromium logs: the pack's surface.json, and a recorded replay (there is
  // none, so the route is replayed synthetically).
  const assertClean = expectNoConsoleErrors(
    page,
    /\/(sites\/baldy-south\/surface\.json|replays\/baldy-south\/manifest\.json)$/,
  );
  await page.goto("/");
  await expect(page.getByText(NOTICE)).toHaveCount(0);
  await page.getByLabel("Scenario").selectOption("baldy-south");
  await expect(page.getByText(NOTICE).first()).toBeVisible();
  // In replay mode the notice says who made the route, and the report panel
  // carries the plan-only sentence too.
  await expect(page.getByText(`${NOTICE} Route made by a script.`)).toHaveCount(
    2,
  );
  await expect(
    page.getByRole("region", { name: "Report", exact: true }),
  ).toContainText(NOTICE);
  await page
    .getByRole("button", { name: "Fly up the mountain and come home" })
    .click();
  await page.getByRole("button", { name: "Plan", exact: true }).click();

  // AGL_CEILING, on the leg from the far end straight home, and nothing else.
  const review = page.getByRole("region", { name: "Mission review" });
  await expect(
    review.getByText(
      /✗ HEIGHT ABOVE GROUND — leg 12 \(wp12->home\) reaches \d+(\.\d)? m above ground \(limit 120 m\)/,
    ),
  ).toBeVisible();
  await expect(review.locator("li", { hasText: /^✗/ })).toHaveCount(1);
  await expect(
    review.getByText("✗ 1 violations in 1 of 8 checks"),
  ).toBeVisible();
  // The leg home is drawn and marked as failing, on the 2D map and in 3D.
  const wayHome = /✗ Way home: 219 m above ground/;
  await expect(page.getByTitle(wayHome)).toBeVisible();
  await expect(page.getByTitle(wayHome)).toContainText(
    "(drawn beside the way out)",
  );
  await page.getByRole("button", { name: "3D view" }).click();
  const view = page.getByTestId("mission-3d");
  await expect(view).toHaveAttribute("data-way-home", "failing");
  await expect(view.getByText(wayHome)).toBeVisible();
  await page.getByRole("button", { name: "2D map" }).click();
  const approve = page.getByRole("button", { name: "Approve" });
  await expect(approve).toBeDisabled();

  await page.getByRole("button", { name: /^Repair/ }).click();
  await expect(
    review.getByRole("rowheader", { name: "wp23", exact: true }),
  ).toBeVisible();
  await expect(review.locator("li", { hasText: /^✗/ })).toHaveCount(0);
  await expect(review.getByText("✓ All 8 checks pass")).toBeVisible();
  await expect(review.getByText("✓ HEIGHT ABOVE GROUND — ok")).toBeVisible();
  await expect(review.getByText("Recorded repair, round 1")).toBeVisible();
  await expect(page.getByText(/LLM repair/)).toHaveCount(0);
  await expect(page.getByTitle(wayHome)).toHaveCount(0);
  await approve.click();

  await page.getByRole("button", { name: "3D view" }).click();
  await expect(view).toHaveAttribute("data-ready", "true");
  await expect(view).toHaveAttribute("data-way-home", "ok");
  await expect(view.getByText(wayHome)).toHaveCount(0);
  await expect(
    view.getByText(/Wilderness boundary: not checked/),
  ).toBeVisible();
  // One picture of this terrain (390,000 triangles) can take over 5 s without
  // a graphics card, as on the CI machine. Longer wait, same threshold.
  await expect
    .poll(() => pixelSpread(view), { timeout: 45_000 })
    .toBeGreaterThan(8);

  const player = page.getByRole("region", { name: "Replay player" });
  await expect(player.getByRole("status")).toContainText("SYNTHETIC");
  await player.getByRole("button", { name: "4×" }).click();
  const slider = player.getByRole("slider");
  const before = await slider.inputValue();
  const toggle = player.getByRole("button", { name: /^(Play|Pause)$/ });
  if ((await toggle.textContent()) === "Play") await toggle.click();
  await expect
    .poll(async () => Number(await slider.inputValue()))
    .toBeGreaterThan(Number(before));
  await expect(view).toHaveAttribute("data-drones", /^drone:-?[\d.]+,/);

  // The replay's battery reading is too kind: only the validator's figure.
  const telemetry = player.locator('dl[aria-label="Telemetry"]');
  await expect(telemetry.getByText("Alt")).toBeVisible();
  await expect(telemetry.getByText("Battery", { exact: true })).toHaveCount(0);
  await expect(telemetry).toContainText(
    /Battery at landing, from the validator\s*3[0-2]% left after \d+ s of flight \(the replay clock is shorter\)/,
  );
  await expect(page.getByText(NOTICE).first()).toBeVisible();
  await expect(
    page.getByRole("region", { name: "Report", exact: true }),
  ).toContainText(NOTICE);
  assertClean();
});
