//! What happens to every compiled route: split into flights, then transit
//! altitude per flight. A route that needs neither comes out unchanged. Last,
//! the validator reads each flight and whatever it flags becomes a warning.

use crate::geo::LatLon;
use crate::mission_v2::{Breach, CompiledMission, Flight, to_validator_mission};
use crate::modifiers::split::{Split, SplitContext, split_by_battery};
use crate::patterns::{CompileInput, DEFAULT_MIN_CLEARANCE_M, Limits};
use crate::transit::{TransitContext, add_transit};
use crate::validate::{AglLimits, Constraints, Site, validate};
use crate::validate_ext::{ObstacleCode, legs};
use std::collections::BTreeMap;

const DEFAULT_MAX_AGL_M: f64 = 120.0;

pub(crate) fn finish(
    input: &CompileInput,
    route: CompiledMission,
) -> Result<CompiledMission, String> {
    // `api::compile` has checked the terrain and the site data
    let clearance = input.min_clearance_m.unwrap_or(DEFAULT_MIN_CLEARANCE_M);
    let limits = input.limits.unwrap_or_default();
    limits.check()?;
    let ctx = transit_context(input, limits, &route);
    let n = route.waypoints.len();

    let split = match input.spec.modifiers().and_then(|m| m.split_by_battery) {
        Some(true) => match limits.battery {
            Some(battery) => split_by_battery(
                &route.waypoints,
                &SplitContext {
                    transit: ctx,
                    battery,
                    speed_mps: input.spec.speed_mps(),
                    max_waypoints: input.max_waypoints,
                },
            )?,
            None => Split {
                flights: std::iter::once(0..n).collect(),
                warnings: vec![
                    "modifiers.split_by_battery needs limits.battery; route not split".into(),
                ],
            },
        },
        _ => Split {
            flights: std::iter::once(0..n).collect(),
            warnings: vec![],
        },
    };
    let mut route = assemble(route, split, &ctx, input.max_waypoints)?;
    let (warnings, breaches) = violations(&route, input, &ctx, &limits, clearance);
    route.warnings.extend(warnings);
    route.breaches = breaches;
    Ok(route)
}

/// One warning per violation code over all flights, against the site's limits
/// (the transit defaults where it gave none). Routes are not changed.
/// Also every breach of the drawn structure or the mesh, which the caller's
/// validator has no data to find itself.
fn violations(
    route: &CompiledMission,
    input: &CompileInput,
    ctx: &TransitContext,
    limits: &Limits,
    clearance: f64,
) -> (Vec<String>, Vec<Breach>) {
    let speed_mps = input.spec.speed_mps();
    let mut site = open_site(ctx.home);
    let c = &mut site.constraints;
    c.ceiling_m = limits.ceiling_m.unwrap_or(c.ceiling_m);
    c.max_leg_m = limits.max_leg_m.unwrap_or(c.max_leg_m);
    if let Some(b) = limits.battery {
        c.battery_wh = b.battery_wh;
        c.cruise_power_w = b.cruise_power_w;
        c.reserve_pct = b.reserve_pct;
    }
    // code -> (how often, the first one)
    let mut found = BTreeMap::new();
    let flights = route.flight_slices();
    let drawn = input.spec.drawn_structure(&input.terrain, &input.buildings);
    let drawn_id = drawn.as_ref().map(|b| b.id.clone());
    let buildings: Vec<_> = input.buildings.iter().cloned().chain(drawn).collect();
    let mut breaches = Vec::new();
    for (i, flight) in flights.iter().enumerate() {
        let mission = to_validator_mission(flight, speed_mps);
        let mut breach = |code: ObstacleCode, detail: String| {
            let detail = match flights.len() {
                1 => detail,
                _ => format!("flight {}: {detail}", i + 1),
            };
            breaches.push(Breach { code, detail });
        };
        let mut add = |code: &'static str, detail: String| {
            let first = || match flights.len() {
                1 => detail,
                _ => format!("flight {}: {detail}", i + 1),
            };
            found.entry(code).or_insert_with(|| (0, first())).0 += 1;
        };
        for v in validate(&mission, &site, Some((ctx.terrain, ctx.agl))).violations {
            add(v.code.name(), v.detail);
        }
        #[cfg(feature = "mesh")]
        if let (crate::patterns::MissionSpec::Viewpoint3d(_), Some(mesh)) =
            (&input.spec, &input.mesh)
        {
            for detail in mesh.breaches(&mission, ctx.home, clearance) {
                breach(ObstacleCode::ObstacleClearance, detail.clone());
                add("mesh_clearance", detail);
            }
        }
        if buildings.is_empty() && input.surface.is_none() {
            continue;
        }
        // ponytail: the building index is rebuilt per flight
        for v in legs(
            &mission,
            ctx.home,
            ctx.terrain,
            &buildings,
            input.surface.as_ref(),
            clearance,
        ) {
            if drawn_id.is_some() && v.building_id == drawn_id {
                breach(v.code, v.detail.clone());
            }
            add(v.code.name(), v.detail);
        }
    }
    let warnings = found
        .into_iter()
        .map(|(code, (n, first))| format!("route breaks {code} ({n}x), first: {first}"))
        .collect();
    (warnings, breaches)
}

/// A site that nothing breaks: callers set the limits they want checked.
pub(crate) fn open_site(home: LatLon) -> Site {
    let corner = LatLon::new;
    Site {
        home,
        constraints: Constraints {
            // the whole world, so no waypoint produces a geofence violation
            geofence: vec![
                corner(-90.0, -180.0),
                corner(-90.0, 180.0),
                corner(90.0, 180.0),
                corner(90.0, -180.0),
            ],
            no_fly: vec![],
            ceiling_m: f64::MAX,
            min_alt_m: f64::MIN,
            max_waypoints: usize::MAX,
            max_leg_m: f64::MAX,
            battery_wh: f64::MAX,
            cruise_power_w: 0.0,
            reserve_pct: 0.0,
        },
    }
}

