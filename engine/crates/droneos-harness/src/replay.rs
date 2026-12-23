//! One TIER A SIM run written out for the app's replay (WAVE-18): injected
//! faults, true positions once a second, and every change of the onboard
//! response with the conditions and sensor readings behind it.

use crate::{Arm, BreachDetail, Env, RUNGS, Scenario, Waypoint, preset_scenarios};
use droneos_engine::envelope::Envelope;
use droneos_engine::geo::LatLon;
use droneos_onboard::Command;
use droneos_onboard::executive::Conditions;
use droneos_onboard::runtime::Output;
use droneos_sim::faults::{FaultEvent, FaultKind, FaultSchedule};
use serde::Serialize;

#[derive(Debug, Serialize)]
pub struct Sample {
    pub t_s: f64,
    pub lat: f64,
    pub lon: f64,
    pub agl_m: f64,
    pub battery_pct: f64,
}

#[derive(Debug, Serialize)]
pub struct Evidence {
    pub sigma_m: f64,
    pub link_age_s: f64,
    pub battery_pct: f64,
    /// Battery needed to fly home from here.
    pub home_pct: f64,
    pub gnss: String,
    pub link: String,
    pub motors_out: u8,
    pub thrust_frac: f64,
    pub imu_bad: bool,
    pub cross_check_lost: bool,
}

#[derive(Debug, Serialize)]
pub struct Decision {
    pub t_s: f64,
    pub from: &'static str,
    pub to: &'static str,
    /// The command flown from this moment.
    pub command: &'static str,
    /// Set when the guard replaced the executive's command.
    pub guard_override: Option<&'static str>,
    /// Names of the executive's conditions that were true.
    pub conditions: Vec<&'static str>,
    pub evidence: Evidence,
}

#[derive(Debug, Serialize)]
pub struct FaultReplay {
    pub label: &'static str,
    pub kind: &'static str,
    pub engine_version: &'static str,
    pub interface_version: &'static str,
    pub scenario_id: String,
    pub schedule_id: String,
    pub seed: u64,
    pub home: LatLon,
    pub envelope: Envelope,
    pub route: Vec<Waypoint>,
    pub duration_s: f64,
    pub faults: Vec<FaultEvent>,
    pub samples: Vec<Sample>,
    pub decisions: Vec<Decision>,
    pub breaches: Vec<BreachDetail>,
    pub end: &'static str,
    #[serde(rename = "P")]
    pub p: f64,
}

fn round(v: f64, places: i32) -> f64 {
    let k = 10f64.powi(places);
    (v * k).round() / k
}

fn command_name(c: Command) -> &'static str {
    match c {
        Command::Setpoint { .. } => "setpoint",
        Command::Hold => "hold",
        Command::Rth { .. } => "rth",
        Command::Land { .. } => "land",
    }
}

fn true_conditions(c: &Conditions) -> Vec<&'static str> {
    [
        (c.unflyable, "unflyable"),
        (c.lost, "position_lost"),
        (c.sigma_near, "sigma_near"),
        (!c.home_reachable, "home_unreachable"),
        (!c.site_reachable, "site_unreachable"),
        (c.battery_at_floor, "battery_at_floor"),
        (c.link_expired, "link_expired"),
        (c.link_lost, "link_lost"),
        (c.cross_check_lost, "cross_check_lost"),
        (c.holding_cheaper, "holding_cheaper"),
        (c.must_skip, "must_skip"),
        (c.nothing_left, "nothing_left"),
        (c.degraded, "degraded"),
    ]
    .into_iter()
    .filter_map(|(is, name)| is.then_some(name))
    .collect()
}

fn decision(env: &Env, t_s: f64, from: &'static str, out: &Output) -> Decision {
    let (mut motors_out, mut thrust_frac) = (0_u8, 1.0_f64);
    for e in env.schedule.events.iter().filter(|e| e.active(t_s)) {
        match e.kind {
            FaultKind::MotorOut => motors_out += 1,
            FaultKind::PartialThrust => {
                thrust_frac = thrust_frac.min(e.params["scale"].as_f64().unwrap_or(0.7));
            }
            _ => {}
        }
    }
    let command = command_name(out.command);
    Decision {
        t_s: round(t_s, 1),
        from,
        to: RUNGS[out.rung as usize],
        command,
        guard_override: out.guarded.then_some(command),
        conditions: true_conditions(&out.conditions),
        evidence: Evidence {
            sigma_m: round(out.sigma_m, 2),
            link_age_s: round(env.link_age_s, 1),
            battery_pct: round(env.battery_pct(), 1),
            home_pct: round(out.home_pct, 1),
            gnss: format!("{:?}", out.health.gnss).to_lowercase(),
            link: format!("{:?}", out.health.link).to_lowercase(),
            motors_out,
            thrust_frac: round(thrust_frac, 2),
            imu_bad: out.health.imu_bad,
            cross_check_lost: out.health.cross_check_lost,
        },
    }
}

fn sample(env: &Env) -> Sample {
    let p = env.state.pos_m();
    let ll = env.enu.to_ll([p[0], p[1]]);
    Sample {
        t_s: round(env.state.t_s(), 1),
        lat: round(ll.lat, 7),
        lon: round(ll.lon, 7),
        agl_m: round(env.true_agl(), 2),
        battery_pct: round(env.battery_pct(), 2),
    }
}

/// Fly the onboard arm once and keep what the replay shows.
pub fn fault_replay(
    scn: &Scenario,
    schedule: &FaultSchedule,
    seed: u64,
) -> Result<FaultReplay, String> {
    let mut env = Env::new(scn, schedule, seed, Arm::Onboard)?;
    let mut samples = vec![sample(&env)];
    let mut decisions: Vec<Decision> = Vec::new();
    let (mut rung, mut guarded) = (RUNGS[0], None);
    let mut tick = 0_u32;
    while !env.done() {
        let t_s = env.state.t_s();
        env.control(None, &mut false);
        env.trace.clear();
        env.estimates.clear();
        if let Some(out) = env.last {
            let now = out.guarded.then_some(command_name(out.command));
            if RUNGS[out.rung as usize] != rung || now != guarded {
                decisions.push(decision(&env, t_s, rung, &out));
                rung = RUNGS[out.rung as usize];
                guarded = now;
            }
        }
        tick += 1;
        if tick.is_multiple_of(10) || env.done() {
            samples.push(sample(&env));
        }
    }
    let record = env.record();
    Ok(FaultReplay {
        label: record.label,
        kind: "fault",
        engine_version: record.engine_version,
        interface_version: record.interface_version,
        scenario_id: record.scenario_id,
        schedule_id: record.schedule_id,
        seed,
        home: scn.home,
        envelope: scn.envelope.clone(),
        route: scn.route.clone(),
        duration_s: round(record.t_end_s, 1),
        faults: schedule.events.clone(),
        samples,
        decisions,
        breaches: record.breach_details,
        end: record.end,
        p: record.p,
    })
}

/// The committed app replay: the `flat-hex` preset under a schedule chosen to
/// walk up the ladder. One run for showing behaviour, not evidence of anything.
pub fn demo_fault_replay() -> Result<FaultReplay, String> {
    let scn = preset_scenarios()
        .into_iter()
        .find(|s| s.id == "flat-hex")
        .ok_or("no flat-hex preset")?;
    let schedule: FaultSchedule =
        serde_json::from_str(include_str!("../presets/replay-fault.json"))
            .map_err(|e| format!("replay-fault.json: {e}"))?;
    fault_replay(&scn, &schedule, 7)
}
