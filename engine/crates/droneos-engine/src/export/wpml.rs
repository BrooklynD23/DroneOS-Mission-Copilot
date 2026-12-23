//! DJI WPML: `wpmz/template.kml` and `wpmz/waylines.wpml` in a stored ZIP.
//! UNVERIFIED (see the module docs). Heights are `relativeToStartPoint`, from
//! `alt_rel_home_m`.
//!
//! Left out on purpose, because the mission does not say which aircraft flies it:
//! `droneInfo`, `payloadInfo` and ellipsoid heights. A DJI app may refuse the
//! file without them.

use super::{Plan, zip};
use crate::mission_v2::{Action, EngineWaypoint};
use std::fmt::Write;

/// Escaped XML text; characters XML 1.0 cannot carry are dropped.
fn escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            '\t' | '\n' | '\r' => out.push(c),
            c if c < ' ' || c == '\u{fffe}' || c == '\u{ffff}' => {}
            c => out.push(c),
        }
    }
    out
}

/// `<wpml:name>value</wpml:name>`; `value` must already be XML.
fn tag(name: &str, value: impl std::fmt::Display) -> String {
    format!("<wpml:{name}>{value}</wpml:{name}>\n")
}

fn group(name: &str, body: &str) -> String {
    tag(name, format_args!("\n{body}"))
}

fn document(plan: &Plan, folder: &str) -> String {
    let takeoff = plan.waypoints[0].alt_rel_home_m.max(1.2);
    let config = [
        tag("flyToWaylineMode", "safely"),
        // no return leg: the validator did not check the aircraft's own
        tag("finishAction", "noAction"),
        tag("exitOnRCLost", "executeLostAction"),
        tag("executeRCLostAction", "hover"),
        tag("takeOffSecurityHeight", takeoff),
        tag("globalTransitionalSpeed", plan.input.speed_mps),
    ]
    .concat();
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <kml xmlns=\"http://www.opengis.net/kml/2.2\" xmlns:wpml=\"http://www.dji.com/wpmz/1.0.2\">\n\
         <Document>\n<description>{}</description>\n{}<Folder>\n{folder}</Folder>\n</Document>\n</kml>\n",
        escape(&plan.labels),
        group("missionConfig", &config),
    )
}

fn point(w: &EngineWaypoint, index: usize) -> String {
    format!(
        "<Point><coordinates>{},{}</coordinates></Point>\n{}",
        w.lon,
        w.lat,
        tag("index", index)
    )
}

fn heading(w: &EngineWaypoint) -> String {
    let body = match w.yaw_deg {
        // WPML headings run -180..180
        Some(yaw) => [
            tag("waypointHeadingMode", "smoothTransition"),
            tag(
                "waypointHeadingAngle",
                if yaw > 180.0 { yaw - 360.0 } else { yaw },
            ),
            tag("waypointHeadingPathMode", "followBadArc"),
        ]
        .concat(),
        None => tag("waypointHeadingMode", "followWayline"),
    };
    group("waypointHeadingParam", &body)
}

/// An action group over the waypoints `first..=last`.
fn action_group(
    id: usize,
    (first, last): (usize, usize),
    trigger: &str,
    param: Option<f64>,
    actions: &[(&str, String)],
) -> String {
    let mut when = tag("actionTriggerType", trigger);
    if let Some(p) = param {
        when += &tag("actionTriggerParam", p);
    }
    let mut body = [
        tag("actionGroupId", id),
        tag("actionGroupStartIndex", first),
        tag("actionGroupEndIndex", last),
        tag("actionGroupMode", "sequence"),
        group("actionTrigger", &when),
    ]
    .concat();
    for (i, (func, params)) in actions.iter().enumerate() {
        let action = [
            tag("actionId", i),
            tag("actionActuatorFunc", func),
            group("actionActuatorFuncParam", params),
        ]
        .concat();
        body += &group("action", &action);
    }
    group("actionGroup", &body)
}

fn gimbal_rotate(pitch_deg: f64) -> String {
    [
        tag("gimbalHeadingYawBase", "north"),
        tag("gimbalRotateMode", "absoluteAngle"),
        tag("gimbalPitchRotateEnable", 1),
        tag("gimbalPitchRotateAngle", pitch_deg),
        tag("gimbalRollRotateEnable", 0),
        tag("gimbalRollRotateAngle", 0),
        tag("gimbalYawRotateEnable", 0),
        tag("gimbalYawRotateAngle", 0),
        tag("gimbalRotateTimeEnable", 0),
        tag("gimbalRotateTime", 0),
        tag("payloadPositionIndex", 0),
    ]
    .concat()
}

