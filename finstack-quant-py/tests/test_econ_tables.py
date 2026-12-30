"""Table views of econ results: each table lays out the result the function returned."""

from __future__ import annotations

import json
import math

import numpy as np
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
    sim = econ.ArdlSimulation.from_json(json.dumps({"steps": [step], "residual_dependence": None}))
    assert not hasattr(econ, "ardl_simulation_table")
    assert sim.residual_dependence is None
    assert sim.steps[0].distribution.seed == 7
    table = sim.to_pandas()
    assert table.values.tolist() == [[13, -1.0, 2.0, 5.0, 0.25, 8, 8]]


def _evaluation(policy: str) -> econ.ForecastEvaluation:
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
    first = _evaluation("first").to_errors_table().to_pandas().set_index("model")
    latest = _evaluation("latest").to_errors_table().to_pandas().set_index("model")
    assert first[["schedule", "unit", "issued", "prediction"]].values.tolist() == [
        ["q3", "USDm", 178, 101.0],
        ["q3", "USDm", 179, 110.0],
    ]
    assert first["policy"].tolist() == ["first", "first"]
    assert first["actual_available"].tolist() == [280, 280]
    assert first["actual_value"].tolist() == [100.0, 100.0]
    assert latest["policy"].tolist() == ["latest", "latest"]
    assert latest["actual_available"].tolist() == [300, 300]
    assert latest["actual_value"].tolist() == [104.0, 104.0]
    assert first["error"].tolist() == [1.0, 10.0]
    assert first["actual"].tolist() == ["initial", "initial"]
    assert latest["error"].tolist() == [-3.0, 6.0]
    assert latest["actual"].tolist() == ["restated", "restated"]
    scores = _evaluation("first").to_arrow().to_pandas()
    assert scores[["model", "bias", "mae", "matched"]].values.tolist() == [
        ["challenger", 1.0, 1.0, 1],
        ["management", 10.0, 10.0, 1],
    ]


def test_forecast_table_distinguishes_failed_and_missing_submissions_before_publication() -> None:
    fit = econ.evaluate_forecasts({
        "as_of": 200,
        "models": ["absent", "failed", "submitted"],
        "schedule": [SCHEDULE],
        "forecasts": [
            {"schedule_id": "q3", "model": "submitted", "issued": 178, "value": 0.0},
            {"schedule_id": "q3", "model": "failed", "issued": 179, "reason": "No history"},
        ],
        "actuals": [{"id": "future", "issuer": "A", "target": "revenue", "period": 3, "available": 280, "value": 100}],
    })
    table = fit.to_errors_table().to_dict()
    assert table["model"] == ["absent", "failed", "submitted"]
    assert table["prediction"] == [None, None, 0.0]
    assert table["issued"] == [None, 179, 178]
    assert table["reason"] == ["Missing forecast", "No history", None]
    assert table["actual_value"] == [None, None, None]
    assert table["exclusion"] == ["incomplete", "incomplete", "incomplete"]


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


def test_encompassing_table_projects_adjusted_p_values_verbatim() -> None:
    # Distinct pre-set adjusted_p_value values verify pure projection without recomputing Holm.
    empty_sample = {"first_row": 0, "rows": [], "excluded": 0, "tested_depth": None}
    fit = {
        "groups": [
            {
                "sample": empty_sample,
                "tests": [
                    {
                        "baseline": "a",
                        "challenger": "other",
                        "intercept": None,
                        "slope": None,
                        "std_error": None,
                        "p_value": 0.04,
                        "adjusted_p_value": 0.17,
                        "unavailable": None,
                    },
                    {
                        "baseline": "b",
                        "challenger": "other",
                        "intercept": None,
                        "slope": None,
                        "std_error": None,
                        "p_value": None,
                        "adjusted_p_value": None,
                        "unavailable": "no variance",
                    },
                ],
            },
            {
                "sample": empty_sample,
                "tests": [
                    {
                        "baseline": "c",
                        "challenger": "other",
                        "intercept": None,
                        "slope": None,
                        "std_error": None,
                        "p_value": 0.01,
                        "adjusted_p_value": 0.09,
                        "unavailable": None,
                    },
                ],
            },
        ]
    }
    table = econ.encompassing_table(fit).to_pandas()
    assert table["group"].tolist() == [0, 0, 1]
    assert table["p_value"].iloc[0] == 0.04
    assert table["p_value"].isna().tolist() == [False, True, False]
    assert table["p_value"].iloc[2] == 0.01
    assert table["adjusted_p_value"].iloc[0] == 0.17
    assert table["adjusted_p_value"].isna().tolist() == [False, True, False]
    assert table["adjusted_p_value"].iloc[2] == 0.09


