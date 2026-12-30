"""Python transport contracts and end-to-end checks for Econ finance studies."""

from __future__ import annotations

import json
from statistics import fmean
from typing import TYPE_CHECKING, cast

import numpy as np
import pandas as pd
import pytest

from finstack_quant import econ

if TYPE_CHECKING:
    from collections.abc import Callable

    from finstack_quant._wire import econ as wire


def _check_wire(name: str, result: object) -> None:
    payload = result.to_json() if hasattr(result, "to_json") else json.dumps(result, allow_nan=False)
    assert not json.loads(econ.schema.validate(f"{name}.schema.json", payload))["has_errors"]


def test_corrected_dcc_excludes_the_holdout_from_the_dated_history() -> None:
    spec: wire.DccSpec = json.loads(econ.schema.get("dcc_spec.schema.json"))["examples"][0]
    spec["corrected"] = True
    fit = econ.dcc(spec)
    assert fit["corrected"]
    assert fit["history"][0]["period"] == 1
    assert fit["history"][-1]["period"] == 21
    assert fit["forecasts"][0]["period"] == 22
    # Initial second moments and corrected profile in tests/reference/conditional_covariance.R.
    assert fit["history"][0]["covariance"][0] == pytest.approx(0.0007, abs=1e-14)
    assert fit["history"][0]["covariance"][3] == pytest.approx(0.00052380952380952, abs=1e-14)
    assert fit["target"][1] == pytest.approx(0.29182806782554, abs=1e-5)
    assert fit["forecasts"][0]["covariance"][1] == pytest.approx(0.00036472068448305, abs=1e-8)
    _check_wire("dcc_fit", fit)
    spec["constant"] = True
    with pytest.raises(ValueError, match="mutually exclusive"):
        econ.dcc(spec)


