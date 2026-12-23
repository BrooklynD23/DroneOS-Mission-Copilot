//! Triangle mesh of a structure, for `viewpoint_3d`.
//!
//! Frame: local metres `[east, north, up]`. The origin is the mission's `home`
//! (the site pack's `site.json` `home`): east/north on the equirectangular
//! tangent plane of `geo::Enu`, up measured from the terrain elevation at home
//! (so up is the same as a waypoint's `alt_rel_home_m`). Triangles are wound
//! counterclockwise seen from outside, so normals point out of the structure.

use serde::{Deserialize, Serialize};

/// The mesh JSON: `{"vertices": [[e,n,u],..], "triangles": [[i,j,k],..]}`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Mesh {
    pub vertices: Vec<[f64; 3]>,
    pub triangles: Vec<[u32; 3]>,
}

pub const MAX_FACES: usize = 50_000;
/// Same reach as the ENU frame it is given in.
const MAX_COORD_M: f64 = 5_000.0;

impl Mesh {
    pub fn check(&self) -> Result<(), String> {
        if self.triangles.is_empty() || self.triangles.len() > MAX_FACES {
            return Err(format!("mesh needs 1..{MAX_FACES} triangles"));
        }
        if self.vertices.len() > 3 * MAX_FACES
            || self
                .vertices
                .iter()
                .flatten()
                .any(|v| v.is_nan() || v.abs() > MAX_COORD_M)
        {
            return Err(format!(
                "mesh vertices must be within {MAX_COORD_M} m of home, at most {}",
                3 * MAX_FACES
            ));
        }
        let n = self.vertices.len();
        if self.triangles.iter().flatten().any(|i| *i as usize >= n) {
            return Err("mesh triangle points outside the vertex list".into());
        }
        Ok(())
    }
}

#[cfg(feature = "mesh")]
pub use geometry::Solid;

#[cfg(feature = "mesh")]
mod geometry {
    use super::Mesh;
    use crate::geo::{Enu, LatLon};
    use crate::validate::Mission;
    use parry3d::math::{Pose, Vector};
    use parry3d::query::{Ray, RayCast, distance};
    use parry3d::shape::{Segment, TriMesh};

    fn v(p: [f64; 3]) -> Vector {
        Vector::new(p[0] as f32, p[1] as f32, p[2] as f32)
    }

    /// A checked mesh with its bounding volume tree.
    pub struct Solid(TriMesh);

    impl Solid {
        pub fn new(m: &Mesh) -> Result<Self, String> {
            m.check()?;
            let vertices = m.vertices.iter().map(|p| v(*p)).collect();
            TriMesh::new(vertices, m.triangles.clone())
                .map(Self)
                .map_err(|e| format!("bad mesh: {e}"))
        }

        /// Distance from the segment `a`-`b` to the mesh surface.
        pub fn gap(&self, a: [f64; 3], b: [f64; 3]) -> f64 {
            let id = Pose::IDENTITY;
            distance(&id, &Segment::new(v(a), v(b)), &id, &self.0)
                // unsupported cannot happen for these shapes; if it did, fail closed
                .map_or(0.0, |d| f64::from(d.distance))
        }

        /// Is the straight view from `from` to `to` blocked before `to`?
        pub fn hides(&self, from: [f64; 3], to: [f64; 3]) -> bool {
            let d = v(to) - v(from);
            let len = d.length();
            len > 0.02
                && self
                    .0
                    .cast_local_ray(&Ray::new(v(from), d / len), len - 0.01, false)
                    .is_some()
        }
    }

    impl Mesh {
        /// One message per leg of the flight (home legs included) that comes
        /// closer than `min_m` to the mesh.
        pub(crate) fn breaches(&self, mission: &Mission, home: LatLon, min_m: f64) -> Vec<String> {
            let solid = match Solid::new(self) {
                Ok(s) => s,
                Err(e) => return vec![e],
            };
            let enu = Enu::new(home);
            let mut stops = vec![("home", [0.0; 3])];
            stops.extend(mission.waypoints.iter().map(|w| {
                let [e, n] = enu.to_xy(LatLon::new(w.lat, w.lon));
                (w.id.as_str(), [e, n, w.alt_m])
            }));
            stops.push(("home", [0.0; 3]));
            stops
                .windows(2)
                .filter_map(|leg| {
                    let d = solid.gap(leg[0].1, leg[1].1);
                    (d < min_m - 0.01).then(|| {
                        format!(
                            "leg {}->{} passes {d:.1} m from the mesh (minimum {min_m} m)",
                            leg[0].0, leg[1].0
                        )
                    })
                })
                .collect()
        }
    }
}
