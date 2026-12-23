//! Health monitor: GNSS consistency (spoof detection), link and thrust state.

use crate::terrain_match::Match;
use crate::types::SensorFrame;
use std::collections::VecDeque;

/// Chi-square 2 dof, p = 0.001.
pub const CHI2_GATE: f64 = 13.82;
const WINDOW_S: f64 = 20.0;
/// VIO path length is summed in chords this long, so frame noise does not add up.
const CHORD_M: f64 = 5.0;
/// Assumed extra uncertainty per second dead-reckoned without VIO.
const NO_VIO_MPS: f64 = 1.0;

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

/// GNSS displacement against VIO displacement, over a sliding window (ramps and
/// jumps) and from an anchor at the first good fix (slow walks).
///
/// Cannot see: a spoofer already there at the anchor fix; a walk slower than
/// about 3 % of ground speed (or than the VIO drift itself); an offset under
/// max(4*acc, 8) m + 3 % of distance; drift hidden in time flown without VIO.
///
/// ponytail: the anchor never moves, so VIO drift beyond that limit (e.g. a very
/// long hover) is a false alarm. Upgrade: estimate VIO drift from an
/// independent source (terrain, neighbours) and re-anchor on that, never on GNSS.
#[derive(Clone, Debug, Default)]
pub struct VioCheck {
    /// (t, fix, odometry)
    window: VecDeque<(f64, [f64; 2], [f64; 2])>,
    anchor: Option<Anchor>,
}

#[derive(Clone, Copy, Debug)]
struct Anchor {
    fix: [f64; 2],
    odom: [f64; 2],
    /// End of the last full chord, and the length of the chords before it.
    mark: [f64; 2],
    chords_m: f64,
    /// Allowance for stretches without VIO.
    slack_m: f64,
}

fn dist(a: [f64; 2], b: [f64; 2]) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

impl VioCheck {
    /// Set once per flight, so a later fix can never move it.
    pub fn anchor(&mut self, fix: [f64; 2], odom: [f64; 2]) {
        self.anchor.get_or_insert(Anchor {
            fix,
            odom,
            mark: odom,
            chords_m: 0.0,
            slack_m: 0.0,
        });
    }

    /// Call every tick, with or without GNSS. `blind_s`: time without VIO.
    pub fn advance(&mut self, odom: [f64; 2], blind_s: f64) {
        if let Some(a) = &mut self.anchor {
            a.slack_m += NO_VIO_MPS * blind_s;
            let chord = dist(odom, a.mark);
            if chord >= CHORD_M {
                a.chords_m += chord;
                a.mark = odom;
            }
        }
    }

    /// `Some(position)` when inconsistent: where VIO says we are from the anchor,
    /// else from the oldest fix in the window.
    pub fn check(&mut self, t: f64, fix: [f64; 2], odom: [f64; 2], acc: f64) -> Option<[f64; 2]> {
        while self.window.front().is_some_and(|w| t - w.0 > WINDOW_S) {
            self.window.pop_front();
        }
        self.window.push_back((t, fix, odom));
        let off = |f0: [f64; 2], o0: [f64; 2], travelled: f64, slack: f64| {
            let at = [f0[0] + odom[0] - o0[0], f0[1] + odom[1] - o0[1]];
            let limit = (4.0 * acc).max(8.0) + 0.03 * travelled + slack;
            (dist(fix, at) > limit).then_some(at)
        };
        let anchored = self
            .anchor
            .and_then(|a| off(a.fix, a.odom, a.chords_m + dist(odom, a.mark), a.slack_m));
        anchored.or_else(|| {
            let &(_, f0, o0) = self.window.front()?;
            off(f0, o0, dist(odom, o0), 0.0)
        })
    }

    /// Drop the window (GNSS outage). The anchor stays.
    pub fn clear(&mut self) {
        self.window.clear();
    }
}
