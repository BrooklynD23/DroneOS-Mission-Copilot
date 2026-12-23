# WAVE-13 — Structure and 3D capture (S2/S3)
Depends on: WAVE-12
Human prerequisites: none (real ODM meshes need HUMAN-07; CI uses synthetic meshes)

Design: [PLAN-11 §4](PLAN-11-engine-and-contracts.md) S2/S3, catalogue rows `structure_scan`, `facade_scan`, `line_follow` (S2), `viewpoint_3d`. Only T13.2 edits engine `Cargo.toml` (adds `parry3d 0.31.1`, `nalgebra 0.35.0`).

## Tasks
### T13.1 — Building scans: `structure_scan`, `facade_scan`, `line_follow` with obstacles
- Files: `engine/crates/droneos-engine/src/patterns/{structure_scan,facade_scan}.rs`, `engine/crates/droneos-engine/src/patterns/line_follow_s2.rs`, `engine/crates/droneos-engine/tests/{structure_scan,facade_scan,line_follow_s2}.rs`
- Do: structure scan = offset footprint (standoff) loops stacked every `layer_step_m` from base to top (top from site-pack building when absent), gimbal toward the wall; facade = vertical lawnmower in a plane parallel to the face at standoff, overlaps from camera footprint; line follow avoids prisms by raising height locally. All routes pass `obstacle_clearance` (WAVE-10).
- Tests: P1–P6 from WAVE-09 plus: every structure-scan point is `standoff ± 0.5 m` from the footprint; facade covers `base..top` with the requested vertical overlap.
- Acceptance: `(cd engine && cargo test --test structure_scan --test facade_scan --test line_follow_s2)`

### T13.2 — `viewpoint_3d`: coverage viewpoints on a mesh
- Files: `engine/Cargo.toml`, `engine/crates/droneos-engine/Cargo.toml`, `engine/crates/droneos-engine/src/patterns/viewpoint_3d.rs`, `engine/crates/droneos-engine/src/mesh.rs`, `engine/crates/droneos-engine/tests/viewpoint_3d.rs`, `engine/fixtures/meshes/**`
- Do: mesh = indexed triangles (ENU metres) + per-face area; candidates sampled along face normals at `standoff_m`; visibility by ray cast (`parry3d`, faces within `max_incidence_deg`); greedy weighted set cover to `target_coverage`; order by nearest-neighbour + 2-opt; collision-free legs (segment vs mesh clearance), else insert a climb-over waypoint. Output coverage % per face in `meta`. Not built into WASM if it bloats the bundle past +150 KB gzip (feature flag `mesh`, server/Python only).
- Tests: synthetic box and gable-roof meshes reach ≥ target coverage; no leg intersects the mesh; deterministic.
- Acceptance: `(cd engine && cargo test --test viewpoint_3d)`

### T13.3 — Mesh import and ODM tooling (offline)
- Files: `sim/droneos_sim/world/mesh.py`, `sim/droneos_sim/world/odm.py`, `sim/tests/test_mesh.py`, `docs/HUMAN-07-workstation-rust-gpu.md` (ODM section)
- Do: `mesh.py` converts PLY/OBJ/GLB (via `trimesh` — add with exact pin and PLAN-01 row, or a minimal PLY/OBJ reader without deps; choose and record) to the engine mesh JSON in ENU of a site pack, decimated to ≤ 50k faces; `odm.py` documents and wraps a local OpenDroneMap Docker run on replay frames (not in CI).
- Tests: tiny OBJ cube → expected JSON; decimation cap; ENU offset correct.
- Acceptance: `uv run --project sim pytest -q sim/tests/test_mesh.py --no-cov`

### T13.4 — Coverage view
- Files: `src/lib/view3d/coverage.ts`, `src/lib/view3d/coverage.test.ts`, `src/components/CoverageLegend.tsx`
- Do: colour faces by coverage with a text legend and numeric %; hide when the pattern is not `viewpoint_3d`.
- Tests: colour ramp + legend labels; zero-coverage faces labelled.
- Acceptance: `pnpm vitest run src/lib/view3d/coverage.test.ts`

## Wave gate
- Commands: common gate core (PLAN-13) `&& bash scripts/build-engine.sh && git diff --exit-code src/lib/engine/pkg`
- Review focus: obstacle clearance on every S2/S3 route; WASM size budget; mesh tooling never in CI with network.
