//! `viewpoint_3d`: photo viewpoints covering a mesh (`crate::mesh` for the frame).
//!
//! Candidates sit `standoff_m` out along face normals. A candidate aimed at its
//! face sees a sample point if the point is within `max_incidence_deg` of its
//! face normal, inside the camera's field of view, within twice the standoff and
//! not hidden by the mesh. Faces are cut into patches no wider than one image,
//! and candidates and sample points are patch centres. Greedy set cover (weighted by area), then nearest
//! neighbour and 2-opt. A leg closer than the clearance to the mesh is replaced
//! by a climb over it. `altitude` is not used.

use crate::patterns::{CompileInput, in_range, standoff, text};

pattern_params! {
    pub struct Viewpoint3d {
        pub mesh_id: String,
        pub standoff_m: f64,
        pub max_incidence_deg: f64,
        pub target_coverage: f64,
    }
}

impl Viewpoint3d {
    pub fn check(&self) -> Result<(), String> {
        self.check_common()?;
        text("mesh_id", &self.mesh_id, 1, 64)?;
        standoff(self.standoff_m)?;
        in_range("max_incidence_deg", self.max_incidence_deg, 1.0, 90.0)?;
        in_range("target_coverage", self.target_coverage, 0.5, 0.99)
    }

    /// The compiler alone has no mesh, so it can only refuse.
    pub fn compile(
        &self,
        _home: crate::geo::LatLon,
        _terrain: &crate::terrain::Terrain,
        _max_waypoints: usize,
    ) -> Result<crate::mission_v2::CompiledMission, String> {
        Err("viewpoint_3d needs a mesh".into())
    }

    #[cfg(not(feature = "mesh"))]
    pub(crate) fn compile_with(
        &self,
        _input: &CompileInput,
    ) -> Result<crate::mission_v2::CompiledMission, String> {
        Err("viewpoint_3d is not built into this engine (feature mesh)".into())
    }

    #[cfg(feature = "mesh")]
    pub(crate) fn compile_with(
        &self,
        input: &CompileInput,
    ) -> Result<crate::mission_v2::CompiledMission, String> {
        cover::compile(self, input)
    }
}

#[cfg(feature = "mesh")]
mod cover {
    use super::Viewpoint3d;
    use crate::geo::Enu;
    use crate::mesh::{Mesh, Solid};
    use crate::mission_v2::{Action, CompiledMission, EngineWaypoint, Gimbal, GimbalMode};
    use crate::patterns::orbit::route;
    use crate::patterns::{CompileInput, DEFAULT_MIN_CLEARANCE_M};

    type P = [f64; 3];

    /// ponytail: candidates from at most this many patches (every k-th one);
    /// visibility is candidates x patches, so raise it with care
    const MAX_CANDIDATES: usize = 1000;
    const MAX_PATCHES: usize = 100_000;
    /// Lowest viewpoint above home.
    const MIN_UP_M: f64 = 2.0;
    /// Assumed half field of view when the spec has no camera.
    const HALF_FOV_DEG: f64 = 30.0;

