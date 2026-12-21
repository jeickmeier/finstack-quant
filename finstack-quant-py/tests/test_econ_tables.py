"""Table views of econ results: each table lays out the result the function returned."""

from __future__ import annotations

import json
import math

import pytest

from finstack_quant import econ

SCHEDULE = {
    "id": "q3",
    "issuer": "A",
    "target": "revenue",
    "unit": "USDm",
    "origin": 2,
    "origin_end": 180,
    "period": 3,
    "period_end": 270,
    "decision": 180,
    "cutoff": 179,
    "slot": "review",
    "scenario": "base",
    "cohort": "industrial",
}


def _path(name: str, mean: list[float]) -> dict:
    return {
        "name": name,
        "names": ["output", "rate"],
        "first": 12,
        "mean": mean,
        "covariance": [],
        "lags": 1,
        "spectral_radius": 0.5,
        "coefficients": [],
        "innovation_covariance": [],
        "innovations": [],
        "n_obs": 0,
        "restrictions": [],
        "fixed_parameters": True,
    }


def test_conditional_var_table_unstacks_quarter_major_means() -> None:
    # Means are stored quarter-major: (output, rate) for quarter 12, then 13.
    fit = {
        "paths": [_path("base", [0.01, 0.04, 0.02, 0.05]), _path("downside", [-0.01, 0.06, -0.02, 0.07])],
        "warnings": [],
    }
    table = econ.conditional_var_table(fit).to_pandas()
    assert table.columns.tolist() == ["path", "period", "output", "rate"]
    assert table.values.tolist() == [
        ["base", 12, 0.01, 0.04],
        ["base", 13, 0.02, 0.05],
        ["downside", 12, -0.01, 0.06],
        ["downside", 13, -0.02, 0.07],
    ]
    with pytest.raises(ValueError, match="whole quarters"):
        econ.conditional_var_table({"paths": [_path("base", [0.01, 0.04, 0.02])], "warnings": []})


def test_ardl_simulation_table_reads_each_step() -> None:
    step = {
        "period": 13,
        "p10": -1.0,
        "p50": 2.0,
        "p90": 5.0,
        "distribution": {
            "negative_frequency": 0.25,
            "seed": 7,
            "replications": 8,
            "successful": 8,
            "blocks": 4,
            "failures": {},
            "draws": None,
        },
    }
    table = econ.ardl_simulation_table({"steps": [step], "residual_dependence": None}).to_pandas()
    assert table.values.tolist() == [[13, -1.0, 2.0, 5.0, 0.25, 8, 8]]


def _evaluation(policy: str) -> dict:
    return econ.evaluate_forecasts({
        "as_of": 400,
        "policy": policy,
        "models": ["challenger", "management"],
        "schedule": [SCHEDULE],
        "forecasts": [
            {"schedule_id": "q3", "model": "management", "issued": 179, "value": 110},
            {"schedule_id": "q3", "model": "challenger", "issued": 178, "value": 101},
        ],
        "actuals": [
            {"id": "initial", "issuer": "A", "target": "revenue", "period": 3, "available": 280, "value": 100},
            {"id": "restated", "issuer": "A", "target": "revenue", "period": 3, "available": 300, "value": 104},
        ],
    })


def test_forecast_tables_follow_the_release_policy() -> None:
    # Errors are forecast minus the selected actual: 101 - 100, 110 - 100 on the
    # first release and 101 - 104, 110 - 104 on the restated one.
    first = econ.forecast_errors_table(_evaluation("first")).to_pandas().set_index("model")
    latest = econ.forecast_errors_table(_evaluation("latest")).to_pandas().set_index("model")
    assert first["error"].tolist() == [1.0, 10.0]
    assert first["actual"].tolist() == ["initial", "initial"]
    assert latest["error"].tolist() == [-3.0, 6.0]
    assert latest["actual"].tolist() == ["restated", "restated"]
    scores = econ.forecast_scores_table(_evaluation("first")).to_pandas()
    assert scores[["model", "bias", "mae", "matched"]].values.tolist() == [
        ["challenger", 1.0, 1.0, 1],
        ["management", 10.0, 10.0, 1],
    ]


