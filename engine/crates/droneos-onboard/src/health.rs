//! Health monitor: GNSS consistency (spoof detection), link and thrust state.

use crate::terrain_match::Match;
use crate::types::SensorFrame;
use std::collections::VecDeque;

/// Chi-square 2 dof, p = 0.001.
pub const CHI2_GATE: f64 = 13.82;
const WINDOW_S: f64 = 20.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Gnss {
    #[default]
    Good,
    Degraded,
    Lost,
    /// Latched for the rest of the flight.
    Spoofed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Link {
    #[default]
    Ok,
    Intermittent,
    Lost,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Health {
    pub gnss: Gnss,
    pub link: Link,
    pub thrust_degraded: bool,
    pub unflyable: bool,
    pub terrain: Match,
}

pub fn link(age_s: f64) -> Link {
    match age_s {
        a if a < 2.0 => Link::Ok,
        a if a < 10.0 => Link::Intermittent,
        _ => Link::Lost,
    }
}

/// (unflyable, thrust degraded)
pub fn thrust(f: &SensorFrame, motors: u8) -> (bool, bool) {
    let unflyable = f.motors_out > 1 || (f.motors_out == 1 && motors < 6);
    (unflyable, f.motors_out > 0 || f.thrust_frac < 0.9)
}

/// GNSS displacement against VIO displacement over a sliding window. This is
/// what catches a ramp too slow for innovation gating.
#[derive(Clone, Debug, Default)]
pub struct VioCheck {
    /// (t, fix, odometry)
    window: VecDeque<(f64, [f64; 2], [f64; 2])>,
}

impl VioCheck {
    /// `Some(position)` when inconsistent: where VIO says we are from the oldest fix.
    pub fn check(&mut self, t: f64, fix: [f64; 2], odom: [f64; 2], acc: f64) -> Option<[f64; 2]> {
        while self.window.front().is_some_and(|w| t - w.0 > WINDOW_S) {
            self.window.pop_front();
        }
        self.window.push_back((t, fix, odom));
        let &(_, f0, o0) = self.window.front()?;
        let moved = [odom[0] - o0[0], odom[1] - o0[1]];
        let diff = (fix[0] - f0[0] - moved[0]).hypot(fix[1] - f0[1] - moved[1]);
        let limit = (4.0 * acc).max(8.0) + 0.03 * moved[0].hypot(moved[1]);
        (diff > limit).then(|| [f0[0] + moved[0], f0[1] + moved[1]])
    }

    pub fn clear(&mut self) {
        self.window.clear();
    }
}
