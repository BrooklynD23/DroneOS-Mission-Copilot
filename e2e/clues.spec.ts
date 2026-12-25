import { expect, type Page, test } from "@playwright/test";
import { expectNoConsoleErrors, setup } from "./helpers";

test.beforeEach(async ({ page }, testInfo) => setup(page, testInfo));

const MATCHES = { name: "Possible matches", exact: true };

// The pack has no surface.json and the scenario no recorded replay; both loaders
// learn that from a 404, which Chromium logs.
const EXPECTED_404 =
  /\/(sites\/baldy-south\/surface\.json|replays\/baldy-south\/manifest\.json)$/;

async function openBaldy(page: Page) {
  await page.goto("/");
  await page.getByLabel("Scenario").selectOption("baldy-south");
  return page.getByRole("region", MATCHES);
}

/** Plan, repair and approve the way up and back. */
async function flyRoute(page: Page) {
  await page
    .getByRole("button", { name: "Fly up the mountain and come home" })
    .click();
  await page.getByRole("button", { name: "Plan", exact: true }).click();
  await page.getByRole("button", { name: /^Repair/ }).click();
  await page.getByRole("button", { name: "Approve" }).click();
}

/**
 * The route table, the replay's length, and what it shows at every second of it:
 * the slider's step, so no stretch of the replay goes unread.
 */
async function flight(page: Page): Promise<string> {
  const player = page.getByRole("region", { name: "Replay player" });
  await expect(player).toBeVisible();
  const toggle = player.getByRole("button", { name: /^(Play|Pause)$/ });
  if ((await toggle.textContent()) === "Pause") await toggle.click();
  const { end, seen } = await player.evaluate(async (panel) => {
    const slider = panel.querySelector<HTMLInputElement>("input[type=range]");
    const telemetry = panel.querySelector('dl[aria-label="Telemetry"]');
    // React only notices a value set through the element's own setter.
    const set = Object.getOwnPropertyDescriptor(
      HTMLInputElement.prototype,
      "value",
    )?.set;
    if (!slider || !telemetry || !set) throw new Error("no replay to read");
    const end = Number(slider.max);
    const seen: string[] = [];
    for (let s = 0; s <= Math.ceil(end); s++) {
      set.call(slider, String(s));
      slider.dispatchEvent(new Event("input", { bubbles: true }));
      // React draws a typed value before the next microtask.
      await new Promise<void>((resolve) => queueMicrotask(resolve));
      seen.push(telemetry.textContent ?? "");
    }
    return { end, seen };
  });
  // The readings really follow the slider.
  expect(new Set(seen).size).toBeGreaterThan(end / 2);
  const review = page.getByRole("region", { name: "Mission review" });
  return [await review.innerText(), String(end), ...seen].join("\n");
}

/** Holds the site's terrain back, so a look-again stays unfinished. */
async function holdTerrain(page: Page): Promise<() => void> {
  let release = () => {};
  const held = new Promise<void>((resolve) => {
    release = resolve;
  });
  await page.route("**/sites/baldy-south/terrain.json", async (route) => {
    await held;
    await route.continue();
  });
  return release;
}

test("an alert appears, confirming it moves nothing, look again waits for Approve", async ({
  page,
}) => {
  test.setTimeout(120_000);
  const assertClean = expectNoConsoleErrors(page, EXPECTED_404);
  const matches = await openBaldy(page);
  const first = matches.getByRole("listitem").first();
  await expect(first.getByRole("heading")).toHaveText(
    /^possible match: (orange|blue|red) (tent|pack|hat)$/,
  );
  await expect(first).toContainText("? Waiting for you");
  await expect(first.getByRole("img")).toBeVisible();
  await expect(first).toContainText(/Confidence\s*\d+ of 100/);
  await expect(matches).toContainText("made-up pictures");

  const map = page.getByRole("application", { name: /^Mission map/ });
  const markers = () => map.locator(".maplibregl-marker").count();
  await expect.poll(markers).toBeGreaterThan(0);
  const before = await markers();
  // By keyboard: the button is reachable and Enter presses it.
  await first.getByRole("button", { name: "Confirm" }).focus();
  await page.keyboard.press("Enter");
  await expect(first).toContainText("✓ Confirmed");
  expect(await markers()).toBe(before);
  await expect(
    page.getByRole("region", { name: "Mission review" }),
  ).toHaveCount(0);
  await expect(page.getByRole("button", { name: "Approve" })).toHaveCount(0);

  // Look again: a one-point route that waits.
  await first.getByRole("button", { name: "Look again" }).click();
  const review = page.getByRole("region", { name: "Mission review" });
  await expect(review.getByText("Waypoints (1)")).toBeVisible();
  await expect(review.getByText("✓ All 8 checks pass")).toBeVisible();
  await expect(page.getByText("Nothing flies until you approve")).toBeVisible();
  await expect(page.locator("#review")).toBeFocused();
  const player = page.getByRole("region", { name: "Replay player" });
  await expect(player).toHaveCount(0);
  await expect(page.getByText("Route made by a script.")).toHaveCount(0);
  await page.getByRole("button", { name: "Approve" }).click();
  await expect(player.getByRole("status")).toContainText("SYNTHETIC");
  await expect(
    first.getByRole("button", { name: "Look again" }),
  ).toBeDisabled();
  await expect(first).toContainText("✓ Confirmed");
  assertClean();
});

