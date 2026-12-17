"""Cross-host econometric fixtures and Python input, schema and failure contracts."""

from __future__ import annotations

import json
from pathlib import Path
import pickle
from statistics import fmean
from typing import TYPE_CHECKING, cast

import numpy as np
import pandas as pd
import polars as pl
import pytest

from finstack_quant import analytics, econ
from finstack_quant.core.table import ArrowTable, LabeledSeries

if TYPE_CHECKING:
    from collections.abc import Callable

    from finstack_quant._wire import econ as wire

LINEAR: wire.LinearSpec = {"names": ["x"], "intercept": True, "covariance": "hc0", "level": 0.95}
IV: wire.IvSpec = {
    "controls": [],
    "instruments": ["z"],
    "treatment": "d",
    "intercept": True,
    "covariance": "classical",
    "level": 0.95,
}


def _check_wire(name: str, fit: object) -> None:
    payload = json.dumps(fit, allow_nan=False)
    assert json.loads(econ.schema.validate(f"{name}.schema.json", payload)) == []


def test_sample_keeps_release_order_and_revised_missing_cells_distinct() -> None:
    spec: wire.SampleSpec = {
        "names": ["sales"],
        "units": ["USD"],
        "peers": ["A"],
        "data_cutoff": 30,
        "as_of": 32,
        "lag": 1,
        "lead": 1,
        "rows": [
            {"id": "r2", "entity": "A", "period": 2, "period_end": 30, "available": 32, "revision": 1, "values": [12]},
            {"id": "r1", "entity": "A", "period": 1, "period_end": 15, "available": 16, "revision": 1, "values": [10]},
            {
                "id": "r3",
                "entity": "A",
                "period": 1,
                "period_end": 15,
                "available": 34,
                "revision": 2,
                "values": [None],
            },
        ],
    }
    panel = econ.sample(spec)
    assert panel["source_rows"] == [1, 0]
    assert panel["positions"] == [1, 0, None]
    assert panel["exclusions"] == [None, None, "not_released"]
    assert panel["leads"] == [[12], [None]]
    assert panel["lags"] == [[None], [10]]
    assert panel["differences"] == [[None], [2]]
    assert panel["lag_reasons"][0] == ["missing_period"]
    later = econ.sample({**spec, "as_of": 34})
    assert later["source_rows"] == [2, 0]
    assert later["exclusions"] == [None, "superseded", None]
    assert later["present"] == [[False], [True]]
    assert later["differences"] == [[None], [None]]
    assert later["difference_reasons"] == [["missing_current"], ["missing_value"]]
    _check_wire("sample_spec", spec)
    _check_wire("sample", later)
    with pytest.raises(ValueError, match="lag"):
        econ.sample({**spec, "lag": 0})


def _visible_macro_rows(
    releases: list[dict[str, object]],
    max_period: int,
    cutoff: int,
) -> list[tuple[int, list[float]]]:
    names = ("output", "cost", "rate")
    latest: dict[tuple[int, int], tuple[int, str, float]] = {}
    for rel in releases:
        entity = cast("str", rel["entity"])
        period = cast("int", rel["period"])
        available = cast("int", rel["available"])
        name = cast("str", rel["name"])
        if entity == "macro" and period <= max_period and available <= cutoff and name in names:
            col = names.index(name)
            key = (period, col)
            cand = (available, cast("str", rel["id"]), float(cast("float", rel["value"])))
            if key not in latest or (cand[0], cand[1]) > (latest[key][0], latest[key][1]):
                latest[key] = cand
    by_period: dict[int, list[float | None]] = {}
    for (period, col), (_, _, value) in latest.items():
        row = by_period.setdefault(period, [None, None, None])
        row[col] = value
    return [
        (p, [cast("float", r[0]), cast("float", r[1]), cast("float", r[2])])
        for p, r in sorted(by_period.items())
        if all(v is not None for v in r)
    ]


def _visible_entity_series(
    releases: list[dict[str, object]],
    entity: str,
    name: str,
    max_period: int,
    cutoff: int,
) -> dict[int, float]:
    latest: dict[int, tuple[int, str, float]] = {}
    for rel in releases:
        if (
            rel["entity"] == entity
            and rel["name"] == name
            and cast("int", rel["period"]) <= max_period
            and cast("int", rel["available"]) <= cutoff
        ):
            period = cast("int", rel["period"])
            cand = (
                cast("int", rel["available"]),
                cast("str", rel["id"]),
                float(cast("float", rel["value"])),
            )
            if period not in latest or (cand[0], cand[1]) > (latest[period][0], latest[period][1]):
                latest[period] = cand
    return {p: v for p, (_, _, v) in sorted(latest.items())}


def _path_drivers(
    macro_history: list[tuple[int, list[float]]],
    path: wire.MacroPath,
    end: int,
) -> list[tuple[int, list[float]]]:
    k = len(path["names"])
    rows: dict[int, list[float]] = {p: list(vals) for p, vals in macro_history if p < path["first"]}
    for step in range(end - path["first"] + 1):
        rows[path["first"] + step] = list(path["mean"][step * k : (step + 1) * k])
    return sorted(rows.items())


def test_forecasting_kernels_compose_and_validate_schemas() -> None:
    fixture = Path(__file__).resolve().parents[2] / "finstack-quant/econ/examples/quarterly_borrower.json"
    fx = json.loads(fixture.read_text(encoding="utf-8"))
    sep = next(d for d in fx["decisions"] if d["id"] == "2025-09-30")
    macro_targets = ["output", "cost", "rate"]

    nowcast_spec: wire.NowcastSpec = {
        "entity": "macro",
        "targets": macro_targets,
        "releases": fx["releases"],
        "monthly": fx["nowcast"]["monthly"],
        "rules": fx["nowcast"]["rules"],
        "calendar": fx["calendar"],
        "first": sep["origin"],
        "last": sep["origin"],
        "period_end": sep["period_end"],
        "cutoff": sep["cutoff"],
        "min_history": fx["nowcast"]["min_history"],
        "min_errors": fx["nowcast"]["min_errors"],
    }
    bridge = econ.nowcast(nowcast_spec)
    _check_wire("nowcast_spec", nowcast_spec)
    _check_wire("nowcast_fit", bridge)
    assert bridge["covariance"] is not None
    assert len(bridge["means"]) == 3
    assert all(v is not None for v in bridge["means"])

    macro_history = _visible_macro_rows(fx["releases"], sep["origin"] - 1, sep["cutoff"])
    initial_mean = [float(v) for v in bridge["means"] if v is not None]
    end_q4 = 8103
    cvar_spec: wire.ConditionalVarSpec = {
        "names": macro_targets,
        "history": macro_history,
        "initial": {"mean": initial_mean, "covariance": bridge["covariance"]},
        "current": sep["origin"],
        "end": end_q4,
        "max_lags": fx["max_lags"],
        "scenarios": fx["scenarios"],
    }
    var_fit = econ.conditional_var(cvar_spec)
    _check_wire("conditional_var_spec", cvar_spec)
    _check_wire("conditional_var_fit", var_fit)
    assert [p["name"] for p in var_fit["paths"]] == ["base", "downside"]
    assert var_fit["warnings"] == []

    periods = [p for p, _ in macro_history]
    x_rows = [row for _, row in macro_history]
    fcf_map = _visible_entity_series(fx["releases"], "Juniper Packaging", "fcf", periods[-1], sep["cutoff"])
    y: list[float | None] = [fcf_map.get(p) for p in periods]
    ardl_spec: wire.ArdlSpec = {
        "names": macro_targets,
        "orders": [{"p": 1, "q": 0}, {"p": 1, "q": 1}],
        "seasonal": True,
    }
    fit = econ.ardl(x_rows, y, periods, ardl_spec)
    _check_wire("ardl_spec", ardl_spec)
    _check_wire("ardl_fit", fit)
    assert fit["order"] == {"p": 1, "q": 0}

    fcf_history: list[tuple[int, float]] = [(p, fcf_map[p]) for p in periods if p in fcf_map]
    base_path, down_path = var_fit["paths"]
    pred_spec: wire.ArdlPredictionSpec = {
        "history": fcf_history,
        "drivers": _path_drivers(macro_history, base_path, end_q4),
        "end": end_q4,
    }
    down_pred_spec: wire.ArdlPredictionSpec = {
        "history": fcf_history,
        "drivers": _path_drivers(macro_history, down_path, end_q4),
        "end": end_q4,
    }
    pred_base = econ.predict_ardl(fit, pred_spec)
    pred_down = econ.predict_ardl(fit, down_pred_spec)
    _check_wire("ardl_prediction_spec", pred_spec)
    _check_wire("ardl_prediction", pred_base)
    assert pred_base["periods"] == [8102, 8103]
    assert pred_base["mean"][1] > pred_down["mean"][1]

    pre_path_drivers = [(p, row) for p, row in macro_history if p < base_path["first"]]
    k = len(base_path["names"])
    var_n = base_path["n_obs"]
    first_innov = pre_path_drivers[-1][0] - var_n + 1
    macro_innovations = [(first_innov + i, base_path["innovations"][i * k : (i + 1) * k]) for i in range(var_n)]
    sim_spec: wire.ArdlSimulationSpec = {
        "fit": fit,
        "history": fcf_history,
        "drivers": pre_path_drivers,
        "path": base_path,
        "end": end_q4,
        "macro_innovations": macro_innovations,
        "simulation": {**fx["simulation"], "retain_draws": True},
    }
    sim_base = econ.simulate_ardl(sim_spec)
    sim_down = econ.simulate_ardl({**sim_spec, "path": down_path, "macro_innovations": None})
    _check_wire("ardl_simulation_spec", sim_spec)
    _check_wire("ardl_simulation", sim_base)
    assert [step["period"] for step in sim_base["steps"]] == [8102, 8103]
    assert sim_base["residual_dependence"] is not None
    draws_base = sim_base["steps"][1]["distribution"]["draws"]
    draws_down = sim_down["steps"][1]["distribution"]["draws"]
    assert draws_base is not None
    assert draws_down is not None
    assert len(draws_base) == 199
    assert sim_base["steps"][1]["p50"] is not None
    assert sim_down["steps"][1]["p50"] is not None
    assert sim_base["steps"][1]["p50"] > sim_down["steps"][1]["p50"]

    far_scenario: wire.Scenario = {
        "name": "far",
        "restrictions": [
            {"driver": "output", "horizon": 12, "value": -0.02, "unit": "decimal", "relative": True, "variance": 0.0}
        ],
    }
    far_var = econ.conditional_var({**cvar_spec, "scenarios": [far_scenario]})
    assert econ.simulate_ardl({**sim_spec, "path": far_var["paths"][0]}) == sim_base

    comb_spec: wire.CombinationSpec = {
        "combination": {"models": ["dynamic", "downside"], "method": "inverse_mse", "window": 2, "distribution": True},
        "history": [
            {"decision": 100, "actual": 10.0, "forecasts": [11.0, 13.0]},
            {"decision": 200, "actual": 8.0, "forecasts": [9.0, 11.0]},
        ],
        "current": [pred_base["mean"][1], pred_down["mean"][1]],
        "draws": [draws_base, draws_down],
        "probabilities": [0.1, 0.5, 0.9],
    }
    blend = econ.combine_forecasts(comb_spec)
    _check_wire("combination_spec", comb_spec)
    _check_wire("combination_result", blend)
    assert blend["fit"]["weights"] == pytest.approx([0.9, 0.1])
    assert blend["point"] == pytest.approx(0.9 * pred_base["mean"][1] + 0.1 * pred_down["mean"][1])
    assert blend["quantiles"] is not None


