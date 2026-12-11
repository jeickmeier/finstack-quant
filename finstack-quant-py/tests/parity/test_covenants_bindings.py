"""Focused parity checks for the covenant binding slice."""

from __future__ import annotations

import datetime
import json
import math
import pickle

import pandas as pd
import pytest

from finstack_quant import covenants


def _specs(template: covenants.CovenantTemplate) -> list[dict[str, object]]:
    return [json.loads(spec.to_json()) for spec in covenants.covenant_template(template)]


def _engine_json(spec: dict[str, object]) -> str:
    return json.dumps({"specs": [spec], "breach_history": [], "windows": [], "waivers": []})


def _evaluate(engine_json: str, metrics: object, as_of: object) -> dict[str, covenants.CovenantReport]:
    """Evaluate an engine held as JSON text: load it, then call the typed method."""
    return covenants.CovenantEngine.from_json(engine_json).evaluate(metrics, as_of)


def test_covenant_template_roundtrip_and_evaluate() -> None:
    specs = _specs(covenants.CovenantTemplate.lbo_standard(5.0, 1.5, 1.2, 10_000_000.0))

    canonical_engine = covenants.CovenantEngine.from_json(_engine_json(specs[0])).to_json()
    reports = _evaluate(
        canonical_engine,
        {"debt_to_ebitda": 4.0},
        "2026-03-31",
    )

    report = reports["max_debt_ebitda"]
    assert isinstance(report, covenants.CovenantReport)
    assert report.passed is True
    assert report.actual_value == pytest.approx(4.0)
    assert report.threshold == pytest.approx(5.0)
    assert report.headroom is not None
    assert report.headroom > 0.0
    assert "numeric_mode" in report.meta


def test_loaded_engine_accepts_dict_metrics_and_specs_only_document() -> None:
    """`{"specs": [...]}` is a complete engine document and metrics may be a dict."""
    specs = _specs(covenants.CovenantTemplate.lbo_standard(5.0, 1.5, 1.2, 10_000_000.0))
    engine = json.dumps({"specs": specs})
    metrics = {
        "debt_to_ebitda": 4.0,
        "interest_coverage": 3.0,
        "fixed_charge_coverage": 1.5,
        "capex": 5_000_000.0,
    }
    reports = _evaluate(engine, metrics, "2026-03-31")
    assert list(reports) == ["max_debt_ebitda", "min_interest_coverage", "min_fcc", "max_capex"]
    assert _evaluate(engine, json.loads(json.dumps(metrics)), "2026-03-31") == reports
    with pytest.raises(TypeError, match="metrics must be a dict"):
        _evaluate(engine, json.dumps(metrics), "2026-03-31")
    assert json.loads(covenants.CovenantEngine.from_json(engine).to_json())["waivers"] == []


def test_loaded_engine_missing_metric_raises_key_error() -> None:
    specs = _specs(covenants.CovenantTemplate.cov_lite(7.0, 4.5))
    with pytest.raises(KeyError, match="senior_leverage"):
        _evaluate(json.dumps({"specs": specs}), {"total_leverage": 5.0}, "2026-03-31")


def test_loaded_engine_report_dataframe_and_pickle() -> None:
    spec = _specs(covenants.CovenantTemplate.lbo_standard(5.0, 1.5, 1.2, 10_000_000.0))[0]
    report = _evaluate(
        _engine_json(spec),
        {"debt_to_ebitda": 5.5},
        "2026-03-31",
    )["max_debt_ebitda"]

    assert report.passed is False

    frame = report.to_pandas()
    assert list(frame.columns) == [
        "covenant_type",
        "covenant_id",
        "passed",
        "actual_value",
        "threshold",
        "headroom",
        "headroom_raw",
        "details",
    ]
    assert len(frame) == 1
    assert not bool(frame["passed"].iloc[0])
    assert report.to_polars().height == 1
    assert report.to_arrow().column_names() == list(frame.columns)

    revived = pickle.loads(pickle.dumps(report))  # noqa: S301
    assert revived.to_json() == report.to_json()
    assert revived == report
    assert repr(report).startswith("CovenantReport(")
    assert 'covenant_id="max_debt_ebitda"' in repr(report)
    assert "Some(" not in repr(report)


