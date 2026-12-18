"""Python transport contracts and end-to-end checks for Econ finance studies."""

from __future__ import annotations

import json
from typing import TYPE_CHECKING, cast

import numpy as np
import pandas as pd
import pytest

from finstack_quant import econ

if TYPE_CHECKING:
    from collections.abc import Callable

    from finstack_quant._wire import econ as wire


def _check_wire(name: str, result: object) -> None:
    payload = json.dumps(result, allow_nan=False)
    assert json.loads(econ.schema.validate(f"{name}.schema.json", payload)) == []


def test_joint_metrics_keep_paired_rows_with_numpy_fortran_layout_and_named_outputs() -> None:
    data = np.asfortranarray([[x, 3 * x + 1] for x in range(6)], dtype=np.float64)
    spec: wire.JointMetricSpec = {
        "names": ["fund", "factor"],
        "seed": 42,
        "block_length": 2,
        "replications": 99,
        "null_values": {"factor": 8.5, "fund": 2.5},
        "alternative": "greater",
    }
    calls = 0

    def metrics(rows: list[list[float]]) -> dict[str, float]:
        nonlocal calls
        calls += 1
        assert len(rows) == 6
        assert all(b == 3 * a + 1 for a, b in rows)
        result = {name: sum(row[i] for row in rows) / len(rows) for i, name in enumerate(spec["names"])}
        rows.clear()
        return result

    test = econ.joint_metric_test(data, metrics, spec)
    assert calls == 100
    assert data.shape == (6, 2)
    assert [m["name"] for m in test["metrics"]] == ["factor", "fund"]
    assert [m["estimate"] for m in test["metrics"]] == pytest.approx([8.5, 2.5])
    assert test["covariance"][0][1] == pytest.approx(3 * test["covariance"][1][1])
    for item in test["metrics"]:
        assert item["adjusted_p_value"] >= item["p_value"]
        assert item["upper"] is None
    _check_wire("joint_metric_test", test)
    assert test == econ.joint_metric_test(pd.DataFrame(data), metrics, spec)


def test_scalar_joint_metric_matches_seeded_metric_test() -> None:
    data = np.arange(5.0)
    test = econ.joint_metric_test(
        data[:, None],
        lambda rows: sum(row[0] for row in rows),
        {"names": ["x"], "seed": 42, "block_length": 2, "level": 0.75, "replications": 9, "null_values": {"value": 7}},
    )
    assert test["metrics"][0]["p_value"] == pytest.approx(0.6)
    assert test["metrics"][0]["adjusted_p_value"] == pytest.approx(0.6)
    assert econ.adjust_p_values(pd.Series([0.03, 0.01, 0.5]), "holm") == pytest.approx([0.06, 0.03, 0.5])


def test_joint_metric_callback_propagates_original_exception_and_stops() -> None:
    data = [[1], [2], [3], [4]]
    error = LookupError("unknown return series")
    calls = 0

    def fail(rows: list[list[float]]) -> float:
        nonlocal calls
        calls += 1
        if calls == 2:
            raise error
        return rows[0][0]

    with pytest.raises(LookupError) as caught:
        econ.joint_metric_test(data, fail, {"names": ["x"], "seed": 42, "block_length": 1})
    assert caught.value is error
    assert calls == 2


def test_joint_metric_rejects_misalignment_and_invalid_callbacks() -> None:
    data = np.arange(8.0).reshape(4, 2)
    spec: wire.JointMetricSpec = {"names": ["x", "y"], "seed": 42, "block_length": 1}

    async def pending(rows: list[list[float]]) -> float:
        return rows[0][0]

    with pytest.raises(ValueError, match="column"):
        econ.joint_metric_test(data.T, lambda rows: rows[0][0], spec)
    with pytest.raises(ValueError, match="masked"):
        econ.joint_metric_test(np.ma.masked_equal(data, 2), lambda rows: rows[0][0], spec)
    with pytest.raises(TypeError, match="synchronous"):
        econ.joint_metric_test(data, cast("Callable[[list[list[float]]], float]", pending), spec)
    with pytest.raises(TypeError):
        econ.joint_metric_test(data, lambda _: {"bad": True}, spec)
    with pytest.raises(TypeError):
        econ.joint_metric_test(data, lambda _: cast("float", np.array(2.0)), spec)
    with pytest.raises(ValueError, match="finite"):
        econ.joint_metric_test(data, lambda _: {"bad": np.nan}, spec)
    labels = iter(["x", "y"])
    with pytest.raises(ValueError, match="labels"):
        econ.joint_metric_test(data, lambda _: {next(labels): 1.0}, spec)