def test_forecasting_kernels_reject_invalid_inputs() -> None:
    ardl_spec: wire.ArdlSpec = {"names": ["x"], "orders": [{"p": 0, "q": 0}], "seasonal": False}
    x = [[float(t)] for t in range(1, 7)]
    y = [float(2 * t) for t in range(1, 7)]
    periods = [1, 2, 3, 4, 5, 6]
    with pytest.raises(ValueError, match="masked"):
        econ.ardl(x, y, np.ma.array(periods, mask=[False] * 5 + [True]), ardl_spec)
    with pytest.raises(TypeError):
        econ.ardl(x, y, [1.5, 2.0, 3.0, 4.0, 5.0, 6.0], ardl_spec)
    with pytest.raises(TypeError):
        econ.ardl(x, cast("list[float | None]", [True, 2.0, 3.0, 4.0, 5.0, 6.0]), periods, ardl_spec)
    with pytest.raises(TypeError):
        econ.ardl(x, y, [True, 2, 3, 4, 5, 6], ardl_spec)

    unstable = [[1.0, 6.0], [2.0, 0.0], [3.0, 17.0], [3.0, 17.0], [5.0, 5.0], [6.0, 22.0], [7.0, 16.0]]
    with pytest.raises(ValueError, match="Unstable"):
        econ.conditional_var({
            "names": ["x", "z"],
            "history": list(enumerate(unstable)),
            "current": 6,
            "end": 7,
            "max_lags": 1,
            "scenarios": [],
        })
    with pytest.raises(ValueError, match="probabilities"):
        econ.combine_forecasts({
            "combination": {"models": ["a", "b"], "method": "equal", "window": 2},
            "history": [],
            "probabilities": [0.5],
        })


def test_explain_forecast_separates_model_update_and_release_revision() -> None:
    spec: wire.ExplanationSpec = {
        "target": "FCF",
        "period": 4,
        "decision": 10,
        "components": [
            {"model": "plan", "weight": 0.8, "forecast": 10},
            {"model": "driver", "weight": 0.2, "forecast": 6, "realized": 5},
        ],
        "update": {
            "decision": 15,
            "components": [
                {"model": "plan", "weight": 0.8, "forecast": 8, "assumptions": 8},
                {"model": "driver", "weight": 0.2, "forecast": 6},
            ],
        },
        "actual": {"first": 4, "first_day": 20, "latest": 3, "latest_day": 30},
    }
    report = econ.explain_forecast(spec)
    assert report["forecast"] == pytest.approx(9.2)
    assert report["update"] is not None
    assert report["update"]["forecast"] == pytest.approx(7.6)
    assert report["update"]["change"] == pytest.approx(-1.6)
    assert report["update"]["assumptions"] == pytest.approx(-1.6)
    assert report["error"] is not None
    assert report["error"]["first_error"] == pytest.approx(5.2)
    assert report["error"]["latest_error"] == pytest.approx(6.2)
    assert report["error"]["driver_error"] == pytest.approx(0.2)
    assert report["error"]["residual_error"] == pytest.approx(0.2)
    assert report["error"]["unattributed"] == pytest.approx(4.8)
    assert report["error"]["revision"] == pytest.approx(1.0)
    _check_wire("explanation_spec", spec)
    _check_wire("forecast_explanation", report)
    with pytest.raises(ValueError, match="weights"):
        econ.explain_forecast({**spec, "components": spec["components"][:1]})


def _forecast_schedule(origin: int, period: int) -> wire.ForecastSchedule:
    return {
        "id": f"revenue-{origin}",
        "issuer": "A",
        "target": "revenue",
        "unit": "USDm",
        "origin": origin,
        "origin_end": origin * 90,
        "period": period,
        "period_end": period * 90,
        "decision": origin * 90,
        "cutoff": origin * 90 - 1,
        "slot": "review",
        "scenario": "base",
        "cohort": "industrial",
    }


def test_evaluate_forecasts_freezes_actual_vintage_and_compares_equal_support() -> None:
    spec: wire.ForecastEvaluationSpec = {
        "as_of": 290,
        "models": ["challenger", "management", "seasonal"],
        "schedule": [_forecast_schedule(2, 3)],
        "forecasts": [
            {"schedule_id": "revenue-2", "issued": 179, "model": "management", "value": 110},
            {"schedule_id": "revenue-2", "issued": 176, "model": "seasonal", "value": 96},
            {
                "schedule_id": "revenue-2",
                "issued": 178,
                "model": "challenger",
                "value": 101,
                "lower": 99,
                "upper": 103,
                "p10": 97,
                "p50": 101,
                "p90": 104,
            },
        ],
        "actuals": [
            {"id": "initial", "issuer": "A", "target": "revenue", "period": 3, "available": 280, "value": 100},
            {"id": "revision", "issuer": "A", "target": "revenue", "period": 3, "available": 300, "value": 999},
        ],
    }
    result = econ.evaluate_forecasts(spec)
    assert (result["matched"], result["excluded"]) == (1, 0)
    assert result["rows"][0]["actual_row"] == 0
    assert result["rows"][0]["actual_available"] == 280
    assert result["rows"][0]["actual_id"] == "initial"
    assert result["rows"][0]["issued"] == [178, 179, 176]
    assert result["rows"][0]["errors"] == [1, 10, -4]
    summary = result["summaries"][0]
    assert result["models"] == spec["models"]
    assert result["loss"] == "absolute"
    assert result["rows"][0]["forecast_rows"] == [2, 0, 1]
    score = summary["scores"]["challenger"]
    assert score["mae"] == score["bias"] == score["rmse"] == 1.0
    assert score["coverage"] == 1.0
    assert score["crossings"] == 0
    crossed = econ.evaluate_forecasts({
        **spec,
        "forecasts": [
            *spec["forecasts"][:2],
            {
                "schedule_id": "revenue-2",
                "issued": 178,
                "model": "challenger",
                "value": 101,
                "p50": 101,
                "crossed": True,
            },
        ],
    })
    crossed_score = crossed["summaries"][0]["scores"]["challenger"]
    assert crossed_score["crossings"] == crossed["cohorts"][0]["crossings"]["challenger"] == 1
    assert crossed_score["interval"] is None
    assert [q["level"] for q in crossed_score["quantiles"]] == [0.5]
    assert [q["level"] for q in score["quantiles"]] == [0.1, 0.5, 0.9]
    assert [q["pinball"] for q in score["quantiles"]] == pytest.approx([0.3, 0.5, 0.4])
    assert score["calibration"]["unavailable"]
    assert [pair["mean_difference"] for pair in summary["comparisons"]] == [-9.0, -3.0, 6.0]
    assert summary["comparisons"][0]["relative_improvement"] == pytest.approx(0.9)
    assert summary["comparisons"][0]["unavailable"]
    partial = econ.evaluate_forecasts({**spec, "forecasts": spec["forecasts"][1:]})
    assert partial["rows"][0]["forecast_rows"] == [1, None, 0]
    assert partial["matched"] == 0
    assert partial["summaries"][0]["scores"] == {}
    assert partial["summaries"][0]["comparisons"] == []
    failed = econ.evaluate_forecasts({
        **spec,
        "forecasts": [
            {"schedule_id": "revenue-2", "model": "management", "issued": 179, "reason": "no guidance"},
            *spec["forecasts"][1:],
        ],
    })
    assert failed["counts"]["failed"] == 1
    assert failed["counts"]["missing"] == 0
    assert failed["rows"][0]["reasons"] == [None, "no guidance", None]
    later = econ.evaluate_forecasts({**spec, "as_of": 300})
    assert later["rows"][0]["actual_row"] == 1
    assert later["rows"][0]["first_actual_id"] == "initial"
    assert later["rows"][0]["actual_id"] == "revision"
    first = econ.evaluate_forecasts({**spec, "as_of": 300, "policy": "first"})
    assert first["rows"][0]["actual_id"] == "initial"
    revised = later["summaries"][0]["scores"]["challenger"]
    assert revised["bias"] == -898.0
    assert revised["coverage"] == 0.0
    _check_wire("forecast_evaluation_spec", spec)
    _check_wire("forecast_evaluation", result)
    missing = econ.evaluate_forecasts({**spec, "forecasts": []})
    assert missing["counts"]["missing"] == missing["counts"]["planned"] == 3
    assert missing["excluded"] == 1
    with pytest.raises(ValueError, match=r"(?i)issued|cutoff"):
        econ.evaluate_forecasts({**spec, "forecasts": [{**spec["forecasts"][0], "issued": 180}]})
    with pytest.raises(ValueError, match="fiscal"):
        econ.evaluate_forecasts({**spec, "schedule": [{**spec["schedule"][0], "origin_end": 179}]})
    with pytest.raises(ValueError, match="depth"):
        econ.evaluate_forecasts({**spec, "forecasts": [{**spec["forecasts"][0], "steps": 0}]})
    with pytest.raises(ValueError, match="unique"):
        econ.evaluate_forecasts({**spec, "models": ["challenger", "challenger"]})