def test_event_reviews_table_lists_each_rule() -> None:
    # Capacity one: the model reviews A (event 10 days after the decision); policy flags B.
    common = {"decision": "2025-01-01", "maturity": "2025-01-31", "segment": "trade", "vintage": "2025Q1"}
    result = econ.evaluate_events({
        "as_of": "2025-01-31",
        "capacity": 1,
        "outcome": "deterioration",
        "rows": [
            {**common, "entity": "A", "probability": 0.8, "policy_flag": False, "event_date": "2025-01-11"},
            {**common, "entity": "B", "probability": 0.2, "policy_flag": True},
        ],
    })
    table = econ.event_reviews_table(result).to_pandas()
    overall = table[table["dimension"] == "overall"].set_index("rule")
    assert overall.loc["model", ["reviewed", "hits", "false_alerts", "missed"]].tolist() == [1, 1, 0, 0]
    assert overall.loc["model", "mean_lead_days"] == 10.0
    assert overall.loc["policy", ["reviewed", "hits", "false_alerts", "missed"]].tolist() == [1, 0, 1, 1]
    assert table[table["dimension"] == "segment"]["group"].unique().tolist() == ["trade"]


def test_variance_ratio_and_reversion_tables() -> None:
    ratios = econ.variance_ratio_table({
        "n_obs": 50,
        "tests": [
            {"horizon": 4, "ratio": 0.5, "statistic": -2.0, "p_value": 0.04, "adjusted_p_value": 0.08},
            {"horizon": 2, "ratio": 0.75, "statistic": -1.0, "p_value": 0.3, "adjusted_p_value": 0.3},
        ],
    }).to_pandas()
    assert ratios.values.tolist() == [[4, 0.5, -2.0, 0.04, 0.08], [2, 0.75, -1.0, 0.3, 0.3]]
    spread = [10, 12, 13, 17, 15, 19, 22, 21, 24, 22, 20, 23, 17, 19, 15, 16]
    spec = {
        "lags": 1,
        "bandwidth": 2,
        "max_lag": 5,
        "horizons": [2, 4],
        "regression": "constant",
        "interval": {"seed": 42},
    }
    report = econ.reversion_report(spread, spec)
    row = econ.reversion_table(report).to_pandas().iloc[0]
    assert row["current"] == 16.0
    assert row["evidence"] == report["evidence"]
    assert row["half_life"] == report["reversion"]["half_life"]
    assert row["hurst"] == report["hurst"]["exponent"]


def test_signal_and_premia_tables_by_delay() -> None:
    # Outcomes rise one for one with the signal: IC 1, premium 0.01 per unit.
    rows = [
        {"entity": e, "period": 1, "delay": 0, "values": [i], "outcome": y}
        for e, i, y in [("A", 0, 0.0), ("B", 1, 0.01), ("C", 2, 0.02)]
    ]
    panel = {"names": ["x"], "horizon": 1, "rows": rows}
    study = econ.signal_study_table(
        econ.signal_study(panel, {"signal": "x", "quantiles": 2, "bandwidth": 0})
    ).to_pandas()
    assert study["delay"].tolist() == [0]
    assert math.isclose(study["ic"][0], 1.0, abs_tol=1e-12)
    premia = econ.fama_macbeth_table(econ.fama_macbeth(panel, {"bandwidth": 0})).to_pandas()
    assert premia["name"].tolist()[1:] == ["x"]
    assert math.isclose(premia.set_index("name").loc["x", "mean"], 0.01, abs_tol=1e-12)


def test_vecm_table_unstacks_horizon_major_forecasts() -> None:
    # Forecasts are stored horizon-major: (issuer, index) for step 1, then 2, then 3.
    spec = json.loads(econ.schema.get("vecm_spec.schema.json"))["examples"][0]
    real = econ.vecm(spec)
    real["forecasts"] = [822.0, 399.0, 839.0, 407.0, 853.0, 413.0]
    table = econ.vecm_table(real).to_pandas()
    assert table.columns.tolist() == ["step", "issuer", "index"]
    assert table.values.tolist() == [[1, 822.0, 399.0], [2, 839.0, 407.0], [3, 853.0, 413.0]]
    real["forecasts"] = None
    assert econ.vecm_table(real).to_pandas().empty


def test_predictive_and_event_study_tables_list_each_row() -> None:
    fit = {
        "names": ["spread"],
        "horizon": 1,
        "n_obs": 10,
        "rho": 0.9,
        "bandwidth": 2,
        "coefficients": [0.1],
        "covariance": None,
        "std_errors": None,
        "wald": None,
        "p_value": None,
        "unavailable": "test",
        "ordinary": [0.0, 0.1],
        "forecasts": [{"origin": 5, "target": 6, "training": 4, "forecast": 0.02, "benchmark": 0.01, "actual": 0.03}],
        "out_of_sample_r2": None,
        "comparison_unavailable": None,
        "directional_accuracy": 1.0,
    }
    assert econ.predictive_table(fit).to_pandas().values.tolist() == [[5, 6, 4, 0.02, 0.01, 0.03]]
    events = {
        "events": [
            {
                "issuer": "A",
                "session": 51,
                "overlaps": False,
                "estimation_sessions": [8, 47],
                "coefficients": [0.0, 0.85],
                "abnormal": [0.0, 0.004, 0.0],
                "car": 0.004,
                "unavailable": None,
            }
        ],
        "matched": 1,
        "mean_car": 0.004,
        "std_error": None,
        "lower": None,
        "upper": None,
        "p_value": None,
        "unavailable": "one event",
        "warnings": [],
    }
    table = econ.event_study_table(events).to_pandas()
    assert table[["issuer", "session", "beta", "car"]].values.tolist() == [["A", 51, 0.85, 0.004]]


