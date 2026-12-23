import { expect, test } from "@playwright/test";
import { expectNoConsoleErrors, setup } from "./helpers";

test.beforeEach(async ({ page }, testInfo) => setup(page, testInfo));

test("fault replay: a chip seeks and shows the onboard response", async ({
  page,
}) => {
  const assertClean = expectNoConsoleErrors(page);
  await page.goto("/");
  await page.getByRole("button", { name: "Fault replay" }).click();
  const player = page.getByRole("region", { name: "Simulator run player" });
  await expect(player.getByText(/TIER A SIM · flat-hex/)).toBeVisible();
  await expect(page.getByText(/PX4 SITL/)).toHaveCount(0);

  const timeline = player.getByRole("region", { name: "Fault timeline" });
  const slider = player.getByRole("slider", { name: /Run time/ });
  await expect(timeline.getByRole("status")).toContainText("▶ CONTINUE");
  for (const label of ["GNSS LOST", "LINK LOST", "MOTOR 3 OUT"]) {
    await expect(
      timeline.getByRole("button", { name: new RegExp(label) }),
    ).toBeVisible();
  }
  await timeline.getByRole("button", { name: /LINK LOST/ }).click();
  await expect(slider).toHaveValue("30");
  await expect(timeline.getByRole("status")).toContainText(
    "▷ CONTINUE DEGRADED",
  );
  await timeline.getByRole("button", { name: /HOLD FOR LINK/ }).click();
  await expect(slider).toHaveValue("39");
  await expect(timeline.getByRole("status")).toContainText("⏸ HOLD FOR LINK");

  const decisions = player.getByRole("region", {
    name: "Decisions in flight",
  });
  await expect(
    decisions.getByText(/t_link_max_s = 60 s/).first(),
  ).toBeVisible();
  await decisions.getByRole("button", { name: "t = 89.0 s" }).click();
  await expect(timeline.getByRole("status")).toContainText("⌂ RTH");

  await player.getByRole("button", { name: "Play" }).click();
  await expect(slider).not.toHaveValue("89");
  await player.getByRole("button", { name: "Pause" }).click();
  assertClean();
});
