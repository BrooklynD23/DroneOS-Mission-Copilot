"""WAVE-16 T16.1: the ``droneos_swarm`` wheel. TIER A SIM, not measured on hardware."""

import copy

import droneos_swarm
import numpy as np
import pytest

from droneos_sim.experiments import e4_baseline

HOME = {"lat": 47.397742, "lon": 8.545594}


def _ll(east_m: float, north_m: float) -> dict:
    return {"lat": HOME["lat"] + north_m / 111_195, "lon": HOME["lon"] + east_m / 75_270}


def scenario(n: int = 3) -> dict:
    return {
        "id": "square",
        "version": "1",
        "synthetic": {"seed": 1, "size_m": 800, "relief_m": 0},
        "drones": [
            {"id": f"d{i + 1}", "airframe": "quad", "battery_wh": 77, "home": _ll(12.0 * i, 0)}
            for i in range(n)
        ],
        "objective": {
            "pattern": "expanding_square",
            "spec": {
                "pattern": "expanding_square",
                "speed_mps": 8,
                "altitude": {"mode": "agl", "value_m": 40},
                "datum": _ll(0, 100),
                "track_spacing_m": 40,
                "legs": 6,
            },
        },
        "comms": {
            "model": "gilbert_elliott",
            "p_gb": 0.02,
            "p_bg": 0.3,
            "loss_good": 0.01,
            "loss_bad": 0.9,
            "latency_ms": 80,
            "range_m": 2000,
        },
        "envelope": {
            "hard_fence": [_ll(-300, -150), _ll(300, -150), _ll(300, 350), _ll(-300, 350)],
            "no_fly": [],
            "agl_band_m": [10, 120],
            "battery_floor": {"mode": "dynamic_rth", "margin_pct": 20},
            "t_link_max_s": 60,
            "sigma_max_m": 10,
            "landing_sites": [HOME],
            "allowed": ["continue", "continue_degraded", "rth", "land_site", "land_now"],
            "objective_priority": [],
        },
        "obs_spec": {
            "fields": list(droneos_swarm.OBS_FIELDS),
            "length": len(droneos_swarm.OBS_FIELDS),
        },
        "action_spec": {"kind": "waypoint_proposal", "length": droneos_swarm.ACTION_LENGTH},
        "budget": {"t_max_s": 300},
    }


def motor_out(drone: str = "d2", t_s: float = 15) -> dict:
    return {
        "id": "motor_out",
        "held_out": False,
        "events": [
            {
                "t_s": t_s,
                "drone_id": drone,
                "group": "actuator",
                "kind": "motor_out",
                "params": {"motor": 0},
                "duration_s": None,
            }
        ],
    }


def finish(env, policy=lambda obs: {}):
    obs, done, info = env.reset(), False, {}
    while not done:
        obs, _, done, info = env.step(policy(obs))
    return info


def test_obs_and_action_shapes_match_the_spec():
    s = scenario()
    env = droneos_swarm.SwarmEnv(s, 1)
    obs = env.reset()
    assert sorted(obs) == ["d1", "d2", "d3"]
    for v in obs.values():
        assert v.dtype == np.float32
        assert v.shape == (s["obs_spec"]["length"],)
        assert np.isfinite(v).all()
    obs, reward, done, info = env.step(
        {"d1": np.zeros(s["action_spec"]["length"], dtype=np.float32)}
    )
    assert isinstance(reward, float) and done is False
    assert info["proposals_accepted"] == info["proposals_rejected"] == info["invalid_actions"] == 0


@pytest.mark.parametrize("key,value", [("obs_spec", 3), ("action_spec", 3)])
def test_a_scenario_with_another_spec_is_refused(key, value):
    s = scenario()
    s[key]["length"] = value
    with pytest.raises(ValueError, match=key):
        droneos_swarm.SwarmEnv(s, 1)


def test_relief_needs_a_terrain():
    s = scenario()
    s["synthetic"]["relief_m"] = 30
    with pytest.raises(ValueError, match="terrain"):
        droneos_swarm.SwarmEnv(s, 1)
    env = droneos_swarm.SwarmEnv(s, 1, terrain={"kind": "flat", "elev_m": 400.0})
    assert env.reset()


def test_batch_of_64_steps_deterministically():
    scenarios, seeds = [scenario()] * 64, list(range(64))

    def roll():
        batch = droneos_swarm.SwarmEnvBatch(scenarios, seeds, faults=[motor_out()] * 64)
        out = [batch.reset()]
        for k in range(30):
            actions = [{"d1": [20.0, float(k % 3)]}] * 64
            obs, rewards, dones, infos = batch.step(actions)
            assert rewards.shape == dones.shape == (64,)
            out.append(obs)
        return out, infos

    (a, ia), (b, ib) = roll(), roll()
    assert ia == ib
    for x, y in zip(a, b, strict=True):
        for p, q in zip(x, y, strict=True):
            assert all(np.array_equal(p[d], q[d]) for d in p)
    single = droneos_swarm.SwarmEnv(scenario(), 5, faults=motor_out())
    single.reset()
    for k in range(30):
        obs, *_ = single.step({"d1": [20.0, float(k % 3)]})
    assert all(np.array_equal(obs[d], a[-1][5][d]) for d in obs)


def test_batch_lengths_must_match():
    with pytest.raises(ValueError, match="seeds"):
        droneos_swarm.SwarmEnvBatch([scenario()], [1, 2])


