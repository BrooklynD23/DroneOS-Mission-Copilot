"""WAVE-16 T16.2: the committed E4 baseline set. TIER A SIM, not measured on hardware."""

import json
from pathlib import Path

import jsonschema

from droneos_sim.experiments import e4_baseline

ROOT = Path(__file__).resolve().parents[2]
COMMITTED = ROOT / "public" / "experiments" / "e4" / "baseline"
FILES = ("scenarios.json", "schedules.json", "records.jsonl", "summary.json")


def records() -> list[dict]:
    return [json.loads(line) for line in (COMMITTED / "records.jsonl").read_text().splitlines()]


def test_the_script_reproduces_the_committed_set_byte_for_byte(tmp_path: Path) -> None:
    e4_baseline.main(["--out", str(tmp_path)])
    assert sorted(p.name for p in COMMITTED.iterdir()) == sorted(FILES)
    for name in FILES:
        assert (tmp_path / name).read_bytes() == (COMMITTED / name).read_bytes(), name


def test_records_are_matched_versioned_baseline_run_records() -> None:
    schema = json.loads((ROOT / "schemas/interface-01/run-record.schema.json").read_text())
    rows = records()
    for r in rows:
        jsonschema.validate(r, schema)
        assert r["arm"] == "baseline"
        assert r["interface_version"] == "0.4.0-draft"
        assert r["engine_version"]
    keys = [(r["schedule_id"], r["layout_id"], r["seed"]) for r in rows]
    assert len(set(keys)) == len(rows) == 7 * 2 * 3


def test_held_out_fault_kinds_never_appear_in_training() -> None:
    schedules = json.loads((COMMITTED / "schedules.json").read_text())
    kinds = {
        held: {e["kind"] for s in schedules if s["held_out"] == held for e in s["events"]}
        for held in (False, True)
    }
    # a combined held-out schedule may reuse a training kind next to a new one
    for s in schedules:
        if s["held_out"]:
            assert {e["kind"] for e in s["events"]} - kinds[False], s["id"]
    assert kinds[True] - kinds[False]


def test_the_summary_reports_what_the_records_say() -> None:
    summary = json.loads((COMMITTED / "summary.json").read_text())
    rows = records()
    assert summary["label"] == "TIER A SIM"
    assert summary["preregistered"] is False
    assert summary["runs"] == len(rows)
    assert summary["records_with_breaches"] == sum(r["breaches"] > 0 for r in rows)
    for name, s in summary["schedules"].items():
        of = [r for r in rows if r["schedule_id"] == name]
        assert s["runs"] == len(of)
        assert s["no_gain_over_floor"] == sum(r["P"] <= r["P_dmg"] for r in of)
        assert s["worse_than_floor"] == sum(r["P"] < r["P_dmg"] for r in of)


def test_exp_04_is_a_draft_with_the_ethics_gate() -> None:
    text = (ROOT / "docs/EXP-04-swarm-dropout.md").read_text()
    assert "NOT PREREGISTERED" in text
    interface = (ROOT / "docs/INTERFACE-01-neurogenesis.md").read_text()
    gate = interface.split("## 7. Ethics gate\n\n")[1].split("\n\n")[0]
    assert gate.split(" Same wording")[0] in text
    for name in [s["id"] for s in json.loads((COMMITTED / "schedules.json").read_text())]:
        assert f"`{name}`" in text, name