def test_covenant_report_json_roundtrip() -> None:
    report = {
        "covenant_type": "Debt/EBITDA <= 5.00x",
        "covenant_id": "max_debt_to_ebitda",
        "passed": False,
        "actual_value": 5.5,
        "threshold": 5.0,
        "details": "Exceeded",
        "headroom": -0.1,
    }

    typed = covenants.CovenantReport.from_json(json.dumps(report))
    canonical = json.loads(typed.to_json())

    # Canonicalization stamps the policy envelope onto the report; every field
    # the caller supplied must survive it byte-for-byte.
    meta = canonical.pop("meta")
    assert canonical == report
    assert meta["numeric_mode"] == "f64"
    assert "mode" not in meta["rounding"]

    assert typed.covenant_type == "Debt/EBITDA <= 5.00x"
    assert typed.covenant_id == "max_debt_to_ebitda"
    assert typed.passed is False
    assert typed.actual_value == pytest.approx(5.5)
    assert typed.threshold == pytest.approx(5.0)
    assert typed.details == "Exceeded"
    assert typed.headroom == pytest.approx(-0.1)


def test_covenant_engine_rejects_unknown_fields() -> None:
    engine = {
        "specs": [],
        "breach_history": [],
        "windows": [],
        "waviers": [],
    }

    with pytest.raises(ValueError, match="unknown field"):
        covenants.CovenantEngine.from_json(json.dumps(engine))


def test_threshold_schedule_validation_maps_to_value_error() -> None:
    spec = _specs(covenants.CovenantTemplate.lbo_standard(5.0, 1.5, 1.2, 10_000_000.0))[0]
    spec["threshold_schedule"] = [
        ["2025-01-01", 5.0],
        ["2025-01-01", 4.5],
    ]

    with pytest.raises(ValueError, match="duplicate date"):
        covenants.CovenantSpec.from_json(json.dumps(spec))


@pytest.mark.parametrize("bad", [math.nan, math.inf, -1.0])
def test_templates_reject_non_finite_and_negative_thresholds(bad: float) -> None:
    with pytest.raises(ValueError, match="finite and non-negative"):
        covenants.covenant_template(covenants.CovenantTemplate.lbo_standard(bad, 2.0, 1.1, 50.0))
    with pytest.raises(ValueError, match="finite and non-negative"):
        covenants.covenant_template(covenants.CovenantTemplate.cov_lite(7.0, bad))


def test_covenant_template_wire_form_and_packages() -> None:
    template = covenants.CovenantTemplate.lbo_standard(6.0, 2.0, 1.1, 50.0)
    assert template.kind == "lbo_standard"
    assert json.loads(template.to_json()) == {
        "kind": "lbo_standard",
        "initial_leverage": 6.0,
        "interest_coverage": 2.0,
        "fixed_charge_coverage": 1.1,
        "max_capex": 50.0,
    }
    assert covenants.CovenantTemplate.from_json(template.to_json()) == template
    assert pickle.loads(pickle.dumps(template)) == template  # noqa: S301 - trusted in-process round trip
    with pytest.raises(ValueError, match="unknown field"):
        covenants.CovenantTemplate.from_json(
            '{"kind": "cov_lite", "max_leverage": 7.0, "max_senior_leverage": 4.5, "x": 1}'
        )
    assert [
        s.covenant.label
        for s in covenants.covenant_template(covenants.CovenantTemplate.project_finance(1.2, 1.1, 10.0, 7.0))
    ] == [
        "min_dscr_default",
        "min_dscr_lockup",
        "min_liquidity",
        "max_net_debt_ebitda",
    ]
    assert [
        s.metric_id for s in covenants.covenant_template(covenants.CovenantTemplate.real_estate(1.25, 0.08, 0.75))
    ] == ["dscr", "debt_yield", "ltv"]
    assert [s.covenant.scope for s in covenants.covenant_template(covenants.CovenantTemplate.cov_lite(7.0, 4.5))] == [
        "incurrence"
    ] * 3