def test_signal_and_premia_tables_by_delay() -> None:
    # Outcomes rise one for one with the signal: IC 1, premium 0.01 per unit.
    rows = [
        {"entity": e, "period": 1, "delay": 0, "values": [i], "outcome": y}
        for e, i, y in [("A", 0, 0.0), ("B", 1, 0.01), ("C", 2, 0.02)]
    ]
    panel = {"names": ["x"], "horizon": 1, "rows": rows}
    study = econ.signal_study(panel, {"signal": "x", "quantiles": 2, "bandwidth": 0}).to_arrow().to_pandas()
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
    table = econ.VarFit.from_json(json.dumps(fit)).to_pandas()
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
    # Independent grouped quantiles and NumPy PCG64 draws in reference/2026-12-30-shared.md.
    fit = econ.quantile(
        [[0.0], [1.0], [0.0], [1.0], [0.0], [1.0], [0.0], [1.0], [0.0], [1.0]],
        [0, 2, 1, 4, 2, 8, 3, 15, 4, 19],
        {
            "names": ["x"],
            "intercept": True,
            "quantiles": [0.25, 0.75],
            "bootstrap": {"seed": 11, "replications": 24, "level": 0.9, "clusters": [1, 1, 2, 2, 3, 3, 4, 4, 5, 5]},
        },
    )
    assert fit.uncertainty is not None
    assert fit.uncertainty["successful"] == [True] * 24
    table = fit.to_arrow().to_pandas()
    assert table["quantile"].tolist() == [0.25, 0.25, 0.75, 0.75]
    assert table["term"].tolist() == ["intercept", "x", "intercept", "x"]
    assert table["estimate"].tolist() == pytest.approx([1, 3, 3, 12], abs=1e-10)
    assert table["std_error"].tolist() == pytest.approx(
        [1.103354568734741, 3.716151585806969, 0.928611242975073, 4.035844828317966], abs=1e-10
    )
    assert table["lower"].tolist() == pytest.approx([0, 2, 1.15, 3.45], abs=1e-10)
    assert table["upper"].tolist() == pytest.approx([3, 12, 4, 15], abs=1e-10)


def test_trial_std_dev_is_zero_for_scaled_copies() -> None:
    returns = [[0.02, 0.04], [-0.01, -0.02], [0.03, 0.06], [0.0, 0.0], [0.01, 0.02]]
    assert econ.trial_std_dev(returns) == 0.0
    with pytest.raises(ValueError, match="two trials"):
        econ.trial_std_dev([[0.01], [0.02], [0.03], [0.04]])


TABLE_EXPORTS = sorted(name for name in econ.__all__ if name.endswith("_table"))


def _example(name: str) -> dict:
    return json.loads(econ.schema.get(f"{name}.schema.json"))["examples"][0]


def test_balance_table_lays_out_balanced_flows() -> None:
    table = econ.balance_table(_example("balance_fit")).to_pandas()
    assert table.columns.tolist() == ["sector", "Energy", "Industry", "row_target", "row_residual"]
    assert len(table) == 2
    assert table.values.tolist() == [
        ["Energy", 1.5, 0.5, 2.0, 0.0],
        ["Industry", 4.5, 1.5, 6.0, 0.0],
    ]


