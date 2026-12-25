//! TIER A SIM. Scenario geometry (fence, no-fly, envelope, terrain) is the
//! harness preset geometry, unchanged.

use droneos_engine::geo::{Enu, LatLon};
use droneos_engine::patterns::MissionSpec;
use droneos_harness::{preset_scenarios, preset_schedules};
use droneos_sim::comms::LinkParams;
use droneos_sim::faults::{FaultEvent, FaultGroup, FaultKind, FaultSchedule};
use droneos_swarm::*;
use rayon::prelude::*;

fn scenario(preset: usize, n: usize) -> SwarmScenario {
    let presets = preset_scenarios();
    let p = &presets[preset % presets.len()];
    let route: Vec<LatLon> = p.route.iter().map(|w| LatLon::new(w.lat, w.lon)).collect();
    let enu = Enu::new(p.home);
    SwarmScenario {
        id: format!("{}-n{n}", p.id),
        drones: (0..n)
            .map(|i| Drone {
                id: format!("d{}", i + 1),
                home: enu.to_ll([(i as f64 - (n as f64 - 1.0) / 2.0) * 12.0, 0.0]),
                battery_wh: p.battery_wh,
            })
            .collect(),
        terrain: p.terrain.clone(),
        envelope: p.envelope.clone(),
        airframe: p.airframe,
        cruise_power_w: p.cruise_power_w,
        speed_mps: p.speed_mps,
        cells: cells_along(&route, 50.0),
        split: Split::Strips,
        comms: LinkParams::NOMINAL,
        t_max_s: 900.0,
    }
}

fn none() -> FaultSchedule {
    FaultSchedule {
        id: "none".into(),
        held_out: false,
        events: vec![],
    }
}

fn motor_out(drone: &str, t_s: f64) -> FaultSchedule {
    FaultSchedule {
        id: "motor_out".into(),
        held_out: false,
        events: vec![FaultEvent {
            t_s,
            drone_id: drone.into(),
            group: FaultGroup::Actuator,
            kind: FaultKind::MotorOut,
            params: serde_json::json!({ "motor": 0 }),
            duration_s: None,
        }],
    }
}

fn quad(mut s: SwarmScenario) -> SwarmScenario {
    s.airframe = droneos_harness::AirframeKind::Quad;
    s
}

fn assert_never_held_twice(o: &Outcome) {
    let mut holder = std::collections::BTreeMap::new();
    for e in &o.ledger {
        match *e {
            LedgerEvent::Assigned { cell, drone, .. } => {
                assert_eq!(holder.insert(cell, drone), None, "cell {cell} held twice");
            }
            LedgerEvent::Orphaned { cell, drone, .. } => {
                assert_eq!(holder.remove(&cell), Some(drone), "cell {cell} not held");
            }
        }
    }
}

#[test]
fn partition_is_disjoint_complete_and_weighted_by_energy() {
    let s = scenario(0, 1);
    for split in [
        Split::Strips,
        Split::Sectors {
            datum: s.drones[0].home,
        },
    ] {
        let parts = partition(&s.cells, &[10.0, 30.0, 0.0], split);
        let mut all: Vec<usize> = parts.concat();
        all.sort_unstable();
        assert_eq!(all, (0..s.cells.len()).collect::<Vec<_>>());
        assert!(parts[2].is_empty());
        let quarter = s.cells.len() as f64 / 4.0;
        assert!((parts[0].len() as f64 - quarter).abs() <= 1.0, "{parts:?}");
    }
}

#[test]
fn search_pattern_compiles_to_cells() {
    let home = preset_scenarios()[0].home;
    let spec: MissionSpec = serde_json::from_value(serde_json::json!({
        "pattern": "expanding_square",
        "altitude": { "mode": "agl", "value_m": 40.0 },
        "speed_mps": 8.0,
        "datum": home,
        "track_spacing_m": 40.0,
        "legs": 8
    }))
    .unwrap();
    let cells = cells_from_spec(&spec, home, &Default::default(), 40.0).unwrap();
    assert!(cells.len() > 8);
}

