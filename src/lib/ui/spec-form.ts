// Logic behind SpecPanel and ExportBar. Input ranges come from the zod contract.
import { z } from "zod";
import type { Mission, Waypoint } from "../schema/mission";
import type { CompiledMission } from "../schema/mission-v2";
import type { Scenario } from "../schema/scenario";
import type { SitePack } from "../schema/site";
import { MissionSpec } from "../schema/spec";

type Json = {
  type?: string;
  const?: unknown;
  minimum?: number;
  maximum?: number;
  properties?: Record<string, Json>;
  anyOf?: Json[];
  oneOf?: Json[];
};

export type Field = {
  key: string;
  label: string;
  value: string;
} & (
  | { kind: "number"; min?: number; max?: number; step: 1 | "any" }
  | { kind: "boolean" }
  | { kind: "choice"; options: string[] }
);

const LABELS: Record<string, string> = {
  speed_mps: "Speed (m/s)",
  terrain_follow: "Follow terrain",
  front_overlap: "Front overlap (0 to 0.95)",
  side_overlap: "Side overlap (0 to 0.95)",
  heading_deg: "Heading (degrees)",
};
const ALTITUDE: Record<string, string> = {
  agl: "Altitude above ground (m)",
  amsl: "Altitude above sea level (m)",
  rel_home: "Altitude above home (m)",
  gsd: "Ground sample distance (cm)",
};

const label = (key: string) => {
  const words = key.replace(/_m$/, " (m)").replace(/_deg$/, " (degrees)");
  const text = words.replaceAll("_", " ");
  return LABELS[key] ?? text.charAt(0).toUpperCase() + text.slice(1);
};

const variants = (z.toJSONSchema(MissionSpec, { io: "input" }) as Json)
  .oneOf as Json[];

const number = (s: Json) => ({
  kind: "number" as const,
  min: s.minimum,
  max: s.maximum,
  step: s.type === "integer" ? (1 as const) : ("any" as const),
});

type Altitude = { mode?: string; value_m?: number; gsd_cm?: number };

/** The editable parameters; geometry and camera are summarised, not edited. */
export function specFields(spec: MissionSpec): Field[] {
  const variant = variants.find(
    (v) => v.properties?.pattern?.const === spec.pattern,
  );
  const values = spec as Record<string, unknown>;
  const fields: Field[] = [];
  for (const [key, s] of Object.entries(variant?.properties ?? {})) {
    const value = String(values[key] ?? "");
    const base = { key, label: label(key), value };
    if (key === "altitude") {
      const a = spec.altitude as Altitude;
      const mode = a.mode ?? "gsd";
      const prop = a.mode ? "value_m" : "gsd_cm";
      const range = s.anyOf?.find((o) =>
        a.mode
          ? o.properties?.mode?.const === a.mode
          : o.properties?.gsd_cm !== undefined,
      )?.properties?.[prop];
      fields.push({
        ...base,
        ...number(range ?? {}),
        label: ALTITUDE[mode] as string,
        value: String(a[prop]),
      });
    } else if (
      s.const === undefined &&
      ["number", "integer"].includes(s.type ?? "")
    )
      fields.push({ ...base, ...number(s) });
    else if (s.type === "boolean") fields.push({ ...base, kind: "boolean" });
    else if (s.anyOf?.every((o) => o.const !== undefined))
      fields.push({
        ...base,
        kind: "choice",
        options: s.anyOf.map((o) => String(o.const)),
      });
  }
  return fields;
}

export type Applied =
  | { ok: true; spec: MissionSpec }
  | { ok: false; error: string };

/** A new spec with one field changed, or why the contract refuses it. */
export function applyField(
  spec: MissionSpec,
  key: string,
  raw: string,
): Applied {
  const field = specFields(spec).find((f) => f.key === key);
  if (!field) return { ok: false, error: `unknown field ${key}` };
  const next: Record<string, unknown> = { ...spec };
  const value =
    raw.trim() === ""
      ? undefined
      : field.kind === "boolean"
        ? raw === "true"
        : Number(raw);
  if (key === "altitude") {
    const a = spec.altitude as Altitude;
    next.altitude = { ...a, [a.mode ? "value_m" : "gsd_cm"]: value };
  } else if (value === undefined) delete next[key];
  else next[key] = value;
  const parsed = MissionSpec.safeParse(next);
  if (parsed.success) return { ok: true, spec: parsed.data };
  return {
    ok: false,
    error: `${field.label}: ${parsed.error.issues[0]?.message}. The previous value (${field.value || "auto"}) was kept.`,
  };
}

export const badge = (source?: "spec" | "raw", spec?: MissionSpec): string =>
  source === "spec" && spec ? `SPEC: ${spec.pattern}` : "RAW WAYPOINTS";

export function geometrySummary(spec: MissionSpec): string[] {
  return Object.entries(spec).flatMap(([key, v]) => {
    if (Array.isArray(v)) return [`${key}: ${v.length} points`];
    if (key === "altitude" || typeof v !== "object") return [];
    return [`${key}: fixed by the plan`];
  });
}

/** What the map and table draw: the mission, else the compiled route. */
export function routeOf(
  mission?: Mission,
  compiled?: CompiledMission,
): Waypoint[] {
  if (mission) return mission.waypoints;
  return (compiled?.waypoints ?? []).map((w) => ({
    id: w.id,
    lat: w.lat,
    lon: w.lon,
    alt_m: w.alt_rel_home_m,
    action: w.action,
    hold_s: w.hold_s ?? 0,
  }));
}

export function replayBlocker(
  mission?: Mission,
  compiled?: CompiledMission,
): string | undefined {
  if (mission || !compiled) return undefined;
  return "This route cannot be replayed here: the replay takes one flight of at most 50 waypoints at up to 15 m/s.";
}

/** `export::ExportInput` of the engine. */
export function exportInput(
  scenario: Scenario,
  site: { regulatory?: SitePack["regulatory"] } | undefined,
  compiled: CompiledMission,
  speedMps: number,
  flight?: number,
) {
  return {
    mission: compiled,
    home: scenario.home,
    speed_mps: speedMps,
    geofence: scenario.constraints.geofence,
    no_fly: scenario.constraints.no_fly,
    ...(site?.regulatory && { regulatory: site.regulatory }),
    ...(flight !== undefined && { flight }),
  };
}

export function exportFileName(
  scenarioId: string,
  compiled: CompiledMission,
  format: "qgc" | "kmz",
  flight?: number,
): string {
  const part = flight === undefined ? "" : `-flight${flight + 1}`;
  return `${scenarioId}-${compiled.pattern}${part}.${format === "qgc" ? "plan" : "kmz"}`;
}