def test_named_forecast_tests_preserve_calendar_gaps_and_pair_orientation() -> None:
    spec: wire.ForecastEvaluationSpec = {
        "models": ["driver", "trend"],
        "loss": "squared",
        "bootstrap": {"seed": 73, "replications": 20, "block_length": 3},
        "as_of": 1000,
        "schedule": [],
        "forecasts": [],
        "actuals": [
            {"id": f"release-{p}", "issuer": "A", "target": "revenue", "period": p, "available": p * 90, "value": 0}
            for p in range(3)
        ],
    }
    for t, error in enumerate([1, -1, 0, 2, -2, -1, 0, 1], start=1):
        slot = _forecast_schedule(t, t + 2)
        spec["schedule"].append(slot)
        spec["actuals"].append({
            "id": f"release-{t + 2}",
            "issuer": "A",
            "target": "revenue",
            "period": t + 2,
            "available": slot["period_end"],
            "value": t + error,
        })
        for name, value in [("driver", t), ("trend", t - 1)]:
            spec["forecasts"].append({
                "schedule_id": slot["id"],
                "issued": slot["cutoff"],
                "base_period": t - 1,
                "base_id": f"release-{t - 1}",
                "steps": 3,
                "model": name,
                "value": value,
            })
    evaluated = econ.evaluate_forecasts(spec)
    assert evaluated["bootstrap"] == spec["bootstrap"]
    summary = evaluated["summaries"][0]
    band = evaluated["cohorts"][0]["comparisons"][0]
    assert band["count"] == 8
    assert band["lower"] is not None
    assert band["upper"] is not None
    assert band["lower"] <= band["upper"]
    assert band == econ.evaluate_forecasts(spec)["cohorts"][0]["comparisons"][0]
    short = econ.evaluate_forecasts({**spec, "bootstrap": {"seed": 73, "replications": 20, "block_length": 2}})
    unsupported = short["cohorts"][0]["comparisons"][0]
    assert unsupported["lower"] is unsupported["upper"] is None
    assert unsupported["unavailable"]
    assert (summary["horizon"], summary["tested_depth"]) == (2, 3)
    assert summary["lag_pairs"] == [8, 7, 6]
    calibration = summary["scores"]["driver"]["calibration"]
    assert calibration["p_value"] is not None
    assert 0 <= calibration["p_value"] <= 1
    pair = summary["comparisons"][0]
    assert (pair["first"], pair["second"], pair["adjustment"]) == ("driver", "trend", "hln")
    assert pair["mean_difference"] == pytest.approx(-1.0)
    assert pair["statistic"] is not None
    # The depth-three Bartlett covariance is 7/3. The squared HLN factor is 30/64.
    assert pair["statistic"] == pytest.approx(-np.sqrt(45 / 28))
    other = econ.evaluate_forecasts({**spec, "models": ["trend", "driver"]})["summaries"][0]["comparisons"][0]
    assert other["statistic"] == pytest.approx(-pair["statistic"])
    assert other["p_value"] == pytest.approx(pair["p_value"])
    # A count alone cannot verify the release. An older verified release changes overlap.
    for base_period, base_id, steps in [(None, None, 3), (0, "release-0", 4)]:
        points = spec["forecasts"].copy()
        points[2] = {**points[2], "base_period": base_period, "base_id": base_id, "steps": steps}
        report = econ.evaluate_forecasts({
            **spec,
            "forecasts": points,
            "bootstrap": {"seed": 73, "replications": 20, "block_length": 4},
        })
        descriptive = report["summaries"][0]
        assert descriptive["tested_depth"] is None
        assert descriptive["inference_unavailable"]
        assert descriptive["comparisons"][0]["mean_difference"] == pair["mean_difference"]
        assert descriptive["comparisons"][0]["p_value"] is None
        assert descriptive["scores"]["driver"]["calibration"]["p_value"] is None
        cohort = report["cohorts"][0]["comparisons"][0]
        assert cohort["lower"] is cohort["upper"] is None
        assert cohort["unavailable"]
    # Omit one decision but retain the release history used to verify later bases.
    omitted = spec["schedule"].pop(2)
    spec["forecasts"] = [f for f in spec["forecasts"] if f["schedule_id"] != omitted["id"]]
    gapped = econ.evaluate_forecasts(spec)["summaries"][0]
    assert gapped["lag_pairs"] == [7, 5, 4]
    assert gapped["comparisons"][0]["adjustment"] == "asymptotic"


def _review_sample() -> wire.EventEvaluationSpec:
    return {
        "as_of": "2025-01-31",
        "capacity": 1,
        "outcome": "deterioration",
        "rows": [
            {
                "entity": "A",
                "decision": "2025-01-01",
                "maturity": "2025-01-31",
                "segment": "trade",
                "vintage": "2025Q1",
                "probability": 0.8,
                "policy_flag": False,
                "event_date": "2025-01-11",
            },
            {
                "entity": "B",
                "decision": "2025-01-01",
                "maturity": "2025-01-31",
                "segment": "trade",
                "vintage": "2025Q1",
                "probability": 0.2,
                "policy_flag": True,
            },
        ],
    }


def test_evaluate_events_scores_policy_and_probabilities_at_review_capacity() -> None:
    spec = _review_sample()
    result = econ.evaluate_events(spec)
    overall = result["overall"]
    assert overall["observed"] == 1
    assert overall["auc"] == 1.0
    assert overall["brier"] == pytest.approx(0.04)
    assert overall["model"]["precision"] == 1.0
    assert overall["model"]["mean_lead_days"] == 10.0
    assert overall["policy"]["missed"] == 1
    assert result["segments"]["trade"]["observed"] == result["vintages"]["2025Q1"]["observed"] == 1
    _check_wire("event_evaluation_spec", spec)
    _check_wire("event_evaluation", result)
    pending = econ.evaluate_events({**spec, "as_of": "2025-01-15"})
    assert pending["overall"]["count"] == 0
    assert pending["decisions"][0]["exclusion"] == "pending"
    assert pending["decisions"][0]["model"] is True
    assert pending["decisions"][1]["model"] is False
    spec["rows"][0]["probability"] = 0.0
    assert econ.evaluate_events(spec)["overall"]["log_loss"] is None
    with pytest.raises(ValueError, match="capacity"):
        econ.evaluate_events({**spec, "capacity": 0})


def test_event_groups_keep_all_dictionary_labels() -> None:
    spec = _review_sample()
    labels = ["__proto__", "constructor", "toString", "東京"]
    spec["rows"] = [
        {**spec["rows"][0], "entity": label, "segment": label, "vintage": label, "grade": label} for label in labels
    ]
    result = econ.evaluate_events(spec)
    for group in (result["segments"], result["vintages"], result["grades"]):
        assert set(group) == set(labels)
        assert all(group[label]["observed"] == 1 for label in labels)
        assert json.loads(json.dumps(group)) == group