def test_invalid_actions_are_counted_and_never_crash():
    env = droneos_swarm.SwarmEnv(scenario(), 1)
    env.reset()
    bad = {
        "d1": [float("nan"), 0.0],
        "d2": [1.0, 2.0, 3.0],
        "d3": "north",
        "ghost": [1.0, 1.0],
    }
    _, _, _, info = env.step(bad)
    assert info["invalid_actions"] == 4
    # finite but far outside the fence: refused by validator and guard
    _, _, _, info = env.step({"d1": [1e30, -1e30], "d2": [5000.0, 0.0]})
    assert info["proposals_accepted"] == 0
    assert info["proposals_rejected"] == 2
    assert info["breaches"] == 0


def test_random_proposals_without_faults_do_not_breach():
    rng = np.random.default_rng(0)
    env = droneos_swarm.SwarmEnv(scenario(), 3)
    info = finish(env, lambda obs: {d: rng.uniform(-200, 200, 2) for d in obs})
    assert info["proposals_accepted"] > 0 and info["proposals_rejected"] > 0
    assert info["breaches"] == 0
    assert env.record()["arm"] == "external"


def test_record_of_an_untouched_cbba_episode_is_the_baseline():
    env = droneos_swarm.SwarmEnv(scenario(), 7, faults=motor_out(), recovery="cbba", layout_id="l1")
    env.reset()
    with pytest.raises(ValueError, match="not done"):
        env.record()
    finish(env)
    r = env.record()
    assert r["arm"] == "baseline"
    assert r["interface_version"] == droneos_swarm.INTERFACE_VERSION
    assert r["engine_version"] == droneos_swarm.__version__
    assert (r["scenario_id"], r["schedule_id"], r["seed"], r["layout_id"]) == (
        "square",
        "motor_out",
        7,
        "l1",
    )
    assert r["P_t"]["rec"][-1] == r["P"]
    assert r["P_dmg"] <= r["P"] <= r["P_pre"]


def test_without_recovery_or_actions_the_episode_is_the_floor():
    env = droneos_swarm.SwarmEnv(scenario(), 7, faults=motor_out())
    finish(env)
    r = env.record()
    assert r["arm"] == "external"
    assert r["P"] == r["P_dmg"] < r["P_pre"]


def test_reset_repeats_the_episode():
    env = droneos_swarm.SwarmEnv(scenario(), 2, faults=motor_out())
    finish(env)
    first = env.record()
    finish(env)
    assert env.record() == first


def test_unknown_scenario_key_is_refused():
    s = copy.deepcopy(scenario())
    s["extra"] = 1
    with pytest.raises(ValueError, match="scenario"):
        droneos_swarm.SwarmEnv(s, 1)


def _episode_record(env, action=None):
    obs, done = env.reset(), False
    while not done:
        obs, _, done, _ = env.step({} if action is None else {d: action for d in obs})
    return env.record()


@pytest.mark.parametrize("layout", ["line", "box"])
@pytest.mark.parametrize("schedule", [s["id"] for s in e4_baseline.schedules()])
def test_a_tiny_action_scores_like_no_action(schedule, layout):
    """Passed cells count the same whether or not a proposal was accepted."""
    s = e4_baseline.scenario(layout)
    faults = next(f for f in e4_baseline.schedules() if f["id"] == schedule)
    seed = e4_baseline.seed_of(s["id"], schedule, layout, 0)
    env = droneos_swarm.SwarmEnv(s, seed, faults=faults, layout_id=layout)
    plain = _episode_record(env)
    tiny = _episode_record(env, [1e-9, 0.0])
    assert plain["P"] == plain["P_dmg"]
    assert tiny["P"] == plain["P"]


@pytest.mark.parametrize(
    "change,why",
    [
        (lambda s: s["drones"][1].update(id="d1"), "drone id"),
        (lambda s: s["drones"][1].update(id=""), "drone id"),
        (lambda s: s["drones"][1]["home"].update(lat=1e300), "home"),
        (lambda s: s["drones"][1]["home"].update(lat=91), "home"),
        (lambda s: s["drones"][1]["home"].update(lon=-181), "home"),
    ],
)
def test_bad_drone_ids_and_homes_are_refused(change, why):
    s = scenario()
    change(s)
    with pytest.raises(ValueError, match=why):
        droneos_swarm.SwarmEnv(s, 1)


def test_a_policy_label_is_refused_while_the_auction_is_on():
    env = droneos_swarm.SwarmEnv(scenario(), 1, recovery="cbba")
    finish(env)
    with pytest.raises(ValueError, match="recovery"):
        env.record(policy_sha256="a" * 64)
    env = droneos_swarm.SwarmEnv(scenario(), 1)
    finish(env)
    assert env.record(policy_sha256="a" * 64)["arm"] == "learned:" + "a" * 64


def test_batch_takes_a_layout_id_per_environment():
    batch = droneos_swarm.SwarmEnvBatch([scenario()] * 2, [1, 2], layout_ids=["line", "box"])
    batch.reset()
    dones = np.zeros(2, dtype=bool)
    while not dones.all():
        _, _, dones, _ = batch.step([{}, {}])
    assert [batch.record(i)["layout_id"] for i in range(2)] == ["line", "box"]
    with pytest.raises(ValueError, match="layout"):
        droneos_swarm.SwarmEnvBatch([scenario()], [1], layout_ids=["a", "b"])
