# engine/ — DroneOS mission engine (Rust)

One pure Rust core, three runtimes: browser and Vercel (WASM), Python on the workstation (PyO3), and later the simulated drone's companion computer. Design: [PLAN-11](../docs/PLAN-11-engine-and-contracts.md). Spike results: [RESEARCH-04 §F](../docs/RESEARCH-04-platform-expansion.md).

| Crate | What |
|---|---|
| `crates/droneos-engine` | Pure core: `geo` (haversine, ENU, exact planar predicates), `terrain` (flat / DEM grid, bilinear), `camera` (GSD, footprint), `patterns` (MissionSpec contract, one module per pattern; only `area_survey` compiles so far), `mission_v2` (compiled output), `envelope` (contingency envelope), `validate` (TS-parity validator + 2.5D terrain checks), `api` (JSON boundary), `pipeline` (modifiers and transit after any compiler), `transit` (home legs over terrain), `modifiers` (battery split, stub) |
| `crates/droneos-engine-wasm` | `wasm-bindgen` wrapper: `compileMission`, `validateMission`, `engineVersion` |
| `crates/droneos-engine-py` | PyO3 abi3 (Python ≥3.12) module `droneos_engine`: `compile_mission`, `validate_mission` |

## Commands (run from `engine/` unless noted)

| Task | Command |
|---|---|
| Unit + property + parity tests | `cargo test` |
| Lint | `cargo fmt --check && cargo clippy --all-targets -p droneos-engine -- -D warnings` |
| Committed WASM for the app (repo root) | `pnpm engine:build` (writes `src/lib/engine/pkg`; commit it, CI fails on drift) |
| Tests (repo root) | `pnpm engine:test` |
| WASM for the Node smoke | `cargo build -p droneos-engine-wasm --target wasm32-unknown-unknown --profile wasm` then `wasm-bindgen --remove-name-section --remove-producers-section --target nodejs --out-dir spike/pkg-nodejs target/wasm32-unknown-unknown/wasm/droneos_engine_wasm.wasm` |
| WASM smoke (repo root) | `pnpm exec tsx engine/spike/smoke.ts` |
| Python wheel | `maturin build --release -m crates/droneos-engine-py/Cargo.toml -o <dir>` |
| Python smoke (repo root) | `uv run --no-project --python 3.12 --with <dir>/droneos_engine-0.1.0-cp312-abi3-*.whl python engine/spike/smoke.py` |
| Refresh parity fixtures (repo root) | `pnpm exec tsx scripts/export-validator-cases.ts` |

Tools: Rust 1.97.0 (pinned in `rust-toolchain.toml`), `wasm-bindgen-cli` 0.2.130 (`cargo install wasm-bindgen-cli --version 0.2.130 --locked`), maturin 1.16.0 (`uv tool install maturin==1.16.0`). `wasm-pack` is not used ([RESEARCH-04 §A](../docs/RESEARCH-04-platform-expansion.md)).

## Rules

- Same as `src/lib`: no clocks, randomness, network or file system in `droneos-engine`; pass them in.
- Every JSON input struct is `deny_unknown_fields` (the zod `.strict()` equivalent).
- The validator must stay rule-for-rule equal to `src/lib/validator/validate.ts` until WAVE-11 retires the TS copy; `tests/parity.rs` enforces it. The Python shapely oracle stays an independent implementation.
- Deliberate shortcuts carry a `ponytail:` comment.