def test_typed_engine_matches_its_json_round_trip() -> None:
    covenant = (
        covenants
        .Covenant(covenants.CovenantType.max_debt_to_ebitda(4.5), "max_total_leverage")
        .with_test_frequency("3M")
        .with_cure_period(60)
        .with_consequence(covenants.CovenantConsequence.rate_increase(200.0))
    )
    assert covenant.cure_period_days == 60
    assert str(covenant.test_frequency) == "3M"
    assert [c.kind for c in covenant.consequences] == ["rate_increase"]
    assert covenant.scope == "maintenance"
    assert covenant.with_scope("incurrence").scope == "incurrence"
    with pytest.raises(ValueError, match="expected `maintenance` or `incurrence`"):
        covenant.with_scope("sometimes")

    engine = covenants.CovenantEngine().add_spec(covenants.CovenantSpec(covenant, "debt_to_ebitda"))
    assert len(engine) == 1
    typed = engine.evaluate({"debt_to_ebitda": 3.2}, datetime.date(2025, 3, 31))
    bridged = _evaluate(engine.to_json(), {"debt_to_ebitda": 3.2}, "2025-03-31")
    assert typed == bridged
    assert typed["max_total_leverage"].passed is True
    assert typed["max_total_leverage"].threshold == pytest.approx(4.5)

    with pytest.raises(KeyError, match="debt_to_ebitda"):
        engine.evaluate({}, "2025-03-31")
    with pytest.raises(ValueError, match="bool"):
        engine.evaluate({"debt_to_ebitda": True}, "2025-03-31")

    revived = pickle.loads(pickle.dumps(engine))  # noqa: S301
    assert revived == engine
    assert covenants.CovenantEngine.from_json('{"specs": []}').specs == []


def test_threshold_schedule_and_waiver_typed() -> None:
    schedule = covenants.ThresholdSchedule([(datetime.date(2027, 1, 1), 6.0), ("2026-01-01", 6.5)])
    assert schedule.entries == [(datetime.date(2026, 1, 1), 6.5), (datetime.date(2027, 1, 1), 6.0)]
    assert schedule.threshold_for("2025-12-31") is None
    assert schedule.threshold_for("2026-06-30") == pytest.approx(6.5)
    with pytest.raises(ValueError, match="duplicate date"):
        covenants.ThresholdSchedule([("2026-01-01", 6.5), ("2026-01-01", 6.0)])

    covenant = covenants.Covenant(covenants.CovenantType.max_debt_to_ebitda(7.0), "max_leverage").with_test_frequency(
        "3M"
    )
    spec = covenants.CovenantSpec(covenant, "debt_to_ebitda").with_threshold_schedule(schedule)
    assert spec.threshold_schedule == schedule
    engine = covenants.CovenantEngine([spec])
    assert engine.evaluate({"debt_to_ebitda": 6.2}, "2025-12-31")["max_leverage"].threshold == pytest.approx(7.0)
    assert engine.evaluate({"debt_to_ebitda": 6.2}, "2026-03-31")["max_leverage"].threshold == pytest.approx(6.5)
    assert engine.evaluate({"debt_to_ebitda": 6.2}, "2027-03-31")["max_leverage"].passed is False

    waiver = covenants.CovenantWaiver("max_leverage", "2027-01-01", "2027-12-31", amended_threshold=8.0)
    engine.add_waiver(waiver)
    assert engine.waivers == [waiver]
    assert engine.evaluate({"debt_to_ebitda": 6.2}, "2027-03-31")["max_leverage"].threshold == pytest.approx(8.0)
    full = covenants.CovenantWaiver("max_leverage", "2028-01-01", description="Full waiver")
    engine.add_waiver(full)
    report = engine.evaluate({"debt_to_ebitda": 9.0}, "2028-06-30")["max_leverage"]
    assert report.passed is True
    assert report.details == "Waived by lender agreement"
    assert full.expiry_date is None
    assert pickle.loads(pickle.dumps(waiver)) == waiver  # noqa: S301