def test_logit_estimates_group_odds_and_scores_held_out_events() -> None:
    spec: wire.LogitSpec = {"names": ["x"], "intercept": True}
    x = np.repeat([0.0, 1.0], 4)[:, None]
    y = [0, 0, 0, 1, 0, 1, 1, 1]
    fit = econ.logit(x, y, spec)
    assert fit["names"] == ["intercept", "x"]
    assert fit["ridge"] == 0.0
    assert fit["n_obs"] == 8
    assert fit["coefficients"] == pytest.approx([-np.log(3), 2 * np.log(3)])
    assert fit["std_errors"] == pytest.approx(np.sqrt([4 / 3, 8 / 3]))
    assert fit["probabilities"] == pytest.approx([0.25] * 4 + [0.75] * 4)
    assert fit["log_likelihood"] == pytest.approx(2 * np.log(0.25) + 6 * np.log(0.75))
    _check_wire("logit_spec", spec)
    _check_wire("logit_fit", fit)

    stored = json.loads(json.dumps(fit))
    scores = econ.predict_logit(stored, [[1], [0]], ["x"])
    assert scores == pytest.approx([0.75, 0.25])
    holdout = _review_sample()
    for row, probability in zip(holdout["rows"], scores, strict=True):
        row["trained_through"] = "2024-12-31"
        row["probability"] = probability
    overall = econ.evaluate_events(holdout)["overall"]
    assert overall["brier"] == pytest.approx(0.0625)
    assert overall["model"]["precision"] == 1.0
    with pytest.raises(ValueError, match="rows"):
        econ.logit(x.T, y, spec)
    with pytest.raises(ValueError, match="column"):
        econ.predict_logit(fit, [[0, 1]], ["x"])
    with pytest.raises(ValueError, match=r"(?i)name|order|column"):
        econ.predict_logit(fit, [[1]], ["other"])
    with pytest.raises(ValueError, match=r"(?i)coefficient|fit|dimension"):
        econ.predict_logit({**fit, "coefficients": []}, [[1]], ["x"])


def test_logit_ridge_handles_separation_and_omits_inference() -> None:
    x = [[0], [0], [1], [1]]
    y = [0, 0, 1, 1]
    spec: wire.LogitSpec = {"names": ["x"], "intercept": True}
    with pytest.raises(ValueError, match=r"(?i)separat"):
        econ.logit(x, y, spec)
    with pytest.raises(ValueError, match=r"(?i)ridge"):
        econ.logit(x, y, {**spec, "ridge": -1.0})
    with pytest.raises(ValueError, match=r"(?i)binary|0|zero"):
        econ.logit(x, [0, 0.5, 1, 1], {**spec, "ridge": 1.0})
    fit = econ.logit(x, y, {**spec, "ridge": 1.0})
    assert fit["std_errors"] is None
    low, high = econ.predict_logit(fit, [[0], [1]], ["x"])
    assert 0.0 < low < 0.5 < high < 1.0
    _check_wire("logit_fit", fit)


def test_logit_intercept_only_predicts_sample_event_rate() -> None:
    fit = econ.logit([], [0, 1, 1, 1], {"names": [], "intercept": True})
    assert fit["coefficients"] == pytest.approx([np.log(3)])
    assert econ.predict_logit(fit, [], []) == pytest.approx([0.75])
    with pytest.raises(ValueError, match="intercept-only"):
        econ.predict_logit(fit, [[], []], [])