def test_coefficient_table_projects_linear_fit_terms() -> None:
    fit = _example("linear_fit")
    fit.update({
        "names": ["intercept", "x"],
        "coefficients": [2.0, 1.5],
        "std_errors": [0.5, 0.25],
        "statistics": [4.0, 6.0],
        "p_values": [0.01, 0.001],
        "lower": [1.0, 1.0],
        "upper": [3.0, 2.0],
        "level": 0.95,
    })
    table = econ.LinearFit.from_json(json.dumps(fit)).to_pandas()
    assert table.columns.tolist() == [
        "term",
        "estimate",
        "std_error",
        "statistic",
        "p_value",
        "lower",
        "upper",
        "level",
    ]
    assert len(table) == 2
    assert table.values.tolist() == [
        ["intercept", 2.0, 0.5, 4.0, 0.01, 1.0, 3.0, 0.95],
        ["x", 1.5, 0.25, 6.0, 0.001, 1.0, 2.0, 0.95],
    ]


def test_dynamic_factor_table_unstacks_monthly_release_ids() -> None:
    fit = _example("dynamic_factor_fit")
    fit.update({
        "names": ["orders", "output"],
        "first_month": 10,
        "source_ids": ["o-10", None, "o-11", "y-11"],
    })
    table = econ.dynamic_factor_table(fit).to_pandas()
    assert table.columns.tolist() == ["month", "orders", "output"]
    assert len(table) == 2
    assert table["month"].tolist() == [10, 11]
    assert table["orders"].tolist() == ["o-10", "o-11"]
    assert table["output"].isna().tolist() == [True, False]
    assert table["output"].iloc[1] == "y-11"


def test_explain_forecast_table_stacks_update_and_error_rows() -> None:
    fit = {
        "target": "revenue",
        "period": 4,
        "decision": 10,
        "forecast": 9.2,
        "contributions": [],
        "update": {
            "decision": 15,
            "forecast": 9.7,
            "change": 0.5,
            "revisions": 0.1,
            "news": 0.2,
            "assumptions": 0.3,
            "refit": -0.1,
            "reweight": 0.0,
            "membership": 0.0,
        },
        "error": {
            "first_day": 20,
            "first_error": 5.2,
            "latest_day": None,
            "latest_error": None,
            "driver_error": 0.2,
            "residual_error": 0.3,
            "unattributed": 4.7,
            "revision": None,
        },
    }
    table = econ.ForecastExplanation.from_json(json.dumps(fit)).to_pandas()
    assert table.columns.tolist() == ["section", "component", "value"]
    assert len(table) == 13
    assert table["section"].tolist() == ["update"] * 7 + ["error"] * 6
    assert table["component"].tolist() == [
        "change",
        "revisions",
        "news",
        "assumptions",
        "refit",
        "reweight",
        "membership",
        "first_error",
        "latest_error",
        "driver_error",
        "residual_error",
        "unattributed",
        "revision",
    ]
    assert table["value"].isna().tolist() == [False] * 8 + [True, False, False, False, True]
    assert table["value"].dropna().tolist() == [
        0.5,
        0.1,
        0.2,
        0.3,
        -0.1,
        0.0,
        0.0,
        5.2,
        0.2,
        0.3,
        4.7,
    ]


