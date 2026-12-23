//! QGroundControl `.plan`, version 1, simple items only. UNVERIFIED (see the
//! module docs). `notes` and the hash are extra top-level keys that QGroundControl
//! is expected to ignore and is not expected to show or keep on re-save.

use super::Plan;
use crate::geo::LatLon;
use crate::mission_v2::Action;
use serde_json::{Value, json};

const NAV_WAYPOINT: u16 = 16;
const DO_CHANGE_SPEED: u16 = 178;
const DO_MOUNT_CONTROL: u16 = 205;
const DO_SET_CAM_TRIGG_DIST: u16 = 206;
const IMAGE_START_CAPTURE: u16 = 2000;
const FRAME_MISSION: u8 = 2;
const FRAME_GLOBAL_RELATIVE_ALT: u8 = 3;

fn item(items: &mut Vec<Value>, command: u16, frame: u8, params: Value) {
    let id = items.len() + 1;
    items.push(json!({
        "type": "SimpleItem",
        "autoContinue": true,
        "command": command,
        "doJumpId": id,
        "frame": frame,
        "params": params,
    }));
}

fn polygon(ring: &[LatLon], inclusion: bool) -> Value {
    let points: Vec<[f64; 2]> = ring.iter().map(|p| [p.lat, p.lon]).collect();
    json!({ "inclusion": inclusion, "polygon": points, "version": 1 })
}

/// Start (`distance` m) or stop (0) the distance trigger.
fn trigger(items: &mut Vec<Value>, distance: f64) {
    let shoot_now = u8::from(distance > 0.0);
    let params = json!([distance, 0, shoot_now, 0, 0, 0, 0]);
    item(items, DO_SET_CAM_TRIGG_DIST, FRAME_MISSION, params);
}

pub(super) fn write(plan: &Plan) -> Result<Vec<u8>, String> {
    let input = plan.input;
    let mut items = Vec::new();
    let speed = json!([1, input.speed_mps, -1, 0, 0, 0, 0]);
    item(&mut items, DO_CHANGE_SPEED, FRAME_MISSION, speed);

    let mut pitch = None;
    for (i, w) in plan.waypoints.iter().enumerate() {
        if let Some((distance, first, _)) = plan.trigger
            && i == first
        {
            trigger(&mut items, distance);
        }
        if let Some(g) = w.gimbal
            && pitch != Some(g.pitch_deg)
        {
            pitch = Some(g.pitch_deg);
            // mode 2: MAV_MOUNT_MODE_MAVLINK_TARGETING
            let params = json!([g.pitch_deg, 0, 0, 0, 0, 0, 2]);
            item(&mut items, DO_MOUNT_CONTROL, FRAME_MISSION, params);
        }
        // a null yaw leaves the heading to the autopilot
        let params = json!([
            w.hold_s.unwrap_or(0.0),
            0,
            0,
            w.yaw_deg,
            w.lat,
            w.lon,
            w.alt_rel_home_m
        ]);
        item(&mut items, NAV_WAYPOINT, FRAME_GLOBAL_RELATIVE_ALT, params);
        if plan.trigger.is_none() && w.action == Action::Photo {
            let params = json!([0, 0, 1, 0, 0, 0, 0]);
            item(&mut items, IMAGE_START_CAPTURE, FRAME_MISSION, params);
        }
        if let Some((_, _, last)) = plan.trigger
            && i == last
        {
            trigger(&mut items, 0.0);
        }
    }

    let mut polygons = Vec::new();
    if !input.geofence.is_empty() {
        polygons.push(polygon(&input.geofence, true));
    }
    polygons.extend(input.no_fly.iter().map(|z| polygon(&z.ring, false)));

    let home_amsl = plan.waypoints[0].alt_amsl_m - plan.waypoints[0].alt_rel_home_m;
    let out = json!({
        "fileType": "Plan",
        "version": 1,
        "groundStation": "QGroundControl",
        "notes": format!(
            "{}\nTake-off, return and landing are not included.",
            plan.labels
        ),
        "geoFence": { "circles": [], "polygons": polygons, "version": 2 },
        "rallyPoints": { "points": [], "version": 2 },
        "mission": {
            "version": 2,
            "firmwareType": 12, // PX4
            "vehicleType": 2,   // quadrotor
            "cruiseSpeed": input.speed_mps,
            "hoverSpeed": input.speed_mps,
            "plannedHomePosition": [input.home.lat, input.home.lon, home_amsl],
            "items": items,
        },
    });
    serde_json::to_vec_pretty(&out).map_err(|e| e.to_string())
}