def test_springing_condition_gates_evaluation() -> None:
    condition = covenants.SpringingCondition("revolver_utilization", "minimum", 0.30)
    covenant = (
        covenants
        .Covenant(covenants.CovenantType.max_total_leverage(5.0), "springing_leverage")
        .with_test_frequency("3M")
        .with_springing_condition(condition)
    )
    assert covenant.springing_condition == condition
    engine = covenants.CovenantEngine([covenants.CovenantSpec(covenant, "total_leverage")])
    unsprung = engine.evaluate({"total_leverage": 6.0, "revolver_utilization": 0.1}, "2026-03-31")
    assert unsprung["springing_leverage"].passed is True
    assert unsprung["springing_leverage"].actual_value is None
    sprung = engine.evaluate({"total_leverage": 6.0, "revolver_utilization": 0.5}, "2026-03-31")
    assert sprung["springing_leverage"].passed is False
    with pytest.raises(ValueError, match="maximum"):
        covenants.SpringingCondition("x", "between", 1.0)


def test_evaluate_and_track_records_and_cures_breaches() -> None:
    engine = covenants.CovenantEngine(covenants.covenant_template(covenants.CovenantTemplate.cov_lite(7.0, 4.5)))
    engine.evaluate_and_track({"total_leverage": 7.5, "senior_leverage": 3.0}, "2026-03-31", "incurrence")
    breach = engine.breach_history[0]
    assert breach.covenant_id == "max_total_leverage"
    assert breach.breach_date == datetime.date(2026, 3, 31)
    assert breach.cure_deadline == datetime.date(2026, 4, 30)
    assert breach.is_cured is False
    engine.evaluate_and_track({"total_leverage": 6.5, "senior_leverage": 3.0}, "2026-04-15", "incurrence")
    assert engine.breach_history[0].is_cured is True
    assert pickle.loads(pickle.dumps(breach)) == breach  # noqa: S301


def test_evaluate_series_and_reports_to_dataframe() -> None:
    engine = covenants.CovenantEngine(covenants.covenant_template(covenants.CovenantTemplate.cov_lite(7.0, 4.5)))
    frame = pd.DataFrame(
        {"total_leverage": [6.0, 7.5], "senior_leverage": [3.0, 3.5]},
        index=pd.to_datetime(["2026-03-31", "2026-06-30"]),
    )
    out_tbl = engine.evaluate_series(frame)
    out = out_tbl.to_pandas()
    assert list(out.columns) == [
        "as_of",
        "covenant",
        "covenant_type",
        "passed",
        "actual_value",
        "threshold",
        "headroom",
        "headroom_raw",
        "details",
    ]
    assert len(out) == 6
    assert out.loc[out["covenant"] == "max_total_leverage", "passed"].tolist() == [True, False]
    assert out["as_of"].iloc[0] == "2026-03-31"
    assert out_tbl.to_polars().height == 6

    reports = engine.evaluate({"total_leverage": 6.0, "senior_leverage": 3.0}, "2026-03-31")
    report_tbl = covenants.reports_table(reports)
    table = report_tbl.to_pandas()
    assert table["covenant"].tolist() == ["max_total_leverage", "max_senior_leverage", "negative"]
    assert bool(table["passed"].all())
    first_date = [
        {key: value for key, value in row.items() if key != "as_of"}
        for row in out_tbl.to_records()
        if row["as_of"] == "2026-03-31"
    ]
    assert first_date == report_tbl.to_records()
    for row in first_date:
        key = row.pop("covenant")
        single = reports[key].to_arrow().to_records()[0]
        assert single.pop("covenant_id") == key
        assert single == row