def test_joint_metric_table_projects_metrics_and_bounds() -> None:
    fit = _example("joint_metric_test")
    fit["metrics"] = [
        {
            "name": "alpha",
            "estimate": 0.02,
            "null_value": 0.0,
            "std_error": 0.01,
            "statistic": 2.0,
            "p_value": 0.05,
            "adjusted_p_value": 0.1,
            "lower": 0.0,
            "upper": 0.04,
            "simultaneous_lower": -0.01,
            "simultaneous_upper": 0.05,
        },
        {
            "name": "beta",
            "estimate": -0.01,
            "null_value": 0.0,
            "std_error": 0.02,
            "statistic": -0.5,
            "p_value": 0.6,
            "adjusted_p_value": 0.6,
            "lower": None,
            "upper": 0.03,
            "simultaneous_lower": None,
            "simultaneous_upper": 0.04,
        },
    ]
    table = econ.joint_metric_table(fit).to_pandas()
    assert table.columns.tolist() == [
        "name",
        "estimate",
        "null_value",
        "std_error",
        "statistic",
        "p_value",
        "adjusted_p_value",
        "lower",
        "upper",
        "simultaneous_lower",
        "simultaneous_upper",
    ]
    assert len(table) == 2
    assert table["name"].tolist() == ["alpha", "beta"]
    assert table["estimate"].tolist() == [0.02, -0.01]
    assert table["null_value"].tolist() == [0.0, 0.0]
    assert table["std_error"].tolist() == [0.01, 0.02]
    assert table["statistic"].tolist() == [2.0, -0.5]
    assert table["p_value"].tolist() == [0.05, 0.6]
    assert table["adjusted_p_value"].tolist() == [0.1, 0.6]
    assert table["lower"].isna().tolist() == [False, True]
    assert table["lower"].iloc[0] == 0.0
    assert table["upper"].tolist() == [0.04, 0.03]
    assert table["simultaneous_lower"].isna().tolist() == [False, True]
    assert table["simultaneous_lower"].iloc[0] == -0.01
    assert table["simultaneous_upper"].tolist() == [0.05, 0.04]


def test_mixed_effects_table_lists_issuer_effects() -> None:
    table = econ.mixed_effects_table(_example("mixed_effects_fit")).to_pandas()
    assert table.columns.tolist() == ["issuer", "sector", "count", "weight", "offset"]
    assert len(table) == 2
    assert table.values.tolist() == [
        ["A", "Food", 2, 0.875, -1.75],
        ["B", "Food", 2, 0.875, 1.75],
    ]


def test_model_confidence_set_table_lists_elimination_steps() -> None:
    sample = {"first_row": 0, "rows": [], "excluded": 0, "tested_depth": None}
    fit = {
        "groups": [
            {
                "sample": sample,
                "retained": ["a", "b"],
                "unavailable": None,
                "tests": [
                    {"statistic": 3.5, "p_value": 0.01, "adjusted_p_value": 0.01, "eliminated": "flat"},
                    {"statistic": 0.9, "p_value": 0.4, "adjusted_p_value": 0.4, "eliminated": None},
                ],
            },
            {
                "sample": sample,
                "retained": ["a"],
                "unavailable": None,
                "tests": [
                    {"statistic": 2.5, "p_value": 0.03, "adjusted_p_value": 0.03, "eliminated": "b"},
                ],
            },
        ]
    }
    table = econ.model_confidence_set_table(fit).to_pandas()
    assert table.columns.tolist() == ["group", "step", "statistic", "p_value", "adjusted_p_value", "eliminated"]
    assert len(table) == 3
    assert table["group"].tolist() == [0, 0, 1]
    assert table["step"].tolist() == [1, 2, 1]
    assert table["statistic"].tolist() == [3.5, 0.9, 2.5]
    assert table["p_value"].tolist() == [0.01, 0.4, 0.03]
    assert table["adjusted_p_value"].tolist() == [0.01, 0.4, 0.03]
    assert table["eliminated"].isna().tolist() == [False, True, False]
    assert table["eliminated"].iloc[0] == "flat"
    assert table["eliminated"].iloc[2] == "b"


def test_news_table_lists_release_contributions() -> None:
    fit = {
        "prior": 10.0,
        "revision": 0.25,
        "news": 0.5,
        "refit": -0.1,
        "current": 10.65,
        "contributions": [
            {"id": "o-2", "previous_id": "o-1", "surprise": 0.5, "weight": 0.5, "impact": 0.25},
            {"id": "s-2", "previous_id": None, "surprise": 2.0, "weight": 0.25, "impact": 0.5},
        ],
    }
    table = econ.news_table(fit).to_pandas()
    assert table.columns.tolist() == ["id", "previous_id", "surprise", "weight", "impact"]
    assert len(table) == 2
    assert table["id"].tolist() == ["o-2", "s-2"]
    assert table["previous_id"].isna().tolist() == [False, True]
    assert table["previous_id"].iloc[0] == "o-1"
    assert table["surprise"].tolist() == [0.5, 2.0]
    assert table["weight"].tolist() == [0.5, 0.25]
    assert table["impact"].tolist() == [0.25, 0.5]