def test_selection_uses_loss_columns_in_declared_order() -> None:
    excess = np.array([0.02, -0.01, 0.04, -0.03, 0.05, 0.01])
    fit = econ.deflated_sharpe(excess, {"effective_trials": 10, "trial_std_dev": 0.1})
    assert fit["probability"] + fit["p_value"] == pytest.approx(1.0)
    _check_wire("deflated_sharpe", fit)
    losses = np.column_stack((-excess, excess))
    spec: wire.SelectionSpec = {"names": ["long", "short"], "seed": 42, "block_length": 2, "replications": 99}
    for compare in (econ.reality_check, econ.spa_test):
        result = compare(np.zeros(6), losses, spec)
        assert result["differences"] == pytest.approx([excess.mean(), -excess.mean()])
        _check_wire("selection_test", result)
        with pytest.raises(ValueError, match="columns"):
            compare(np.zeros(6), losses.T, spec)


def test_rolling_hac_and_joint_restrictions_reuse_saved_fit() -> None:
    x = np.arange(1, 9, dtype=float)[:, None]
    y = [1, 4, 3, 8, 9, 8, 10, 13]
    periods = [1, 3, 4, 5, 6, 7, 8, 9]
    spec: wire.LinearSpec = {
        "names": ["x"],
        "intercept": True,
        "level": 0.95,
        "covariance": {"hac": {"kernel": "bartlett", "bandwidth": 1}},
        "periods": periods,
    }
    fit = econ.linear(x, y, spec)
    test = econ.wald_test(json.loads(json.dumps(fit)), {"restrictions": [[0, 1]], "targets": [1]})
    assert test["differences"][0] == pytest.approx(fit["coefficients"][1] - 1.0)
    _check_wire("wald_test", test)
    rolling = econ.rolling_linear(
        x,
        y,
        {
            "names": ["x"],
            "intercept": True,
            "level": 0.95,
            "window": 8,
            "bandwidth": 1,
            "kernel": "bartlett",
            "periods": periods,
        },
    )
    assert rolling["end_periods"] == [9]
    assert rolling["std_errors"][0] == pytest.approx(fit["std_errors"])
    classical: wire.LinearSpec = {"names": ["x"], "intercept": True, "level": 0.95, "covariance": "classical"}
    _check_wire("chow_test", econ.chow_test(x, y, 4, classical))
    _check_wire("cusum_test", econ.cusum_test(econ.linear(x, y, classical)))
    with pytest.raises(TypeError):
        econ.chow_test(x, y, True, classical)


def test_reversion_components_match_report_and_frozen_weights() -> None:
    bp = [10, 12, 13, 17, 15, 19, 22, 21, 24, 22, 20, 23, 17, 19, 15, 16]
    bp += [18, 14, 12, 16, 19, 17, 12, 13, 15, 14, 17, 15, 18, 21, 16, 14]
    levels = np.array(bp, dtype=float)
    options: wire.ReversionSpec = {
        "lags": 1,
        "bandwidth": 2,
        "max_lag": 5,
        "horizons": [2, 4],
        "regression": "constant",
        "interval": {"seed": 42, "replications": 99},
    }
    report = econ.reversion_report(levels, options)
    assert report["kpss"] == econ.kpss(levels, {"bandwidth": 2, "regression": "constant"})
    assert report["variance_ratio"] == econ.variance_ratio(levels, range(2, 5, 2))
    with pytest.raises(TypeError):
        econ.variance_ratio(levels, [2, True])
    with pytest.raises(OverflowError):
        econ.variance_ratio(levels, [2, -1])
    assert report["half_life_interval"] == econ.half_life_interval(levels, options["interval"])
    model = econ.ou_fit(levels, 0.5)
    periods = econ.mean_reversion(levels)["half_life"]
    assert periods is not None
    assert model["half_life"] == pytest.approx(0.5 * periods)
    _check_wire("reversion_report", report)
    with pytest.raises(TypeError):
        econ.ou_fit(levels, True)
    data = np.array([[2 * i + levels[i % 32], i + ((i * 7) % 3)] for i in range(64)])
    study = econ.spread_study(
        data, {"names": ["y", "x"], "periods": list(range(64)), "train_end": 31, "report": options}
    )
    pair = econ.engle_granger(data[:32, 0], data[:32, 1], {"lags": 1, "regression": "constant"})
    assert study["engle_granger"] == pair
    assert data[32:] @ study["weights"] == pytest.approx(study["holdout_spread"])
    _check_wire("spread_study", study)
    basket = econ.johansen(data, {"names": ["y", "x"], "lags": 2, "regression": "constant"})
    assert len(basket["vectors"]) == 2
    _check_wire("johansen_test", basket)


