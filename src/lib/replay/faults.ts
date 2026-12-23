// Fault chips and onboard response over replay time (WAVE-18). Every state is
// words plus an icon, never colour alone.
import type { FaultEvent } from "../schema/interface01";
import type { Decision, Rung } from "../schema/sim-run";

export const RUNG_VIEW: Record<Rung, { icon: string; label: string }> = {
  continue: { icon: "▶", label: "CONTINUE" },
  continue_degraded: { icon: "▷", label: "CONTINUE DEGRADED" },
  skip_segment: { icon: "⇥", label: "SKIP SEGMENT" },
  hold_for_link: { icon: "⏸", label: "HOLD FOR LINK" },
  rth: { icon: "⌂", label: "RTH" },
  land_site: { icon: "▽", label: "LAND AT SITE" },
  land_now: { icon: "▼", label: "LAND NOW" },
};

const FAULT_WORDS: Record<FaultEvent["kind"], string> = {
  link_loss: "LINK LOST",
  burst_loss: "LINK BURST LOSS",
  latency: "LINK LATENCY",
  corruption: "LINK CORRUPTION",
  d2d_loss: "PEER LINK LOST",
  degraded: "GNSS DEGRADED",
  loss: "GNSS LOST",
  spoofing: "GNSS SPOOFED",
  partial_thrust: "THRUST LOSS",
  motor_out: "MOTOR OUT",
  payload_shift: "PAYLOAD SHIFT",
  compass: "COMPASS FAULT",
  baro: "BARO FAULT",
  imu: "IMU FAULT",
  camera: "CAMERA FAULT",
  faster_sag: "BATTERY SAG",
};

const GROUP_ICON: Record<FaultEvent["group"], string> = {
  comms: "⇎",
  gnss: "⌖",
  actuator: "✖",
  sensor: "◇",
  power: "▼",
};

/** Motors are numbered from 1 in the label; `params.motor` is an index. */
export function faultLabel(e: FaultEvent): string {
  const motor = e.params?.motor;
  return e.kind === "motor_out" && typeof motor === "number"
    ? `MOTOR ${motor + 1} OUT`
    : FAULT_WORDS[e.kind];
}

export const faultIcon = (e: FaultEvent): string => GROUP_ICON[e.group];

export type FaultChip = {
  id: string;
  label: string;
  icon: string;
  start_s: number;
  end_s: number;
};

/** Faults with the same label that overlap or touch become one chip. */
export function buildTimeline(
  faults: readonly FaultEvent[],
  duration_s: number,
): FaultChip[] {
  const chips: FaultChip[] = [];
  const open = new Map<string, FaultChip>();
  for (const e of [...faults].sort((a, b) => a.t_s - b.t_s)) {
    if (e.t_s >= duration_s) continue;
    const label = faultLabel(e);
    const key = `${e.drone_id}:${label}`;
    const end_s = Math.min(e.t_s + (e.duration_s ?? duration_s), duration_s);
    const last = open.get(key);
    if (last && e.t_s <= last.end_s) {
      last.end_s = Math.max(last.end_s, end_s);
      continue;
    }
    const chip = {
      id: `${key}:${e.t_s}`,
      label,
      icon: faultIcon(e),
      start_s: e.t_s,
      end_s,
    };
    open.set(key, chip);
    chips.push(chip);
  }
  return chips;
}

type Change = Pick<Decision, "t_s" | "to" | "guard_override">;

/** The response in force at `t`: the last change at or before it. */
export function rungAt(
  changes: readonly Change[],
  t: number,
): { rung: Rung; guard: Change["guard_override"] } {
  const last = changes.findLast((c) => c.t_s <= t);
  return {
    rung: last?.to ?? "continue",
    guard: last?.guard_override ?? null,
  };
}

export type RungSpan = { rung: Rung; start_s: number; end_s: number };

export function rungSpans(
  changes: readonly Change[],
  duration_s: number,
): RungSpan[] {
  const spans: RungSpan[] = [
    { rung: "continue", start_s: 0, end_s: duration_s },
  ];
  for (const c of changes) {
    const last = spans[spans.length - 1] as RungSpan;
    if (c.to === last.rung) continue;
    last.end_s = c.t_s;
    spans.push({ rung: c.to, start_s: c.t_s, end_s: duration_s });
  }
  return spans.filter((s) => s.end_s > s.start_s);
}