def test_forecast_covenant_and_breaches_from_dataframe() -> None:
    spec = covenants.CovenantSpec(
        covenants.Covenant(covenants.CovenantType.max_debt_to_ebitda(4.5), "max_leverage").with_test_frequency("3M"),
        "debt_to_ebitda",
    )
    frame = pd.DataFrame(
        {"debt_to_ebitda": [4.0, 4.4, 4.8]},
        index=pd.to_datetime(["2026-03-31", "2026-06-30", "2026-09-30"]),
    )
    forecast = covenants.forecast_covenant(spec, frame)
    assert forecast.test_dates == [datetime.date(2026, 3, 31), datetime.date(2026, 6, 30), datetime.date(2026, 9, 30)]
    assert forecast.breach_probability == [0.0, 0.0, 1.0]
    assert forecast.first_breach_date == datetime.date(2026, 9, 30)
    assert forecast.comparator == "at_most"
    table = forecast.to_pandas()
    assert list(table.columns) == [
        "test_date",
        "projected_value",
        "threshold",
        "headroom",
        "headroom_raw",
        "breach_probability",
        "breach_probability_stderr",
    ]
    assert len(table) == 3
    assert forecast.to_polars().height == 3
    assert forecast.to_arrow().num_rows == 3
    assert pickle.loads(pickle.dumps(forecast)) == forecast  # noqa: S301

    config = covenants.CovenantForecastConfig(stochastic=True, volatility=0.25, reference_date="2025-12-31")
    stochastic = covenants.forecast_covenant(spec, frame, config)
    assert all(0.0 < p < 1.0 for p in stochastic.breach_probability[:2])
    with pytest.raises(ValueError, match="volatility"):
        covenants.forecast_covenant(
            spec, frame, covenants.CovenantForecastConfig(stochastic=True, reference_date="2025-12-31")
        )
    # Frame rows carry only test dates, so a stochastic forecast must say where
    # its horizon starts; a default anchor would be one period too short.
    with pytest.raises(ValueError, match="reference_date"):
        covenants.forecast_covenant(spec, frame, covenants.CovenantForecastConfig(stochastic=True, volatility=0.25))
    with pytest.raises(ValueError, match="reference_date"):
        covenants.forecast_breaches(
            covenants.CovenantEngine([spec]),
            frame,
            covenants.CovenantForecastConfig(stochastic=True, volatility=0.25),
        )
    with pytest.raises(KeyError, match="debt_to_ebitda"):
        covenants.forecast_covenant(spec, frame.rename(columns={"debt_to_ebitda": "other"}))

    explicit = covenants.CovenantSpec(
        covenants.Covenant(covenants.CovenantType.max_debt_to_ebitda(4.5), "adjusted").with_test_frequency("3M"),
        "adjusted_leverage",
    )
    with pytest.raises(KeyError, match="adjusted_leverage"):
        covenants.forecast_covenant(explicit, frame)

    engine = covenants.CovenantEngine(covenants.covenant_template(covenants.CovenantTemplate.cov_lite(7.0, 4.5)))
    projections = pd.DataFrame(
        {"total_leverage": [6.0, 7.5], "senior_leverage": [3.0, 5.0]},
        index=pd.to_datetime(["2026-03-31", "2026-06-30"]),
    )
    breaches = covenants.forecast_breaches(
        engine, projections, covenants.CovenantForecastConfig().with_scope("incurrence")
    )
    # Rust sorts breaches by (breach_date, covenant_id), not by spec order.
    assert [(b.covenant_id, b.breach_date) for b in breaches] == [
        ("max_senior_leverage", datetime.date(2026, 6, 30)),
        ("max_total_leverage", datetime.date(2026, 6, 30)),
    ]
    assert covenants.breaches_table(breaches).to_pandas()["breach_date"].tolist() == ["2026-06-30", "2026-06-30"]
    assert covenants.breaches_table([]).column_names()[0] == "covenant_id"


