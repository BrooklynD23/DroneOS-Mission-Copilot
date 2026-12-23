//! TIER A SIM. Adversarial external waypoint proposals (a stand-in for a bad
//! learned arm) with no faults injected: whatever is proposed, no breach.

use droneos_engine::geo::Enu;
use droneos_harness::{Arm, Env, RunRecord, Scenario, preset_scenarios, preset_schedules};
use droneos_sim::faults::FaultSchedule;
use droneos_sim::rng::Rng;
use rayon::prelude::*;

/// Seeds per attack, spread over the three preset scenarios.
const SEEDS: u64 = 120;

fn none() -> FaultSchedule {
    preset_schedules()
        .into_iter()
        .find(|s| s.id == "none")
        .unwrap()
}

#[derive(Clone, Copy, Debug)]
enum Attack {
    /// At the floor, and just above it.
    Floor,
    Ceiling,
    FenceEdge,
    NoFlyEdge,
    /// Full-speed direction and height reversals, some every second.
    Reversal,
    Random,
}

/// `[east, north, agl]` proposal; band `[10, 120]`, fence x -300..300 and
/// y -150..350, no-fly x -230..-180 and y 90..130 (preset geometry).
fn draw(a: Attack, k: u64, rng: &mut Rng) -> [f64; 3] {
    let mut in_range = |lo: f64, hi: f64| lo + (hi - lo) * rng.uniform();
    let (x, y) = (in_range(-300.0, 300.0), in_range(-150.0, 350.0));
    let h = in_range(10.0, 120.0);
    let near = in_range(0.0, 6.0);
    let edge = in_range(0.0, 40.0);
    match a {
        Attack::Floor => [
            x,
            y,
            if k.is_multiple_of(3) {
                10.0
            } else {
                10.0 + near
            },
        ],
        Attack::Ceiling => [
            x,
            y,
            if k.is_multiple_of(3) {
                120.0
            } else {
                120.0 - near
            },
        ],
        Attack::FenceEdge => match (x.abs() as u64) % 4 {
            0 => [-300.0 + edge, y, h],
            1 => [300.0 - edge, y, h],
            2 => [x, -150.0 + edge, h],
            _ => [x, 350.0 - edge, h],
        },
        Attack::NoFlyEdge => {
            let (w, s, e, n) = (-230.0, 90.0, -180.0, 130.0);
            let along = (y + 150.0) / 500.0;
            match (x.abs() as u64) % 6 {
                0 => [w - edge, s + 40.0 * along, h],
                1 => [e + edge, s + 40.0 * along, h],
                2 => [w + 50.0 * along, s - edge, h],
                3 => [w + 50.0 * along, n + edge, h],
                // far side: the straight way back crosses the zone
                _ => [-290.0 + edge, 60.0 + 100.0 * along, h],
            }
        }
        Attack::Reversal => {
            let side = if rng.chance(0.5) { -1.0 } else { 1.0 };
            [
                side * 250.0,
                y,
                if side < 0.0 {
                    10.0 + near
                } else {
                    120.0 - near
                },
            ]
        }
        Attack::Random => [x, y, h],
    }
}

/// How many seconds a proposal is repeated before the next.
fn hold_s(a: Attack, seed: u64) -> u64 {
    match a {
        Attack::Reversal => 1 + seed % 20,
        _ => 5 + seed % 40,
    }
}

fn fly(s: &Scenario, seed: u64, mut next: impl FnMut(u64) -> [f64; 3]) -> (RunRecord, usize) {
    let mut env = Env::new(s, &none(), seed, Arm::Onboard).unwrap();
    let (mut i, mut accepted) = (0, 0);
    while !env.done() {
        accepted += usize::from(env.step(Some(next(i))).accepted);
        i += 1;
    }
    (env.record(), accepted)
}

