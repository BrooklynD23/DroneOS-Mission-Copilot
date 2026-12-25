// Writes src/lib/llm/fixtures/baldy-south.json from the committed site pack:
// 12 points from home to the far end, 60 m above the ground, then either
// straight home (the plan) or back over the same points (the repair).
// No model writes these routes. Run: pnpm exec tsx scripts/make-baldy.ts
import { writeFileSync } from "node:fs";
import { pathToFileURL } from "node:url";
import { replayKey } from "../src/lib/llm/key";
import type { Fixture } from "../src/lib/llm/replay";
import { getScenario } from "../src/lib/scenarios";
import type { Mission, Waypoint } from "../src/lib/schema/mission";
import { loadScenarioSite } from "../src/lib/sites";
import { elevationAt } from "../src/lib/view3d/terrain-mesh";

const FAR_END = { lat: 34.276, lon: -117.64 };
const POINTS = 12;
const HEIGHT_M = 60;
const SPEED_MPS = 10;

const round = (n: number, places: number) => Number(n.toFixed(places));

export async function makeBaldyFixtures(): Promise<Fixture[]> {
  const scenario = getScenario("baldy-south");
  const pack = scenario && (await loadScenarioSite(scenario));
  const request = scenario?.preset_requests[0];
  if (!pack || !request)
    throw new Error("baldy-south scenario or pack missing");
  const { home } = scenario;
  const groundAtHome = elevationAt(pack.terrain, home);

  // A straight line in lat/lon, like the validator's legs.
  const out = Array.from({ length: POINTS }, (_, i) => {
    const f = (i + 1) / POINTS;
    const p = {
      lat: round(home.lat + (FAR_END.lat - home.lat) * f, 6),
      lon: round(home.lon + (FAR_END.lon - home.lon) * f, 6),
    };
    // alt_m is above home.
    const alt = elevationAt(pack.terrain, p) - groundAtHome + HEIGHT_M;
    return { ...p, alt_m: round(alt, 1) };
  });
  const mission = (mission_id: string, points: typeof out, note: string) => ({
    mission_id,
    speed_mps: SPEED_MPS,
    waypoints: points.map(
      (p, i): Waypoint => ({
        id: `wp${i + 1}`,
        ...p,
        action: "none",
        hold_s: 0,
      }),
    ),
    notes: [note],
  });
  const plan: Mission = mission(
    "baldy-south-plan",
    out,
    "12 points, 60 m above ground, then straight home. Made by a script.",
  );
  const back: Mission = mission(
    "baldy-south-repair-1",
    [...out, ...out.slice(0, -1).reverse()],
    "12 points out, then home along the same points. Made by a script.",
  );
  return [
    {
      key: replayKey(scenario.id, request),
      request,
      plan,
      repairs: [back],
    },
  ];
}

if (import.meta.url === pathToFileURL(process.argv[1] ?? "").href) {
  makeBaldyFixtures().then((fixtures) => {
    writeFileSync(
      "src/lib/llm/fixtures/baldy-south.json",
      `${JSON.stringify(fixtures, null, 2)}\n`,
    );
  });
}
