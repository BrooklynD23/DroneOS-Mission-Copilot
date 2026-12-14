//! Rust validator vs TS validator on all 100 fixtures (exported by
//! `pnpm exec tsx scripts/export-validator-cases.ts`). Same violations in the
//! same order with the same text, and the same stats.

use droneos_engine::validate::{Mission, Site, validate};
use serde::Deserialize;
use serde_json::Value;

#[derive(Deserialize)]
struct Case {
    name: String,
    scenario: Site,
    mission: Mission,
    codes: Vec<String>,
    expected: Value,
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-6 * (1.0 + a.abs().max(b.abs()))
}

#[test]
fn rust_matches_ts_on_all_fixtures() {
    let raw = include_str!("../../../fixtures/validator-cases.json");
    let cases: Vec<Case> = serde_json::from_str(raw).expect("fixture parses");
    assert_eq!(cases.len(), 100);
    let mut failures = Vec::new();
    for c in &cases {
        let got = serde_json::to_value(validate(&c.mission, &c.scenario, None)).unwrap();
        let (gv, ev) = (&got["violations"], &c.expected["violations"]);
        let codes: Vec<&str> = gv
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v["code"].as_str().unwrap())
            .collect();
        let mut want = c.codes.clone();
        want.sort();
        let mut have: Vec<String> = codes.iter().map(|s| s.to_string()).collect();
        have.sort();
        have.dedup();
        want.dedup();
        if have != want {
            failures.push(format!("{}: codes {have:?} != fixture {want:?}", c.name));
            continue;
        }
        let (ga, ea) = (gv.as_array().unwrap(), ev.as_array().unwrap());
        if ga.len() != ea.len() {
            failures.push(format!(
                "{}: {} violations vs TS {}",
                c.name,
                ga.len(),
                ea.len()
            ));
            continue;
        }
        for (g, e) in ga.iter().zip(ea) {
            for k in ["code", "waypoint_id", "leg", "zone_id", "detail"] {
                if g.get(k) != e.get(k) {
                    failures.push(format!(
                        "{}: {k} {:?} vs TS {:?}",
                        c.name,
                        g.get(k),
                        e.get(k)
                    ));
                }
            }
            for k in ["measured", "limit"] {
                match (
                    g.get(k).and_then(Value::as_f64),
                    e.get(k).and_then(Value::as_f64),
                ) {
                    (Some(a), Some(b)) if close(a, b) => {}
                    (None, None) => {}
                    (a, b) => failures.push(format!("{}: {k} {a:?} vs TS {b:?}", c.name)),
                }
            }
        }
        for k in ["route_m", "flight_s", "energy_wh", "reserve_left_pct"] {
            let (a, b) = (
                got["stats"][k].as_f64().unwrap(),
                c.expected["stats"][k].as_f64().unwrap(),
            );
            if !close(a, b) {
                failures.push(format!("{}: stats.{k} {a} vs TS {b}", c.name));
            }
        }
    }
    assert!(
        failures.is_empty(),
        "{} mismatches:\n{}",
        failures.len(),
        failures.join("\n")
    );
}
