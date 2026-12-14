# WAVE-12 — Viewer: MapLibre editor and three.js 3D view
Depends on: WAVE-11
Human prerequisites: none (HUMAN-08 optional; without a key the photoreal layer is hidden)

Design: [PLAN-11 §9](PLAN-11-engine-and-contracts.md). Only T12.1 edits `package.json` / lockfile: adds `maplibre-gl 6.22.0`, `three 0.187.0`, `@types/three` (matching), `3d-tiles-renderer 0.5.4`, and a MapLibre draw tool (pick and pin one, record in RESEARCH-04 and PLAN-01 §7); removes `leaflet`, `@geoman-io/leaflet-geoman-free`, `@types/leaflet` at the end of the task.

## Tasks
### T12.1 — MapLibre 2D/2.5D editor (replaces Leaflet)
- Files: `package.json`, `pnpm-lock.yaml`, `src/components/MapView.tsx`, `src/components/MapView.module.css`, `src/lib/ui/map-layers.ts`, `src/lib/ui/map-layers.test.ts`, `src/app/layout.tsx` (CSS import), `next.config.ts` (CSP)
- Do: MapLibre with raster OSM style by default (`NEXT_PUBLIC_TILE_URL` honoured, attribution visible); terrain hillshade and `fill-extrusion` buildings from the site pack (GeoJSON sources, no external vector tiles); draw/edit polygon, line and point; layers for fence, no-fly, area, compiled route (colour + dashed pattern + text labels for violations, AGENT.md #10), drone marker. `map-layers.ts` builds every GeoJSON source/layer spec as pure functions.
- Tests: layer builders (snapshot of specs, violation styling has a text label); `pnpm e2e` demo still passes unchanged (keep the existing `data-testid`s).
- Acceptance: `pnpm vitest run src/lib/ui/map-layers.test.ts`, `pnpm build`, `pnpm e2e e2e/demo.spec.ts`

### T12.2 — three.js 3D scene library and component
- Files: `src/lib/view3d/{scene.ts,terrain-mesh.ts,buildings.ts,route.ts,camera.ts,tokens.ts}`, `src/lib/view3d/*.test.ts`, `src/components/Mission3D.tsx`, `src/components/Mission3D.module.css`
- Do: ENU metres, Z up (engine frame). Pure builders return geometry buffers: terrain mesh from `Terrain::Grid` (decimated to ≤ 65k vertices), extruded buildings, route ribbon with vertical "AGL curtains" to the ground, waypoint markers coloured + labelled by violation, drone pose from replay `sampleAt(t)`, swarm-ready (N drones); canopy surface as a translucent layer when the pack has `surface.json`; **drape** a site display raster (NAIP or the scanned topo map, D22/D24) on the terrain mesh with UVs from its bounds, layer toggle and attribution line: the scanned 2D map lifted onto 3D terrain. `Mission3D` owns only the renderer lifecycle: `WebGPURenderer` with automatic WebGL 2 fallback, orbit controls, `prefers-reduced-motion` honoured, a text label `3D PREVIEW`. `tokens.ts` holds colours in the visual style of the NeuroGenesis 3D Previews (borrowed style, no shared contract).
- Tests: builders on fixtures (vertex counts, bounds, a curtain per waypoint, decimation cap, drape UVs at the raster corners); no three.js renderer in unit tests.
- Acceptance: `pnpm vitest run src/lib/view3d`

### T12.3 — Photoreal display layer (optional; deferred by D24, build only once a key exists)
- Files: `src/lib/view3d/photoreal.ts`, `src/lib/view3d/photoreal.test.ts`, `src/components/PhotorealToggle.tsx`, `.env.example`
- Do: when `NEXT_PUBLIC_GOOGLE_TILES_KEY` is set, a toggle loads Google Photorealistic 3D Tiles through `3d-tiles-renderer` **for display only**: no caching beyond HTTP `max-age`, no geometry extraction, attributions aggregated in one line, label `PHOTOREAL DISPLAY ONLY`. A test asserts that nothing under `src/lib/engine/**` or `src/lib/sites*` imports `photoreal.ts` (static import scan).
- Tests: attribution line builder; toggle hidden without key; import-boundary test.
- Acceptance: `pnpm vitest run src/lib/view3d/photoreal.test.ts`

### T12.4 — 3D in the page and e2e
- Files: `src/components/MissionApp.tsx`, `e2e/view3d.spec.ts`, `e2e/helpers.ts`
- Do: 2D/3D toggle (both views stay in sync on selection and replay time); 3D view lazy-loaded (`next/dynamic`, `ssr:false`); bundle budget: 3D chunk ≤ 900 KB gzip.
- Tests: e2e in headless Chromium (WebGL via SwiftShader): open 3D, canvas non-blank (pixel variance check), `3D PREVIEW` label visible, replay time scrub moves the drone (exposed via a `data-` attribute), no console errors.
- Acceptance: `pnpm e2e e2e/view3d.spec.ts`

## Wave gate
- Commands: common gate core (PLAN-13) `&& pnpm e2e`
- Review focus: Leaflet fully removed; status never colour-only; Google tiles cannot reach planning code; CSP allows only needed hosts; reduced motion respected; no hydration warnings.
