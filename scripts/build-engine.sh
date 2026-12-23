#!/usr/bin/env bash
# Build the engine's browser/Vercel WASM into src/lib/engine/pkg. The output is
# committed (Vercel has no Rust); CI rebuilds it and fails on drift.
# Needs engine/rust-toolchain.toml and wasm-bindgen-cli 0.2.130.
set -euo pipefail
root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$root/engine"

# Panic messages embed source paths; remap them so every machine builds the same bytes.
export RUSTFLAGS="--remap-path-prefix=${CARGO_HOME:-$HOME/.cargo}=/cargo --remap-path-prefix=$root=/repo"
target="${CARGO_TARGET_DIR:-$root/engine/target}"

cargo build --locked -p droneos-engine-wasm --target wasm32-unknown-unknown --profile wasm
wasm-bindgen --target web --remove-name-section --remove-producers-section \
  --out-dir "$root/src/lib/engine/pkg" \
  "$target/wasm32-unknown-unknown/wasm/droneos_engine_wasm.wasm"

# Generated code: keep `pnpm lint` (Biome) off it. Written here so it survives rebuilds.
cat > "$root/src/lib/engine/pkg/biome.json" <<'JSON'
{
  "root": false,
  "linter": { "enabled": false },
  "formatter": { "enabled": false },
  "assist": { "enabled": false }
}
JSON
