# HUMAN-07 — Workstation: Rust, maturin, CUDA, Docker (RTX 3080)

Needed for: full Tier A sweeps, E4 learned-arm training (in the separate swarm training project, PLAN-10 D25), ODM meshing (WAVE-13). CI never needs this.

## Steps

1. Install Rust with rustup; `cd engine` picks 1.97.0 from `rust-toolchain.toml` automatically. Check: `cargo --version`.
2. `cargo install wasm-bindgen-cli --version 0.2.130 --locked`; `uv tool install maturin==1.16.0`.
3. Build and test the engine: `cd engine && cargo test` (expect all pass) and `pnpm exec tsx engine/spike/smoke.ts` from the repo root (expect `parity 100/100`).
4. GPU: confirm the driver and VRAM with `nvidia-smi` and record the VRAM (10 or 12 GB) in INTERFACE-01 §6. NeuroGenesis also lists it as unverified, so tell their session too.
5. Docker with NVIDIA Container Toolkit (WSL2 users: follow HUMAN-04 first). For ODM: `docker run --rm opendronemap/odm --help` works.
6. The workstation's nights are shared with NeuroGenesis: book long runs through the owner, using their night types (INTERFACE-01 §6).

## Verification

```bash
cd engine && cargo test && cd .. && pnpm exec tsx engine/spike/smoke.ts | grep -q "parity 100/100" && nvidia-smi --query-gpu=name,memory.total --format=csv
```