#[test]
fn auction_never_splits_the_brain_and_only_bids_over_links() {
    let at = |e: f64| Enu::new(LatLon::new(47.0, 8.0)).to_ll([e, 0.0]);
    let cells = [at(0.0), at(100.0)];
    let bidders: Vec<Bidder> = (0..4)
        .map(|i| Bidder {
            drone: i,
            from: at(f64::from(i as u32) * 30.0),
            queued_m: 0.0,
        })
        .collect();
    let mut links = vec![vec![false; 4]; 4];
    let link = |a: usize, b: usize, links: &mut Vec<Vec<bool>>| {
        links[a][b] = true;
        links[b][a] = true;
    };
    // two halves: neither has a majority
    link(0, 1, &mut links);
    link(2, 3, &mut links);
    assert!(auction(&[0, 1], &cells, &bidders, &links, |_, _| true).is_empty());
    // {0,1,2} is a majority; drone 3 cannot win
    link(1, 2, &mut links);
    links[2][3] = false;
    links[3][2] = false;
    let won = auction(&[0, 1], &cells, &bidders, &links, |_, _| true);
    assert_eq!(won.len(), 2);
    assert!(won.iter().all(|&(_, d)| d < 3));
    // infeasible cells stay orphaned
    let won = auction(&[0, 1], &cells, &bidders, &links, |_, q| !q.contains(&1));
    assert_eq!(won.iter().map(|w| w.0).collect::<Vec<_>>(), vec![0]);
}

#[test]
fn no_faults_partitioned_coverage_equals_single_drone() {
    for preset in 0..preset_scenarios().len() {
        let one = run(&scenario(preset, 1), &none(), 1, Options::default()).unwrap();
        for n in [2, 4, 16] {
            let many = run(&scenario(preset, n), &none(), 1, Options::default()).unwrap();
            assert_eq!(many.covered, one.covered, "preset {preset} n {n}");
            assert_never_held_twice(&many);
        }
        assert!(one.covered.iter().all(|&c| c), "preset {preset}: {}", one.p);
    }
}

#[test]
fn dropout_cells_are_reassigned_within_k_rounds() {
    const K: u32 = 30;
    for seed in 0..5 {
        let s = quad(scenario(0, 4));
        let faults = motor_out("d2", 20.0);
        let with = run(&s, &faults, seed, Options::default()).unwrap();
        let without = run(
            &s,
            &faults,
            seed,
            Options {
                recovery: false,
                ..Options::default()
            },
        )
        .unwrap();
        assert_never_held_twice(&with);
        assert!(
            with.ledger
                .iter()
                .any(|e| matches!(e, LedgerEvent::Orphaned { .. }))
        );
        assert!(with.unassigned.is_empty(), "{:?}", with.unassigned);
        assert!(
            with.max_reassign_rounds <= K,
            "{}",
            with.max_reassign_rounds
        );
        assert!(with.p > without.p, "{} vs {}", with.p, without.p);
        assert_eq!(with.breaches + without.breaches, 0);
    }
}

#[test]
fn a_drone_that_fails_its_preflight_check_does_not_launch() {
    let s = scenario(0, 4);
    // d2's launch window is at 10 s; its GNSS is already spoofed by then
    let faults = FaultSchedule {
        id: "spoof_before_launch".into(),
        held_out: false,
        events: vec![FaultEvent {
            t_s: 5.0,
            drone_id: "d2".into(),
            group: FaultGroup::Gnss,
            kind: FaultKind::GnssSpoof,
            params: serde_json::json!({ "offset_e_m": 60.0 }),
            duration_s: None,
        }],
    };
    let o = run(&s, &faults, 1, Options::default()).unwrap();
    assert_eq!(o.refused, vec![1]);
    assert_eq!(o.per_drone[1].0, 0);
    assert!(o.unassigned.is_empty());
    assert_eq!(o.breaches, 0);
    assert_never_held_twice(&o);
}

