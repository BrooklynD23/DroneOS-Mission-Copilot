//! `line_follow`: follow a polyline (cable, pipe) at an offset and height.
//! `offset_m` is positive to the right of the drawn direction. There is no
//! line height data, so the line is taken to lie on the terrain.

use crate::geo::LatLon;
use crate::mission_v2::CompiledMission;
use crate::patterns::corridor_scan::{FlyPath, fly, offset_line, project_line, unused_options};
use crate::patterns::{Altitude, AltitudeMode, in_range, points};
use crate::terrain::Terrain;
use std::collections::BTreeMap;

pattern_params! {
    pub struct LineFollow {
        pub line: Vec<LatLon>,
        pub offset_m: f64,
        pub height_above_line_m: f64,
    }
}

impl LineFollow {
    pub fn check(&self) -> Result<(), String> {
        self.check_common()?;
        points("line", &self.line, 2, 200)?;
        in_range("offset_m", self.offset_m, -100.0, 100.0)?;
        in_range("height_above_line_m", self.height_above_line_m, 2.0, 500.0)
    }

    pub fn compile(
        &self,
        home: LatLon,
        terrain: &Terrain,
        max_waypoints: usize,
    ) -> Result<CompiledMission, String> {
        self.check()?;
        terrain.check()?;
        let mut warnings = unused_options("line_follow", self.trigger, self.modifiers);
        let agl = self.height_above_line_m;
        let same_height = matches!(
            self.altitude,
            Altitude::Height(h) if h.mode == AltitudeMode::Agl && h.value_m == agl
        );
        if !same_height {
            warnings.push(format!(
                "altitude is not used by line_follow; height_above_line_m ({agl} m) applies"
            ));
        }

        let (proj, line) = project_line(&self.line)?;
        let (path, sharp) = offset_line(&line, self.offset_m);
        if sharp {
            warnings.push(
                "the line turns too sharply for offset_m; the route may run outside the offset"
                    .into(),
            );
        }
        let flown = fly(&FlyPath {
            path: path.iter().map(|p| proj.to_ll(*p)).collect(),
            home,
            terrain,
            agl,
            follow: self.terrain_follow,
            gimbal: self.gimbal,
            max_waypoints,
        })?;
        warnings.extend(flown.warnings);

        Ok(CompiledMission {
            pattern: "line_follow".into(),
            meta: BTreeMap::from(
                [
                    ("agl_m", agl),
                    ("offset_m", self.offset_m),
                    ("route_m", flown.route_m),
                ]
                .map(|(k, v)| (k.to_string(), v)),
            ),
            waypoints: flown.waypoints,
            warnings,
            breaches: vec![],
            envelope: None,
            flights: None,
        })
    }
}
