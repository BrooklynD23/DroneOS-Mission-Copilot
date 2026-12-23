# Hand-off: WAVE-13 (structure and 3D capture), 2026-12-23

## Done
- `structure_scan`, `facade_scan`, `line_follow` over buildings, `viewpoint_3d` (parry3d, in WASM, +63 KB gzip).
- Clearance breaches against drawn structures and meshes block Approve and Export. An LLM repair may not drop or change a drawn structure.
- PLY/OBJ mesh import and an ODM wrapper (`world/mesh.py`, `world/odm.py`); the Docker run was never executed.

## Open
- The app loads no mesh: `viewpoint_3d` is not offered to the model, and `coverage.ts` / `CoverageLegend.tsx` are tested but not on any screen.
- Before the app loads meshes: enforce that the mesh origin (site home) equals the mission home, and allow for decimation moving surfaces by about one grid cell.
- An LLM spec repair can still move or shrink other drawn geometry (areas, fields); the result is validated as usual.
- `line_follow` climbs over buildings, not canopy. Coverage is computed from patch centres, not measured.
- `mesh.py` truncates non-integer PLY face indices.
- Python `geo.to_xy` uses 111320 m/deg, the engine about 111195. Only the mesh tool was aligned with the engine.