def test_frozen_signal_study_consumes_third_party_and_dated_panels() -> None:
    spec: wire.ForwardSpec = json.loads(econ.schema.get("forward_spec.schema.json"))["examples"][0]
    panel = econ.forward_returns(spec)
    stored = json.loads(json.dumps(panel))
    results = econ.signal_study(stored, {"signal": "score", "quantiles": 2, "bandwidth": 0})
    premia = econ.fama_macbeth(stored, {"bandwidth": 0})
    _check_wire("forward_returns", panel)
    _check_wire("signal_study", results)
    _check_wire("fama_macbeth_fit", premia)
    assert len(results["delays"][0]["dates"]) == len(premia["delays"][0]["dates"]) == 3
    with pytest.raises(ValueError, match="signal"):
        econ.signal_study(stored, {"signal": "missing", "quantiles": 2, "bandwidth": 0})


def test_risk_diagnostics_and_saved_volatility_forecast() -> None:
    y = [-1, 0, 1, 0, -1, 1, 10, -11, 8, -9, 10, -6, 1, -1, 0, 1, -1, 0, 8, -11, 11, -9, 8, -9]
    _check_wire("arch_lm_test", econ.arch_lm(y, {"lags": 2}))
    _check_wire("distribution_fit", econ.distribution_fit(y, {"family": "normal", "seed": 42, "replications": 19}))
    assert not hasattr(econ, "markov_switching")
    regime = econ.regime({"y": y, "names": [], "x": [], "lags": 0, "train_rows": len(y)})
    _check_wire("regime_fit", regime)
    assert regime["durations"][0] * regime["transition"][0][1] == pytest.approx(1.0)
    assert regime["durations"][1] * regime["transition"][1][0] == pytest.approx(1.0)
    shocks = [0.2, -0.1, 0.1, -0.3, 0.2, -0.2, 2.0, -1.5, 1.7, -1.9, 1.2, -1.0]
    shocks += [0.4, -0.3, 0.3, -0.2, 0.3, -0.2, 1.6, -1.3, 1.9, -1.6, 1.3, -1.0]
    shocks += [0.3, -0.5, 0.2, -0.2, 0.3, -0.2, 0.2, -0.3]
    fit = econ.garch(shocks, {})
    forecast = econ.volatility_forecast(json.loads(json.dumps(fit)), {"horizon": 2, "seed": 42})
    assert forecast["variance"][0] == pytest.approx(fit["next_variance"])
    _check_wire("garch_fit", fit)
    _check_wire("volatility_forecast", forecast)
    with pytest.raises(ValueError, match="squared shocks"):
        econ.garch([0.01, -0.01] * 6, {})


def test_signed_risk_replay_matches_prepared_forecasts() -> None:
    actual = np.array([-0.04, 0.01, 0.02, -0.05, 0.01, 0.02, 0.03, -0.06])
    replay = econ.risk_replay(
        actual, {"periods": list(range(1, 9)), "confidence": 0.95, "window": 4, "model": "historical"}
    )
    assert replay["failed"] == 0
    forecasts = replay["forecasts"]
    assert [row["breached"] for row in forecasts] == [False, False, False, True]
    var = [row["var"] for row in forecasts if row["var"] is not None]
    es = [row["es"] for row in forecasts if row["es"] is not None]
    assert econ.risk_backtest(actual[4:], var, es, {"confidence": 0.95}) == replay["backtest"]
    _check_wire("risk_replay", replay)
    coverage = econ.risk_backtest(actual[4:], var, None, {"confidence": 0.95})
    assert coverage["joint_calibration"]["unavailable"]
    with pytest.raises(ValueError, match="ES"):
        econ.risk_backtest(actual, [-0.05] * 8, [-0.03] * 8, {"confidence": 0.95})
