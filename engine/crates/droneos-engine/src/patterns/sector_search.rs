//! `sector_search`: search pattern of sectors through a datum.

use crate::geo::{Enu, LatLon};
use crate::mission_v2::CompiledMission;
use crate::patterns::expanding_square::fly;
use crate::patterns::orbit::route::{self, Route};
use crate::patterns::{point, search_m};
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

    /// IAMSAR sector search: triangles of side `radius_m` with 120 degree turns to
    /// starboard, each returning to the datum, the next starting straight on. Six
    /// sectors repeat the three, turned 60 degrees, to fill the gaps.
    // ponytail: the first leg is always north; the spec has no drift heading.
    pub fn compile(
        &self,
        home: LatLon,
        terrain: &Terrain,
        max_waypoints: usize,
    ) -> Result<CompiledMission, String> {
        self.check()?;
        let mut at = [0.0, 0.0];
        let mut path = vec![at];
        for sector in 0..u32::from(self.sectors) {
            let first = 240 * (sector % 3) + 60 * (sector / 3);
            for (leg, turn) in [0, 120, 240].into_iter().enumerate() {
                let b = f64::from((first + turn) % 360).to_radians();
                at = if leg == 2 {
                    [0.0, 0.0] // exact, so rounding does not accumulate
                } else {
                    [at[0] + self.radius_m * b.sin(), at[1] + self.radius_m * b.cos()]
                };
                path.push(at);
            }
        }
        let meta = [
            ("radius_m", self.radius_m),
            ("sectors", f64::from(self.sectors)),
        ];
        let route = Route {
            pattern: "sector_search",
            altitude: self.altitude,
            camera: self.camera,
            terrain_follow: self.terrain_follow,
            home,
            terrain,
            max_waypoints,
            enu: Enu::new(self.datum),
            meta: &meta,
            warnings: route::ignored(self.trigger, self.modifiers),
        };
        fly(route, &path, self.gimbal)
    }
}
