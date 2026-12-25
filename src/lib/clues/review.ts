// What the reviewer sees and may decide. Nothing here can move a drone: it only
// changes an alert's status.
import {
  type Alert,
  type AlertStatus,
  DemoManifest,
  Evaluation,
} from "./schema";

export const NOTHING_MATCHED =
  "Nothing matched here. That does not mean nothing is here.";

/** A waiting alert nobody decides about becomes "not reviewed" [assumption]. */
export const REVIEW_WINDOW_MIN = 10;

/** A sign and a word, so a status never rests on colour. */
export const STATUS_TEXT: Record<AlertStatus, string> = {
  waiting: "? Waiting for you",
  confirmed: "✓ Confirmed",
  dismissed: "✗ Dismissed",
  not_reviewed: "○ Not reviewed",
};

/** Said unless a result was read and clearly says otherwise. */
export const demonstrationOnly = (
  e: Pick<Evaluation, "demonstration_only"> | null,
): boolean => e?.demonstration_only !== false;

const MARK_PAD_PX = 4;
const MARK_MIN_PX = 24;

/** Where the mark goes on a picture: around the finder's box, big enough to see. */
export function markOf(
  [x0, y0, x1, y1]: readonly [number, number, number, number],
  [width, height]: readonly [number, number],
) {
  const span = (low: number, high: number, size: number) => {
    const long = Math.max(high - low + 2 * MARK_PAD_PX, MARK_MIN_PX);
    const from = Math.min(Math.max((low + high - long) / 2, 0), size - long);
    return [`${(100 * from) / size}%`, `${(100 * long) / size}%`] as const;
  };
  const [left, wide] = span(x0, x1, width);
  const [top, tall] = span(y0, y1, height);
  return { left, top, width: wide, height: tall };
}

export const alertText = (a: Pick<Alert, "colour" | "item">): string =>
  `possible match: ${a.colour} ${a.item}`;

export const review = (
  alerts: readonly Alert[],
  id: string,
  decision: "confirmed" | "dismissed",
): Alert[] => alerts.map((a) => (a.id === id ? { ...a, status: decision } : a));

export const expireWaiting = (alerts: readonly Alert[]): Alert[] =>
  alerts.map((a) =>
    a.status === "waiting" ? { ...a, status: "not_reviewed" } : a,
  );

export function searchSummary(alerts: readonly Alert[]): string {
  const waiting = alerts.filter((a) => a.status === "waiting").length;
  const matches = alerts.length === 1 ? "match" : "matches";
  return `${alerts.length} possible ${matches}, ${waiting} waiting for you.`;
}

export type Demo = DemoManifest & { evaluation: Evaluation | null };

type FetchFn = (url: string) => Promise<Response>;

/** The committed demo pictures, and how well their finder did when measured. */
export async function loadDemo(
  fetchFn: FetchFn = (u) => fetch(u),
): Promise<Demo> {
  const res = await fetchFn("/clues/demo/alerts.json");
  if (!res.ok) throw new Error(`alerts.json: HTTP ${res.status}`);
  const demo = DemoManifest.parse(await res.json());
  // Without a readable result the pictures still show, as a demonstration only.
  let evaluation: Evaluation | null = null;
  try {
    const measured = await fetchFn("/experiments/clues.json");
    if (measured.ok) evaluation = Evaluation.parse(await measured.json());
  } catch (e) {
    console.warn("Measured result unavailable", e);
  }
  return { ...demo, evaluation };
}