def test_joint_metrics_keep_paired_rows_with_numpy_fortran_layout_and_named_outputs() -> None:
    data = np.asfortranarray([[0, 1], [1, 4], [2, 7], [3, 10], [4, 13], [5, 16]], dtype=np.float64)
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
        assert all(row in data.tolist() for row in rows)
        # The callback is the caller input for this resampling API.
        result = {name: fmean(column) for name, column in zip(spec["names"], zip(*rows, strict=True), strict=True)}
        rows.clear()
        return result

    test = econ.joint_metric_test(data, metrics, spec)
    assert calls == 100
    assert data.shape == (6, 2)
    assert [m["name"] for m in test["metrics"]] == ["factor", "fund"]
    assert [m["estimate"] for m in test["metrics"]] == pytest.approx([8.5, 2.5])
    # NumPy PCG64, stream 0 and seed 42. Sample covariance of 99 circular
    # two-row block resample means in alphabetic metric order.
    np.testing.assert_allclose(
        test["covariance"],
        [
            [5.468975468975469, 1.8229918229918227],
            [1.8229918229918227, 0.6076639409972743],
        ],
        rtol=1e-12,
    )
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
    # Bailey–López de Prado threshold 0.157459830134575 and sample Sharpe
    # 0.442807442770048. Independent normal CDF on the moment-adjusted z.
    assert fit["probability"] == pytest.approx(0.7258569294798429)
    assert fit["p_value"] == pytest.approx(0.2741430705201571)
    _check_wire("deflated_sharpe", fit)
    losses = np.array([[-0.02, 0.02], [0.01, -0.01], [-0.04, 0.04], [0.03, -0.03], [-0.05, 0.05], [-0.01, 0.01]])
    spec: wire.SelectionSpec = {"names": ["long", "short"], "seed": 42, "block_length": 2, "replications": 99}
    for compare in (econ.reality_check, econ.spa_test):
        result = compare(np.zeros(6), losses, spec)
        assert result["differences"] == pytest.approx([0.013333333333333334, -0.013333333333333334])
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
    test = econ.wald_test(econ.LinearFit.from_json(fit.to_json()), {"restrictions": [[0, 1]], "targets": [1]})
    # Independent least squares with a Bartlett lag-one calendar kernel.
    assert fit.coefficients == pytest.approx([0.035714285714286, 1.547619047619048])
    assert test["differences"] == pytest.approx([0.547619047619048])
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
    assert rolling.end_periods == [9]
    assert fit.std_errors == pytest.approx([0.531536049344267, 0.105453796021851])
    assert rolling.std_errors[0] == pytest.approx([0.531536049344267, 0.105453796021851])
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
    # OLS on 31 AR(1) pairs gives phi 0.585668467251857.
    assert periods == pytest.approx(1.295598804077244)
    assert model["half_life"] == pytest.approx(0.647799402038622)
    _check_wire("reversion_report", report)
    with pytest.raises(TypeError):
        econ.ou_fit(levels, True)
    data = np.array([
        [10, 0],
        [14, 2],
        [17, 4],
        [23, 3],
        [23, 5],
        [29, 7],
        [34, 6],
        [35, 8],
        [40, 10],
        [40, 9],
        [40, 11],
        [45, 13],
        [41, 12],
        [45, 14],
        [43, 16],
        [46, 15],
        [50, 17],
        [48, 19],
        [48, 18],
        [54, 20],
        [59, 22],
        [59, 21],
        [56, 23],
        [59, 25],
        [63, 24],
        [64, 26],
        [69, 28],
        [69, 27],
        [74, 29],
        [79, 31],
        [76, 30],
        [76, 32],
        [74, 34],
        [78, 33],
        [81, 35],
        [87, 37],
        [87, 36],
        [93, 38],
        [98, 40],
        [99, 39],
        [104, 41],
        [104, 43],
        [104, 42],
        [109, 44],
        [105, 46],
        [109, 45],
        [107, 47],
        [110, 49],
        [114, 48],
        [112, 50],
        [112, 52],
        [118, 51],
        [123, 53],
        [123, 55],
        [120, 54],
        [123, 56],
        [127, 58],
        [128, 57],
        [133, 59],
        [133, 61],
        [138, 60],
        [143, 62],
        [140, 64],
        [140, 63],
    ])
    study = econ.spread_study(
        data, {"names": ["y", "x"], "periods": list(range(64)), "train_end": 31, "report": options}
    )
    pair = econ.engle_granger(data[:32, 0], data[:32, 1], {"lags": 1, "regression": "constant"})
    assert study.engle_granger == pair
    # NumPy least squares on the 32 training pairs. Hold out the final 32 rows.
    assert study.weights == pytest.approx([1.0, -1.9463082688889133])
    assert study.holdout_spread == pytest.approx([
        7.825518857776942,
        13.771827126665855,
        12.879210588888029,
        14.986594051110202,
        16.932902319999116,
        19.04028578222129,
        20.147669244443463,
        23.093977513332376,
        24.20136097555455,
        20.308744437776724,
        22.255052706665637,
        23.36243616888781,
        15.469819631109985,
        21.416127899998898,
        15.523511362221072,
        14.630894824443246,
        20.57720309333216,
        14.684586555554333,
        10.791970017776507,
        18.73827828666542,
        19.845661748887593,
        15.953045211109767,
        14.89935347999868,
        14.006736942220854,
        14.114120404443028,
        17.06042867333194,
        18.167812135554115,
        14.275195597776289,
        21.221503866665202,
        22.328887328887376,
        15.43627079110955,
        17.382579059998463,
    ])
    _check_wire("spread_study", study)
    fixed = econ.spread_study(
        data,
        {"names": ["y", "x"], "periods": list(range(64)), "train_end": 31, "report": options, "weights": [1.0, -2.0]},
    )
    # Fixed hedge y - 2x on the first holdout rows (74, 34) and (78, 33): 6 and 12.
    assert fixed.weights == [1.0, -2.0]
    assert fixed.holdout_spread[:2] == [6.0, 12.0]
    assert fixed.engle_granger == pair
    with pytest.raises(ValueError, match="Fixed hedge weights"):
        econ.spread_study(
            data,
            {
                "names": ["y", "x"],
                "periods": list(range(64)),
                "train_end": 31,
                "report": options,
                "weights": [0.0, -2.0],
            },
        )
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
    # One-period outcomes and independent Pearson and OLS calculations
    # on the four scores (0, 1, 2, 3) at each of three decisions.
    assert [r["outcome"] for r in panel["rows"]] == pytest.approx([
        0.01,
        -0.01,
        0.03,
        0.05,
        -0.02,
        0.02,
        0.01,
        0.03,
        0.01,
        0.03,
        0.05,
        0.02,
    ])
    assert [r["ic"] for r in results.delays[0]["dates"]] == pytest.approx([
        0.8,
        0.8366600265340756,
        0.37796447300922725,
    ])
    np.testing.assert_allclose(
        [r["coefficients"] for r in premia["delays"][0]["dates"]],
        [[-0.004, 0.016], [-0.011, 0.014], [0.02, 0.005]],
        rtol=0,
        atol=1e-14,
    )
    with pytest.raises(ValueError, match="signal"):
        econ.signal_study(stored, {"signal": "missing", "quantiles": 2, "bandwidth": 0})


