//! DroneOS mission engine (PLAN-11).
//!
//! One pure Rust core, three runtimes: the browser and Vercel (WASM, via
//! `droneos-engine-wasm`), Python on the workstation (`droneos-engine-py`), and later
//! the simulated drone's companion computer. Rules from AGENT.md convention 3 hold:
//! no clocks, randomness, network or file system in this crate.

pub mod api;
pub mod camera;
pub mod envelope;
pub mod envelope_compile;
pub mod export;
pub mod geo;
pub mod geo_utm;
pub mod mesh;
pub mod mission_v2;
pub mod modifiers;
pub mod obstacles;
pub mod patterns;
pub mod pipeline;
pub mod terrain;
pub mod transit;
pub mod validate;
pub mod validate_ext;

pub const ENGINE_VERSION: &str = env!("CARGO_PKG_VERSION");
