"""Round trip through the closed-loop harness (TIER A SIM) from Python."""

import json
from pathlib import Path
from typing import Any

import droneos_engine
import pytest

PRESETS = Path(__file__).parents[2] / "engine" / "crates" / "droneos-harness" / "presets"


def _scenario(**extra: Any) -> dict[str, Any]:
    return {**json.loads((PRESETS / "scenarios.json").read_text())[0], **extra}


def _fly(env: Any) -> tuple[list[float], float, dict[str, Any]]:
    obs, total, done = env.reset(), 0.0, False
    while not done:
        obs, reward, done, info = env.step({})
        total += reward
    return obs["d1"], total, env.record()


def test_round_trip_is_deterministic() -> None:
    env = droneos_engine.SimEnv(_scenario(), seed=1)
    obs = env.reset()["d1"]
    assert len(obs) == 8
    assert obs[2] == pytest.approx(40.0)

    last, total, record = _fly(env)
    assert record["label"] == "TIER A SIM"
    assert record["interface_version"] == "0.4.0-draft"
    assert record["scenario_id"] == "flat-hex"
    assert record["schedule_id"] == "none"
    assert record["seed"] == 1
    assert record["arm"] == "onboard"
    assert total == pytest.approx(record["P"])
    assert last[6] == pytest.approx(record["P"])
    # reset starts the same run again
    assert _fly(env) == (last, total, record)


def test_faults_come_from_the_scenario() -> None:
    schedules = json.loads((PRESETS / "schedules.json").read_text())
    link_loss = next(s for s in schedules if s["id"] == "link_loss")
    env = droneos_engine.SimEnv(_scenario(faults=link_loss), seed=1)
    assert _fly(env)[2]["schedule_id"] == "link_loss"


def test_proposals_are_checked_before_they_are_flown() -> None:
    env = droneos_engine.SimEnv(_scenario(), seed=1)
    env.reset()
    assert env.step({"d1": [5000.0, 0.0, 40.0]})[3] == {"proposal_accepted": False}
    assert env.step({"d1": [50.0, -50.0, 40.0]})[3] == {"proposal_accepted": True}


@pytest.mark.parametrize("actions", [{"d2": [0.0, 0.0, 40.0]}, {"d1": [0.0, 0.0]}])
def test_bad_actions_are_refused(actions: dict[str, list[float]]) -> None:
    env = droneos_engine.SimEnv(_scenario(), seed=1)
    env.reset()
    with pytest.raises((ValueError, TypeError)):
        env.step(actions)


def test_bad_scenario_is_refused() -> None:
    with pytest.raises(ValueError):
        droneos_engine.SimEnv(_scenario(route=[]), seed=1)