/// Transit per flight, then one numbered waypoint list.
fn assemble(
    mut route: CompiledMission,
    split: Split,
    ctx: &TransitContext,
    max_waypoints: usize,
) -> Result<CompiledMission, String> {
    let n = route.waypoints.len();
    route.warnings.extend(split.warnings);

    let mut waypoints = Vec::with_capacity(n);
    let mut flights = Vec::with_capacity(split.flights.len());
    for range in split.flights {
        let resume_index = range.start;
        let part = route
            .waypoints
            .get(range)
            .ok_or("split_by_battery returned a range outside the route")?;
        let t = add_transit(part, ctx);
        route.warnings.extend(t.warnings);
        flights.push(Flight {
            first: waypoints.len(),
            count: t.waypoints.len(),
            transit_out: t.out,
            transit_back: t.back,
            resume_index,
        });
        waypoints.extend(t.waypoints);
    }

    let transit: usize = flights.iter().map(|f| f.transit_out + f.transit_back).sum();
    if transit == 0 && flights.len() == 1 {
        return Ok(route);
    }
    if waypoints.len() > max_waypoints {
        return Err(format!(
            "route needs {} waypoints ({transit} of them transit), over max_waypoints {}",
            waypoints.len(),
            max_waypoints
        ));
    }
    for (i, w) in waypoints.iter_mut().enumerate() {
        w.id = format!("wp{}", i + 1);
    }
    route.waypoints = waypoints;
    if transit > 0 {
        route.meta.insert("transit".into(), 1.0);
    }
    match flights.as_slice() {
        [only] => {
            route
                .meta
                .insert("transit_out".into(), only.transit_out as f64);
            route
                .meta
                .insert("transit_back".into(), only.transit_back as f64);
        }
        _ => route.flights = Some(flights),
    }
    Ok(route)
}

/// Fill the limits the caller did not give.
fn transit_context<'a>(
    input: &'a CompileInput,
    limits: Limits,
    route: &CompiledMission,
) -> TransitContext<'a> {
    let lowest = route
        .waypoints
        .iter()
        .map(|w| w.alt_agl_m)
        .fold(f64::MAX, f64::min);
    TransitContext {
        home: input.home,
        terrain: &input.terrain,
        agl: AglLimits {
            // ponytail: without site limits, "too low" means 20 % under the
            // pattern's lowest point; callers with a site pass `limits`.
            min_agl_m: limits.min_agl_m.unwrap_or((0.8 * lowest).max(0.0)),
            max_agl_m: limits.max_agl_m.unwrap_or(DEFAULT_MAX_AGL_M),
        },
        ceiling_m: limits.ceiling_m,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geo::Enu;
    use crate::mission_v2::{Action, EngineWaypoint};
    use crate::terrain::Terrain;

    const HOME: LatLon = LatLon::new(47.397742, 8.545594);

    /// Two flights over flat ground, far enough (> 600 m at 30 m) to need transit.
    fn two_flights(max_waypoints: usize) -> Result<CompiledMission, String> {
        let enu = Enu::new(HOME);
        let waypoints = (0..4)
            .map(|i| {
                let p = enu.to_ll([1000.0 + 100.0 * f64::from(i), 0.0]);
                EngineWaypoint {
                    id: format!("wp{}", i + 1),
                    lat: p.lat,
                    lon: p.lon,
                    alt_amsl_m: 30.0,
                    alt_agl_m: 30.0,
                    alt_rel_home_m: 30.0,
                    action: Action::Photo,
                    gimbal: None,
                    hold_s: None,
                    yaw_deg: None,
                }
            })
            .collect();
        let route = CompiledMission {
            pattern: "area_survey".into(),
            waypoints,
            meta: Default::default(),
            warnings: vec![],
            breaches: vec![],
            envelope: None,
            flights: None,
        };
        let terrain = Terrain::Flat { elev_m: 0.0 };
        let ctx = TransitContext {
            home: HOME,
            terrain: &terrain,
            agl: AglLimits {
                min_agl_m: 24.0,
                max_agl_m: 120.0,
            },
            ceiling_m: None,
        };
        // the second flight resumes at the last point of the first
        let split = Split {
            flights: vec![0..2, 1..4],
            warnings: vec![],
        };
        assemble(route, split, &ctx, max_waypoints)
    }

    #[test]
    fn each_flight_gets_its_own_transit_and_ids_run_on() {
        let c = two_flights(999).unwrap();
        let flights = c.flights.as_ref().unwrap();
        let summary: Vec<_> = flights
            .iter()
            .map(|f| {
                (
                    f.first,
                    f.count,
                    f.transit_out,
                    f.transit_back,
                    f.resume_index,
                )
            })
            .collect();
        assert_eq!(summary, [(0, 4, 1, 1, 0), (4, 5, 1, 1, 1)]);
        assert_eq!(c.meta["transit"], 1.0);
        assert!(!c.meta.contains_key("transit_out"));
        assert_eq!(c.flight_slices().len(), 2);
        assert_eq!(c.pattern_waypoints().len(), 5);
        let ids: Vec<_> = c.waypoints.iter().map(|w| w.id.as_str()).collect();
        assert_eq!(ids.join(","), "wp1,wp2,wp3,wp4,wp5,wp6,wp7,wp8,wp9");
    }

    #[test]
    fn the_cap_covers_all_flights_together() {
        assert!(two_flights(8).unwrap_err().contains("max_waypoints"));
    }
}
