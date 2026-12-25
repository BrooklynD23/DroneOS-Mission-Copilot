import type { ValidationResult, ViolationCode } from "../schema/validation";

export type Badge = {
  code: ViolationCode;
  label: string;
  ok: boolean;
  text: string;
};

const CHECKS: readonly (readonly [ViolationCode, string])[] = [
  ["geofence", "GEOFENCE"],
  ["ceiling", "CEILING"],
  ["min_alt", "MIN ALT"],
  ["no_fly", "NO-FLY"],
  ["battery", "BATTERY"],
  ["max_waypoints", "WAYPOINTS"],
  ["max_leg", "LEG LENGTH"],
];

// Site checks get a badge only when they fail, except the height above ground
// where the site is known to check it.
const SITE_CHECKS: typeof CHECKS = [
  ["terrain_clearance", "TERRAIN"],
  ["agl_ceiling", "HEIGHT ABOVE GROUND"],
  ["obstacle_clearance", "BUILDINGS"],
  ["surface_clearance", "SURFACE"],
];

const checksFor = (v: ValidationResult, heightChecked: boolean) => [
  ...CHECKS,
  ...SITE_CHECKS.filter(
    ([code]) =>
      (heightChecked && code === "agl_ceiling") ||
      v.violations.some((x) => x.code === code),
  ),
];

/** `heightChecked`: the route was validated against a site's height band. */
export function toBadges(v: ValidationResult, heightChecked = false): Badge[] {
  return checksFor(v, heightChecked).map(([code, label]) => {
    const hits = v.violations.filter((x) => x.code === code);
    const first = hits[0];
    if (first) {
      const n = hits.length > 1 ? ` ×${hits.length}` : "";
      return {
        code,
        label,
        ok: false,
        text: `✗ ${label}${n} — ${first.detail}`,
      };
    }
    const why =
      code === "battery"
        ? `${Math.round(v.stats.reserve_left_pct)}% reserve left`
        : "ok";
    return { code, label, ok: true, text: `✓ ${label} — ${why}` };
  });
}

export function summary(v: ValidationResult, heightChecked = false): string {
  const total = checksFor(v, heightChecked).length;
  if (v.ok && v.violations.length === 0) return `✓ All ${total} checks pass`;
  const failing = new Set(v.violations.map((x) => x.code)).size;
  return `✗ ${v.violations.length} violations in ${failing} of ${total} checks`;
}
