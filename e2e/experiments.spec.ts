import { expect, test } from "@playwright/test";
import { expectNoConsoleErrors, setup } from "./helpers";

test.beforeEach(async ({ page }, testInfo) => setup(page, testInfo));

test("/experiments: honest status and no invented results", async ({
  page,
}) => {
  const assertClean = expectNoConsoleErrors(page);
  await page.goto("/");
  await page.getByRole("link", { name: "Experiments" }).click();
  await expect(
    page.getByRole("heading", { name: "Experiments", level: 1 }),
  ).toBeVisible();

  const prereg = page.getByRole("region", { name: "Preregistrations" });
  for (const code of ["E1", "E2", "E3"]) {
    const row = prereg.getByRole("row", { name: new RegExp(`${code}:`) });
    await expect(row).toContainText("✔ PREREGISTERED");
    await expect(row).toContainText("no results yet");
  }
  await expect(prereg.getByRole("row", { name: /E2:/ })).toContainText(
    "Held-out conditions were exposed",
  );
  await expect(
    prereg.getByText("Held-out conditions were exposed"),
  ).toHaveCount(1);
  const e4 = prereg.getByRole("row", { name: /E4:/ });
  await expect(e4).toContainText("Draft, not preregistered");
  await expect(e4).not.toContainText("✔");
  await expect(e4).toContainText("no results yet");

  const exploratory = page.getByRole("region", {
    name: "Exploratory runs, not preregistered",
  });
  await expect(
    exploratory.getByText("E4: not preregistered, exploratory"),
  ).toBeVisible();
  await expect(exploratory.getByText("◇ TIER A SIM")).toBeVisible();
  await expect(
    exploratory.getByText(/held-out schedules have already been seen/i),
  ).toBeVisible();
  await expect(exploratory.getByRole("table")).toContainText("motor_out");
  await expect(page.getByText("PX4 SITL")).toHaveCount(0);
  assertClean();
});