def test_vecm_accepts_levels_as_date_rows() -> None:
    spec = json.loads(econ.schema.get("vecm_spec.schema.json"))["examples"][0]
    assert all(len(row) == 2 for row in spec["levels"])
    ragged = {**spec, "levels": [*spec["levels"][:-1], [1.0]]}
    with pytest.raises(ValueError, match="one value per series"):
        econ.vecm(ragged)


def test_var_fevd_table_lists_each_horizon_and_response() -> None:
    # Hand-made shares (horizon, response, shock): two series, two horizons.
    fit = json.loads(econ.schema.get("var_fit.schema.json"))["examples"][0]
    names = fit["spec"]["names"][:2]
    fit["spec"]["names"] = names
    fit["fevd"] = [1.0, 0.0, 0.25, 0.75, 0.9, 0.1, 0.3, 0.7]
    table = econ.var_fevd_table(fit).to_pandas()
    assert table.columns.tolist() == ["horizon", "response", *names]
    assert table.values.tolist() == [
        [1, names[0], 1.0, 0.0],
        [1, names[1], 0.25, 0.75],
        [2, names[0], 0.9, 0.1],
        [2, names[1], 0.3, 0.7],
    ]


def test_equilibrium_table_unstacks_period_major_levels() -> None:
    fit = json.loads(econ.schema.get("equilibrium_fit.schema.json"))["examples"][0]
    fit["variables"] = ["a", "b"]
    fit["periods"] = 2
    fit["simulation"] = [100.0, 60.0, 97.0, 58.0]
    table = econ.equilibrium_table(fit).to_pandas()
    assert table.values.tolist() == [[0, 100.0, 60.0], [1, 97.0, 58.0]]


def test_dcc_scores_table_averages_holdout_losses() -> None:
    fit = json.loads(econ.schema.get("dcc_fit.schema.json"))["examples"][0]
    template = fit["scores"][0]
    fit["scores"] = [
        {**template, **{m: {"qlike": q, "negative_log_score": s} for m in ("model", "ewma", "shrinkage", "historical")}}
        for q, s in [(1.0, 2.0), (3.0, 4.0)]
    ]
    table = econ.dcc_scores_table(fit).to_pandas()
    assert table["model"].tolist() == ["model", "ewma", "shrinkage", "historical"]
    assert table["periods"].tolist() == [2, 2, 2, 2]
    assert table["qlike"].tolist() == [2.0, 2.0, 2.0, 2.0]
    assert table["negative_log_score"].tolist() == [3.0, 3.0, 3.0, 3.0]


def test_quantile_table_pairs_bootstrap_errors_with_terms() -> None:
    fit = json.loads(econ.schema.get("quantile_fit.schema.json"))["examples"][0]
    fit["names"] = ["intercept", "x"]
    fit["quantiles"] = [0.1, 0.5]
    fit["coefficients"] = [[1.0, 2.0], [3.0, 4.0]]
    fit["uncertainty"] = {
        "seed": 1,
        "replications": 9,
        "level": 0.9,
        "cluster_count": None,
        "failed": 0,
        "std_errors": [0.1, 0.2, 0.3, 0.4],
        "lower": None,
        "upper": None,
        "warnings": [],
    }
    table = econ.quantile_table(fit).to_pandas()
    assert table[["quantile", "term", "estimate", "std_error"]].values.tolist() == [
        [0.1, "intercept", 1.0, 0.1],
        [0.1, "x", 2.0, 0.2],
        [0.5, "intercept", 3.0, 0.3],
        [0.5, "x", 4.0, 0.4],
    ]
    assert table["lower"].isna().all()


def test_trial_std_dev_is_zero_for_scaled_copies() -> None:
    returns = [[0.02, 0.04], [-0.01, -0.02], [0.03, 0.06], [0.0, 0.0], [0.01, 0.02]]
    assert econ.trial_std_dev(returns) == 0.0
    with pytest.raises(ValueError, match="two trials"):
        econ.trial_std_dev([[0.01], [0.02], [0.03], [0.04]])
