//! `sector_search`: search pattern of sectors through a datum.

use crate::geo::LatLon;
use crate::mission_v2::CompiledMission;
use crate::patterns::{point, search_m, not_implemented};
use crate::terrain::Terrain;

pattern_params! {
    pub struct SectorSearch {
        pub datum: LatLon,
        pub radius_m: f64,
        pub sectors: u8,
    }
}

impl SectorSearch {
    pub fn check(&self) -> Result<(), String> {
        self.check_common()?;
        point("datum", self.datum)?;
        search_m("radius_m", self.radius_m)?;
        if !matches!(self.sectors, 3 | 6) {
            return Err("sectors must be 3 or 6".into());
        }
        Ok(())
    }

    pub fn compile(
        &self,
        _home: LatLon,
        _terrain: &Terrain,
        _max_waypoints: usize,
    ) -> Result<CompiledMission, String> {
        Err(not_implemented("sector_search"))
    }
}
