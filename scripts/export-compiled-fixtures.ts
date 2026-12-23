// Compiles every implemented pattern's spec fixture, over flat ground and over a
// hill, into engine/fixtures/compiled for the Python oracle
// (sim/tests/test_compiled_routes.py). Run: pnpm exec tsx scripts/export-compiled-fixtures.ts
import { mkdirSync, readdirSync, readFileSync, writeFileSync } from "node:fs";
import { compile } from "@/lib/engine/server";

const SPECS = "engine/fixtures/specs";
const OUT = "engine/fixtures/compiled";
// The LLM's own route: nothing to compile.
const UNIMPLEMENTED = ["waypoints"];
// viewpoint_3d photographs a mesh: the synthetic box 100 m south of home,
// clear of the fixture hill.
const mesh = JSON.parse(
  readFileSync("engine/fixtures/meshes/box.json", "utf8"),
);

const HOME = { lat: 47.397742, lon: 8.545594 };
const M_PER_DEG = (6_371_008.8 * Math.PI) / 180;

/** 60 m hill on a 400 m plain, 150 m north-east of home (the Rust tests' hill). */
function hill() {
  const [rows, cols, dlat, dlon] = [81, 81, 0.0001, 0.00015];
  const [lat0, lon0] = [HOME.lat - 0.001, HOME.lon - 0.0015];
  const east = M_PER_DEG * Math.cos((HOME.lat * Math.PI) / 180);
  const heights_m = Array.from({ length: rows * cols }, (_, i) => {
    const n = (lat0 + Math.floor(i / cols) * dlat - HOME.lat) * M_PER_DEG;
    const e = (lon0 + (i % cols) * dlon - HOME.lon) * east;
    const d2 = (e - 150) ** 2 + (n - 150) ** 2;
    // millimetres, so the engine (f32) and the oracle (f64) read the same ground
    return Math.round((400 + 60 * Math.exp(-d2 / (2 * 80 ** 2))) * 1000) / 1000;
  });
  const kind = "grid" as const;
  return { kind, lat0, lon0, dlat, dlon, rows, cols, heights_m };
}

// Synthetic fence, 0.01 degrees each way from home, for the default envelope.
const corner = (dLat: number, dLon: number) => ({
  lat: HOME.lat + dLat,
  lon: HOME.lon + dLon,
});
const envelope_site = {
  geofence: [
    corner(-0.01, -0.01),
    corner(-0.01, 0.01),
    corner(0.01, 0.01),
    corner(0.01, -0.01),
  ],
  no_fly: [],
  agl_band_m: [5, 120] as [number, number],
};
const flat = { kind: "flat" as const, elev_m: 400 };
const sites = {
  flat: { home: HOME, terrain: flat, envelope_site },
  hill: { home: HOME, terrain: hill(), envelope_site },
};

const save = (path: string, data: unknown) =>
  writeFileSync(path, `${JSON.stringify(data)}\n`);

mkdirSync(`${OUT}/sites`, { recursive: true });
for (const [name, site] of Object.entries(sites)) {
  save(`${OUT}/sites/${name}.json`, site);
}
for (const file of readdirSync(SPECS).sort()) {
  const pattern = file.replace(".json", "");
  if (UNIMPLEMENTED.includes(pattern)) continue;
  const spec = JSON.parse(readFileSync(`${SPECS}/${file}`, "utf8"));
  for (const [name, site] of Object.entries(sites)) {
    const suffix = name === "flat" ? "" : `.${name}`;
    save(
      `${OUT}/${pattern}${suffix}.json`,
      compile({ ...site, spec, ...(pattern === "viewpoint_3d" && { mesh }) }),
    );
  }
}
