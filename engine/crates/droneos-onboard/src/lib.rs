//! Tier A onboard runtime (PLAN-12 §4-6). Simulation only. Reads `SensorFrame`s,
//! emits `Command`s. No clocks, randomness or I/O.

// `!(a <= b)` is deliberate here: NaN must count as a breach.
#![allow(clippy::neg_cmp_op_on_partial_ord)]

pub mod estimator;
pub mod executive;
pub mod guard;
pub mod health;
pub mod replanner;
pub mod runtime;
pub mod terrain_match;
pub mod types;

pub use types::{Airframe, Command, GnssFix, NeighbourRange, SensorFrame};
