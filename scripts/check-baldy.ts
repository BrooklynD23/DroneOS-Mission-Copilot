// The four known answers for the Mt. Baldy route, checked with the validator on
// the committed pack. Exits 1 if any differs. Run: pnpm exec tsx scripts/check-baldy.ts
import fixtures from "../src/lib/llm/fixtures/baldy-south.json";
import { getScenario } from "../src/lib/scenarios";
import { Mission } from "../src/lib/schema/mission";
import type { ViolationCode } from "../src/lib/schema/validation";
import { loadScenarioSite } from "../src/lib/sites";
import { validate } from "../src/lib/validator/validate";

type Case = {
  name: string;
  route: "plan" | "repair";
  battery_wh: number;
  codes: ViolationCode[];
  /** Battery left at landing, percent. */
  left?: [number, number];
};

const CASES: Case[] = [
  {
    name: "straight home, 77 Wh",
    route: "plan",
    battery_wh: 77,
    codes: ["agl_ceiling", "battery"],
  },
  {
    name: "straight home, 120 Wh",
    route: "plan",
    battery_wh: 120,
    codes: ["agl_ceiling"],
  },
  {
    name: "back the same way, 77 Wh",
    route: "repair",
    battery_wh: 77,
    codes: ["battery"],
  },
  {
    name: "back the same way, 120 Wh",
    route: "repair",
    battery_wh: 120,
    codes: [],
    left: [30, 32],
  },
];

async function main(): Promise<void> {
  const scenario = getScenario("baldy-south");
  const site = scenario && (await loadScenarioSite(scenario));
  const fixture = fixtures[0];
  if (!scenario || !site || !fixture) throw new Error("baldy-south is missing");
  let failed = 0;
  for (const c of CASES) {
    const mission = Mission.parse(
      c.route === "plan" ? fixture.plan : fixture.repairs[0],
    );
    const { violations, stats } = validate(
      mission,
      {
        ...scenario,
        constraints: { ...scenario.constraints, battery_wh: c.battery_wh },
      },
      site,
    );
    const codes = [...new Set(violations.map((v) => v.code))].sort();
    const left = stats.reserve_left_pct;
    const ok =
      codes.join() === c.codes.join() &&
      (!c.left || (left >= c.left[0] && left <= c.left[1]));
    if (!ok) failed++;
    console.log(
      `${ok ? "PASS" : "FAIL"} ${c.name}: ${codes.join(", ") || "no violation"}; ` +
        `${left.toFixed(1)}% left, ${stats.flight_s.toFixed(0)} s, ` +
        `${stats.energy_wh.toFixed(1)} Wh, ${stats.route_m.toFixed(0)} m`,
    );
    for (const v of violations) console.log(`     ${v.detail}`);
  }
  if (failed > 0) process.exitCode = 1;
}

main();
