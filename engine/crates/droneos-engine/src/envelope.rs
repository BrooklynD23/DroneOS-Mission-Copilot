//! Contingency envelope (PLAN-12 §4, D18): approved with the route, enforced
//! onboard by the guard (WAVE-14). Mirrors `src/lib/schema/envelope.ts`.

use crate::geo::LatLon;
use crate::patterns::{in_range, point, positive_up_to, ring, text};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Zone {
    pub id: String,
    pub name: String,
    pub ring: Vec<LatLon>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BatteryFloorMode {
    /// Reserve to reach home or a landing site from here, recomputed in flight.
    DynamicRth,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BatteryFloor {
    pub mode: BatteryFloorMode,
    pub margin_pct: f64,
}

/// Contingency actions the replanner may choose.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Contingency {
    Continue,
    ContinueDegraded,
    SkipSegment,
    HoldForLink,
    Rth,
    LandSite,
    LandNow,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Envelope {
    pub hard_fence: Vec<LatLon>,
    pub no_fly: Vec<Zone>,
    /// `[min, max]` height above ground.
    pub agl_band_m: [f64; 2],
    pub battery_floor: BatteryFloor,
    /// Longest time allowed without ground link.
    pub t_link_max_s: f64,
    /// Largest allowed horizontal position uncertainty (1 sigma).
    pub sigma_max_m: f64,
    pub landing_sites: Vec<LatLon>,
    pub allowed: Vec<Contingency>,
    /// Segment ids, most important first.
    pub objective_priority: Vec<String>,
}

impl Envelope {
    pub fn check(&self) -> Result<(), String> {
        ring("hard_fence", &self.hard_fence)?;
        in_range("no_fly length", self.no_fly.len(), 0, 10)?;
        self.no_fly
            .iter()
            .try_for_each(|z| ring("no_fly.ring", &z.ring))?;
        let [lo, hi] = self.agl_band_m;
        in_range("agl_band_m", lo, 0.0, 500.0)?;
        in_range("agl_band_m", hi, 0.0, 500.0)?;
        if lo >= hi {
            return Err("agl_band_m min must be below max".into());
        }
        in_range(
            "battery_floor.margin_pct",
            self.battery_floor.margin_pct,
            0.0,
            90.0,
        )?;
        positive_up_to("t_link_max_s", self.t_link_max_s, 3600.0)?;
        positive_up_to("sigma_max_m", self.sigma_max_m, 100.0)?;
        in_range("landing_sites length", self.landing_sites.len(), 0, 20)?;
        self.landing_sites
            .iter()
            .try_for_each(|p| point("landing_sites", *p))?;
        in_range("allowed length", self.allowed.len(), 1, 7)?;
        in_range(
            "objective_priority length",
            self.objective_priority.len(),
            0,
            999,
        )?;
        self.objective_priority
            .iter()
            .try_for_each(|s| text("objective_priority", s, 1, 64))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ok() -> Envelope {
        let p = |lat, lon| LatLon::new(lat, lon);
        Envelope {
            hard_fence: vec![p(47.0, 8.0), p(47.01, 8.0), p(47.01, 8.01)],
            no_fly: vec![],
            agl_band_m: [10.0, 120.0],
            battery_floor: BatteryFloor {
                mode: BatteryFloorMode::DynamicRth,
                margin_pct: 20.0,
            },
            t_link_max_s: 30.0,
            sigma_max_m: 5.0,
            landing_sites: vec![p(47.001, 8.001)],
            allowed: vec![Contingency::Continue, Contingency::LandSite],
            objective_priority: vec!["s1".into()],
        }
    }

    fn rejects(edit: impl FnOnce(&mut Envelope), what: &str) {
        let mut e = ok();
        edit(&mut e);
        let msg = e.check().unwrap_err();
        assert!(msg.contains(what), "{msg}");
    }

    #[test]
    fn accepts_a_valid_envelope() {
        assert_eq!(ok().check(), Ok(()));
    }

    #[test]
    fn rejects_bad_values() {
        let zone = |ring| Zone {
            id: "z".into(),
            name: "z".into(),
            ring,
        };
        rejects(|e| e.hard_fence.truncate(2), "hard_fence");
        rejects(|e| e.no_fly.push(zone(vec![])), "no_fly");
        rejects(
            |e| e.no_fly = vec![zone(e.hard_fence.clone()); 11],
            "no_fly",
        );
        rejects(|e| e.agl_band_m = [50.0, 50.0], "agl_band_m");
        rejects(|e| e.agl_band_m = [0.0, 501.0], "agl_band_m");
        rejects(|e| e.battery_floor.margin_pct = 91.0, "margin_pct");
        rejects(|e| e.t_link_max_s = 0.0, "t_link_max_s");
        rejects(|e| e.t_link_max_s = 3601.0, "t_link_max_s");
        rejects(|e| e.sigma_max_m = f64::NAN, "sigma_max_m");
        rejects(|e| e.sigma_max_m = 101.0, "sigma_max_m");
        rejects(|e| e.landing_sites[0].lat = 91.0, "landing_sites");
        rejects(
            |e| e.landing_sites = vec![e.hard_fence[0]; 21],
            "landing_sites",
        );
        rejects(|e| e.allowed.clear(), "allowed");
        rejects(|e| e.allowed = vec![Contingency::Rth; 8], "allowed");
        rejects(
            |e| e.objective_priority = vec![String::new()],
            "objective_priority",
        );
    }

    #[test]
    fn json_is_strict() {
        let mut v = serde_json::to_value(ok()).unwrap();
        assert!(serde_json::from_value::<Envelope>(v.clone()).is_ok());
        v["ignore_geofence"] = true.into();
        assert!(serde_json::from_value::<Envelope>(v).is_err());
    }
}