def test_forecast_rejects_duplicate_columns_and_incomplete_observations() -> None:
    spec = covenants.CovenantSpec(
        covenants.Covenant(covenants.CovenantType.max_debt_to_ebitda(4.5), "leverage").with_test_frequency("3M"), "x"
    )
    engine = covenants.CovenantEngine([spec])
    index = pd.to_datetime(["2026-03-31"])
    duplicate = pd.DataFrame([[8.0, 2.0]], columns=["x", "x"], index=index)
    for call in (lambda: engine.evaluate_series(duplicate), lambda: covenants.forecast_covenant(spec, duplicate)):
        with pytest.raises(ValueError, match="duplicate metric columns"):
            call()
    for value in (math.nan, math.inf, -math.inf):
        frame = pd.DataFrame({"x": [value]}, index=index)
        with pytest.raises(ValueError, match="finite"):
            engine.evaluate({"x": value}, "2026-03-31")
        with pytest.raises(ValueError, match="finite"):
            _evaluate(engine.to_json(), {"x": value}, "2026-03-31")
        with pytest.raises(ValueError, match="finite"):
            covenants.forecast_breaches(engine, frame)
    with pytest.raises(KeyError):
        covenants.forecast_breaches(engine, pd.DataFrame({"other": [1.0]}, index=index))


def test_window_terms_and_waivers_reconcile_spot_forecast_and_history() -> None:
    spec = covenants.CovenantSpec(
        covenants
        .Covenant(covenants.CovenantType.max_debt_to_ebitda(4.5), "leverage")
        .with_test_frequency("3M")
        .with_consequence(covenants.CovenantConsequence.rate_increase(100.0)),
        "x",
    )
    engine = covenants.CovenantEngine.from_json(
        json.dumps({
            "specs": [],
            "windows": [{"start": "2026-01-01", "end": "2026-12-31", "covenants": [json.loads(spec.to_json())]}],
        })
    )
    engine.evaluate_and_track({"x": 5.0}, "2026-03-31", "maintenance")
    breach = engine.breach_history[0]
    assert breach.cure_deadline == datetime.date(2026, 4, 30)
    assert [c.kind for c in breach.consequences] == ["rate_increase"]
    assert covenants.CovenantEngine.from_json(engine.to_json()) == engine
    frame = pd.DataFrame({"x": [5.0]}, index=pd.to_datetime(["2026-06-30"]))
    assert len(covenants.forecast_breaches(engine, frame)) == 1
    engine.add_waiver(covenants.CovenantWaiver("leverage", "2026-06-01", amended_threshold=6.0))
    assert engine.evaluate({"x": 5.0}, "2026-06-30")["leverage"].passed
    assert covenants.forecast_breaches(engine, frame) == []
    engine.add_waiver(covenants.CovenantWaiver("leverage", "2026-07-01", amended_threshold=4.0))
    with pytest.raises(ValueError, match="overlapping waivers"):
        engine.validate()


def test_net_cash_and_negative_earnings_have_distinct_outcomes() -> None:
    spec = covenants.CovenantSpec(
        covenants.Covenant(covenants.CovenantType.max_net_debt_to_ebitda(4.5), "net").with_test_frequency("3M"),
        "net_ratio",
    ).with_denominator_metric("adjusted_ebitda")
    assert spec.denominator_metric_id == "adjusted_ebitda"
    engine = covenants.CovenantEngine([spec])
    for earnings in (50.0, -50.0, 0.0):
        metrics = {"net_ratio": -1.0, "adjusted_ebitda": earnings}
        spot = engine.evaluate(metrics, "2026-03-31")["net"]
        assert spot.passed == (earnings > 0)
        assert (spot.headroom is not None) == (earnings > 0)
        assert _evaluate(engine.to_json(), metrics, "2026-03-31")["net"] == spot
        forecast = covenants.forecast_covenant(spec, pd.DataFrame([metrics], index=pd.to_datetime(["2026-03-31"])))
        assert forecast.breach_probability == [0.0 if earnings > 0 else 1.0]
    with pytest.raises(KeyError):
        engine.evaluate({"net_ratio": -1.0}, "2026-03-31")


