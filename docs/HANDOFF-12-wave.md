# Hand-off: WAVE-12 (viewer), 2026-12-23

## Done
- MapLibre editor replaces Leaflet (draw tool: terra-draw). three.js 3D view with a 2D/3D toggle, lazy-loaded (240 KB gzip, budget 900 KB).

## Open
- T12.3 photoreal layer deferred (D24, no key).
- Only the existing area can be edited; drawing a new polygon, line or point is not offered.
- Site packs have no display raster or canopy; those 3D layers were checked with generated data only.
- Checked in headless Chromium (WebGL 2) only: no WebGPU, real GPU, touch or dev-mode hydration check.
- Opening 3D logs a console 404 for the optional `surface.json`; listing pack files in `site.json` would fix it.
- Escape hides the area's vertex handles until it is clicked again.
- The Plan button reads "Planning…" during review.
- `lib/ui/geo.ts` keeps two Leaflet-named helpers used only by their test.