def test_nowcast_table_projects_targets_and_covariance_diag() -> None:
    fit = _example("nowcast_fit")
    eq_template = fit["rows"][0]["equations"][0]
    fit["covariance"] = [0.25, 0.0, 0.0, 0.0]
    fit["rows"] = [
        {
            "period": 8,
            "target": "output",
            "observed_id": None,
            "value": 3.5,
            "reason": None,
            "update": None,
            "update_reason": None,
            "equations": [
                {**eq_template, "mask": [True, False, False]},
                {**eq_template, "mask": [True, True, False]},
            ],
        },
        {
            "period": 7,
            "target": "output",
            "observed_id": "q-7",
            "value": 2.25,
            "reason": "closed",
            "update": None,
            "update_reason": None,
            "equations": [],
        },
    ]
    table = econ.nowcast_table(fit).to_pandas()
    assert table.columns.tolist() == [
        "period",
        "target",
        "value",
        "observed",
        "months_observed",
        "std_error",
        "reason",
    ]
    assert len(table) == 2
    assert table["period"].tolist() == [8, 7]
    assert table["target"].tolist() == ["output", "output"]
    assert table["value"].tolist() == [3.5, 2.25]
    assert table["observed"].tolist() == [False, True]
    assert table["months_observed"].isna().tolist() == [False, True]
    assert table["months_observed"].iloc[0] == 2
    assert table["std_error"].tolist() == [0.5, 0.0]
    assert table["reason"].isna().tolist() == [True, False]
    assert table["reason"].iloc[1] == "closed"


def test_pca_table_lists_component_loadings() -> None:
    fit = _example("pca_fit")
    fit.update({
        "names": ["first", "second"],
        "components": 2,
        "loadings": [[0.6, -0.8], [0.8, 0.6]],
    })
    table = econ.PcaFit.from_json(json.dumps(fit)).to_pandas()
    assert table.columns.tolist() == ["name", "pc1", "pc2"]
    assert len(table) == 2
    assert table.values.tolist() == [
        ["first", 0.6, -0.8],
        ["second", 0.8, 0.6],
    ]


def test_penalized_table_lists_penalty_path_and_slopes() -> None:
    fit = _example("penalized_fit")
    fit["model"]["names"] = ["x1", "x2"]
    fit["selected"] = 1
    fit["path"] = [
        {
            "lambda": 1.0,
            "coefficients": [0.5, 0.0],
            "intercept": 2.0,
            "objective": 3.0,
            "validation_mse": None,
            "fold_mse": [],
            "iterations": 1,
            "kkt_error": 0.0,
        },
        {
            "lambda": 0.2,
            "coefficients": [1.5, -0.5],
            "intercept": 1.0,
            "objective": 1.5,
            "validation_mse": 0.25,
            "fold_mse": [0.25],
            "iterations": 2,
            "kkt_error": 0.0,
        },
    ]
    table = econ.penalized_table(fit).to_pandas()
    assert table.columns.tolist() == [
        "lambda",
        "selected",
        "validation_mse",
        "objective",
        "intercept",
        "x1",
        "x2",
    ]
    assert len(table) == 2
    assert table["lambda"].tolist() == [1.0, 0.2]
    assert table["selected"].tolist() == [False, True]
    assert table["validation_mse"].isna().tolist() == [True, False]
    assert table["validation_mse"].iloc[1] == 0.25
    assert table["objective"].tolist() == [3.0, 1.5]
    assert table["intercept"].tolist() == [2.0, 1.0]
    assert table["x1"].tolist() == [0.5, 1.5]
    assert table["x2"].tolist() == [0.0, -0.5]


