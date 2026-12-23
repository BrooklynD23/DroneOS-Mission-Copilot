// "Decisions in flight": every change of the onboard response, with the
// telemetry time, the readings behind it and the envelope rule.
import { z } from "zod";
import { RUNG_VIEW } from "../replay/faults";
import type { Envelope } from "../schema/envelope";
import { type Decision, type FaultRun, Rung } from "../schema/sim-run";

export const DecisionEntry = z
  .object({
    t_s: z.number().min(0),
    to: Rung,
    title: z.string().min(1),
    evidence: z.array(z.string().min(1)).min(1),
    rule: z.string().min(1),
  })
  .strict();
export type DecisionEntry = z.infer<typeof DecisionEntry>;

// `sigma_near` fraction and the link ages are constants of droneos-onboard.
function rules(env: Envelope): Record<Rung, [string, string][]> {
  const margin = env.battery_floor.margin_pct;
  const sigma = env.sigma_max_m;
  return {
    land_now: [
      ["unflyable", "Airframe cannot keep flying: land now."],
      [
        "position_lost",
        `Position uncertainty above sigma_max_m = ${sigma} m: land now.`,
      ],
      [
        "home_unreachable",
        "Battery reaches neither home nor an approved landing site: land now.",
      ],
    ],
    land_site: [
      [
        "home_unreachable",
        "Home out of reach: land at an approved landing site.",
      ],
    ],
    rth: [
      [
        "link_expired",
        `Link silent for t_link_max_s = ${env.t_link_max_s} s: return home.`,
      ],
      [
        "battery_at_floor",
        `Battery at the reserve of ${margin} % plus the way home: return home.`,
      ],
      [
        "sigma_near",
        `Position uncertainty above 0.8 × sigma_max_m = ${sigma} m: return home.`,
      ],
      [
        "cross_check_lost",
        "The independent cross-check on GNSS is gone: return home.",
      ],
      ["nothing_left", "Nothing left to fly: return home."],
    ],
    hold_for_link: [
      [
        "link_lost",
        `Link lost (silent 10 s or more) and holding is cheaper than going on: hold, for up to t_link_max_s = ${env.t_link_max_s} s.`,
      ],
    ],
    skip_segment: [
      [
        "must_skip",
        "The replanner could not fit all segments: skip the lowest-priority ones.",
      ],
    ],
    continue_degraded: [
      [
        "degraded",
        "Degraded GNSS, thrust, IMU or link: continue inside the envelope.",
      ],
    ],
    continue: [],
  };
}

function holds(d: Decision, condition: string): boolean {
  const has = (c: string) => d.conditions.includes(c);
  // "Nowhere to go" is the reason only if no site is left either, and with the
  // position lost, reachability was judged from a position that cannot be used.
  if (d.to === "land_now" && condition === "home_unreachable")
    return has(condition) && has("site_unreachable") && !has("position_lost");
  return has(condition);
}

function ruleFor(env: Envelope, d: Decision): string {
  const found = rules(env)
    [d.to].filter(([condition]) => holds(d, condition))
    .map(([, text]) => text);
  if (d.guard_override)
    found.push(
      `The safety guard replaced the command with "${d.guard_override}".`,
    );
  if (found.length > 0) return found.join(" ");
  return d.to === "continue"
    ? "No contingency condition holds: fly the plan."
    : "Held from an earlier decision (the response never steps back down from RTH).";
}

function evidenceFor(d: Decision): string[] {
  const e = d.evidence;
  return [
    `t = ${d.t_s.toFixed(1)} s · link silent ${e.link_age_s.toFixed(1)} s (link ${e.link})`,
    `GNSS ${e.gnss} · position uncertainty ${e.sigma_m.toFixed(2)} m (1σ, onboard estimate)`,
    `battery ${e.battery_pct.toFixed(1)} % · way home needs ${e.home_pct.toFixed(1)} %`,
    ...(e.motors_out > 0 ? [`${e.motors_out} motor(s) out`] : []),
    ...(e.thrust_frac < 1
      ? [`thrust available ${Math.round(e.thrust_frac * 100)} %`]
      : []),
    ...(e.imu_bad ? ["accelerometer rejected"] : []),
    ...(e.cross_check_lost ? ["GNSS cross-check lost"] : []),
  ];
}

export function buildContingency(run: FaultRun): DecisionEntry[] {
  return run.decisions.map((d) => {
    const { icon, label } = RUNG_VIEW[d.to];
    const guard = d.guard_override
      ? ` · guard override: ${d.guard_override}`
      : "";
    return DecisionEntry.parse({
      t_s: d.t_s,
      to: d.to,
      title: `${icon} ${label}${guard}`,
      evidence: evidenceFor(d),
      rule: ruleFor(run.envelope, d),
    });
  });
}
