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
    /// The accelerometer is condemned; latched, and no longer used.
    pub imu_bad: bool,
    /// VIO was cross-checking GNSS and is gone, so a spoofer would go unseen.
    pub cross_check_lost: bool,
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

/// Fixes are averaged over this long before being compared, so receiver noise
/// alone cannot latch "Spoofed". A jump far over the limit still trips at once.
const AVERAGE_S: f64 = 1.0;
/// Good fixes averaged into the anchor.
const ANCHOR_FIXES: u32 = 20;

/// GNSS displacement against VIO displacement, over a sliding window (ramps and
/// jumps) and from an anchor over the first good fixes (slow walks). Both
/// compare `fix - odometry`, which is constant while the two agree.
///
/// Cannot see: a spoofer already there at the anchor fixes; a walk slower than
/// about 3 % of ground speed (or than the VIO drift itself); an offset under
/// max(4*acc, 8) m + 3 % of distance; drift hidden in time flown without VIO.
///
/// ponytail: the anchor never moves once filled, so VIO drift beyond that limit
/// (e.g. a very long hover) is a false alarm. Upgrade: estimate VIO drift from
/// an independent source (terrain, neighbours) and re-anchor on that, never on
/// GNSS.
#[derive(Clone, Debug, Default)]
pub struct VioCheck {
    /// (t, fix - odometry, odometry)
    window: VecDeque<(f64, [f64; 2], [f64; 2])>,
    anchor: Option<Anchor>,
}

#[derive(Clone, Copy, Debug)]
struct Anchor {
    /// Mean of `fix - odometry`.
    offset: [f64; 2],
    fixes: u32,
    /// End of the last full chord, and the length of the chords before it.
    mark: [f64; 2],
    chords_m: f64,
    /// Allowance for stretches without VIO.
    slack_m: f64,
}

fn dist(a: [f64; 2], b: [f64; 2]) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

fn mean(v: impl Iterator<Item = [f64; 2]>) -> [f64; 2] {
    let (sum, n) = v.fold(([0.0; 2], 0.0_f64), |(s, n), x| {
        ([s[0] + x[0], s[1] + x[1]], n + 1.0)
    });
    [sum[0] / n.max(1.0), sum[1] / n.max(1.0)]
}

impl VioCheck {
    /// Call with each good fix. Only the first few count, so a later fix can
    /// never move the anchor.
    pub fn anchor(&mut self, fix: [f64; 2], odom: [f64; 2]) {
        let a = self.anchor.get_or_insert(Anchor {
            offset: [0.0; 2],
            fixes: 0,
            mark: odom,
            chords_m: 0.0,
            slack_m: 0.0,
        });
        if a.fixes < ANCHOR_FIXES {
            a.fixes += 1;
            let k = f64::from(a.fixes);
            for i in 0..2 {
                a.offset[i] += (fix[i] - odom[i] - a.offset[i]) / k;
            }
        }
    }

    pub fn anchored(&self) -> bool {
        self.anchor.is_some()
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
    /// else from the start of the window.
    pub fn check(&mut self, t: f64, fix: [f64; 2], odom: [f64; 2], acc: f64) -> Option<[f64; 2]> {
        while self.window.front().is_some_and(|w| t - w.0 > WINDOW_S) {
            self.window.pop_front();
        }
        self.window
            .push_back((t, [fix[0] - odom[0], fix[1] - odom[1]], odom));
        let recent = mean(
            self.window
                .iter()
                .filter(|w| t - w.0 < AVERAGE_S)
                .map(|w| w.1),
        );
        let off = |offset: [f64; 2], travelled: f64, slack: f64| {
            let limit = (4.0 * acc).max(8.0) + 0.03 * travelled + slack;
            (dist(recent, offset) > limit).then_some([offset[0] + odom[0], offset[1] + odom[1]])
        };
        let anchored = self
            .anchor
            .and_then(|a| off(a.offset, a.chords_m + dist(odom, a.mark), a.slack_m));
        anchored.or_else(|| {
            let &(t0, _, o0) = self.window.front()?;
            let start = mean(
                self.window
                    .iter()
                    .filter(|w| w.0 - t0 < AVERAGE_S)
                    .map(|w| w.1),
            );
            off(start, dist(odom, o0), 0.0)
        })
    }

    /// Drop the window (GNSS outage). The anchor stays.
    pub fn clear(&mut self) {
        self.window.clear();
    }
}

/// Accelerometer against VIO: the velocity change between two 1 s windows as
/// VIO saw it, against the integrated acceleration (horizontal).
#[derive(Clone, Debug, Default)]
pub struct ImuCheck {
    /// Integrated acceleration, VIO displacement, duration.
    now: ([f64; 2], [f64; 2], f64),
    /// Integrated acceleration and VIO velocity of the window before.
    last: Option<([f64; 2], [f64; 2])>,
}

/// Disagreement in velocity change per window that condemns the accelerometer.
/// Assumption: well above VIO noise and timing skew in a turn.
const ACCEL_GATE_MPS: f64 = 2.0;

impl ImuCheck {
    /// `true` when the two disagree. A tick without VIO restarts the windows.
    pub fn disagrees(&mut self, dt: f64, accel: [f64; 2], vio: Option<[f64; 2]>) -> bool {
        let Some(d) = vio else {
            *self = Self::default();
            return false;
        };
        for k in 0..2 {
            self.now.0[k] += accel[k] * dt;
            self.now.1[k] += d[k];
        }
        self.now.2 += dt;
        let (dv, moved, secs) = self.now;
        if secs < AVERAGE_S - 1e-6 {
            return false;
        }
        let vel = moved.map(|m| m / secs);
        self.now = Default::default();
        self.last.replace((dv, vel)).is_some_and(|(dv0, vel0)| {
            let seen = [vel[0] - vel0[0], vel[1] - vel0[1]];
            let felt = [(dv[0] + dv0[0]) / 2.0, (dv[1] + dv0[1]) / 2.0];
            dist(seen, felt) > ACCEL_GATE_MPS
        })
    }
}