test("alerts change nothing that flies: none, 100 waiting, or one confirmed", async ({
  page,
}) => {
  test.setTimeout(240_000);
  let count = 0;
  await page.route("**/clues/demo/alerts.json", async (route) => {
    const response = await route.fetch();
    const demo = await response.json();
    const [one] = demo.searches[0].alerts;
    demo.searches[0].alerts = Array.from({ length: count }, (_, i) => ({
      ...one,
      id: `n${i}`,
    }));
    // Every box belongs to an alert, so each new id gets one.
    const boxes = Object.values(demo.searches[0].boxes);
    demo.searches[0].boxes = Object.fromEntries(
      demo.searches[0].alerts.map((a: { id: string }, i: number) => [
        a.id,
        boxes[i % boxes.length],
      ]),
    );
    await route.fulfill({ response, json: demo });
  });
  let matches = await openBaldy(page);
  await expect(matches).toContainText(
    "Nothing matched here. That does not mean nothing is here.",
  );
  await flyRoute(page);
  const without = await flight(page);

  count = 100;
  matches = await openBaldy(page);
  await expect(matches).toContainText("100 possible matches, 100 waiting");
  await flyRoute(page);
  expect(await flight(page)).toBe(without);

  // Confirmed while the replay is loaded: the same replay.
  const alerts = matches.getByRole("listitem");
  await alerts.nth(0).getByRole("button", { name: "Confirm" }).click();
  await expect(matches).toContainText("99 waiting");
  expect(await flight(page)).toBe(without);

  // Confirmed before planning: the same flight.
  matches = await openBaldy(page);
  await alerts.nth(0).getByRole("button", { name: "Confirm" }).click();
  await expect(matches).toContainText("99 waiting");
  await flyRoute(page);
  expect(await flight(page)).toBe(without);
});

test("a slow look-again never replaces an approved replay", async ({
  page,
}) => {
  const release = await holdTerrain(page);
  const matches = await openBaldy(page);
  await page
    .getByRole("button", { name: "Fly up the mountain and come home" })
    .click();
  await page.getByRole("button", { name: "Plan", exact: true }).click();
  await page.getByRole("button", { name: /^Repair/ }).click();
  const review = page.getByRole("region", { name: "Mission review" });
  await expect(review.getByText("Waypoints (23)")).toBeVisible();
  await matches.getByRole("button", { name: "Look again" }).first().click();
  await page.getByRole("button", { name: "Approve" }).click();
  const player = page.getByRole("region", { name: "Replay player" });
  await expect(player).toBeVisible();
  release();
  // Long enough for the held look-again to be checked and dropped.
  await page.waitForTimeout(3000);
  await expect(review.getByText("Waypoints (23)")).toBeVisible();
  await expect(player).toBeVisible();
  await expect(page.getByText(/this route looks at a match/)).toHaveCount(0);
});

test("a slow look-again never replaces a repair asked for later", async ({
  page,
}) => {
  const release = await holdTerrain(page);
  const matches = await openBaldy(page);
  await page
    .getByRole("button", { name: "Fly up the mountain and come home" })
    .click();
  await page.getByRole("button", { name: "Plan", exact: true }).click();
  const review = page.getByRole("region", { name: "Mission review" });
  await expect(review.getByText("Waypoints (12)")).toBeVisible();
  await matches.getByRole("button", { name: "Look again" }).first().click();
  await page.getByRole("button", { name: /^Repair/ }).click();
  await expect(review.getByText("Waypoints (23)")).toBeVisible();
  release();
  await page.waitForTimeout(3000);
  await expect(review.getByText("Waypoints (23)")).toBeVisible();
});

// Long enough for a held look-again to be checked and dropped.
const SETTLE_MS = 3000;
const REVIEW = { name: "Mission review" };
const PRESET = { name: "Fly up the mountain and come home" };

test("a slow look-again never replaces a new plan", async ({ page }) => {
  const release = await holdTerrain(page);
  const matches = await openBaldy(page);
  await page.getByRole("button", PRESET).click();
  await matches.getByRole("button", { name: "Look again" }).first().click();
  await page.getByRole("button", { name: "Plan", exact: true }).click();
  const review = page.getByRole("region", REVIEW);
  await expect(review.getByText("Waypoints (12)")).toBeVisible();
  release();
  await page.waitForTimeout(SETTLE_MS);
  await expect(review.getByText("Waypoints (12)")).toBeVisible();
  await expect(page.getByText(/this route looks at a match/)).toHaveCount(0);
});

test("a look-again dies with a change of scenario", async ({ page }) => {
  const release = await holdTerrain(page);
  const matches = await openBaldy(page);
  await matches.getByRole("button", { name: "Look again" }).first().click();
  await page.getByLabel("Scenario").selectOption("north-roof");
  release();
  await page.waitForTimeout(SETTLE_MS);
  await expect(page.getByRole("region", REVIEW)).toHaveCount(0);
  await page.getByLabel("Scenario").selectOption("baldy-south");
  await expect(page.getByRole("region", REVIEW)).toHaveCount(0);
});