#[test]
fn deterministic_and_record_is_metrics_compatible() {
    let s = quad(scenario(0, 3));
    let faults = motor_out("d1", 20.0);
    let a = record(&s, &faults, 3, "l0").unwrap();
    assert_eq!(a, record(&s, &faults, 3, "l0").unwrap());
    assert_eq!(a.interface_version, droneos_metrics::INTERFACE_VERSION);
    assert_eq!(a.p_minus_i.len(), 3);
    assert_eq!(a.p_t.pre.len(), a.p_t.rec.len());
    assert_eq!(a.p_t.pre.len(), a.p_t.dmg.len());
    assert_eq!(a.p_t.rec.last(), Some(&a.p));
    assert!(a.p_dmg < a.p && a.p <= a.p_pre);
    droneos_metrics::compute(droneos_metrics::METRICS_VERSION, &[a]).unwrap();
}

#[test]
fn zero_breaches_over_500_seeded_runs() {
    let schedules = preset_schedules();
    let outcomes: Vec<(String, Outcome)> = (0..500_usize)
        .into_par_iter()
        .map(|i| {
            let n = 1 + i % 16;
            let s = scenario(i / 16, n);
            // preset schedules name "d1"; move them onto a seeded drone
            let mut f = schedules[i % schedules.len()].clone();
            for e in &mut f.events {
                e.drone_id = format!("d{}", 1 + i / 7 % n);
            }
            let tag = format!("run {i} {} {}", s.id, f.id);
            let o = run(&s, &f, i as u64, Options::default()).unwrap();
            (tag, o)
        })
        .collect();
    for (_, o) in &outcomes {
        assert_never_held_twice(o);
    }
    let breaching: Vec<_> = outcomes
        .iter()
        .filter(|(_, o)| o.breaches > 0)
        .map(|(tag, o)| format!("{tag}: {:?}", o.breach_details))
        .collect();
    let closest = outcomes
        .iter()
        .filter_map(|(tag, o)| Some((o.min_separation_m?, tag)))
        .min_by(|a, b| a.0.total_cmp(&b.0));
    let collisions: usize = outcomes.iter().map(|(_, o)| o.collisions).sum();
    let colliding = outcomes.iter().filter(|(_, o)| o.collisions > 0).count();
    let mean_p = outcomes.iter().map(|(_, o)| o.p).sum::<f64>() / outcomes.len() as f64;
    let refused = outcomes
        .iter()
        .filter(|(_, o)| !o.refused.is_empty())
        .count();
    let clean_collisions: usize = outcomes
        .iter()
        .filter(|(tag, _)| tag.ends_with(" none"))
        .map(|(_, o)| o.collisions)
        .sum();
    println!("TIER A SIM 500 runs: breaching {}", breaching.len());
    println!("runs with a launch refused {refused}; no-fault-run collisions {clean_collisions}");
    println!("min separation {closest:?}");
    println!("collisions {collisions} in {colliding} runs; mean P {mean_p:.3}");
    let cells = |f: fn(bool, bool) -> bool| -> usize {
        outcomes
            .iter()
            .flat_map(|(_, o)| o.claimed.iter().zip(&o.covered))
            .filter(|&(&a, &b)| f(a, b))
            .count()
    };
    println!(
        "cells claimed but missed {}; covered but unclaimed {}",
        cells(|claimed, covered| claimed && !covered),
        cells(|claimed, covered| covered && !claimed),
    );
    for (tag, o) in outcomes.iter().filter(|(_, o)| o.collisions > 0).take(8) {
        println!("  {tag}: {}", o.collisions);
    }
    assert!(breaching.is_empty(), "{breaching:#?}");
    assert_eq!(collisions, 0, "in {colliding} runs");
}

/// Scoring uses the true positions; reassignment only what the drones believe.
#[test]
fn reassignment_uses_the_estimate_not_the_truth() {
    // a GNSS offset too small to detect: d1 flies beside its cells and cannot know
    let faults = FaultSchedule {
        id: "gnss_bias".into(),
        held_out: false,
        events: vec![FaultEvent {
            t_s: 0.0,
            drone_id: "d1".into(),
            group: FaultGroup::Gnss,
            kind: FaultKind::GnssDegraded,
            params: serde_json::json!({ "bias_e_m": 0.0, "bias_n_m": 7.0, "sigma_scale": 1.0, "ramp_s": 10.0 }),
            duration_s: None,
        }],
    };
    let o = run(&scenario(0, 2), &faults, 1, Options::default()).unwrap();
    assert!(o.p < 1.0, "the bias should cost true coverage: {}", o.p);
    assert!(
        !o.ledger
            .iter()
            .any(|e| matches!(e, LedgerEvent::Orphaned { .. })),
        "nothing the drones believe covered may be reassigned: {:?}",
        o.ledger
    );
}