def test_risk_diagnostics_and_saved_volatility_forecast() -> None:
    y: list[float] = [-1, 0, 1, 0, -1, 1, 10, -11, 8, -9, 10, -6, 1, -1, 0, 1, -1, 0, 8, -11, 11, -9, 8, -9]
    _check_wire("arch_lm_test", econ.arch_lm(y, {"lags": 2}))
    _check_wire("distribution_fit", econ.distribution_fit(y, {"family": "normal", "seed": 42, "replications": 19}))
    regime = econ.regime({"y": y, "names": [], "x": [], "lags": 0, "train_rows": len(y)})
    _check_wire("regime_fit", regime)
    report = econ.report({"model": {"kind": "regime", "fit": regime, "response": "y"}})
    assert report.equations == ["y [state 1]", "y [state 2]"]
    assert report.terms == ["intercept"]
    assert report.coefficient_band == "unavailable"
    assert report.to_arrow().to_dict()["std_error"] == [None, None]
    assert regime.durations[0] * regime.transition[0][1] == pytest.approx(1.0)
    assert regime.durations[1] * regime.transition[1][0] == pytest.approx(1.0)
    shocks = [0.2, -0.1, 0.1, -0.3, 0.2, -0.2, 2.0, -1.5, 1.7, -1.9, 1.2, -1.0]
    shocks += [0.4, -0.3, 0.3, -0.2, 0.3, -0.2, 1.6, -1.3, 1.9, -1.6, 1.3, -1.0]
    shocks += [0.3, -0.5, 0.2, -0.2, 0.3, -0.2, 0.2, -0.3]
    fit = econ.garch(shocks, {})
    forecast = econ.volatility_forecast(econ.GarchFit.from_json(fit.to_json()), {"horizon": 2, "seed": 42})
    # Independent Newton solution on the beta=0 face, with positive
    # profile derivative into the interior. Allow 1 ppm solver error.
    assert fit.next_variance == pytest.approx(0.439415032889543, rel=1e-6)
    assert forecast["variance"] == pytest.approx([0.439415032889543, 0.636187498563894], rel=1e-6)
    _check_wire("garch_fit", fit)
    _check_wire("volatility_forecast", forecast)
    with pytest.raises(ValueError, match="squared shocks"):
        econ.garch([0.01, -0.01] * 6, {})


def test_signed_risk_replay_matches_prepared_forecasts() -> None:
    actual = np.array([-0.04, 0.01, 0.02, -0.05, 0.01, 0.02, 0.03, -0.06])
    replay = econ.risk_replay(
        actual, {"periods": list(range(1, 9)), "confidence": 0.95, "window": 4, "model": "historical"}
    )
    assert replay.failed == 0
    forecasts = replay.forecasts
    assert [row["breached"] for row in forecasts] == [False, False, False, True]
    # Four-point type-7 5th percentiles. Each lower 5% tail lies entirely
    # in its minimum observation (-5%).
    var = [-0.0485, -0.041, -0.041, -0.041]
    es = [-0.05, -0.05, -0.05, -0.05]
    estimates: list[float] = []
    tails: list[float] = []
    for row in forecasts:
        assert row["var"] is not None
        assert row["es"] is not None
        estimates.append(row["var"])
        tails.append(row["es"])
    assert estimates == pytest.approx(var)
    assert tails == pytest.approx(es)
    direct = econ.risk_backtest(actual[4:], var, es, {"confidence": 0.95})
    assert direct["mean_exceedance"] == pytest.approx(0.019, abs=1e-15)
    assert replay.backtest is not None
    assert replay.backtest["mean_exceedance"] == pytest.approx(0.019, abs=1e-15)
    # Check lossless routing of the already verified, unrounded inputs.
    assert econ.risk_backtest(actual[4:], estimates, tails, {"confidence": 0.95}) == replay.backtest
    _check_wire("risk_replay", replay)
    coverage = econ.risk_backtest(actual[4:], var, None, {"confidence": 0.95})
    assert coverage["joint_calibration"]["unavailable"]
    with pytest.raises(ValueError, match="ES"):
        econ.risk_backtest(actual, [-0.05] * 8, [-0.03] * 8, {"confidence": 0.95})


