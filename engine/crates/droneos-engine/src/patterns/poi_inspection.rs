//! `poi_inspection`: hold and look at a list of points of interest.

use crate::geo::LatLon;
use crate::mission_v2::CompiledMission;
use crate::patterns::{in_range, point, standoff, text, not_implemented};
use crate::terrain::Terrain;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InspectionPoint {
    pub id: String,
    pub lat: f64,
    pub lon: f64,
    pub standoff_m: f64,
    pub hold_s: f64,
}

pattern_params! {
    pub struct PoiInspection {
        pub pois: Vec<InspectionPoint>,
    }
}

impl PoiInspection {
    pub fn check(&self) -> Result<(), String> {
        self.check_common()?;
        in_range("pois length", self.pois.len(), 1, 50)?;
        self.pois.iter().try_for_each(|p| {
            text("pois.id", &p.id, 1, 64)?;
            point("pois", LatLon::new(p.lat, p.lon))?;
            standoff(p.standoff_m)?;
            in_range("pois.hold_s", p.hold_s, 0.0, 60.0)
        })
    }

    pub fn compile(
        &self,
        _home: LatLon,
        _terrain: &Terrain,
        _max_waypoints: usize,
    ) -> Result<CompiledMission, String> {
        Err(not_implemented("poi_inspection"))
    }
}