def test_signals_table_lists_horizons_and_delays() -> None:
    fit = _example("evaluate_signals_fit")
    horizon_template = fit["horizons"][0]
    delay_template = horizon_template["study"]["delays"][0]
    stat_template = delay_template["ic"]

    def _stat(mean: float | None, p_value: float | None = None, n_dates: int = 2) -> dict:
        return {**stat_template, "mean": mean, "p_value": p_value, "n_dates": n_dates}

    fit["horizons"] = [
        {
            **horizon_template,
            "horizon": 1,
            "study": {
                **horizon_template["study"],
                "delays": [
                    {
                        **delay_template,
                        "delay": 0,
                        "ic": _stat(0.5),
                        "rank_ic": _stat(0.6),
                        "quantiles": [_stat(-0.2), _stat(0.0), _stat(0.4)],
                        "spread": _stat(0.6, 0.04, 3),
                    },
                ],
            },
        },
        {
            **horizon_template,
            "horizon": 4,
            "study": {
                **horizon_template["study"],
                "delays": [
                    {
                        **delay_template,
                        "delay": 1,
                        "ic": _stat(None),
                        "rank_ic": _stat(0.2),
                        "quantiles": [_stat(-0.1), _stat(0.1)],
                        "spread": _stat(0.2, None, 2),
                    },
                ],
            },
        },
    ]
    table = econ.EvaluateSignalsFit.from_json(json.dumps(fit)).to_pandas()
    assert table.columns.tolist() == [
        "horizon",
        "delay",
        "dates",
        "ic",
        "rank_ic",
        "bottom",
        "top",
        "spread",
        "spread_p_value",
    ]
    assert len(table) == 2
    assert table["horizon"].tolist() == [1, 4]
    assert table["delay"].tolist() == [0, 1]
    assert table["dates"].tolist() == [3, 2]
    assert table["ic"].isna().tolist() == [False, True]
    assert table["ic"].iloc[0] == 0.5
    assert table["rank_ic"].tolist() == [0.6, 0.2]
    assert table["bottom"].tolist() == [-0.2, -0.1]
    assert table["top"].tolist() == [0.4, 0.1]
    assert table["spread"].tolist() == [0.6, 0.2]
    assert table["spread_p_value"].isna().tolist() == [False, True]
    assert table["spread_p_value"].iloc[0] == 0.04


def test_table_exports_enumeration_matches_live_surface() -> None:
    result_tables = [name for name in econ.__all__ if callable(getattr(getattr(econ, name), "to_arrow", None))]
    assert set(result_tables) == {
        "FeFit",
        "RiskReplay",
        "RollingFit",
        "ForecastSummary",
        "EvaluateSignalsFit",
        "IvFit",
        "VarFit",
        "ForecastExplanation",
        "DidFit",
        "KalmanFit",
        "SignalStudy",
        "GarchFit",
        "ArdlSimulation",
        "DecompositionFit",
        "CorrelogramFit",
        "ForecastEvaluation",
        "LinearFit",
        "LogitFit",
        "QuantileFit",
        "RobustFit",
        "RegimeFit",
        "ReportFit",
        "SpreadStudy",
        "PcaFit",
        "ArimaFit",
    }
    assert len(TABLE_EXPORTS) == 20
    secondary = {
        (owner, method)
        for owner in result_tables
        for method in dir(getattr(econ, owner))
        if method.startswith("to_") and method.endswith("_table") and callable(getattr(getattr(econ, owner), method))
    }
    assert secondary == {("ForecastEvaluation", "to_errors_table"), ("ReportFit", "to_prediction_table")}


@pytest.mark.parametrize("name", TABLE_EXPORTS)
@pytest.mark.parametrize("bad_input", ["{}", [], 1])
def test_table_exports_reject_non_dict_inputs(name: str, bad_input: object) -> None:
    with pytest.raises(TypeError):
        getattr(econ, name)(bad_input)


class _HookedMasked(np.ma.MaskedArray):
    def to_dict(self) -> dict[str, object]:
        raise AssertionError("to_dict must not run before active-mask rejection")

    def to_json(self) -> str:
        raise AssertionError("to_json must not run before active-mask rejection")


