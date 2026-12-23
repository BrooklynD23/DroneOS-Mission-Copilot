import {
  expect,
  type Locator,
  type Page,
  type TestInfo,
} from "@playwright/test";

// 1x1 transparent PNG
const PNG = Buffer.from(
  "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNkYPhfDwAChwGA60e6kgAAAABJRU5ErkJggg==",
  "base64",
);

/** Serve a 1x1 PNG for every map tile: offline, deterministic, no OSM load. */
export async function blockTiles(page: Page): Promise<void> {
  const fulfill = (route: { fulfill: (o: object) => Promise<void> }) =>
    route.fulfill({
      status: 200,
      contentType: "image/png",
      // MapLibre fetches tiles, so the stub needs CORS like a real tile host.
      headers: { "access-control-allow-origin": "*" },
      body: PNG,
    });
  await page.route("**/*tile*.png", fulfill);
  const custom = process.env.NEXT_PUBLIC_TILE_URL;
  if (custom) {
    const origin = new URL(custom.replace(/\{[^}]*\}/g, "0")).origin;
    await page.route(`${origin}/**`, fulfill);
  }
  // default OSM tiles (tile.openstreetmap.org/z/x/y.png)
  await page.route("**://*.tile.openstreetmap.org/**", fulfill);
  await page.route("**://tile.openstreetmap.org/**", fulfill);
}

/** Fails the test on any console error or uncaught page error. */
export function expectNoConsoleErrors(
  page: Page,
  /** URL of a request whose failure is expected. */
  expected?: RegExp,
): () => void {
  const errors: string[] = [];
  page.on("console", (m) => {
    if (m.type() === "error" && !expected?.test(m.location().url))
      errors.push(m.text());
  });
  page.on("pageerror", (e) => errors.push(e.message));
  return () => expect(errors).toEqual([]);
}

/** Stable per-test documentation-range IP: 203.0.113.<1..254>. */
export function uniqueIp(testInfo: TestInfo): string {
  let h = testInfo.workerIndex;
  for (const c of testInfo.title) h = (h * 31 + c.charCodeAt(0)) >>> 0;
  return `203.0.113.${(h % 254) + 1}`;
}

/** Page ready with tiles stubbed and a private rate-limit bucket. */
export async function setup(page: Page, testInfo: TestInfo): Promise<void> {
  await page.setExtraHTTPHeaders({ "x-forwarded-for": uniqueIp(testInfo) });
  await blockTiles(page);
}

/** North-roof preset planned and waiting for repair (approval still gated). */
export async function planRoofMission(page: Page): Promise<void> {
  await page.getByLabel("Scenario").selectOption("north-roof");
  await page
    .getByRole("button", { name: "Inspect the north roof, stay below 40 m" })
    .click();
  await page.getByRole("button", { name: "Plan", exact: true }).click();
  await expect(page.getByText(/✗ GEOFENCE/)).toBeVisible();
  await expect(page.getByRole("button", { name: "Approve" })).toBeDisabled();
}

export async function approveRoofMission(page: Page): Promise<void> {
  await page.getByRole("button", { name: /^Repair/ }).click();
  await page.getByRole("button", { name: "Approve" }).click();
}

/**
 * Standard deviation of the grey levels in the middle of an element, clear of
 * the corner overlays. A blank canvas is 0.
 */
export async function pixelSpread(element: Locator): Promise<number> {
  const png = (await element.screenshot()).toString("base64");
  return element.page().evaluate(async (data) => {
    const img = new Image();
    img.src = `data:image/png;base64,${data}`;
    await img.decode();
    const w = Math.floor(img.width / 2);
    const h = Math.floor(img.height / 2);
    const canvas = document.createElement("canvas");
    canvas.width = w;
    canvas.height = h;
    const g = canvas.getContext("2d");
    if (!g) return 0;
    g.drawImage(img, w / 2, h / 2, w, h, 0, 0, w, h);
    const rgba = g.getImageData(0, 0, w, h).data;
    let sum = 0;
    let squares = 0;
    for (let i = 0; i < rgba.length; i += 4) {
      const v = ((rgba[i] ?? 0) + (rgba[i + 1] ?? 0) + (rgba[i + 2] ?? 0)) / 3;
      sum += v;
      squares += v * v;
    }
    const n = rgba.length / 4;
    return Math.sqrt(Math.max(squares / n - (sum / n) ** 2, 0));
  }, png);
}
