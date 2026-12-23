//! Default contingency envelope (WAVE-14 T14.3, PLAN-12 §4).

use droneos_engine::api::compile_json;
use droneos_engine::envelope::{Contingency, Envelope};
use droneos_engine::envelope_compile::battery_floor_wh;
use droneos_engine::geo::{Enu, LatLon};
use droneos_engine::mission_v2::CompiledMission;
use droneos_engine::patterns::Battery;
use serde_json::{Value, json};

const HOME: LatLon = LatLon::new(47.397742, 8.545594);
const FIXTURE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../fixtures/envelope/orbit.json"
);

fn ll(east: f64, north: f64) -> Value {
    serde_json::to_value(Enu::new(HOME).to_ll([east, north])).unwrap()
}

fn square(half: f64) -> Value {
    json!([
        ll(-half, -half),
        ll(half, -half),
        ll(half, half),
        ll(-half, half)
    ])
}

fn site() -> Value {
    json!({
        "geofence": square(500.0),
        "no_fly": [{ "id": "z1", "name": "shed", "ring": [ll(200.0, 200.0), ll(220.0, 200.0), ll(220.0, 220.0)] }],
        "agl_band_m": [5.0, 120.0],
    })
}

fn input(site: Option<Value>) -> Value {
    let spec: Value =
        serde_json::from_str(include_str!("../../../fixtures/specs/orbit.json")).unwrap();
    let mut v = json!({ "spec": spec, "home": HOME, "terrain": { "kind": "flat", "elev_m": 400 } });
    if let Some(s) = site {
        v["envelope_site"] = s;
    }
    v
}

fn run(v: &Value) -> Result<CompiledMission, String> {
    compile_json(&v.to_string()).map(|s| serde_json::from_str(&s).unwrap())
}

fn envelope(v: &Value) -> Envelope {
    run(v).unwrap().envelope.expect("envelope")
}

const BATTERY: Battery = Battery {
    battery_wh: 100.0,
    cruise_power_w: 360.0,
    reserve_pct: 25.0,
};

#[test]
fn no_site_means_no_envelope() {
    assert!(run(&input(None)).unwrap().envelope.is_none());
}

#[test]
fn defaults_come_from_the_site_and_the_route() {
    let s = site();
    let out = run(&input(Some(s.clone()))).unwrap();
    let e = out.envelope.clone().unwrap();
    assert_eq!(serde_json::to_value(&e.hard_fence).unwrap(), s["geofence"]);
    assert_eq!(serde_json::to_value(&e.no_fly).unwrap(), s["no_fly"]);
    assert_eq!(e.agl_band_m, [5.0, 120.0]);
    assert_eq!((e.t_link_max_s, e.sigma_max_m), (60.0, 10.0));
    assert_eq!(e.battery_floor.margin_pct, 20.0);
    assert_eq!(e.landing_sites, [HOME]);
    assert_eq!(e.allowed.len(), 7);
    assert_eq!(e.allowed[0], Contingency::Continue);
    let ids: Vec<_> = out.pattern_waypoints().iter().map(|w| &w.id).collect();
    assert_eq!(e.objective_priority.iter().collect::<Vec<_>>(), ids);
}

#[test]
fn margin_and_landing_sites_come_from_the_caller() {
    let mut v = input(Some(site()));
    v["limits"] =
        json!({ "battery": { "battery_wh": 100, "cruise_power_w": 360, "reserve_pct": 30 } });
    // outside the fence and inside the no-fly zone are not approved
    v["envelope_site"]["landing_sites"] = json!([ll(100.0, 0.0), ll(900.0, 0.0), ll(215.0, 205.0)]);
    let e = envelope(&v);
    assert_eq!(e.battery_floor.margin_pct, 30.0);
    assert_eq!(
        serde_json::to_value(&e.landing_sites).unwrap(),
        json!([ll(100.0, 0.0)])
    );
}

#[test]
fn a_bad_site_is_refused() {
    let mut s = site();
    s["agl_band_m"] = json!([50.0, 50.0]);
    assert!(run(&input(Some(s))).unwrap_err().contains("agl_band_m"));
    let mut s = site();
    s["surprise"] = true.into();
    assert!(run(&input(Some(s))).unwrap_err().contains("surprise"));
}

#[test]
fn floor_rises_with_distance_from_home() {
    let e = envelope(&input(Some(site())));
    let at = |m: f64| {
        battery_floor_wh(
            &e,
            HOME,
            Enu::new(HOME).to_ll([m, 0.0]),
            30.0,
            &BATTERY,
            5.0,
        )
    };
    assert!(at(0.0) < at(100.0) && at(100.0) < at(400.0));
    // the validator's model: 500 m at 5 m/s + 2 x 30 m at 2.5 m/s = 124 s at 360 W,
    // on top of 20 % of 100 Wh
    assert!((at(500.0) - (20.0 + 12.4)).abs() < 0.05, "{}", at(500.0));
}

#[test]
fn a_nearer_landing_site_lowers_the_floor() {
    let mut s = site();
    s["landing_sites"] = json!([ll(400.0, 0.0)]);
    let e = envelope(&input(Some(s)));
    let from = Enu::new(HOME).to_ll([390.0, 0.0]);
    let here = battery_floor_wh(&e, HOME, from, 30.0, &BATTERY, 5.0);
    let home_only = envelope(&input(Some(site())));
    assert!(here < battery_floor_wh(&home_only, HOME, from, 30.0, &BATTERY, 5.0));
}

/// The committed fixture is what zod parses (src/lib/engine/envelope.test.ts).
/// Rewrite it with `UPDATE_FIXTURES=1 cargo test --test envelope`.
#[test]
fn fixture_is_current_and_round_trips() {
    let e = envelope(&input(Some(site())));
    let json = format!("{}\n", serde_json::to_string(&e).unwrap());
    if std::env::var_os("UPDATE_FIXTURES").is_some() {
        std::fs::write(FIXTURE, &json).unwrap();
    }
    let committed = std::fs::read_to_string(FIXTURE).expect("committed fixture");
    assert_eq!(committed, json);
    assert_eq!(serde_json::from_str::<Envelope>(&committed).unwrap(), e);
}