def test_invalid_trigger_and_inactive_forecast_cannot_create_false_decisions() -> None:
    covenant = covenants.Covenant(covenants.CovenantType.max_debt_to_ebitda(4.5), "leverage").with_test_frequency("3M")
    invalid = covenant.with_springing_condition(covenants.SpringingCondition("utilization", "minimum", math.nan))
    with pytest.raises(ValueError, match="threshold finite"):
        covenants.CovenantEngine([covenants.CovenantSpec(invalid, "x")]).validate()
    raw = json.loads(covenants.CovenantSpec(covenant, "x").to_json())
    raw["covenant"]["is_active"] = False
    inactive = covenants.CovenantSpec.from_json(json.dumps(raw))
    frame = pd.DataFrame({"other": [1.0]}, index=pd.to_datetime(["2026-03-31"]))
    forecast = covenants.forecast_covenant(inactive, frame)
    assert forecast.breach_probability == [0.0]
    assert forecast.projected_values == [None]


def test_forecast_scope_and_mc_boundaries() -> None:
    engine = covenants.CovenantEngine(covenants.covenant_template(covenants.CovenantTemplate.cov_lite(7.0, 4.5)))
    frame = pd.DataFrame({"total_leverage": [8.0], "senior_leverage": [5.0]}, index=pd.to_datetime(["2026-03-31"]))
    assert covenants.forecast_breaches(engine, frame) == []
    config = covenants.CovenantForecastConfig().with_scope("incurrence")
    assert config.scope == "incurrence"
    assert len(covenants.forecast_breaches(engine, frame, config)) == 2
    with pytest.raises(ValueError, match="expected `maintenance` or `incurrence`"):
        config.with_scope("invalid")
    with pytest.raises(ValueError, match="independent samples"):
        covenants.forecast_breaches(
            engine,
            frame,
            covenants.CovenantForecastConfig(stochastic=True, volatility=0.2, num_paths=1, reference_date="2025-12-31"),
        )


@pytest.mark.parametrize(
    ("metrics", "error", "message"),
    [
        ('{"debt_to_ebitda": true}', ValueError, "Metric 'debt_to_ebitda' must be a number, got bool"),
        ("[1,2]", TypeError, "metrics must be a dict[str, float], got list"),
    ],
)
def test_metric_map_refuses_json_text_and_wrong_shapes(metrics: str, error: type[Exception], message: str) -> None:
    """A metric map is a ``dict``: JSON text is refused, and a wrong shape loaded with ``json.loads`` raises.

    An engine loaded from text and the engine it was loaded into raise the same error for the same input.
    """
    specs = _specs(covenants.CovenantTemplate.lbo_standard(5.0, 1.5, 1.2, 10_000_000.0))
    engine_json = _engine_json(specs[0])
    engine = covenants.CovenantEngine.from_json(engine_json)
    with pytest.raises(TypeError, match="metrics must be a dict"):
        _evaluate(engine_json, metrics, "2026-03-31")
    with pytest.raises(TypeError, match="metrics must be a dict"):
        engine.evaluate(metrics, "2026-03-31")
    with pytest.raises(error) as from_function:
        _evaluate(engine_json, json.loads(metrics), "2026-03-31")
    assert str(from_function.value).startswith(message)
    with pytest.raises(error) as from_method:
        engine.evaluate(json.loads(metrics), "2026-03-31")
    assert str(from_method.value) == str(from_function.value)