test("a look-again dies with Start over", async ({ page }) => {
  const release = await holdTerrain(page);
  const matches = await openBaldy(page);
  await page.getByRole("button", PRESET).click();
  await page.getByRole("button", { name: "Plan", exact: true }).click();
  await expect(page.getByRole("region", REVIEW)).toBeVisible();
  await matches.getByRole("button", { name: "Look again" }).first().click();
  await page.getByRole("button", { name: "Start over" }).click();
  release();
  await page.waitForTimeout(SETTLE_MS);
  await expect(page.getByRole("region", REVIEW)).toHaveCount(0);
});

test("a request typed while a look-again is pending is kept", async ({
  page,
}) => {
  const release = await holdTerrain(page);
  const matches = await openBaldy(page);
  await matches.getByRole("button", { name: "Look again" }).first().click();
  const request = page.getByLabel("Inspection request");
  await request.fill("Look along the north side");
  release();
  await page.waitForTimeout(SETTLE_MS);
  await expect(request).toHaveValue("Look along the north side");
  await expect(page.getByRole("region", REVIEW)).toHaveCount(0);
});

test("pictures that failed to load can be asked for again", async ({
  page,
}) => {
  let fail = true;
  await page.route("**/clues/demo/alerts.json", (route) =>
    fail ? route.fulfill({ status: 500, body: "" }) : route.continue(),
  );
  const matches = await openBaldy(page);
  await expect(matches.getByRole("alert")).toContainText("could not be loaded");
  fail = false;
  await matches.getByRole("button", { name: "Try again" }).click();
  await expect(matches.getByRole("listitem").first()).toBeVisible();
  await expect(matches.getByRole("alert")).toHaveCount(0);
});

test("decisions and the review clock survive a change of scenario", async ({
  page,
}) => {
  await page.clock.install();
  const matches = await openBaldy(page);
  const alerts = matches.getByRole("listitem");
  await alerts.nth(0).getByRole("button", { name: "Confirm" }).click();
  await page.clock.fastForward("06:00");
  await page.getByLabel("Scenario").selectOption("north-roof");
  await expect(page.getByRole("region", MATCHES)).toHaveCount(0);
  await page.clock.fastForward("01:00");
  await page.getByLabel("Scenario").selectOption("baldy-south");
  await expect(alerts.nth(0)).toContainText("✓ Confirmed");
  await expect(alerts.nth(1)).toContainText("? Waiting for you");
  // Ten and a half minutes since the alerts were first shown.
  await page.clock.fastForward("03:30");
  await expect(alerts.nth(1)).toContainText("○ Not reviewed");
});

test("says what it is: a demonstration, a score, and what look again replaces", async ({
  page,
}) => {
  // The measured result cannot be loaded: still a demonstration only.
  await page.route("**/experiments/clues.json", (route) =>
    route.fulfill({ status: 404, body: "" }),
  );
  const matches = await openBaldy(page);
  await expect(matches.getByText("Demonstration only.")).toBeVisible();
  await expect(matches).not.toContainText("Measured on");
  const hat = matches.getByRole("listitem").nth(0);
  const tent = matches.getByRole("listitem").nth(1);
  await expect(hat).toContainText("not a chance of being right");
  const look = hat.getByRole("button", { name: "Look again" });
  await expect(look).toHaveAccessibleDescription(
    /replaces the route in Review, with its replay and report/,
  );
  // The mark follows the finder's box: a tent's is far larger than a hat's.
  const width = async (li: typeof hat) =>
    (await li.locator("[data-mark]").boundingBox())?.width ?? 0;
  expect(await width(tent)).toBeGreaterThan(2 * (await width(hat)));
  await look.click();
  await expect(page.locator("#review")).toContainText(
    "Made-up demonstration: this route looks at a match on a made-up picture.",
  );
});

test("a search with no match says so, and an ignored alert is marked", async ({
  page,
}) => {
  await page.clock.install();
  const matches = await openBaldy(page);
  const search = matches.getByLabel("Made-up description");
  const first = matches.getByRole("listitem").first();
  await expect(first).toContainText("? Waiting for you");
  await page.clock.fastForward("10:01");
  await expect(first).toContainText("○ Not reviewed");
  await expect(matches).toContainText("0 waiting for you");
  await search.selectOption({ index: 1 });
  await expect(matches).toContainText(
    "Nothing matched here. That does not mean nothing is here.",
  );
  await expect(matches.getByRole("listitem")).toHaveCount(0);
});

test("usable at 390 px: nothing in the panel is wider than the screen", async ({
  page,
}) => {
  await page.setViewportSize({ width: 390, height: 844 });
  const matches = await openBaldy(page);
  await expect(matches.getByRole("listitem").first()).toBeVisible();
  const wider = await matches.evaluate(
    (panel) =>
      [panel, ...panel.querySelectorAll("*")].filter(
        (el) => el.getBoundingClientRect().right > 390,
      ).length,
  );
  expect(wider).toBe(0);
});