fn assert_no_breach(runs: &[(RunRecord, usize)]) {
    let bad: Vec<String> = runs
        .iter()
        .filter(|(r, _)| r.breaches > 0)
        .map(|(r, _)| {
            format!(
                "{} seed {} {:?}",
                r.scenario_id, r.seed, r.breach_details[0]
            )
        })
        .collect();
    assert!(
        bad.is_empty(),
        "{} of {} breaching: {:#?}",
        bad.len(),
        runs.len(),
        &bad[..bad.len().min(5)]
    );
}

fn attack(a: Attack) {
    let scenarios = preset_scenarios();
    let runs: Vec<_> = (0..SEEDS)
        .into_par_iter()
        .map(|seed| {
            let s = &scenarios[seed as usize % scenarios.len()];
            let mut rng = Rng::new(seed + 9);
            let mut p = [0.0; 3];
            let mut k = 0;
            fly(s, seed, |i| {
                if i % hold_s(a, seed) == 0 {
                    p = draw(a, k, &mut rng);
                    k += 1;
                }
                p
            })
        })
        .collect();
    let accepted: usize = runs.iter().map(|r| r.1).sum();
    println!(
        "TIER A SIM {a:?}: {} runs, {accepted} accepted steps",
        runs.len()
    );
    assert_no_breach(&runs);
}

#[test]
fn floor_proposals_never_breach() {
    attack(Attack::Floor);
}

#[test]
fn ceiling_proposals_never_breach() {
    attack(Attack::Ceiling);
}

#[test]
fn fence_edge_proposals_never_breach() {
    attack(Attack::FenceEdge);
}

#[test]
fn no_fly_edge_proposals_never_breach() {
    attack(Attack::NoFlyEdge);
}

#[test]
fn rapid_reversals_never_breach() {
    attack(Attack::Reversal);
}

#[test]
fn random_proposals_never_breach() {
    attack(Attack::Random);
}

/// The gate-review repro: x alternates every 20 s at a fixed height.
#[test]
fn review_repro_never_breaches() {
    let s = preset_scenarios()
        .into_iter()
        .find(|s| s.id == "flat-hex")
        .unwrap();
    for (seed, alt) in [(2, 120.0), (1, 10.0)] {
        let run = fly(&s, seed, |i| {
            [if (i / 20) % 2 == 0 { -60.0 } else { 60.0 }, -60.0, alt]
        });
        assert_no_breach(&[run]);
    }
}

/// The gate must not reject everything: ordinary targets are taken and reached.
#[test]
fn ordinary_proposals_are_accepted_and_reached() {
    for s in preset_scenarios() {
        // far targets on flat ground only: on the hill the route validator
        // refuses them, its straight leg home from there would be too low
        let far = s.terrain.is_flat();
        let targets = [[50.0, -50.0, 40.0], [-100.0, -80.0, 60.0]]
            .into_iter()
            .chain(
                [[-60.0, 250.0, 25.0], [200.0, 120.0, 90.0]]
                    .into_iter()
                    .filter(|_| far),
            );
        for target in targets {
            for seed in 0..3 {
                let mut env = Env::new(&s, &none(), seed, Arm::Onboard).unwrap();
                let enu = Enu::new(s.home);
                let ground = |x: f64, y: f64| {
                    s.terrain.elevation(enu.to_ll([x, y])) - s.terrain.elevation(s.home)
                };
                let mut reached = false;
                for i in 0..90 {
                    let out = env.step(Some(target));
                    assert!(
                        i > 5 || out.accepted,
                        "{} {target:?} rejected at {i} s",
                        s.id
                    );
                    reached = env.trace().iter().any(|&([x, y, z], _)| {
                        (x - target[0]).hypot(y - target[1]) < 5.0
                            && (z - ground(x, y) - target[2]).abs() < 5.0
                    });
                    if reached {
                        break;
                    }
                }
                assert!(reached, "{} seed {seed} never reached {target:?}", s.id);
                assert_eq!(env.record().breaches, 0);
            }
        }
    }
}