def test_formation_and_prior_only_spread_signals() -> None:
    # Exact rebased paths, linear spreads and two-point population moments.
    prices = [[2, 4, 8], [4, 4, 16], [2, 6, 8]]
    names = ["a", "b", "c"]
    assert econ.pair_distances(prices, names) == [[0, 1.25, 0], [1.25, 0, 1.25], [0, 1.25, 0]]
    assert econ.basket_spread([[2, 1, 1], [6, 2, 2], [5, 1, 1]], [1, -1, -1]) == [0, 2, 3]
    assert econ.spread_scores([0, 2], [4, 2, 0]) == [3, 1, -1]
    assert econ.rolling_spread_scores([0, 2, 4, 2, 0], 2) == [3, -1, -3]
    assert econ.band_positions([3, 3, 1, 2, 1, 0.5, -2, -1, 3, 0, -2], 2, 0.5) == [
        0,
        0,
        0,
        -1,
        -1,
        0,
        1,
        1,
        0,
        0,
        1,
    ]
    # Independent NumPy VAR projection documented in econ/tests/diagnostic.rs.
    x = [
        [1, 2, 4],
        [2, 4, 3],
        [3, 5, 6],
        [5, 2, 2],
        [2, 7, 8],
        [6, 8, 4],
        [9, 2, 1],
        [4, 8, 7],
        [3, 9, 6],
        [7, 3, 4],
        [8, 7, 3],
        [2, 8, 2],
    ]
    assert econ.least_predictable_basket(x, names) == pytest.approx(
        [0.8015241554693517, -0.306518611947481, 1.0], abs=1e-10, rel=0
    )
    spec: wire.BasketSpec = {
        "names": ["a", "b", "c"],
        "grid": [-2, -1, 0, 1, 2],
        "gross_units": 4,
        "max_net_units": 0,
        "max_legs": 3,
        "min_std": 1.5,
        "max_std": 2.0,
        "exposures": [{"loadings": [1, 2, -1], "lower": 0, "upper": 1}],
        "turnover": {"previous_units": [2, 0, -2], "max_units": 2},
    }
    fit = econ.constrained_basket(x, spec)
    _check_wire("basket_spec", spec)
    _check_wire("basket_fit", fit)
    assert fit["units"] == [2, -1, -1]
    assert fit["weights"] == [0.5, -0.25, -0.25]
    assert fit["feasible"] == 2
    assert fit["turnover_units"] == 2
    assert fit["exposures"] == [0.25]
    assert fit["spread_std"] == pytest.approx(1.9402223609466405, abs=1e-10, rel=0)
    assert fit["predictability"] == pytest.approx(0.17622251878464326, abs=1e-10, rel=0)
    assert fit["lower_bound"] == pytest.approx(5.656469250114321e-05, abs=1e-10, rel=0)
    with pytest.raises(ValueError, match="No feasible"):
        econ.constrained_basket(x, {**spec, "max_std": 1.6})
    with pytest.raises(ValueError, match="strictly positive"):
        econ.pair_distances([[1, 0], [1, 2]], ["a", "b"])
    with pytest.raises(ValueError, match="column"):
        econ.basket_spread(prices, [1, -1])
    with pytest.raises(ValueError, match="exit"):
        econ.band_positions([1, 2], 2, 2)
    with pytest.raises(TypeError):
        econ.rolling_spread_scores([1, 2, 3], True)


def test_relative_value_methods_match_independent_r_controls() -> None:
    # Fixed controls and matrix conventions in econ/PAIRS_AND_BASKETS.md.
    names = ["a", "b", "c"]
    x = [
        [1, 2, 4],
        [2, 4, 3],
        [3, 5, 6],
        [5, 2, 2],
        [2, 7, 8],
        [6, 8, 4],
        [9, 2, 1],
        [4, 8, 7],
        [3, 9, 6],
        [7, 3, 4],
        [8, 7, 3],
        [2, 8, 2],
    ]
    fit = econ.partial_cointegration(
        [4, 3, 6, 2, 8, 4, 1, 7, 6, 4, 3, 2],
        [1, 2, 3, 5, 2, 6, 9, 4, 3, 7, 8, 2],
        10,
        [-0.5, 0, 0.5, 0.8],
        [0, 0.25, 0.5, 0.75, 1],
    )
    _check_wire("partial_fit", fit)
    assert fit["beta"] == pytest.approx(-0.8045834294976081, abs=1e-10, rel=0)
    assert fit["transient"][-1] == pytest.approx(-2.5578732166837388, abs=1e-10, rel=0)
    vine = econ.vine_scores(x, names, 8)
    _check_wire("vine_fit", vine)
    assert vine["probabilities"] == pytest.approx(
        [0.03240930771717486, 0.9523310919275578, 0.3216816268178831, 0.00002864147309422478], abs=1e-10, rel=0
    )
    assert econ.ou_passage(-0.5, 1, 0, 1, 1) == pytest.approx(4.731392761083201, abs=1e-10, rel=0)
    cycle = econ.ou_thresholds(0, 1, 1, 0.5)
    _check_wire("ou_bands", cycle)
    assert cycle["exit"] == pytest.approx(0.7786247197212174, abs=1e-10, rel=0)
    sparse = econ.sparse_basket(x, {"names": names, "max_legs": 2, "search": "forward"})
    _check_wire("sparse_fit", sparse)
    assert sparse["selected"] == ["a", "c"]
    assert sparse["weights"] == pytest.approx([0.7306148841409833, 0, 1], abs=1e-10, rel=0)
    groups = econ.pair_clusters(x, names, 0.501)
    _check_wire("cluster_fit", groups)
    assert groups["labels"] == [0, 1, 0]
    assert econ.kernel_residuals(x, names, 8, 1, 0.1) == pytest.approx(
        [-0.9110789199625691, 2.294582199709977, 0.0655166667022824, -5.732742407865034], abs=1e-10, rel=0
    )
    with pytest.raises(TypeError):
        econ.vine_scores(x, names, True)
    with pytest.raises(ValueError, match="Invalid kernel"):
        econ.kernel_residuals(x, names, 8, 1, 0)
    with pytest.raises(ValueError, match="round-trip cost"):
        econ.ou_thresholds(0, 1, 1, 0)