    fn sub(a: P, b: P) -> P {
        [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
    }
    fn dot(a: P, b: P) -> f64 {
        a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
    }
    fn norm(a: P) -> f64 {
        dot(a, a).sqrt()
    }
    fn dist(a: P, b: P) -> f64 {
        norm(sub(a, b))
    }

    /// A piece of one face, small enough for its centre to stand for it.
    struct Patch {
        face: usize,
        centre: P,
        normal: P,
        area: f64,
    }

    /// Every face cut in four until its edges are at most `max_edge`, and the
    /// area of each face.
    fn patches(mesh: &Mesh, max_edge: f64) -> Result<(Vec<Patch>, Vec<f64>), String> {
        let mut out = Vec::new();
        let mut areas = Vec::with_capacity(mesh.triangles.len());
        for (face, t) in mesh.triangles.iter().enumerate() {
            let [a, b, c] = t.map(|i| mesh.vertices[i as usize]);
            let (u, v) = (sub(b, a), sub(c, a));
            let n = [
                u[1] * v[2] - u[2] * v[1],
                u[2] * v[0] - u[0] * v[2],
                u[0] * v[1] - u[1] * v[0],
            ];
            let len = norm(n);
            areas.push(len / 2.0);
            if len.is_nan() || len <= 1e-9 {
                continue;
            }
            let normal = n.map(|x| x / len);
            let longest = dist(a, b).max(dist(b, c)).max(dist(c, a));
            let level = (longest / max_edge).log2().ceil().max(0.0) as u32;
            let k = 1usize << level.min(12);
            if out.len() + k * k > MAX_PATCHES {
                return Err(
                    "mesh is too large for this standoff; raise standoff_m or decimate".into(),
                );
            }
            // `k` rows of the triangle's own grid: k*k equal small triangles
            let at = |i: f64, j: f64| [0, 1, 2].map(|d| a[d] + (u[d] * i + v[d] * j) / k as f64);
            for i in 0..k {
                for j in 0..k - i {
                    let (x, y) = (i as f64, j as f64);
                    let mut push = |o: f64| {
                        out.push(Patch {
                            face,
                            centre: at(x + o, y + o),
                            normal,
                            area: len / 2.0 / (k * k) as f64,
                        });
                    };
                    push(1.0 / 3.0);
                    if i + j + 1 < k {
                        push(2.0 / 3.0);
                    }
                }
            }
        }
        Ok((out, areas))
    }

    struct View {
        at: P,
        /// Unit view direction.
        look: P,
        sees: Vec<u32>,
    }

    /// The path from `a` to `b` (without them) that stays `clearance` from the
    /// mesh: nothing if the straight leg does, else up, across and down, moving
    /// out sideways first if something overhangs.
    fn detour(solid: &Solid, a: P, b: P, top: f64, out: [f64; 3], clearance: f64) -> Vec<P> {
        let clear = |path: &[P]| {
            path.windows(2)
                .all(|l| solid.gap(l[0], l[1]) >= clearance)
        };
        if clear(&[a, b]) {
            return Vec::new();
        }
        let up = |p: P| [p[0], p[1], top.max(p[2])];
        // `out`: centre and radius of a circle around the mesh
        let aside = |p: P| {
            let d = [p[0] - out[0], p[1] - out[1]];
            let len = d[0].hypot(d[1]);
            if len >= out[2] {
                return p;
            }
            let d = if len > 1e-6 {
                [d[0] / len, d[1] / len]
            } else {
                [1.0, 0.0]
            };
            [out[0] + d[0] * out[2], out[1] + d[1] * out[2], p[2]]
        };
        let over = vec![a, up(a), up(b), b];
        let around = vec![a, aside(a), up(aside(a)), up(aside(b)), aside(b), b];
        let path = if clear(&over) { over } else { around };
        // if neither is clear, `pipeline` warns about the legs that breach
        let mut mid = path[1..path.len() - 1].to_vec();
        mid.dedup_by(|x, y| dist(*x, *y) < 0.01);
        mid.retain(|p| dist(*p, a) >= 0.01 && dist(*p, b) >= 0.01);
        mid
    }

    pub(super) fn compile(s: &Viewpoint3d, input: &CompileInput) -> Result<CompiledMission, String> {
        s.check()?;
        input.terrain.check()?;
        let mesh = input
            .mesh
            .as_ref()
            .ok_or_else(|| format!("viewpoint_3d needs the mesh {}", s.mesh_id))?;
        let solid = Solid::new(mesh)?;
        let clearance = input.min_clearance_m.unwrap_or(DEFAULT_MIN_CLEARANCE_M);
        if s.standoff_m < clearance {
            return Err(format!(
                "standoff_m {} is under the minimum clearance {clearance} m",
                s.standoff_m
            ));
        }
        let half_fov = s.camera.map_or(HALF_FOV_DEG, |c| {
            (c.sensor_h_mm / (2.0 * c.focal_mm)).atan().to_degrees()
        });
        let (min_incidence, min_fov) = (
            s.max_incidence_deg.to_radians().cos() - 1e-9,
            half_fov.to_radians().cos(),
        );
        // a patch is at most the radius of one image on the surface
        let (patches, areas) = patches(mesh, s.standoff_m * half_fov.to_radians().tan())?;
        let total: f64 = areas.iter().sum();
        if patches.is_empty() {
            return Err("mesh has no area".into());
        }

        let stride = patches.len().div_ceil(MAX_CANDIDATES);
        let mut views = Vec::new();
        for f in patches.iter().step_by(stride) {
            let c = f.centre;
            let mut at = [0, 1, 2].map(|k| c[k] + f.normal[k] * s.standoff_m);
            at[2] = at[2].max(MIN_UP_M);
            let d = sub(c, at);
            let look = d.map(|x| x / norm(d));
            // the gimbal cannot look up more than 30 deg
            if look[2] > 0.5 || solid.gap(at, at) < clearance {
                continue;
            }
            let mut sees = Vec::new();
            for (i, patch) in patches.iter().enumerate() {
                let d = sub(patch.centre, at);
                let len = norm(d);
                if len <= 2.0 * s.standoff_m
                    && -dot(d, patch.normal) >= min_incidence * len
                    && dot(d, look) >= min_fov * len
                    && !solid.hides(at, patch.centre)
                {
                    sees.push(i as u32);
                }
            }
            views.push(View { at, look, sees });
        }

        // greedy weighted set cover
        let area = |x: u32| patches[x as usize].area;
        let mut seen = vec![false; patches.len()];
        let mut covered = 0.0;
        let mut chosen: Vec<usize> = Vec::new();
        while covered < s.target_coverage * total - 1e-9 {
            let gain = |v: &View| {
                v.sees
                    .iter()
                    .filter(|x| !seen[**x as usize])
                    .map(|x| area(*x))
                    .sum::<f64>()
            };
            let best = views
                .iter()
                .enumerate()
                .map(|(i, v)| (i, gain(v)))
                .fold((0, 0.0), |a, b| if b.1 > a.1 + 1e-12 { b } else { a });
            if best.1 <= 0.0 {
                break;
            }
            covered += best.1;
            for x in &views[best.0].sees {
                seen[*x as usize] = true;
            }
            chosen.push(best.0);
            if chosen.len() > input.max_waypoints {
                return Err(format!(
                    "viewpoint_3d needs more than max_waypoints {}",
                    input.max_waypoints
                ));
            }
        }
        if chosen.is_empty() {
            return Err("no viewpoint sees the mesh; check standoff_m and the face winding".into());
        }

        order(&mut chosen, &views);

        // legs, home included
        let (mut lo, mut hi) = ([f64::MAX; 3], [f64::MIN; 3]);
        for v in &mesh.vertices {
            for k in 0..3 {
                lo[k] = lo[k].min(v[k]);
                hi[k] = hi[k].max(v[k]);
            }
        }
        let top = hi[2] + clearance + 0.5;
        let out = [
            (lo[0] + hi[0]) / 2.0,
            (lo[1] + hi[1]) / 2.0,
            (hi[0] - lo[0]).hypot(hi[1] - lo[1]) / 2.0 + clearance + 1.0,
        ];
        // (point, view it photographs)
        let mut path: Vec<(P, Option<usize>)> = Vec::new();
        let mut from = [0.0; 3];
        for &i in &chosen {
            let to = views[i].at;
            path.extend(
                detour(&solid, from, to, top, out, clearance)
                    .into_iter()
                    .map(|p| (p, None)),
            );
            path.push((to, Some(i)));
            from = to;
        }
        path.extend(
            detour(&solid, from, [0.0; 3], top, out, clearance)
                .into_iter()
                .map(|p| (p, None)),
        );
        if path.len() > input.max_waypoints {
            return Err(format!(
                "viewpoint_3d needs {} waypoints, over max_waypoints {}",
                path.len(),
                input.max_waypoints
            ));
        }

        let enu = Enu::new(input.home);
        let home_ground = input.terrain.elevation(input.home);
        let waypoints: Vec<EngineWaypoint> = path
            .iter()
            .enumerate()
            .map(|(n, (p, view))| {
                let ll = enu.to_ll([p[0], p[1]]);
                let amsl = home_ground + p[2];
                let look = view.map(|i| views[i].look);
                EngineWaypoint {
                    id: format!("wp{}", n + 1),
                    lat: ll.lat,
                    lon: ll.lon,
                    alt_amsl_m: amsl,
                    alt_agl_m: amsl - input.terrain.elevation(ll),
                    alt_rel_home_m: p[2],
                    action: if look.is_some() {
                        Action::Photo
                    } else {
                        Action::None
                    },
                    gimbal: look.map(|l| {
                        s.gimbal.unwrap_or(Gimbal {
                            pitch_deg: l[2].clamp(-1.0, 1.0).asin().to_degrees().clamp(-90.0, 30.0),
                            mode: GimbalMode::Fixed,
                        })
                    }),
                    hold_s: None,
                    yaw_deg: look
                        .filter(|l| l[0].hypot(l[1]) > 1e-6)
                        .map(|l| route::compass([l[0], l[1]])),
                }
            })
            .collect();

        let coverage = 100.0 * covered / total;
        let mut warnings = route::ignored(s.trigger, s.modifiers);
        warnings.push(
            "altitude is not used by viewpoint_3d; coverage is computed from patch centres, not measured"
                .into(),
        );
        if covered < s.target_coverage * total - 1e-9 {
            warnings.push(format!(
                "coverage {coverage:.1} % is below the target {:.0} %; faces out of view stay uncovered",
                100.0 * s.target_coverage
            ));
        }
        let mut result = crate::patterns::area_survey::mission(
            "viewpoint_3d",
            waypoints,
            [
                ("coverage_pct", coverage),
                ("faces", areas.len() as f64),
                ("viewpoints", chosen.len() as f64),
                ("standoff_m", s.standoff_m),
            ],
            warnings,
        );
        let mut shot = vec![0.0; areas.len()];
        for (patch, _) in patches.iter().zip(&seen).filter(|(_, s)| **s) {
            shot[patch.face] += patch.area;
        }
        for (i, (shot, area)) in shot.iter().zip(&areas).enumerate() {
            let pct = if *area > 0.0 {
                (100.0 * shot / area).min(100.0)
            } else {
                0.0
            };
            result.meta.insert(format!("face_{i}_pct"), pct);
        }
        Ok(result)
    }

    /// Nearest neighbour from home, then 2-opt on the tour that ends at home.
    fn order(chosen: &mut [usize], views: &[View]) {
        let mut from = [0.0; 3];
        for i in 0..chosen.len() {
            let near = (i..chosen.len())
                .min_by(|a, b| {
                    dist(from, views[chosen[*a]].at).total_cmp(&dist(from, views[chosen[*b]].at))
                })
                .unwrap_or(i);
            chosen.swap(i, near);
            from = views[chosen[i]].at;
        }
        let n = chosen.len();
        let at = |c: &[usize], i: usize| {
            if i == 0 || i > n {
                [0.0; 3]
            } else {
                views[c[i - 1]].at
            }
        };
        // ponytail: straight-line lengths; detours are added afterwards
        for _ in 0..20 {
            let mut better = false;
            for i in 1..n {
                for j in i + 1..=n {
                    let (a, b, c, d) = (
                        at(chosen, i - 1),
                        at(chosen, i),
                        at(chosen, j),
                        at(chosen, j + 1),
                    );
                    if dist(a, c) + dist(b, d) < dist(a, b) + dist(c, d) - 1e-9 {
                        chosen[i - 1..j].reverse();
                        better = true;
                    }
                }
            }
            if !better {
                break;
            }
        }
    }
}
