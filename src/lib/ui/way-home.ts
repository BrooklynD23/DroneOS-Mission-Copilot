// The leg from the last waypoint back to home, which the validator checks but
// the route's waypoints do not show. Drawn for plan-only sites.
// Violation leg numbers restart in each flight, so a split route gets no leg.
import type { Violation } from "../schema/validation";

export type WayHome = { failing: boolean; label: string };

export function wayHomeOf(
  waypoints: number,
  violations: readonly Violation[],
  flights = 1,
): WayHome | undefined {
  if (waypoints === 0 || flights > 1) return undefined;
  // leg i ends at waypoint i, so the leg home has the next index
  const found = violations.filter((v) => v.leg === waypoints);
  const high = found.find((v) => v.code === "agl_ceiling");
  if (high?.measured !== undefined)
    return {
      failing: true,
      label: `✗ Way home: ${Math.round(high.measured)} m above ground`,
    };
  const [first] = found;
  return first
    ? { failing: true, label: `✗ Way home: ${first.code}` }
    : { failing: false, label: "Way home" };
}
