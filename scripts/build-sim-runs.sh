#!/usr/bin/env bash
# Regenerate the app's committed TIER A SIM replays from the simulator. The
# output is committed; `cargo test` fails if it drifts.
set -euo pipefail
root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
mkdir -p "$root/public/sim-runs"
cd "$root/engine"
cargo run --release --locked -p droneos-harness -- replay --out "$root/public/sim-runs/fault.json"
cargo run --release --locked -p droneos-swarm --bin swarm-replay -- --out "$root/public/sim-runs/swarm.json"
