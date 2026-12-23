//! Exporters. Golden files live in `engine/fixtures/export`; regenerate with
//! `UPDATE_GOLDEN=1 cargo test --test export` and review the diff.

use droneos_engine::export::{ExportInput, export, export_json, mission_sha256, sha256, zip};
use serde_json::{Value, json};

const LABEL: &str = "Simulation-validated only. Not validated for flight.";

fn dir() -> String {
    format!("{}/../../fixtures/export", env!("CARGO_MANIFEST_DIR"))
}

fn input_value() -> Value {
    let raw = std::fs::read_to_string(format!("{}/input.json", dir())).unwrap();
    serde_json::from_str(&raw).unwrap()
}

fn input(v: Value) -> ExportInput {
    serde_json::from_value(v).unwrap()
}

fn text(v: Value, format: &str) -> String {
    String::from_utf8(export(&input(v), format).unwrap()).unwrap()
}

fn golden(name: &str, got: &[u8]) {
    let path = format!("{}/{name}", dir());
    if std::env::var_os("UPDATE_GOLDEN").is_some() {
        std::fs::write(&path, got).unwrap();
    }
    let want = std::fs::read(&path).expect(&path);
    assert_eq!(
        String::from_utf8_lossy(got),
        String::from_utf8_lossy(&want),
        "{name}"
    );
}

fn le16(b: &[u8], at: usize) -> usize {
    u16::from_le_bytes([b[at], b[at + 1]]) as usize
}

fn le32(b: &[u8], at: usize) -> usize {
    u32::from_le_bytes(b[at..at + 4].try_into().unwrap()) as usize
}

/// Reads a stored ZIP through its central directory, checking sizes and CRCs.
fn unzip(b: &[u8]) -> Vec<(String, String)> {
    let end = b.len() - 22;
    assert_eq!(le32(b, end), 0x0605_4b50);
    let (n, mut at) = (le16(b, end + 10), le32(b, end + 16));
    assert_eq!(at + le32(b, end + 12), end);
    (0..n)
        .map(|_| {
            assert_eq!(le32(b, at), 0x0201_4b50);
            assert_eq!(le16(b, at + 10), 0, "stored");
            let (crc, size) = (le32(b, at + 16), le32(b, at + 24));
            let name_len = le16(b, at + 28);
            assert_eq!(le32(b, at + 20), size);
            let name = String::from_utf8(b[at + 46..at + 46 + name_len].to_vec()).unwrap();
            let local = le32(b, at + 42);
            assert_eq!(le32(b, local), 0x0403_4b50);
            let start = local + 30 + le16(b, local + 26) + le16(b, local + 28);
            let data = &b[start..start + size];
            assert_eq!(zip::crc32(data) as usize, crc);
            at += 46 + name_len + le16(b, at + 30) + le16(b, at + 32);
            (name, String::from_utf8(data.to_vec()).unwrap())
        })
        .collect()
}

fn commands(plan: &Value) -> Vec<u64> {
    let items = plan["mission"]["items"].as_array().unwrap();
    items
        .iter()
        .map(|i| i["command"].as_u64().unwrap())
        .collect()
}

#[test]
fn sha256_nist_vectors() {
    let cases: [(&[u8], &str); 3] = [
        (
            b"",
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855",
        ),
        (
            b"abc",
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
        ),
        (
            b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq",
            "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1",
        ),
    ];
    for (data, want) in cases {
        assert_eq!(sha256::hex(data), want);
    }
    assert_eq!(
        sha256::hex(&vec![b'a'; 1_000_000]),
        "cdc76e5c9914fb9281a1c7e284d73e67f1809a48a497200e046d39ccc7112cd0"
    );
}

#[test]
fn crc32_check_value() {
    assert_eq!(zip::crc32(b"123456789"), 0xcbf4_3926);
}

#[test]
fn hash_changes_when_one_waypoint_moves() {
    let a = input(input_value());
    let mut b = a.clone();
    b.mission.waypoints[1].lat += 1e-6;
    assert_ne!(mission_sha256(&a.mission), mission_sha256(&b.mission));
}