def test_quantile_median_and_cluster_bootstrap_preserve_term_order() -> None:
    spec: wire.QuantileSpec = {
        "names": [],
        "intercept": True,
        "quantiles": [0.25, 0.5, 0.75],
        "bootstrap": {"seed": 42, "replications": 20, "clusters": [i // 5 for i in range(15)]},
    }
    y = [base + shift for shift in [-0.1, 0.0, 0.1] for base in [0, 1, 3, 5, 100]]
    fit = econ.quantile([], y, spec)
    assert fit["names"] == ["intercept"]
    assert fit["coefficients"][1][0] == pytest.approx(3.0)
    boot = fit["uncertainty"]
    assert boot is not None
    assert boot["cluster_count"] == 3
    assert boot["failed"] == 0
    assert boot["lower"] is not None
    assert len(boot["lower"]) == 3
    assert boot == econ.quantile([], y, spec)["uncertainty"]
    forecast = econ.predict_quantile(fit, [], [])
    assert forecast["crossings"] == 0
    np.testing.assert_allclose(forecast["predictions"], fit["coefficients"])
    _check_wire("quantile_spec", spec)
    _check_wire("quantile_fit", fit)
    _check_wire("quantile_prediction", forecast)
    with pytest.raises(ValueError, match="increasing"):
        econ.quantile([], y, {**spec, "quantiles": [0.5, 0.5]})
    with pytest.raises(ValueError, match="cluster code"):
        econ.quantile([], y, {**spec, "bootstrap": {"seed": 42, "clusters": [1, 2]}})


def test_quantile_predictions_report_crossings_without_reordering() -> None:
    spec: wire.QuantileSpec = {"names": ["x"], "intercept": True, "quantiles": [0.25, 0.75]}
    x = np.repeat([0.0, 1.0], 5)[:, None]
    y = [-10, -3, 0, 3, 10, -2, -1, 0, 1, 2]
    fit = econ.quantile(x, y, spec)
    assert fit["uncertainty"] is None
    assert fit["crossings"] == 0
    saved = json.loads(json.dumps(fit))
    prediction = econ.predict_quantile(saved, [[0], [1], [2]], ["x"])
    np.testing.assert_allclose(prediction["predictions"], [[-3, -1, 1], [3, 1, -1]], atol=1e-6)
    assert prediction["crossings"] == 1
    with pytest.raises(ValueError, match="columns"):
        econ.quantile(x.T, y, spec)
    with pytest.raises(ValueError, match="names"):
        econ.predict_quantile(saved, [[0]], ["other"])


def test_robust_fit_resamples_rows_and_issuer_histories() -> None:
    x = np.tile(np.arange(-2.0, 3.0), 3)[:, None]
    y = [base + shift for shift in [-0.1, 0.0, 0.1] for base in [0, 0, 3, 4, 8]]
    spec: wire.RobustSpec = {
        "names": ["signal"],
        "intercept": True,
        "bootstrap": {"seed": 67, "replications": 20, "clusters": [i // 5 for i in range(15)]},
    }
    fit = econ.robust(x, y, spec)
    assert fit["coefficients"] == pytest.approx([3.0, 2.0])
    assert fit["uncertainty"] is not None
    assert fit["uncertainty"]["cluster_count"] == 3
    assert fit["uncertainty"]["std_errors"] is not None
    assert len(fit["uncertainty"]["std_errors"]) == 2
    assert econ.predict_robust(json.loads(json.dumps(fit)), [[4], [2]], ["signal"]) == pytest.approx([11, 7])
    rows = econ.robust(x, y, {**spec, "bootstrap": {"seed": 67, "replications": 20}})
    assert rows["uncertainty"] is not None
    assert rows["uncertainty"]["cluster_count"] is None
    outlier = econ.robust([], [0, 1, 2, 3, 4, 5, 100], {"names": [], "intercept": True})
    assert outlier["weights"][-1] < 0.1
    assert outlier["uncertainty"] is None
    _check_wire("robust_spec", spec)
    _check_wire("robust_fit", fit)
    with pytest.raises(ValueError, match="column"):
        econ.predict_robust(fit, [[2, 4]], ["signal"])
    with pytest.raises(ValueError, match="scale"):
        econ.robust([], [5, 5, 5], {"names": [], "intercept": True})
    with pytest.raises(ValueError, match="tuning"):
        econ.robust(x, y, {**spec, "tuning": 0.0})


def test_pca_reuses_training_scale_and_projects_in_fit_order() -> None:
    training = np.asfortranarray([[1, 2], [2, 4], [3, 6]], dtype=float)
    spec: wire.PcaSpec = {"names": ["a", "b"], "standardize": True, "threshold": 0.95}
    fit = econ.pca(training, spec)
    assert fit["components"] == fit["rank"] == 1
    assert fit["means"] == pytest.approx([2, 4])
    assert fit["scales"] == pytest.approx([1, 2])
    assert fit["explained_variance"] == pytest.approx([1])
    restored = json.loads(json.dumps(fit))
    scores = econ.project_pca(restored, [[4, 8], [5, 10]], ["a", "b"])
    assert np.shape(scores) == (2, 1)
    assert scores[0][0] ** 2 == pytest.approx(8)
    np.testing.assert_allclose(econ.reconstruct_pca(restored, scores), [[4, 8], [5, 10]])
    np.testing.assert_allclose(econ.reconstruct_pca(fit, fit["scores"]), training)
    _check_wire("pca_spec", spec)
    _check_wire("pca_fit", fit)
    with pytest.raises(ValueError, match="column"):
        econ.reconstruct_pca(fit, np.asarray(scores).T)
    with pytest.raises(ValueError, match="names"):
        econ.project_pca(fit, [[1, 2]], ["b", "a"])
    with pytest.raises(ValueError, match="column"):
        econ.pca(training.T, spec)
    with pytest.raises(ValueError, match="exactly one"):
        econ.pca(training, {**spec, "components": 1})
    with pytest.raises(ValueError, match="constant"):
        econ.pca([[1, 2], [1, 3]], spec)


def test_published_fits_can_be_reused_after_schema_rounding() -> None:
    fit: wire.PcaFit = json.loads(econ.schema.get("pca_fit.schema.json"))["examples"][0]
    _check_wire("pca_fit", fit)
    scores = econ.project_pca(fit, [[3, 4]], fit["names"])
    np.testing.assert_allclose(scores, [[3]])
    np.testing.assert_allclose(econ.reconstruct_pca(fit, scores), [[3, 0]])
    fit["loadings"][0][0] = 0.99
    with pytest.raises(ValueError, match="orthonormal"):
        econ.project_pca(fit, [[3, 4]], fit["names"])
    with pytest.raises(ValueError, match="orthonormal"):
        econ.reconstruct_pca(fit, scores)

    robust = json.loads(econ.schema.get("robust_fit.schema.json"))["examples"][0]
    assert econ.predict_robust(robust, [[2]], ["x"]) == pytest.approx([8])
    logit = json.loads(econ.schema.get("logit_fit.schema.json"))["examples"][0]
    assert econ.predict_logit(logit, [[0], [1]], ["signal"]) == pytest.approx([0.25, 0.75])
    quantile = json.loads(econ.schema.get("quantile_fit.schema.json"))["examples"][0]
    assert econ.predict_quantile(quantile, [], [])["predictions"] == [[1], [3], [5]]
    panel = json.loads(econ.schema.get("fe_fit.schema.json"))["examples"][0]
    assert econ.panel_dependence(panel)["entities"] == 4


def test_active_masks_reject_hidden_payloads_before_array_conversion() -> None:
    x = np.arange(5)[:, None]
    y = [0, 0, 2, 3, 5]
    mask = [False] * 4 + [True]
    for hidden in (0.0, 1000.0):
        with pytest.raises(ValueError, match="masked"):
            econ.linear(x, np.ma.array([*y[:4], hidden], mask=mask), LINEAR)
    masked = np.ma.array(x, mask=mask)
    for rows in (masked, masked[::-1], list(masked), list(masked[::-1])):
        with pytest.raises(ValueError, match="masked"):
            econ.linear(rows, y, LINEAR)
    expected = econ.linear(x, y, LINEAR)
    assert econ.linear(np.ma.array(x, mask=False), np.ma.array(y, mask=False), LINEAR) == expected


def test_specs_and_saved_fits_require_named_dictionaries() -> None:
    x = [[0], [1], [2], [3], [4]]
    y = [0, 0, 2, 3, 5]
    fit = econ.linear(x, y, LINEAR)
    for spec in ([["x"], True, "hc0", 0.95, None, None, None], json.dumps(LINEAR)):
        with pytest.raises(TypeError):
            econ.linear(x, y, cast("wire.LinearSpec", spec))
    for saved in (list(fit.values()), json.dumps(fit)):
        with pytest.raises(TypeError):
            econ.predict(cast("wire.LinearFit", saved), [[3]], ["x"])
    with pytest.raises(ValueError, match="unknown field"):
        econ.predict(cast("wire.LinearFit", {**fit, "extra": True}), [[3]], ["x"])


def test_linear_inference_and_rectangular_transport() -> None:
    x = np.arange(-2.0, 3.0)[:, None]
    y = np.array([0.0, 0.0, 2.0, 3.0, 5.0])
    fit = econ.linear(x, y, LINEAR)
    assert fit["names"] == ["intercept", "x"]
    assert fit["coefficients"] == pytest.approx([2.0, 1.3])
    assert fit["rss"] == pytest.approx(1.1)
    np.testing.assert_allclose(fit["covariance"], [[0.044, -0.016], [-0.016, 0.0266]])
    assert fit["leverage"] == pytest.approx([0.6, 0.3, 0.2, 0.3, 0.6])
    assert fit["cooks_distance"] is not None
    assert len(fit["cooks_distance"]) == 5
    assert fit["reference_df"] == fit["residual_df"] == 3
    assert fit["rows"] == list(range(5))
    assert fit["residuals"] == pytest.approx([0.6, -0.7, 0, -0.3, 0.4])
    assert pickle.loads(pickle.dumps(fit)) == fit  # noqa: S301
    _check_wire("linear_fit", fit)
    assert econ.linear(x.tolist(), y.tolist(), LINEAR) == fit
    assert econ.linear(pd.DataFrame(x), pd.Series(y), LINEAR) == fit
    reversed_fit = econ.linear(x[::-1], y[::-1], LINEAR)
    assert reversed_fit["residuals"] == pytest.approx(fit["residuals"][::-1])
    labels = [str(row) for row in fit["rows"]]
    table = LabeledSeries(labels, fit["residuals"], name="residual", index_name="row").to_arrow()
    assert table.to_dict()["row"] == labels
    assert table.to_dict()["residual"] == fit["residuals"]


def test_predict_preserves_order_and_conditional_mean_uncertainty() -> None:
    fit = econ.linear([[-2], [-1], [0], [1], [2]], [0, 0, 2, 3, 5], {**LINEAR, "level": 0.9})
    new_rows = np.array([[2.0], [1.0], [0.0]])[::-2]
    predictions = econ.predict(fit, new_rows, ["x"])
    assert predictions["mean"] == pytest.approx([2.0, 4.6])
    assert predictions["std_errors"] == pytest.approx(np.sqrt([0.044, 0.0864]))
    assert predictions["level"] == 0.9
    assert predictions["lower"][0] == pytest.approx(fit["lower"][0])
    assert predictions["upper"][0] == pytest.approx(fit["upper"][0])
    _check_wire("prediction", predictions)
    # Replay the native Rust example on new rows without refitting.
    path = Path(__file__).parents[2] / "finstack-quant/econ/schemas/econ/1/linear_fit.schema.json"
    stored = json.loads(path.read_text())["examples"][0]
    _check_wire("linear_fit", stored)
    restored = econ.predict(stored, new_rows, ["x"])
    assert restored["mean"] == pytest.approx(predictions["mean"])
    assert restored["std_errors"] == pytest.approx(predictions["std_errors"])
    assert restored["level"] == 0.95
    assert restored["lower"][0] < predictions["lower"][0]
    assert econ.coefficient_table(stored).to_dict()["term"] == stored["names"]
    with pytest.raises(ValueError, match="column"):
        econ.predict(fit, new_rows.T, ["x"])
    with pytest.raises(ValueError, match=r"name|order|column"):
        econ.predict(fit, new_rows, ["other"])
    with pytest.raises(ValueError, match=r"finite|prediction rows"):
        econ.predict(fit, [[float("inf")]], ["x"])
    with pytest.raises(ValueError, match="covariance"):
        econ.predict({**fit, "covariance": [[1.0]]}, [[1]], ["x"])


def test_intercept_only_prediction_has_one_row() -> None:
    fit = econ.linear([], [1, 2, 3], {**LINEAR, "names": []})
    result = econ.predict(fit, [], [])
    assert result["mean"] == pytest.approx([2.0])
    assert result["std_errors"] == pytest.approx(fit["std_errors"])
    assert econ.predict(fit, [[]], []) == result
    with pytest.raises(ValueError, match="intercept-only"):
        econ.predict(fit, [[], []], [])


def test_coefficient_table_uses_arrow_table_and_nullable_inference() -> None:
    fit = econ.linear([[0], [0], [0], [1]], [5] * 4, {**LINEAR, "level": 0.9})
    table = econ.coefficient_table(fit)
    assert isinstance(table, ArrowTable)
    assert table.num_rows == 2
    columns = table.to_dict()
    assert list(columns) == ["term", "estimate", "std_error", "statistic", "p_value", "lower", "upper", "level"]
    assert columns["term"] == fit["names"]
    assert columns["estimate"] == fit["coefficients"]
    assert columns["statistic"] == columns["p_value"] == [None, None]
    assert columns["lower"] == columns["upper"] == [None, None]
    assert columns["level"] == [0.9, 0.9]
    assert table.to_pandas().shape[0] == 2
    assert table.to_polars().height == 2
    assert table.to_pyarrow().num_rows == 2
    with pytest.raises(ValueError, match="coefficient"):
        econ.coefficient_table({**fit, "std_errors": []})


def test_linear_omits_only_unsupported_inference() -> None:
    x = [[1, 1], [1, -1]] * 100 + [[0, 1]] * 200
    y = [10, -10] * 100 + [9, 11] * 100
    spec: wire.LinearSpec = {**LINEAR, "names": ["flag", "trend"], "intercept": False, "covariance": "hc1"}
    fit = econ.linear(x, y, spec)
    _check_wire("linear_fit", fit)
    assert fit["coefficients"] == pytest.approx([0, 10])
    assert fit["std_errors"][0] == pytest.approx(np.sqrt(fit["covariance"][0][0]))
    assert any("flag" in warning for warning in fit["warnings"])
    columns = econ.coefficient_table(fit).to_dict()
    for name, values in (
        ("statistic", fit["statistics"]),
        ("p_value", fit["p_values"]),
        ("lower", fit["lower"]),
        ("upper", fit["upper"]),
    ):
        assert columns[name] == values
        assert values[0] is None
        assert values[1] is not None
    with pytest.raises(ValueError, match="confidence bounds"):
        econ.coefficient_table({**fit, "lower": [0.0, fit["lower"][1]]})


def test_weighted_polars_fit_matches_r_reference() -> None:
    suite = json.loads((Path(__file__).parents[2] / "finstack-quant/econ/tests/golden/linear.json").read_text())
    tolerance = suite["meta"]["extra"]["abs_tolerance"]
    x = pl.DataFrame({"x": [-2, -1, 0, 1, 2, 3, 4, 6], "z": [1, 1, -1, 0, 2, -2, 1, 0]})
    y = pl.Series([2, -3, 1, 3, 6, 1, -2, 7])
    weights: list[float] = [1, 2, 1, 3, 1, 4, 2, 1]
    for case in suite["cases"]:
        method: wire.Covariance = case["method"]
        spec: wire.LinearSpec = {**LINEAR, "names": ["x", "z"], "weights": weights, "covariance": method}
        if method.startswith("cr"):
            spec["clusters"] = [1, 1, 1, 2, 2, 2, 3, 3]
        fit = econ.linear(x, y, spec)
        assert fit["leverage"] is not None
        assert fit["cooks_distance"] is not None
        for key in ("covariance", "p_values", "lower", "leverage"):
            np.testing.assert_allclose(np.asarray(fit[key], dtype=float), case[key], atol=tolerance, rtol=0)
        np.testing.assert_allclose(fit["coefficients"], case["beta"], atol=tolerance, rtol=0)
        np.testing.assert_allclose(
            np.asarray(fit["cooks_distance"], dtype=float), case["cooks"], atol=tolerance, rtol=0
        )


def test_matrix_order_and_singular_design() -> None:
    x = np.array([[0, 0], [1, 0], [0, 1], [1, 1]], dtype=float)
    y = [5, 7, 2, 4]
    spec: wire.LinearSpec = {**LINEAR, "names": ["a", "b"]}
    for matrix in (np.ascontiguousarray(x), np.asfortranarray(x)):
        assert econ.linear(matrix, y, spec)["coefficients"] == pytest.approx([5, 2, -3])
    with pytest.raises(ValueError, match="columns"):
        econ.linear(x.T, y, spec)
    with pytest.raises(ValueError, match=r"ragged|rectangular"):
        econ.linear([[0], [1, 0], [0, 1], [1, 1]], y, spec)
    with pytest.raises(ValueError, match="rank"):
        econ.linear(x[:, [0, 0]], y, spec)
    with pytest.raises(ValueError, match="finite"):
        econ.linear(x, [1, float("nan"), 3, 4], spec)
    with pytest.raises(ValueError, match="unknown field"):
        econ.linear(x, y, cast("wire.LinearSpec", {**spec, "extra": True}))
    with pytest.raises(TypeError):
        econ.linear(x, [1, True, 3, 4], spec)
    constant = econ.linear([[0], [0], [0], [1]], [5] * 4, LINEAR)
    assert constant["statistics"] == constant["p_values"] == [None, None]
    assert constant["warnings"]
    _check_wire("linear_fit", constant)


def test_analytic_weights_and_cluster_reference_law() -> None:
    x = [[0], [1], [2], [3], [4], [5]]
    y = [0, 0, 3, 5, 4, 8]
    weights: list[float] = [1, 4, 1, 4, 1, 4]
    spec: wire.LinearSpec = {**LINEAR, "weights": weights, "clusters": [1, 1, 3, 3, 5, 5], "covariance": "cr1"}
    fit = econ.linear(x, y, spec)
    scaled = econ.linear(x, y, {**spec, "weights": [2 * w for w in weights]})
    assert fit["weighted"] is True
    assert fit["cluster_count"] == 3
    assert fit["reference_df"] == 2
    np.testing.assert_allclose(fit["covariance"], scaled["covariance"])
    with pytest.raises(ValueError, match="weight"):
        econ.linear(x, y, {**spec, "weights": [0] * 6})
    with pytest.raises(ValueError, match="invalid LinearSpec"):
        econ.linear(x, y, {**spec, "clusters": [2**32] * 6})


def test_two_way_clustering_uses_all_three_group_counts() -> None:
    spec: wire.LinearSpec = {
        **LINEAR,
        "names": [],
        "clusters": [1, 1, 2, 2],
        "other_clusters": [1, 2, 1, 2],
        "covariance": "cr0_two_way",
    }
    y = [0, 0, 2, 2]
    fit = econ.linear([], y, spec)
    assert fit["cluster_count"] == fit["other_cluster_count"] == 2
    assert fit["intersection_count"] == 4
    assert fit["reference_df"] == 1
    assert fit["covariance"][0][0] == pytest.approx(0.25)
    corrected = econ.linear([], y, {**spec, "covariance": "cr1_two_way"})
    assert corrected["covariance"][0][0] == pytest.approx(2 / 3)
    _check_wire("linear_spec", spec)
    _check_wire("linear_fit", corrected)
    with pytest.raises(ValueError, match="covariance"):
        econ.linear([], [0, 2, 2, 0], spec)
    with pytest.raises(ValueError, match="cluster"):
        econ.linear([], y, {**spec, "other_clusters": None})


def test_panel_dependence_uses_original_keys_and_retained_dates() -> None:
    panel: wire.PanelIndex = {
        "entities": [10] * 3 + [20] * 3 + [30],
        "periods": [1, 2, 4] * 2 + [1],
        "time_effects": False,
    }
    spec: wire.FeSpec = {"names": ["x"], "panel": panel, "covariance": "cr0_two_way", "level": 0.95}
    fit = econ.fixed_effects([[1], [-2], [1]] * 2 + [[0]], [0, -2, 2] * 2 + [99], spec)
    assert fit["fit"]["other_cluster_count"] == 3
    assert fit["fit"]["intersection_count"] == 6
    assert fit["panel"]["singleton_rows"] == [6]
    assert fit["entities"] == panel["entities"][:6]
    assert fit["periods"] == panel["periods"][:6]
    assert len(fit["residual_tolerances"]) == 6
    result = econ.panel_dependence(json.loads(json.dumps(fit)))
    assert result["valid_pairs"] == 1
    assert result["excluded_pairs"] == 0
    assert result["pairs"][0]["overlap"] == 3
    assert result["pairs"][0]["correlation"] == pytest.approx(1.0)
    assert result["cd"] == pytest.approx(np.sqrt(3))
    assert result["p_value"] == pytest.approx(0.0832645166635504)
    _check_wire("panel_dependence", result)
    with pytest.raises(ValueError, match="period"):
        econ.panel_dependence({**fit, "periods": [1, 2]})
    with pytest.raises(ValueError, match="tolerance"):
        econ.panel_dependence({**fit, "residual_tolerances": [-1.0] * 6})


@pytest.mark.parametrize("scale", [1, 10])
def test_panel_dependence_ignores_roundoff_on_an_exact_subset(scale: int) -> None:
    panel: wire.PanelIndex = {
        "entities": [i // 3 for i in range(33)],
        "periods": [1, 2, 3] * 11,
        "time_effects": False,
    }
    spec: wire.FeSpec = {"names": ["x"], "panel": panel, "covariance": "classical", "level": 0.95}
    y = [scale * value for value in [1, 2, 3] * 10 + [2, 0, 4]]
    fit = econ.fixed_effects([[1], [2], [3]] * 11, y, spec)
    diagnostic = econ.panel_dependence(fit)
    assert diagnostic["valid_pairs"] == 0
    assert diagnostic["excluded_pairs"] == 55
    assert diagnostic["cd"] is None
    assert diagnostic["p_value"] is None


def test_fixed_effects_and_instrumented_panel_share_the_sample() -> None:
    z = [-1, 0, 1] * 2 + [1, 0, -1] * 2
    u = [-1, 0, 1, 1, 0, -1] * 2
    d = [a + b for a, b in zip(z, u, strict=True)]
    y = [3 * t + 2 * b + i // 3 + i % 3 for i, (t, b) in enumerate(zip(d, u, strict=True))]
    panel: wire.PanelIndex = {"entities": [i // 3 for i in range(12)], "periods": [1, 2, 3] * 4, "time_effects": True}
    fe_spec: wire.FeSpec = {"names": ["d"], "panel": panel, "covariance": "cr1", "level": 0.95}
    fe = econ.fixed_effects([[v] for v in d], y, fe_spec)
    iv_spec: wire.IvSpec = {**IV, "panel": panel, "intercept": False, "covariance": "cr1"}
    instruments = [[v] for v in z]
    fit = econ.iv([], y, d, instruments, iv_spec)
    assert fe["fit"]["coefficients"] == pytest.approx([4])
    assert fit["fit"]["coefficients"] == pytest.approx([3])
    assert fit["partial_r_squared"] == pytest.approx(0.5)
    assert fit["panel"] is not None
    assert fe["panel"]["rows"] == fit["panel"]["rows"] == list(range(12))
    assert fit["panel"]["absorbed_rank"] == 6
    assert fit["first_stage"]["law"] == "chi_squared"
    diagnostic = econ.panel_dependence(fe)
    assert diagnostic["cd"] is None
    assert diagnostic["p_value"] is None
    assert diagnostic["reason"]
    for model in (fe, fit):
        table = econ.coefficient_table(model["fit"])
        columns = table.to_dict()
        assert columns["term"] == ["d"]
        assert columns["estimate"] == pytest.approx(model["fit"]["coefficients"])
        with pytest.raises(ValueError, match="linear fit"):
            econ.predict(model["fit"], [[1]], ["d"])
    _check_wire("fe_fit", fe)
    _check_wire("iv_fit", fit)
    with pytest.raises(ValueError, match="Duplicate panel key"):
        econ.fixed_effects([[v] for v in d], y, {**fe_spec, "panel": {**panel, "periods": [1] * 12}})


def test_iv_and_anderson_rubin() -> None:
    d = [0, 2, 0, 2, 2, 4, 2, 4]
    y = [3 * t + e for t, e in zip(d, [-1, 1, 1, -1] * 2, strict=True)]
    z = [[0]] * 4 + [[1]] * 4
    fit = econ.iv([], y, d, z, IV)
    assert fit["fit"]["coefficients"] == pytest.approx([0, 3])
    assert fit["partial_r_squared"] == pytest.approx(0.5)
    assert fit["first_stage"]["law"] == "f"
    assert econ.coefficient_table(fit["fit"]).num_rows == 2
    ar = econ.anderson_rubin([], y, d, z, IV, null=3.0)
    assert ar["p_value"] == pytest.approx(1.0)
    _check_wire("instrument_test", ar)
    with pytest.raises(TypeError):
        econ.anderson_rubin([], y, d, z, IV, null=True)


def test_adoption_effects_and_boolean_input() -> None:
    spec: wire.DidSpec = {"entities": [i // 4 for i in range(12)], "periods": [1, 2, 3, 4] * 3, "level": 0.95}
    y = [0, 2, 4, 6, 0, 0, 10, 12, 0, 0, 0, 0]
    treated = np.array(y) > 0
    fit = econ.did(y, treated, spec)
    assert fit["simple"]["estimate"] == pytest.approx(6.8)
    assert fit["simple"]["std_error"] is None
    assert fit["simple"]["lower"] is None
    assert fit["simple"]["upper"] is None
    assert fit["simple"]["unavailable"]
    assert fit["covariance"][-1][-1] == pytest.approx(2.0 * 1.68**2)
    reference = next(e["effect"] for e in fit["events"] if e["event_time"] == -1)
    assert reference["std_error"] == 0
    assert reference["unavailable"] is None
    assert [e["effect"]["estimate"] for e in fit["events"] if e["event_time"] >= 0] == pytest.approx([6, 8, 6])
    assert np.shape(fit["covariance"]) == (len(fit["names"]),) * 2
    _check_wire("did_fit", fit)
    with pytest.raises(TypeError, match="boolean"):
        econ.did(y, treated.astype(int), spec)
    with pytest.raises(ValueError, match="masked"):
        econ.did(y, np.ma.array(treated, mask=True), spec)
    treated[2] = False
    with pytest.raises(ValueError, match="revers"):
        econ.did(y, treated, spec)


def test_cutoff_ties_support_and_fuzzy_ratio() -> None:
    score = np.repeat(np.arange(-4, 5), 4)
    spec: wire.RdSpec = {"cutoff": 0, "bandwidth": 5, "bias_bandwidth": 5, "level": 0.95}
    sharp = econ.rd(score, 1 + 2 * score + 5 * (score >= 0), None, spec)
    assert sharp["estimate"] == pytest.approx(5.0)
    assert sharp["lower"] is not None
    assert sharp["upper"] is not None
    assert sharp["lower"] <= sharp["estimate"] <= sharp["upper"]
    assert sharp["bias_corrected"] == pytest.approx(5.0)
    assert sharp["robust_lower"] is not None
    assert sharp["robust_upper"] is not None
    assert sharp["robust_lower"] <= sharp["bias_corrected"] <= sharp["robust_upper"]
    assert (sharp["n_left"], sharp["n_right"]) == (16, 20)
    assert sharp["treatment_jump"] is None
    d = (np.arange(len(score)) % 4 < np.where(score < 0, 1, 3)).astype(float)
    fuzzy = econ.rd(score, 1 + 2 * score + 4 * d, d, spec)
    assert fuzzy["estimate"] == pytest.approx(4)
    assert fuzzy["treatment_jump"] == pytest.approx(0.5)
    assert fuzzy["outcome_jump"] == pytest.approx(2)
    _check_wire("rd_fit", fuzzy)


def test_forecasts_include_impact_then_positive_horizons() -> None:
    spec: wire.VarSpec = {"names": ["x"], "lags": 1, "intercept": True, "horizon": 2}
    fit = econ.var([[0], [1], [0], [2], [1], [2], [3]], spec)
    assert fit["n_obs"] == 6
    assert len(fit["irf"]) == 3
    assert fit["fevd"] == pytest.approx([1, 1])
    intercept, slope = fit["coefficients"]
    assert fit["forecasts"][0] == pytest.approx(intercept + slope * 3)
    assert fit["forecast_covariance"][0] == pytest.approx(fit["covariance"][0])
    assert fit["granger"] == []
    reconstruction = np.asarray(fit["initial"]) + fit["deterministic"] + fit["history"]
    np.testing.assert_allclose(reconstruction, [1, 0, 2, 1, 2, 3], atol=1e-12)
    _check_wire("var_fit", fit)


def test_missing_kalman_measurement_advances_the_clock() -> None:
    spec: wire.KalmanSpec = {
        "initial_mean": [0],
        "initial_covariance": [1],
        "transition": [1],
        "state_offset": [0],
        "process_covariance": [0.25],
        "observation": [1],
        "observation_offset": [0],
        "measurement_covariance": [3],
        "horizon": 1,
    }
    fit = econ.kalman([4, None], spec)
    assert fit["observed"] == 1
    assert fit["filtered_mean"] == pytest.approx([1, 1])
    assert fit["filtered_covariance"] == pytest.approx([0.75, 1.0])
    assert fit["forecast_covariance"] == pytest.approx([4.25])
    _check_wire("kalman_fit", fit)
    with pytest.raises(ValueError, match="finite"):
        econ.kalman([4, float("nan")], spec)
    with pytest.raises(ValueError, match="masked"):
        econ.kalman(cast("list[float | None]", np.ma.array([4.0, 7.0], mask=[False, True])), spec)


def test_economic_systems_preserve_sector_and_period_order() -> None:
    io = econ.leontief({
        "sectors": ["A", "B"],
        "transactions": [[20, 5], [20, 0]],
        "final_demand": [75, 30],
        "demand_shock": [7.8, 0],
        "cost_shock": [0.078, 0],
    })
    assert io["output"] == pytest.approx([100, 50])
    assert io["output_change"] == pytest.approx([10, 2])
    assert io["leontief_price_change"] == pytest.approx([0.1, 0.01])
    assert io["ghosh_value_change"] == pytest.approx([10.0, 0.5])
    _check_wire("io_fit", io)
    fit = econ.equilibrium({
        "variables": ["output"],
        "shocks": ["demand"],
        "current": [1],
        "lagged": [0.8],
        "constant": [2],
        "loadings": [0.3],
        "innovations": [1, 0, 0],
        "horizon": 3,
    })
    assert fit["steady_state"] == pytest.approx([10])
    assert fit["responses"] == pytest.approx([0.3, 0.24, 0.192])
    assert fit["simulation"] == pytest.approx([10.3, 10.24, 10.192])
    _check_wire("equilibrium_fit", fit)


@pytest.mark.parametrize(("code", "lost"), [(1, 0), (2, 1), (3, 2), (4, 0), (5, 1), (6, 2), (7, 2)])
def test_transform_round_trip(code: int, lost: int) -> None:
    original = [100, 110, 121, 125]
    path = econ.transform(original, code)
    assert econ.inverse_transform(path, code, original[:lost]) == pytest.approx(original[lost:])


def test_transform_rejects_bad_codes_and_anchors() -> None:
    with pytest.raises(TypeError):
        econ.transform([1, 2, 3], True)
    with pytest.raises(ValueError, match="code"):
        econ.transform([1, 2, 3], 8)
    with pytest.raises(ValueError, match="anchors"):
        econ.inverse_transform([3], 2, [])
    with pytest.raises(ValueError, match="strictly positive"):
        econ.transform([1, 2, -1], 7)
    with pytest.raises(ValueError, match="finite"):
        econ.inverse_transform([9999], 4, [])


def test_gmm_exact_identification_and_column_names() -> None:
    x = [[0], [0], [2], [2]]
    y = [1, 3, 7, 9]
    instruments = [[-1], [-1], [1], [1]]
    spec: wire.GmmSpec = {"names": ["d"], "instruments": ["z"], "intercept": True, "weighting": "two_step"}
    fit = econ.gmm(x, y, instruments, spec)
    assert fit["coefficients"] == pytest.approx([2, 3])
    assert fit["df"] == 0
    assert fit["hansen_j"] is None
    assert fit["p_value"] is None
    assert fit["unavailable"]
    _check_wire("gmm_fit", fit)
    with pytest.raises(ValueError, match="instruments"):
        econ.gmm(x, y, [[-1, -1], [1, 1]], spec)


def test_var_lags_share_a_common_estimation_window() -> None:
    x = [[1], [0], [-1], [1], [1], [0], [-1], [1]]
    spec: wire.VarSpec = {"names": ["x"], "lags": 2, "intercept": False, "horizon": 2}
    selection = econ.select_lags(x, spec)
    assert selection["n_obs"] == 6
    assert [s["lags"] for s in selection["scores"]] == [1, 2]
    assert selection["aic"] == selection["hq"] == selection["bic"] == 2
    _check_wire("lag_selection", selection)
    with pytest.raises(ValueError, match="column"):
        econ.select_lags([[1, 0], [-1, 1], [1, 0], [-1, 1]], spec)


def test_arima_random_walk_with_drift() -> None:
    spec: wire.ArimaSpec = {"p": 0, "d": 1, "q": 0, "intercept": True, "select_p": False, "horizon": 2}
    fit = econ.arima(np.array([9, 7, 4, 3, 1])[::-1], spec)
    assert fit["coefficients"] == pytest.approx([2])
    assert fit["variance"] == pytest.approx(0.5)
    assert fit["forecasts"] == pytest.approx([11, 13])
    assert fit["forecast_variance"] == pytest.approx([0.5, 1.0])
    _check_wire("arima_fit", fit)


def test_metric_test_resamples_the_same_periods_for_paired_series() -> None:
    a = np.array([3, 6, 4, -3, 2, 8, -2, 6])
    b = np.array([-1, 3, -2, -1, 0, 1, -3, 3])
    spec: wire.MetricSpec = {"seed": 42, "block_length": 2, "null_value": 2}
    paired = econ.metric_test(a, pd.Series(b), fmean, spec)
    single = econ.metric_test(a - b, None, fmean, spec)
    assert paired["estimate_a"] == fmean(a)
    assert paired["estimate_b"] == fmean(b)
    assert single["estimate_b"] is None
    assert paired["estimate"] == single["estimate"] == 3
    assert paired["std_error"] == single["std_error"] > 0
    assert paired["p_value"] == single["p_value"]
    assert paired["lower"] == single["lower"] == 6 - paired["upper"]
    assert (paired["replications"], paired["level"], paired["null_value"]) == (999, 0.95, 2)
    _check_wire("metric_spec", spec)
    _check_wire("metric_test", paired)
    _check_wire("metric_test", single)


def test_metric_test_accepts_an_analytics_metric() -> None:
    monthly = [0.01, -0.01, 0.03, 0.02, 0.01, 0.02]
    fit = econ.metric_test(
        monthly,
        None,
        lambda sample: analytics.volatility(sample, 12),
        {"block_length": 2, "seed": 42, "null_value": 0.05},
    )
    assert fit["estimate"] == analytics.volatility(monthly, 12)
    assert fit["lower"] < 0.05 < fit["upper"]


def test_metric_test_preserves_callback_exceptions_and_stops_on_failure() -> None:
    calls: list[list[float]] = []
    error = ArithmeticError("metric undefined on this draw")

    def metric(sample: list[float]) -> float:
        calls.append(sample)
        if len(calls) == 3:
            raise error
        return fmean(sample)

    with pytest.raises(ArithmeticError, match="metric undefined") as caught:
        econ.metric_test([1, 2, 3, 4], None, metric, {"seed": 42, "block_length": 1})
    assert caught.value is error
    assert len(calls) == 3
    assert all(isinstance(sample, list) for sample in calls)
    assert len({id(sample) for sample in calls}) == len(calls)


def test_metric_test_rejects_invalid_callbacks_and_bootstrap_settings() -> None:
    a = [1.0, 2.0, 3.0, 4.0]
    spec: wire.MetricSpec = {"seed": 42, "block_length": 1, "replications": 99}

    async def deferred(sample: list[float]) -> float:
        return fmean(sample)

    with pytest.raises(TypeError, match="synchronous"):
        econ.metric_test(a, None, cast("Callable[[list[float]], float]", deferred), spec)
    with pytest.raises(TypeError, match="callable"):
        econ.metric_test(a, None, cast("Callable[[list[float]], float]", 3), spec)
    with pytest.raises(TypeError, match="bool"):
        econ.metric_test(a, None, lambda _: True, spec)
    with pytest.raises(TypeError, match="scalar"):
        econ.metric_test(a, None, lambda _: cast("float", np.array(2.0)), spec)
    with pytest.raises(ValueError, match="finite"):
        econ.metric_test(a, None, lambda _: float("nan"), spec)
    with pytest.raises(ValueError, match="variation"):
        econ.metric_test(a, a, fmean, spec)
    with pytest.raises(ValueError, match="level"):
        econ.metric_test(a, None, fmean, {**spec, "level": 0.999})


def test_paired_sharpe_test_returns_annualized_difference_and_interval() -> None:
    a = np.array([0.01, -0.01, 0.03, 0.02, 0.01, 0.02])
    b = np.array([0.02, -0.02, 0.01, -0.01, 0.03, 0.00])
    spec: wire.SharpeSpec = {"periods_per_year": 12, "bandwidth": 1, "level": 0.95}
    test = econ.sharpe_test(a, pd.Series(b), spec)
    expected = np.sqrt(12) * (a.mean() / a.std(ddof=1) - b.mean() / b.std(ddof=1))
    assert test["difference"] == pytest.approx(expected)
    assert test["lower"] < 0 < test["difference"] < test["upper"]
    assert test["p_value"] == pytest.approx(0.0725024892)
    assert test["p_value"] == pytest.approx(econ.sharpe_test(b, a, spec)["p_value"])
    _check_wire("sharpe_spec", spec)
    _check_wire("sharpe_test", test)
    with pytest.raises(ValueError, match="matched"):
        econ.sharpe_test(a[:-1], b, spec)
    with pytest.raises(ValueError, match="masked"):
        econ.sharpe_test(a, np.ma.array(b, mask=[True, False, False, False, False, False]), spec)


def test_adf_and_hurst_use_consecutive_level_differences() -> None:
    y = np.array([10, 12, 13, 17, 15, 19, 22, 21, 24, 22, 20, 23, 17, 19, 15, 16])
    spec: wire.AdfSpec = {"lags": 1, "regression": "constant"}
    test = econ.adf(y, spec)
    assert test["n_obs"] == len(y) - 2
    assert test["statistic"] == pytest.approx(-1.899661375)
    assert test["statistic"] > test["critical_5pct"]
    assert 0.05 < test["p_value"] <= 1
    _check_wire("adf_spec", spec)
    _check_wire("adf_test", test)
    fit = econ.hurst(y, max_lag=4)
    assert fit["lag_std_dev"] == pytest.approx([np.std(y[h:] - y[:-h]) for h in range(1, 5)])
    assert fit["exponent"] == pytest.approx(0.45602318)
    _check_wire("hurst_fit", fit)
    with pytest.raises(TypeError):
        econ.hurst(y, True)
    with pytest.raises(ValueError, match="degrees of freedom"):
        econ.adf(y, {**spec, "lags": len(y)})


def test_mean_reversion_distinguishes_finite_and_unavailable_half_lives() -> None:
    fit = econ.mean_reversion([4, 6, 7, 7.5, 7.75])
    assert fit["n_obs"] == 4
    assert fit["phi"] == pytest.approx(0.5)
    assert fit["equilibrium"] == pytest.approx(8)
    assert fit["half_life"] == pytest.approx(1)
    _check_wire("mean_reversion", fit)
    explosive = econ.mean_reversion([1, 3, 7, 15, 31])
    assert explosive["equilibrium"] is None
    assert explosive["half_life"] is None
    _check_wire("mean_reversion", explosive)


def test_correlogram_exact_calendar_pairs_and_long_run_covariance() -> None:
    y: list[float] = [1, 2, 1, 2, 1, 2]
    spec: wire.CorrelogramSpec = {"max_lag": 2, "fit_df": 0, "bandwidth": 1, "kernel": "bartlett", "demean": True}
    fit = econ.correlogram(y, spec)
    assert fit["pair_counts"] == [6, 5, 4]
    assert fit["acf"] == pytest.approx([1, -5 / 6, 2 / 3])
    assert fit["long_run_covariance"][0][0] == pytest.approx(1 / 24)
    assert fit["p_value"] is not None
    assert 0 <= fit["p_value"] <= 1
    _check_wire("correlogram_fit", fit)
    gapped = econ.correlogram(y, {**spec, "periods": [1, 2, 3, 5, 6, 7], "other": y})
    assert gapped["pair_counts"] == [6, 4, 3]
    assert gapped["cross_correlation"] is not None
    assert gapped["cross_correlation"][2] == pytest.approx(1.0)
    assert gapped["ljung_box"] is None
    assert gapped["p_value"] is None
    assert gapped["unavailable"]


def test_table_balance_matches_both_margins() -> None:
    spec: wire.BalanceSpec = {
        "sectors": ["A", "B"],
        "transactions": [[1, 1], [1, 1]],
        "row_targets": [3, 7],
        "column_targets": [4, 6],
    }
    balanced = econ.balance(spec)
    np.testing.assert_allclose(balanced["transactions"], [[1.2, 1.8], [2.8, 4.2]])
    assert balanced["max_error"] < 1e-8
    _check_wire("balance_fit", balanced)


def test_output_decomposition_with_fixed_technology() -> None:
    base: wire.IoSpec = {"sectors": ["A"], "transactions": [[10]], "final_demand": [90]}
    current: wire.IoSpec = {"sectors": ["A"], "transactions": [[12]], "final_demand": [108]}
    fit = econ.decompose({"base": base, "current": current})
    assert fit["change"] == pytest.approx([20])
    assert fit["technology"] == pytest.approx([0])
    assert fit["final_demand"] == pytest.approx([20])
    _check_wire("decomposition_fit", fit)


@pytest.mark.parametrize("method", ["policy_iteration", "value_iteration"])
def test_bellman_uses_feasible_actions_and_zero_based_policy(method: wire.BellmanMethod) -> None:
    spec: wire.BellmanSpec = {
        "states": ["empty", "stocked"],
        "actions": ["hold", "sell"],
        "rewards": [0, 0, 0, 2],
        "feasible": [True, False, True, True],
        "transitions": [0, 1, 0, 0, 0, 1, 1, 0],
        "discount": 0.5,
        "method": method,
        "tolerance": 1e-10,
        "max_iterations": 100,
    }
    fit = econ.bellman(spec)
    assert fit["policy"] == [0, 1]
    assert fit["values"] == pytest.approx([4 / 3, 8 / 3])
    assert fit["residual"] <= spec["tolerance"]
    _check_wire("bellman_fit", fit)


@pytest.mark.parametrize(
    ("name", "reason"),
    [
        ("iv", "projected treatment loses rank"),
        ("gmm", "weighting matrix is rank deficient"),
        ("arima", "innovation variance"),
        ("kalman", "innovation covariance is singular"),
        ("leontief", "baseline output"),
        ("bellman", "stalled"),
    ],
)
def test_unsupported_estimates_raise_mapped_errors(name: str, reason: str) -> None:
    source = Path(__file__).parents[2] / "finstack-quant/econ/tests/golden/host_rejections.json"
    args = json.loads(source.read_text())[name]
    error = RuntimeError if name == "bellman" else ValueError
    with pytest.raises(error, match=reason):
        getattr(econ, name)(*args)