def test_metric_less_spec_matches_rust_and_its_json_round_trips() -> None:
    """CFCC-004: ``CovenantSpec(covenant)`` is Rust ``CovenantSpec::new``."""
    covenant = covenants.Covenant(covenants.CovenantType.max_net_debt_to_ebitda(4.0), "lev").with_test_frequency("3M")
    spec = covenants.CovenantSpec(covenant)
    assert spec.metric_id is None
    assert spec.denominator_metric_id == covenants.CovenantSpec(covenant, "lev").denominator_metric_id == "ebitda"
    assert covenants.CovenantSpec.from_json(spec.to_json()) == spec


def test_covenant_json_loaders_validate_configuration() -> None:
    covenant = covenants.Covenant(covenants.CovenantType.max_net_debt_to_ebitda(4.0), "lev").with_test_frequency("3M")
    spec = json.loads(covenants.CovenantSpec(covenant).to_json())
    del spec["denominator_metric_id"]

    with pytest.raises(ValueError, match="requires denominator_metric_id"):
        covenants.CovenantSpec.from_json(json.dumps(spec))
    with pytest.raises(ValueError, match="requires denominator_metric_id"):
        covenants.CovenantEngine.from_json(json.dumps({"specs": [spec]}))


def test_scope_and_threshold_labels_are_parsed_by_one_rust_parser() -> None:
    """CFCC-006: every scope entry point reports the same serde error."""
    covenant = covenants.Covenant(covenants.CovenantType.max_debt_to_ebitda(4.5), "lev").with_test_frequency("3M")
    engine = covenants.CovenantEngine([covenants.CovenantSpec(covenant, "lev")])
    messages = set()
    for call in (
        lambda: covenant.with_scope("Maintenance"),
        lambda: covenants.CovenantForecastConfig().with_scope("Maintenance"),
        lambda: engine.evaluate_and_track({"lev": 3.0}, "2025-03-31", "Maintenance"),
    ):
        with pytest.raises(ValueError, match="unknown variant") as caught:
            call()
        messages.add(str(caught.value))
    assert len(messages) == 1
    assert covenant.with_scope("incurrence").scope == "incurrence"
    assert json.loads(covenant.to_json())["scope"] == covenant.scope == "maintenance"
    assert covenants.CovenantType.custom("ltv", "maximum", 0.75).bound_kind == "at_most"
    assert covenants.CovenantType.min_dscr(1.2).bound_kind == "at_least"
    condition = covenants.SpringingCondition("u", "minimum", 0.3)
    assert (condition.test, condition.value) == ("minimum", 0.3)
    for build in (
        lambda: covenants.CovenantType.custom("ltv", "Maximum", 0.75),
        lambda: covenants.SpringingCondition("u", "Maximum", 0.3),
    ):
        with pytest.raises(ValueError, match=r'test must be "maximum" or "minimum", got "Maximum"'):
            build()


@pytest.mark.parametrize("bad", [math.nan, math.inf, -math.inf])
def test_loaded_engine_matches_typed_evaluate_for_non_finite_metrics(bad: float) -> None:
    """CFCC-016: a metric dict reaches Rust as numbers, never as JSON text."""
    covenant = covenants.Covenant(covenants.CovenantType.max_debt_to_ebitda(4.5), "lev").with_test_frequency("3M")
    engine = covenants.CovenantEngine([covenants.CovenantSpec(covenant, "lev")])
    engine_json = engine.to_json()
    unread = {"lev": 3.0, "unused": bad}
    assert _evaluate(engine_json, unread, "2025-03-31") == engine.evaluate(unread, "2025-03-31")
    read = {"lev": bad}
    with pytest.raises(ValueError, match="must be finite") as typed:
        engine.evaluate(read, "2025-03-31")
    with pytest.raises(ValueError, match="must be finite") as via_json:
        _evaluate(engine_json, read, "2025-03-31")
    assert str(via_json.value) == str(typed.value) == "Validation error: metric 'lev' must be finite"
