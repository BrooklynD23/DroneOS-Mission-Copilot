import { expect, test } from "@playwright/test";
import { planRoofMission, setup } from "./helpers";

test.beforeEach(async ({ page }, testInfo) => setup(page, testInfo));

for (const width of [1280, 1440]) {
  test(`violating waypoints are inside the map at ${width} px`, async ({
    page,
  }) => {
    await page.setViewportSize({ width, height: 800 });
    await page.goto("/");
    await planRoofMission(page);
    const map = page.getByRole("application");
    const bad = page.getByTitle(/violates a constraint/);
    await expect(bad.first()).toBeAttached();
    await expect
      .poll(async () => {
        const box = await map.boundingBox();
        if (!box) return -1;
        let outside = 0;
        for (const marker of await bad.all()) {
          const m = await marker.boundingBox();
          if (
            !m ||
            m.x < box.x ||
            m.y < box.y ||
            m.x + m.width > box.x + box.width ||
            m.y + m.height > box.y + box.height
          )
            outside++;
        }
        return outside;
      })
      .toBe(0);
  });
}

test("a scenario without a site pack drops the site layers", async ({
  page,
}) => {
  await page.goto("/");
  const map = page.getByRole("application");
  await expect(map.getByText(/Synthetic terrain/)).toBeVisible();
  await page.getByLabel("Scenario").selectOption("solar-east");
  await expect(map.getByText(/Synthetic terrain/)).toHaveCount(0);
  await expect(map.getByText(/OpenStreetMap/)).toBeVisible();
  await page.getByLabel("Scenario").selectOption("north-roof");
  await expect(map.getByText(/Synthetic terrain/)).toBeVisible();
});