#[test]
fn qgc_plan_golden_and_shape() {
    let out = text(input_value(), "qgc");
    golden("mission.plan", out.as_bytes());
    let p: Value = serde_json::from_str(&out).unwrap();
    assert_eq!(p["fileType"], "Plan");
    assert_eq!(p["version"], 1);
    let notes = p["notes"].as_str().unwrap();
    assert!(notes.contains(LABEL) && !notes.contains("PROHIBITED"));
    assert!(notes.contains(&mission_sha256(&input(input_value()).mission)));
    // speed, trigger on, wp1, wp2 gimbal, wp2, wp3, trigger off
    assert_eq!(commands(&p), [178, 206, 16, 205, 16, 16, 206]);
    let items = &p["mission"]["items"];
    assert_eq!(items[1]["params"][0], 12.5);
    assert_eq!(items[6]["params"][0], 0.0);
    assert_eq!(items[2]["params"][3], Value::Null);
    assert_eq!(items[4]["params"][3], 270.0);
    assert_eq!(items[5]["params"][0], 5.0);
    assert_eq!(p["mission"]["plannedHomePosition"][2], 488.0);
    let fence = &p["geoFence"]["polygons"];
    assert_eq!(fence[0]["inclusion"], true);
    assert_eq!(fence[1]["inclusion"], false);
}

#[test]
fn qgc_photo_waypoints_capture_when_there_is_no_distance_trigger() {
    let mut v = input_value();
    v["mission"]["meta"] = json!({});
    let p: Value = serde_json::from_str(&text(v, "qgc")).unwrap();
    assert_eq!(commands(&p), [178, 16, 205, 16, 2000, 16]);
}

#[test]
fn kmz_golden_and_shape() {
    let bytes = export(&input(input_value()), "kmz").unwrap();
    let files = unzip(&bytes);
    let names: Vec<&str> = files.iter().map(|f| f.0.as_str()).collect();
    assert_eq!(names, ["wpmz/template.kml", "wpmz/waylines.wpml"]);
    for (name, body) in &files {
        golden(name.strip_prefix("wpmz/").unwrap(), body.as_bytes());
        assert!(body.contains(LABEL) && !body.contains("PROHIBITED"));
        assert!(body.contains(&mission_sha256(&input(input_value()).mission)));
        assert_eq!(body.matches("<Placemark>").count(), 3);
    }
    let (template, waylines) = (&files[0].1, &files[1].1);
    assert!(template.contains("<wpml:heightMode>relativeToStartPoint</wpml:heightMode>"));
    assert!(
        waylines.contains("<wpml:executeHeightMode>relativeToStartPoint</wpml:executeHeightMode>")
    );
    assert!(waylines.contains("<wpml:waypointHeadingAngle>-90</wpml:waypointHeadingAngle>"));
    assert!(waylines.contains("multipleDistance"));
}

#[test]
fn prohibited_site_is_labelled_and_escaped() {
    let mut v = input_value();
    v["regulatory"] = json!({
        "flight_prohibited": true,
        "authority": "A<&>\"'B\u{1}",
        "note": "n"
    });
    let want = "FLIGHT PROHIBITED AT THIS SITE: A";
    let plan: Value = serde_json::from_str(&text(v.clone(), "qgc")).unwrap();
    let notes = plan["notes"].as_str().unwrap();
    assert!(notes.contains(&format!("{want}<&>\"'B")));
    for (_, body) in unzip(&export(&input(v), "kmz").unwrap()) {
        assert!(body.contains(&format!("{want}&lt;&amp;&gt;&quot;&apos;B")));
        assert!(!body.contains('\u{1}'));
    }
}

#[test]
fn split_mission_exports_one_flight_at_a_time() {
    let mut v = input_value();
    v["mission"]["flights"] = json!([
        {"first": 0, "count": 2, "transit_out": 0, "transit_back": 0, "resume_index": 0},
        {"first": 2, "count": 1, "transit_out": 0, "transit_back": 0, "resume_index": 2}
    ]);
    let err = export(&input(v.clone()), "qgc").unwrap_err();
    assert!(err.contains("flight"), "{err}");
    v["flight"] = json!(1);
    let p: Value = serde_json::from_str(&text(v.clone(), "qgc")).unwrap();
    assert_eq!(commands(&p).iter().filter(|c| **c == 16).count(), 1);
    v["flight"] = json!(2);
    assert!(export(&input(v), "qgc").is_err());
}

#[test]
fn bad_input_is_rejected() {
    assert!(export(&input(input_value()), "gpx").is_err());
    for (path, bad) in [
        ("/speed_mps", json!(0)),
        ("/home/lat", json!(91)),
        ("/mission/waypoints/0/lon", json!(181)),
        ("/mission/waypoints", json!([])),
    ] {
        let mut v = input_value();
        *v.pointer_mut(path).unwrap() = bad;
        assert!(export(&input(v), "qgc").is_err(), "{path}");
    }
    assert!(export_json("{}", "qgc").is_err());
    assert!(export_json(&input_value().to_string(), "qgc").is_ok());
}
