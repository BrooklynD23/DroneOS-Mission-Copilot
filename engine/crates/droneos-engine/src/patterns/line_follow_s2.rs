//! S2 step of `line_follow`: where the track passes a site building, climb in
//! place, cross level above it, and come back down. Canopy (`surface.json`) and
//! the legs from and to home are not avoided; `pipeline` warns about those.
//!
//! The track is read every `SAMPLE_M`. A stretch starts and ends on samples at
//! least `clearance + MARGIN_M` from every footprint, so the vertical climbs are
//! clear, and `MARGIN_M` exceeds what can hide between two samples.

use crate::geo::{Enu, LatLon, haversine_m};
use crate::mission_v2::{CompiledMission, EngineWaypoint};
use crate::obstacles::footprint_distance;
use crate::patterns::CompileInput;

const SAMPLE_M: f64 = 0.5;
const MARGIN_M: f64 = 0.5;

struct Sample {
    s: f64,
    /// Waypoint leg it lies on, and how far along.
    leg: usize,
    t: f64,
    /// Altitude AMSL needed here, if a building is near and the track is low.
    need: Option<f64>,
}

pub(crate) fn raise(
    route: &mut CompiledMission,
    input: &CompileInput,
    clearance: f64,
) -> Result<(), String> {
    let w = &route.waypoints;
    if input.buildings.is_empty() || w.len() < 2 {
        return Ok(());
    }
    let enu = Enu::new(input.home);
    let prisms: Vec<(Vec<[f64; 2]>, f64)> = input
        .buildings
        .iter()
        .map(|b| {
            let ring = b.footprint.iter().map(|p| enu.to_xy(*p)).collect();
            (ring, b.base_m + b.height_m)
        })
        .collect();
    let ll = |w: &EngineWaypoint| LatLon::new(w.lat, w.lon);
    let at = |leg: usize, t: f64| {
        let (a, b) = (ll(&w[leg]), ll(&w[leg + 1]));
        LatLon::new(a.lat + (b.lat - a.lat) * t, a.lon + (b.lon - a.lon) * t)
    };
    let z =
        |leg: usize, t: f64| w[leg].alt_amsl_m + (w[leg + 1].alt_amsl_m - w[leg].alt_amsl_m) * t;

    let mut samples = Vec::new();
    let mut s = 0.0;
    for leg in 0..w.len() - 1 {
        let len = haversine_m(ll(&w[leg]), ll(&w[leg + 1]));
        let n = (len / SAMPLE_M).ceil().max(1.0) as usize;
        if samples.len() + n > 200_000 {
            return Err("line is too long to check against buildings; split it".into());
        }
        // the last sample of a leg is the first of the next, except at the end
        let end = if leg == w.len() - 2 { n + 1 } else { n };
        for i in 0..end {
            let t = i as f64 / n as f64;
            let p = enu.to_xy(at(leg, t));
            let top = prisms
                .iter()
                .filter(|(ring, _)| footprint_distance(p, ring) < clearance + MARGIN_M)
                .map(|(_, top)| top + clearance + MARGIN_M)
                .fold(f64::MIN, f64::max);
            samples.push(Sample {
                s: s + len * t,
                leg,
                t,
                need: (top > f64::MIN).then_some(top),
            });
        }
        s += len;
    }

    // stretches of samples, widened by one clear sample each side and merged
    let mut spans: Vec<(usize, usize)> = Vec::new();
    for (i, x) in samples.iter().enumerate() {
        if x.need.is_none_or(|need| z(x.leg, x.t) >= need) {
            continue;
        }
        // extend over every near sample: the climb must be clear of them all
        let mut a = i;
        while a > 0 && samples[a].need.is_some() {
            a -= 1;
        }
        let mut b = i;
        while b + 1 < samples.len() && samples[b].need.is_some() {
            b += 1;
        }
        match spans.last_mut() {
            Some(last) if a <= last.1 => last.1 = last.1.max(b),
            _ => spans.push((a, b)),
        }
    }
    if spans.is_empty() {
        return Ok(());
    }

    let home_ground = input.terrain.elevation(input.home);
    let point = |leg: usize, t: f64, amsl: f64| {
        let p = at(leg, t);
        let mut out = w[leg].clone();
        (out.lat, out.lon, out.alt_amsl_m) = (p.lat, p.lon, amsl);
        out.alt_agl_m = amsl - input.terrain.elevation(p);
        out.alt_rel_home_m = amsl - home_ground;
        out
    };
    // distance along the track of each original waypoint
    let along: Vec<f64> = std::iter::once(0.0)
        .chain(w.windows(2).scan(0.0, |s, p| {
            *s += haversine_m(ll(&p[0]), ll(&p[1]));
            Some(*s)
        }))
        .collect();

    let mut out: Vec<EngineWaypoint> = Vec::new();
    let mut next = 0; // first original waypoint not yet copied
    let mut highest = f64::MIN;
    for &(a, b) in &spans {
        let (first, last) = (&samples[a], &samples[b]);
        let inner: Vec<usize> = (next..w.len())
            .filter(|&k| along[k] > first.s && along[k] < last.s)
            .collect();
        // level over the whole stretch, and never below the followed height
        let level = samples[a..=b]
            .iter()
            .map(|x| x.need.unwrap_or(f64::MIN).max(z(x.leg, x.t)))
            .fold(f64::MIN, f64::max);
        highest = highest.max(level - home_ground);
        while next < w.len() && along[next] < first.s {
            out.push(w[next].clone());
            next += 1;
        }
        // climb and descend in place (not needed at the very ends of the line,
        // if they are under a building)
        if first.need.is_none() {
            out.push(point(first.leg, first.t, z(first.leg, first.t)));
        }
        out.push(point(first.leg, first.t, level));
        for &k in &inner {
            let leg = k.min(w.len() - 2);
            let t = if k == leg { 0.0 } else { 1.0 };
            out.push(point(leg, t, level));
            next = k + 1;
        }
        out.push(point(last.leg, last.t, level));
        if last.need.is_none() {
            out.push(point(last.leg, last.t, z(last.leg, last.t)));
        }
        while next < w.len() && along[next] <= last.s {
            next += 1;
        }
    }
    out.extend_from_slice(&w[next..]);
    out.dedup_by(|b, a| {
        (a.lat - b.lat).abs() < 1e-9
            && (a.lon - b.lon).abs() < 1e-9
            && (a.alt_amsl_m - b.alt_amsl_m).abs() < 1e-6
    });
    if out.len() > input.max_waypoints {
        return Err(format!(
            "line_follow needs {} waypoints to climb over buildings, over max_waypoints {}",
            out.len(),
            input.max_waypoints
        ));
    }
    for (i, p) in out.iter_mut().enumerate() {
        p.id = format!("wp{}", i + 1);
    }
    route.warnings.push(format!(
        "raised to up to {highest:.1} m above home over buildings ({} stretches)",
        spans.len()
    ));
    route
        .meta
        .insert("raised_sections".into(), spans.len() as f64);
    route.waypoints = out;
    Ok(())
}