@pytest.mark.parametrize(
    ("name", "payload_key"),
    [
        ("event_study_table", "events"),
        ("nowcast_table", "covariance"),
        ("penalized_table", "coefficients"),
    ],
)
def test_table_exports_reject_masked_arrays_before_hooks(name: str, payload_key: str) -> None:
    fn = getattr(econ, name)
    plain = np.ma.array([1.0, 2.0], mask=[False, True])
    with pytest.raises(ValueError, match="masked"):
        fn({payload_key: plain})
    hooked = np.ma.array([1.0, 2.0], mask=[False, True]).view(_HookedMasked)
    with pytest.raises(ValueError, match="masked"):
        fn({payload_key: hooked})


def test_quantile_report_rejects_masked_arrays_before_hooks() -> None:
    record = json.loads(econ.schema.get("quantile_fit.schema.json"))["examples"][0]
    plain = np.ma.array([1.0, 2.0], mask=[False, True])
    for quantiles in (plain, plain.view(_HookedMasked)):
        record["quantiles"] = quantiles
        with pytest.raises(ValueError, match="masked"):
            econ.report({"model": {"kind": "quantile", "fit": record, "response": "y"}})


def test_rolling_linear_table_preserves_end_period() -> None:
    record = _example("rolling_fit")
    fit = econ.RollingFit.from_json(json.dumps(record))
    assert fit.to_arrow().to_dict()["end_period"] == record["end_periods"]


def test_did_table_preserves_event_time() -> None:
    record = _example("did_fit")
    fit = econ.DidFit.from_json(json.dumps(record))
    assert fit.to_arrow().to_dict()["event_time"] == [event["event_time"] for event in record["events"]]


def test_correlogram_table_preserves_acf() -> None:
    record = _example("correlogram_fit")
    fit = econ.CorrelogramFit.from_json(json.dumps(record))
    assert fit.to_arrow().to_dict()["acf"] == record["acf"]


def test_garch_table_preserves_variance() -> None:
    record = _example("garch_fit")
    fit = econ.GarchFit.from_json(json.dumps(record))
    assert fit.to_arrow().to_dict()["variance"] == record["variance"]


def test_regime_table_preserves_filtered_0() -> None:
    record = _example("regime_fit")
    fit = econ.RegimeFit.from_json(json.dumps(record))
    assert fit.to_arrow().to_dict()["filtered_0"] == [row[0] for row in record["filtered"]]


def test_kalman_table_preserves_filtered() -> None:
    record = _example("kalman_fit")
    fit = econ.KalmanFit.from_json(json.dumps(record))
    assert fit.to_arrow().to_dict()["filtered"] == record["filtered_mean"]


def test_arima_table_preserves_forecast() -> None:
    record = _example("arima_fit")
    fit = econ.ArimaFit.from_json(json.dumps(record))
    assert fit.to_arrow().to_dict()["forecast"] == record["forecasts"]


def test_forecast_summary_table_preserves_model() -> None:
    record = _example("forecast_evaluation")["summaries"][0]
    fit = econ.ForecastSummary.from_json(json.dumps(record))
    assert fit.to_arrow().to_dict()["model"] == sorted(record["scores"])


def test_decompose_table_preserves_change() -> None:
    record = _example("decomposition_fit")
    fit = econ.DecompositionFit.from_json(json.dumps(record))
    assert fit.to_arrow().to_dict()["change"] == record["change"]


def test_spread_study_table_preserves_period() -> None:
    record = _example("spread_study")
    fit = econ.SpreadStudy.from_json(json.dumps(record))
    assert fit.to_arrow().to_dict()["period"] == record["spec"]["periods"]


def test_risk_replay_table_preserves_actual() -> None:
    record = _example("risk_replay")
    fit = econ.RiskReplay.from_json(json.dumps(record))
    assert fit.to_arrow().to_dict()["actual"] == [row["actual"] for row in record["forecasts"]]