/// Actions on reaching a waypoint: aim, wait, shoot.
fn actions(plan: &Plan, w: &EngineWaypoint) -> Vec<(&'static str, String)> {
    let mut out = Vec::new();
    if let Some(g) = w.gimbal {
        out.push(("gimbalRotate", gimbal_rotate(g.pitch_deg)));
    }
    if let Some(s) = w.hold_s.filter(|s| *s > 0.0) {
        out.push(("hover", tag("hoverTime", s)));
    }
    if plan.trigger.is_none() && w.action == Action::Photo {
        out.push(("takePhoto", tag("payloadPositionIndex", 0)));
    }
    out
}

fn template(plan: &Plan) -> String {
    let speed = plan.input.speed_mps;
    let mut folder = [
        tag("templateType", "waypoint"),
        tag("templateId", 0),
        group(
            "waylineCoordinateSysParam",
            &[
                tag("coordinateMode", "WGS84"),
                tag("heightMode", "relativeToStartPoint"),
            ]
            .concat(),
        ),
        tag("autoFlightSpeed", speed),
        tag("globalHeight", plan.waypoints[0].alt_rel_home_m),
        tag("gimbalPitchMode", "usePointSetting"),
        group(
            "globalWaypointHeadingParam",
            &tag("waypointHeadingMode", "followWayline"),
        ),
        tag(
            "globalWaypointTurnMode",
            "toPointAndStopWithDiscontinuityCurvature",
        ),
    ]
    .concat();
    for (i, w) in plan.waypoints.iter().enumerate() {
        let mut mark = point(w, i);
        mark += &tag("height", w.alt_rel_home_m);
        mark += &tag("useGlobalHeight", 0);
        mark += &tag("useGlobalSpeed", 1);
        mark += &tag("useGlobalHeadingParam", u8::from(w.yaw_deg.is_none()));
        if w.yaw_deg.is_some() {
            mark += &heading(w);
        }
        mark += &tag("useGlobalTurnParam", 1);
        if let Some(g) = w.gimbal {
            mark += &tag("gimbalPitchAngle", g.pitch_deg);
        }
        let _ = writeln!(folder, "<Placemark>\n{mark}</Placemark>");
    }
    document(plan, &folder)
}

fn waylines(plan: &Plan) -> String {
    let speed = plan.input.speed_mps;
    let mut folder = [
        tag("templateId", 0),
        tag("executeHeightMode", "relativeToStartPoint"),
        tag("waylineId", 0),
        tag("autoFlightSpeed", speed),
    ]
    .concat();
    let mut groups = 0;
    for (i, w) in plan.waypoints.iter().enumerate() {
        let mut mark = point(w, i);
        mark += &tag("executeHeight", w.alt_rel_home_m);
        mark += &tag("waypointSpeed", speed);
        mark += &heading(w);
        let turn = [
            tag(
                "waypointTurnMode",
                "toPointAndStopWithDiscontinuityCurvature",
            ),
            tag("waypointTurnDampingDist", 0),
        ]
        .concat();
        mark += &group("waypointTurnParam", &turn);
        mark += &tag("useStraightLine", 1);
        if let Some((distance, first, last)) = plan.trigger
            && i == first
        {
            let shoot = [("takePhoto", tag("payloadPositionIndex", 0))];
            mark += &action_group(
                groups,
                (first, last),
                "multipleDistance",
                Some(distance),
                &shoot,
            );
            groups += 1;
        }
        let here = actions(plan, w);
        if !here.is_empty() {
            mark += &action_group(groups, (i, i), "reachPoint", None, &here);
            groups += 1;
        }
        let _ = writeln!(folder, "<Placemark>\n{mark}</Placemark>");
    }
    document(plan, &folder)
}

pub(super) fn write(plan: &Plan) -> Vec<u8> {
    zip::stored(&[
        ("wpmz/template.kml", template(plan).as_bytes()),
        ("wpmz/waylines.wpml", waylines(plan).as_bytes()),
    ])
}
