# HUMAN-07 — Workstation: Rust, maturin, CUDA, Docker (RTX 3080)

Needed for: full Tier A sweeps, E4 learned-arm training (in the separate swarm training project, PLAN-10 D25), ODM meshing (WAVE-13). CI never needs this.

## Steps

1. Install Rust with rustup; `cd engine` picks 1.97.0 from `rust-toolchain.toml` automatically. Check: `cargo --version`.
2. `cargo install wasm-bindgen-cli --version 0.2.130 --locked`; `uv tool install maturin==1.16.0`.
3. Build and test the engine: `cd engine && cargo test` (expect all pass) and `pnpm exec tsx engine/spike/smoke.ts` from the repo root (expect `parity 100/100`).
4. GPU: confirm the driver and VRAM with `nvidia-smi` and record the VRAM (10 or 12 GB) in INTERFACE-01 §6. NeuroGenesis also lists it as unverified, so tell their session too.
5. Docker with NVIDIA Container Toolkit (WSL2 users: follow HUMAN-04 first). For ODM: `docker run --rm opendronemap/odm --help` works.
6. The workstation's nights are shared with NeuroGenesis: book long runs through the owner, using their night types (INTERFACE-01 §6).

## ODM meshing (WAVE-13, optional)

Local only; CI uses synthetic meshes. The Docker run is UNVERIFIED: nobody has run it from this repo yet.

1. Check Docker: `docker run --rm opendronemap/odm --help`.
2. Take a recorded SITL replay with JPEG frames ([HUMAN-05](HUMAN-05-record-sitl-replays.md)) and its site pack. Synthetic replays have SVG frames and are refused.
3. Run ODM (`--dry-run` only prepares `<dir>/project` and prints the command; use a fresh `<dir>`):
   `uv run --project sim python -m droneos_sim.world.odm --replay public/replays/<id> --site public/sites/<id> --out <dir>`
4. Convert the mesh to engine JSON (at most 50k faces; PLY or OBJ only, no GLB):
   `uv run --project sim python -m droneos_sim.world.mesh <dir>/project/odm_texturing/odm_textured_model_geo.obj --coords <dir>/project/odm_georeferencing/coords.txt --site public/sites/<id> --out mesh.json`
   If your ODM version writes no `coords.txt`, pass `--utm-epsg <code> --utm-offset <east> <north>`.
5. Heights must be AMSL in the site DEM's datum. If the camera GPS used another datum, correct with `--z-offset <metres>` and check the ground of the mesh sits near the terrain.

Mesh JSON: `{"vertices": [[e,n,u],...], "triangles": [[i,j,k],...]}`, metres from the site pack's `home`; `u = 0` is the terrain elevation at home.

## Verification

```bash
cd engine && cargo test && cd .. && pnpm exec tsx engine/spike/smoke.ts | grep -q "parity 100/100" && nvidia-smi --query-gpu=name,memory.total --format=csv
```