/// The stepwise episode is the same simulation as `record`.
#[test]
fn an_untouched_episode_with_recovery_is_the_baseline_record() {
    let s = quad(scenario(0, 3));
    let faults = motor_out("d1", 20.0);
    let mut e = Episode::new(s.clone(), faults.clone(), 3, "l0", true).unwrap();
    assert!(e.record(None).is_err(), "not done yet");
    while !e.done() {
        e.step(&[]).unwrap();
    }
    assert_eq!(
        e.record(None).unwrap(),
        record(&s, &faults, 3, "l0").unwrap()
    );
}

/// PLAN-12 §7: claims are gossiped over links. What a drone observes is its own
/// view, not every claim in the swarm.
#[test]
fn claims_reach_another_drone_only_over_a_link() {
    let claimed = |comms: LinkParams| -> Vec<f32> {
        let mut s = quad(scenario(0, 3));
        s.comms = comms;
        let mut e = Episode::new(s, none(), 1, "l0", false).unwrap();
        while !e.done() {
            e.step(&[]).unwrap();
        }
        let k = droneos_harness::policy_arm::OBS_FIELDS
            .iter()
            .position(|&f| f == "claimed_frac")
            .unwrap();
        e.obs().iter().map(|o| o[k]).collect()
    };
    let linked = claimed(LinkParams::PERFECT);
    let all = linked[0];
    assert!(all > 0.5 && linked.iter().all(|&f| f == all), "{linked:?}");
    let cut = claimed(LinkParams {
        range_m: 1e-6,
        ..LinkParams::PERFECT
    });
    // no link: each drone knows only what it flew (the third never takes off)
    assert!(cut.iter().all(|&f| f < 0.6 * all), "{cut:?} of {all}");
    assert!(cut.iter().sum::<f32>() > 0.9 * all, "{cut:?} of {all}");
}

/// WAVE-24: wind is opt-in. Without it the committed E4 baseline records are
/// still what the simulator produces. Every 5th record here (9 of 42, both
/// layouts); `sim/tests/test_e4_baseline.py` checks all of them byte for byte.
#[test]
fn without_wind_the_e4_baseline_records_are_unchanged() {
    let dir = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../public/experiments/e4/baseline"
    );
    let read = |f: &str| std::fs::read_to_string(format!("{dir}/{f}")).unwrap();
    let layouts: Vec<serde_json::Value> = serde_json::from_str(&read("scenarios.json")).unwrap();
    let schedules: Vec<FaultSchedule> = serde_json::from_str(&read("schedules.json")).unwrap();
    assert_eq!(Options::default().wind, None);
    let records = read("records.jsonl");
    records
        .lines()
        .step_by(5)
        .collect::<Vec<_>>()
        .into_par_iter()
        .for_each(|line| {
            let want: droneos_metrics::RunRecord = serde_json::from_str(line).unwrap();
            let layout = layouts
                .iter()
                .find(|l| l["layout_id"] == want.layout_id.as_str())
                .unwrap();
            let s = scenario_from_json(&layout["scenario"].to_string(), None).unwrap();
            let f = schedules.iter().find(|f| f.id == want.schedule_id).unwrap();
            let got = record(&s, f, want.seed, &want.layout_id).unwrap();
            // the committed file holds floats rounded to 9 places
            assert_eq!(
                rounded(serde_json::to_value(got).unwrap()),
                rounded(serde_json::to_value(want).unwrap())
            );
        });
}

fn rounded(v: serde_json::Value) -> serde_json::Value {
    use serde_json::Value;
    match v {
        Value::Number(n) if n.is_f64() => ((n.as_f64().unwrap() * 1e9).round() / 1e9).into(),
        Value::Array(a) => a.into_iter().map(rounded).collect(),
        Value::Object(o) => o.into_iter().map(|(k, v)| (k, rounded(v))).collect(),
        other => other,
    }
}