def test_four_leg_vine_and_exhaustive_subset_selection() -> None:
    # R controls in PAIRS_AND_BASKETS.md. The last four rows are out of sample for the vine.
    panel = [
        [3, 3, 11, 13],
        [18, 16, 1, 6],
        [2, 2, 12, 9],
        [5, 15, 2, 16],
        [12, 3, 17, 8],
        [13, 9, 12, 7],
        [10, 7, 3, 10],
        [6, 9, 18, 17],
        [10, 4, 15, 18],
        [10, 2, 3, 8],
        [6, 12, 18, 10],
        [16, 9, 17, 11],
        [16, 11, 6, 17],
        [3, 7, 10, 12],
        [4, 13, 8, 2],
        [3, 5, 10, 13],
    ]
    names = ["a", "b", "c", "d"]
    manual: wire.VineSpec = {
        "names": names,
        "training": 12,
        "student_df": 5,
        "selection": {
            "mode": "per_edge",
            "families": [["student_t", "gaussian", "frank"], ["student_t", "clayton"], ["gumbel"]],
        },
    }
    automatic: wire.VineSpec = {
        "names": names,
        "training": 12,
        "student_df": 5,
        "selection": {
            "mode": "automatic",
            "families": [
                "independence",
                "gaussian",
                "student_t",
                "clayton",
                "gumbel",
                "frank",
                "clayton90",
                "clayton180",
                "clayton270",
                "gumbel90",
                "gumbel180",
                "gumbel270",
            ],
        },
    }
    fixed = econ.mixed_vine(panel, manual)
    selected = econ.mixed_vine(panel, automatic)
    _check_wire("vine_spec", manual)
    _check_wire("vine_spec", automatic)
    _check_wire("mixed_vine_fit", fixed)
    _check_wire("mixed_vine_fit", selected)
    assert fixed["edges"][0][0]["family"] == "student_t"
    assert fixed["probabilities"] == pytest.approx(
        [0.9909265943529148, 0.3530410737594892, 0.00056771015505181, 0.4339093556042225], abs=5e-7, rel=0
    )
    assert selected["edges"][0][2]["family"] == "clayton90"
    assert selected["edges"][2][0]["family"] == "independence"
    assert selected["probabilities"][1] == pytest.approx(0.224218110376211, abs=5e-7, rel=0)
    spec: wire.SparseSpec = {"names": names, "max_legs": 3, "search": "exhaustive"}
    fit = econ.sparse_basket(panel, spec)
    _check_wire("sparse_spec", spec)
    _check_wire("sparse_fit", fit)
    assert fit["evaluated"] == [6, 4]
    assert fit["supports"] == [["a", "d"], ["b", "c", "d"]]
    assert fit["path"] == pytest.approx([0.044352403972117, 0.0118652883755105], abs=1e-10, rel=0)
    with pytest.raises(ValueError, match="triangular"):
        econ.mixed_vine(panel, {**manual, "selection": {"mode": "per_edge", "families": [["student_t"]]}})
    with pytest.raises(ValueError, match="student_df"):
        econ.mixed_vine(panel, {**automatic, "student_df": 2})
