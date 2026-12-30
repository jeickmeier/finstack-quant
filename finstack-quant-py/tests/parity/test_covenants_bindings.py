"""Focused parity checks for the covenant binding slice."""

from __future__ import annotations

import datetime
from decimal import Decimal
import json
import math
import pickle

import pandas as pd
import pytest

from finstack_quant import covenants
from finstack_quant.core.money import Money

CONFLICT_POLICY = covenants.ConsequenceConflictPolicy(
    rate_increase="cumulative",
    cash_sweep="max_fraction",
    cash_trap="max_fraction",
    accelerate_maturity="earliest_date",
)


def _terms(label: str, scope: str = "maintenance", cure_period_days: int | None = None) -> dict[str, object]:
    return {
        "label": label,
        "scope": scope,
        "test_frequency": {"count": 3, "unit": "months"},
        "is_active": True,
        "cure_period_days": cure_period_days,
        "consequences": [],
    }


def _lbo(
    lev: float = 5.0,
    icr: float = 1.5,
    fcc: float = 1.2,
    capex: Decimal = Decimal("10000000"),
) -> covenants.CovenantTemplate:
    return covenants.CovenantTemplate.lbo_standard(
        debt_to_ebitda={
            "terms": _terms("max_debt_ebitda"),
            "metric_id": "debt_to_ebitda",
            "denominator_metric_id": "ebitda",
            "threshold": lev,
        },
        interest_coverage={
            "terms": _terms("min_interest_coverage"),
            "metric_id": "interest_coverage",
            "denominator_metric_id": "interest_expense",
            "threshold": icr,
        },
        fixed_charge_coverage={
            "terms": _terms("min_fcc"),
            "metric_id": "fixed_charge_coverage",
            "denominator_metric_id": "fixed_charges",
            "threshold": fcc,
        },
        max_capex={"terms": _terms("max_capex"), "metric_id": "capex", "threshold": capex},
        conflict_policy=CONFLICT_POLICY,
    )


def _cov_lite(max_lev: float = 7.0, max_sen: float = 4.5) -> covenants.CovenantTemplate:
    return covenants.CovenantTemplate.cov_lite(
        total_leverage={
            "terms": _terms("max_total_leverage", "incurrence"),
            "metric_id": "total_leverage",
            "denominator_metric_id": "ebitda",
            "threshold": max_lev,
        },
        senior_leverage={
            "terms": _terms("max_senior_leverage", "incurrence"),
            "metric_id": "senior_leverage",
            "denominator_metric_id": "ebitda",
            "threshold": max_sen,
        },
        negative_restriction={"terms": _terms("negative", "incurrence"), "description": "No liens"},
        conflict_policy=CONFLICT_POLICY,
    )


def _specs(template: covenants.CovenantTemplate) -> list[dict[str, object]]:
    return [json.loads(spec.to_json()) for spec in covenants.covenant_template(template)]


def _engine_json(spec: dict[str, object]) -> str:
    return json.dumps({"specs": [spec], "breach_history": [], "windows": [], "waivers": []})


def _evaluate(
    engine_json: str, metrics: object, as_of: object, scope: str = "maintenance"
) -> dict[str, covenants.CovenantReport]:
    """Evaluate an engine held as JSON text: load it, then call the typed method."""
    return covenants.CovenantEngine.from_json(engine_json).evaluate(metrics, as_of, scope)


def test_covenant_template_roundtrip_and_evaluate() -> None:
    specs = _specs(_lbo())

    canonical_engine = covenants.CovenantEngine.from_json(_engine_json(specs[0])).to_json()
    reports = _evaluate(
        canonical_engine,
        {"debt_to_ebitda": 4.0, "ebitda": 100.0},
        "2026-03-31",
        "maintenance",
    )

    report = reports["max_debt_ebitda"]
    assert isinstance(report, covenants.CovenantReport)
    assert report.outcome == "passed"
    assert report.passed is True
    assert report.actual_value == pytest.approx(4.0)
    assert report.threshold == pytest.approx(5.0)
    assert report.threshold_source == "static"
    assert report.headroom == pytest.approx(0.2)
    assert report.meta is None


def test_loaded_engine_accepts_dict_metrics_and_specs_only_document() -> None:
    """`{"specs": [...]}` is a complete engine document and metrics may be a dict."""
    specs = _specs(_lbo())
    engine = json.dumps({"specs": specs})
    metrics = {
        "debt_to_ebitda": 4.0,
        "ebitda": 100.0,
        "interest_coverage": 3.0,
        "interest_expense": 50.0,
        "fixed_charge_coverage": 1.5,
        "fixed_charges": 80.0,
        "capex": Decimal("5000000"),
    }
    reports = _evaluate(engine, metrics, "2026-03-31", "maintenance")
    assert list(reports) == ["max_debt_ebitda", "min_interest_coverage", "min_fcc", "max_capex"]
    assert _evaluate(engine, metrics, "2026-03-31", "maintenance") == reports
    with pytest.raises(TypeError, match="metrics must be a dict"):
        _evaluate(engine, json.dumps({k: float(v) for k, v in metrics.items()}), "2026-03-31", "maintenance")
    assert json.loads(covenants.CovenantEngine.from_json(engine).to_json())["waivers"] == []


def test_loaded_engine_missing_metric_returns_incomplete() -> None:
    specs = _specs(_cov_lite(7.0, 4.5))
    reports = _evaluate(
        json.dumps({"specs": specs}), {"total_leverage": 5.0, "ebitda": 100.0}, "2026-03-31", "incurrence"
    )
    assert reports["max_senior_leverage"].outcome == "incomplete"
    assert reports["max_senior_leverage"].passed is None
    assert "senior_leverage" in (reports["max_senior_leverage"].missing_metric or "")


def test_loaded_engine_report_dataframe_and_pickle() -> None:
    spec = _specs(_lbo())[0]
    report = _evaluate(
        _engine_json(spec),
        {"debt_to_ebitda": 5.5, "ebitda": 100.0},
        "2026-03-31",
        "maintenance",
    )["max_debt_ebitda"]

    assert report.outcome == "breached"
    assert report.passed is False

    frame = report.to_pandas()
    assert len(frame) == 1
    assert not bool(frame["passed"].iloc[0])
    assert frame["outcome"].iloc[0] == "breached"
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
        "as_of": "2026-03-31",
        "covenant_type": "Debt/EBITDA <= 5.00x",
        "covenant_id": "max_debt_ebitda",
        "scope": "maintenance",
        "outcome": "breached",
        "actual_value": 5.5,
        "threshold": 5.0,
        "threshold_source": "static",
        "details": "Exceeded",
        "headroom": -0.1,
    }

    typed = covenants.CovenantReport.from_json(json.dumps(report))
    canonical = json.loads(typed.to_json())
    assert canonical == report
    assert typed.covenant_type == "Debt/EBITDA <= 5.00x"
    assert typed.covenant_id == "max_debt_ebitda"
    assert typed.outcome == "breached"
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
    spec = _specs(_lbo())[0]
    spec["threshold_schedule"] = [
        ["2025-01-01", 5.0],
        ["2025-01-01", 4.5],
    ]

    with pytest.raises(ValueError, match="duplicate date"):
        covenants.CovenantSpec.from_json(json.dumps(spec))


@pytest.mark.parametrize("bad", [math.nan, math.inf, -1.0])
def test_templates_reject_non_finite_and_negative_thresholds(bad: float) -> None:
    with pytest.raises(ValueError, match=r"non-finite|non-negative"):
        covenants.covenant_template(_lbo(lev=bad))
    with pytest.raises(ValueError, match=r"non-finite|non-negative"):
        covenants.covenant_template(_cov_lite(7.0, bad))


def test_covenant_template_wire_form_and_packages() -> None:
    template = _lbo(6.0, 2.0, 1.1, Decimal("50"))
    assert template.kind == "lbo_standard"
    assert template.conflict_policy == CONFLICT_POLICY
    assert covenants.CovenantTemplate.from_json(template.to_json()) == template
    assert pickle.loads(pickle.dumps(template)) == template  # noqa: S301
    with pytest.raises(ValueError, match="unknown field"):
        covenants.CovenantTemplate.from_json(
            '{"kind": "cov_lite", "max_leverage": 7.0, "max_senior_leverage": 4.5, "x": 1}'
        )
    pf = covenants.CovenantTemplate.project_finance(
        dscr_tiers={
            "metric_id": "dscr",
            "denominator_metric_id": "ds",
            "default_dscr": 1.1,
            "default_terms": _terms("min_dscr_default"),
            "lockup_dscr": 1.2,
            "lockup_terms": _terms("min_dscr_lockup"),
        },
        min_liquidity={"terms": _terms("min_liquidity"), "metric_id": "liq", "threshold": Decimal("10")},
        max_net_leverage={
            "terms": _terms("max_net_debt_ebitda"),
            "metric_id": "net_lev",
            "denominator_metric_id": "ebitda",
            "threshold": 7.0,
        },
        conflict_policy=CONFLICT_POLICY,
    )
    assert [s.covenant.label for s in covenants.covenant_template(pf)] == [
        "min_dscr_default",
        "min_dscr_lockup",
        "min_liquidity",
        "max_net_debt_ebitda",
    ]
    for bad_lockup in (1.1, 1.0):
        with pytest.raises(ValueError, match="lockup_dscr"):
            covenants.covenant_template(
                covenants.CovenantTemplate.project_finance(
                    dscr_tiers={
                        "metric_id": "dscr",
                        "denominator_metric_id": "ds",
                        "default_dscr": 1.1,
                        "default_terms": _terms("min_dscr_default"),
                        "lockup_dscr": bad_lockup,
                        "lockup_terms": _terms("min_dscr_lockup"),
                    },
                    min_liquidity={"terms": _terms("min_liquidity"), "metric_id": "liq", "threshold": Decimal("10")},
                    max_net_leverage={
                        "terms": _terms("max_net_debt_ebitda"),
                        "metric_id": "net_lev",
                        "denominator_metric_id": "ebitda",
                        "threshold": 7.0,
                    },
                    conflict_policy=CONFLICT_POLICY,
                )
            )
    real_estate = covenants.covenant_template(
        covenants.CovenantTemplate.real_estate(
            min_dscr={
                "terms": _terms("min_dscr"),
                "metric_id": "dscr",
                "denominator_metric_id": "debt_service",
                "threshold": 1.25,
            },
            min_debt_yield={
                "terms": _terms("min_debt_yield"),
                "metric_id": "debt_yield",
                "denominator_metric_id": "debt",
                "threshold": 0.08,
            },
            max_ltv={
                "terms": _terms("max_ltv"),
                "metric_id": "ltv",
                "denominator_metric_id": "property_value",
                "threshold": 0.75,
            },
            conflict_policy=CONFLICT_POLICY,
        )
    )
    assert [s.metric_id for s in real_estate] == ["dscr", "debt_yield", "ltv"]
    assert [s.covenant.covenant_type.covenant_id for s in real_estate] == [
        "min_dscr",
        "min_debt_yield",
        "max_ltv",
    ]
    assert [s.covenant.scope for s in covenants.covenant_template(_cov_lite(7.0, 4.5))] == ["incurrence"] * 3


def test_typed_engine_matches_its_json_round_trip() -> None:
    covenant_type = covenants.CovenantType.max_debt_to_ebitda(4.5)
    covenant = (
        covenants
        .Covenant(covenant_type, "max_total_leverage", "maintenance", "3M", True, 60)
        .with_consequence(covenants.CovenantConsequence.rate_increase(Decimal("200")))
        .with_comparison_rounding(covenants.ComparisonRounding(2, "midpoint_away_from_zero"))
        .with_indeterminate_policy("contractual_breach")
    )
    assert covenant.cure_period_days == 60
    assert str(covenant.test_frequency) == "3M"
    assert [c.kind for c in covenant.consequences] == ["rate_increase"]
    assert covenant.scope == "maintenance"
    assert covenants.Covenant(covenant_type, "max_total_leverage", "incurrence", "3M", True, 60).scope == "incurrence"
    with pytest.raises(ValueError, match="expected `maintenance` or `incurrence`"):
        covenants.Covenant(covenant_type, "max_total_leverage", "sometimes", "3M", True, 60)
    assert covenant_type.covenant_id == "max_debt_ebitda"

    spec = covenants.CovenantSpec.with_metric(covenant, "debt_to_ebitda").with_denominator_metric("ebitda")
    engine = covenants.CovenantEngine().add_spec(spec)
    assert len(engine) == 1
    typed = engine.evaluate({"debt_to_ebitda": 3.2, "ebitda": 100.0}, datetime.date(2025, 3, 31), "maintenance")
    bridged = _evaluate(engine.to_json(), {"debt_to_ebitda": 3.2, "ebitda": 100.0}, "2025-03-31", "maintenance")
    assert typed == bridged
    assert typed["max_total_leverage"].outcome == "passed"
    assert typed["max_total_leverage"].threshold == pytest.approx(4.5)

    missing = engine.evaluate({}, "2025-03-31", "maintenance")["max_total_leverage"]
    assert missing.outcome == "incomplete"
    with pytest.raises(TypeError, match="bool"):
        engine.evaluate({"debt_to_ebitda": True}, "2025-03-31", "maintenance")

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

    covenant = covenants.Covenant(
        covenants.CovenantType.max_debt_to_ebitda(7.0), "max_leverage", "maintenance", "3M", True, None
    )
    spec = (
        covenants.CovenantSpec
        .with_metric(covenant, "debt_to_ebitda")
        .with_denominator_metric("ebitda")
        .with_threshold_schedule(schedule)
    )
    assert spec.threshold_schedule == schedule
    engine = covenants.CovenantEngine([spec])
    assert engine.evaluate({"debt_to_ebitda": 6.2, "ebitda": 100.0}, "2025-12-31", "maintenance")[
        "max_leverage"
    ].threshold == pytest.approx(7.0)
    assert engine.evaluate({"debt_to_ebitda": 6.2, "ebitda": 100.0}, "2026-03-31", "maintenance")[
        "max_leverage"
    ].threshold == pytest.approx(6.5)
    assert (
        engine.evaluate({"debt_to_ebitda": 6.2, "ebitda": 100.0}, "2027-03-31", "maintenance")["max_leverage"].outcome
        == "breached"
    )

    waiver = covenants.CovenantWaiver("max_leverage", "2027-01-01", "2027-12-31", amended_threshold=8.0)
    engine.add_waiver(waiver)
    assert engine.waivers == [waiver]
    assert engine.evaluate({"debt_to_ebitda": 6.2, "ebitda": 100.0}, "2027-03-31", "maintenance")[
        "max_leverage"
    ].threshold == pytest.approx(8.0)
    full = covenants.CovenantWaiver("max_leverage", "2028-01-01", description="Full waiver")
    engine.add_waiver(full)
    report = engine.evaluate({"debt_to_ebitda": 9.0, "ebitda": 100.0}, "2028-06-30", "maintenance")["max_leverage"]
    assert report.outcome == "waived"
    assert report.passed is None
    assert report.details == "Waived by lender agreement"
    assert full.expiry_date is None
    assert pickle.loads(pickle.dumps(waiver)) == waiver  # noqa: S301


def test_springing_condition_gates_evaluation() -> None:
    condition = covenants.SpringingCondition("revolver_utilization", "minimum", 0.30)
    covenant = covenants.Covenant(
        covenants.CovenantType.max_total_leverage(5.0), "springing_leverage", "maintenance", "3M", True, None
    ).with_springing_condition(condition)
    assert covenant.springing_condition == condition
    spec = covenants.CovenantSpec.with_metric(covenant, "total_leverage").with_denominator_metric("ebitda")
    engine = covenants.CovenantEngine([spec])
    unsprung = engine.evaluate(
        {"total_leverage": 6.0, "ebitda": 100.0, "revolver_utilization": 0.1}, "2026-03-31", "maintenance"
    )
    assert unsprung["springing_leverage"].outcome == "untriggered"
    assert unsprung["springing_leverage"].actual_value is None
    sprung = engine.evaluate(
        {"total_leverage": 6.0, "ebitda": 100.0, "revolver_utilization": 0.5}, "2026-03-31", "maintenance"
    )
    assert sprung["springing_leverage"].outcome == "breached"
    with pytest.raises(ValueError, match="maximum"):
        covenants.SpringingCondition("x", "between", 1.0)


def test_evaluate_and_track_records_and_cures_breaches() -> None:
    cov = covenants.Covenant(
        covenants.CovenantType.max_total_leverage(7.0), "max_total_leverage", "incurrence", "3M", True, 30
    )
    spec = covenants.CovenantSpec.with_metric(cov, "total_leverage").with_denominator_metric("ebitda")
    engine = covenants.CovenantEngine([spec])
    engine.evaluate_and_track(
        {"total_leverage": 7.5, "ebitda": 100.0},
        "2026-03-31",
        "incurrence",
        action_id="bond-2026",
        occurrence_date="2026-03-31",
    )
    breach = engine.breach_history[0]
    assert breach.covenant_id == "max_total_leverage"
    assert breach.breach_date == datetime.date(2026, 3, 31)
    assert breach.cure_deadline == datetime.date(2026, 4, 30)
    assert breach.is_cured is False
    assert len(engine.active_breaches()) == 1
    engine.record_cure(
        breach.episode_id,
        covenants.CureRecord("2026-04-15", "documented_cure", "USD 5m equity cure received"),
    )
    assert engine.breach_history[0].is_cured is True
    assert len(engine.tracking_log) == 1
    assert pickle.loads(pickle.dumps(breach)) == breach  # noqa: S301


def test_evaluate_series_and_reports_to_dataframe() -> None:
    engine = covenants.CovenantEngine(covenants.covenant_template(_cov_lite(7.0, 4.5)))
    frame = pd.DataFrame(
        {"total_leverage": [6.0, 7.5], "senior_leverage": [3.0, 3.5], "ebitda": [100.0, 100.0]},
        index=pd.to_datetime(["2026-03-31", "2026-06-30"]),
    )
    out_tbl = engine.evaluate_series(frame, "incurrence")
    out = out_tbl.to_pandas()
    assert len(out) == 6
    assert out.loc[out["covenant"] == "max_total_leverage", "outcome"].tolist() == ["passed", "breached"]
    assert out["as_of"].iloc[0] == "2026-03-31"
    assert out_tbl.to_polars().height == 6

    reports = engine.evaluate(
        {"total_leverage": 6.0, "senior_leverage": 3.0, "ebitda": 100.0}, "2026-03-31", "incurrence"
    )
    report_tbl = covenants.reports_table(reports)
    table = report_tbl.to_pandas()
    assert table["covenant"].tolist() == ["max_total_leverage", "max_senior_leverage", "negative"]
    assert out_tbl.to_records()[0]["covenant"] == report_tbl.to_records()[0]["covenant"]


def test_forecast_covenant_and_breaches_from_dataframe() -> None:
    spec = covenants.CovenantSpec.with_metric(
        covenants.Covenant(
            covenants.CovenantType.max_debt_to_ebitda(4.5), "max_leverage", "maintenance", "3M", True, None
        ),
        "debt_to_ebitda",
    ).with_denominator_metric("ebitda")
    frame = pd.DataFrame(
        {"debt_to_ebitda": [4.0, 4.4, 4.8], "ebitda": [100.0, 100.0, 100.0]},
        index=pd.to_datetime(["2026-03-31", "2026-06-30", "2026-09-30"]),
    )
    det = covenants.CovenantForecastConfig.deterministic("maintenance")
    forecast = covenants.forecast_covenant(spec, frame, det)
    assert forecast.test_dates == [datetime.date(2026, 3, 31), datetime.date(2026, 6, 30), datetime.date(2026, 9, 30)]
    assert forecast.outcomes == ["passed", "passed", "breached"]
    assert forecast.breach_probability == [0.0, 0.0, 1.0]
    assert forecast.first_breach_date == datetime.date(2026, 9, 30)
    assert forecast.comparator == "at_most"
    table = forecast.to_pandas()
    assert len(table) == 3
    assert forecast.to_polars().height == 3
    assert forecast.to_arrow().num_rows == 3
    assert pickle.loads(pickle.dumps(forecast)) == forecast  # noqa: S301

    config = covenants.CovenantForecastConfig.analytic("maintenance", 0.25, "2025-12-31", 0.05)
    stochastic = covenants.forecast_covenant(spec, frame, config)
    assert all(p is not None and 0.0 < p < 1.0 for p in stochastic.breach_probability[:2])
    with pytest.raises(ValueError, match="reference_date"):
        covenants.CovenantForecastConfig.from_json(
            '{"scope":"maintenance","mode":{"kind":"analytic","volatility":0.25},"breach_probability_cutoff":0.05}'
        )

    engine = covenants.CovenantEngine(covenants.covenant_template(_cov_lite(7.0, 4.5)))
    projections = pd.DataFrame(
        {"total_leverage": [6.0, 7.5], "senior_leverage": [3.0, 5.0], "ebitda": [100.0, 100.0]},
        index=pd.to_datetime(["2026-03-31", "2026-06-30"]),
    )
    batch = covenants.forecast_breaches(
        engine, projections, covenants.CovenantForecastConfig.deterministic("incurrence")
    )
    assert isinstance(batch, covenants.BatchCovenantForecast)
    assert batch.coverage_table().num_rows == 6
    assert [(b.covenant_id, b.breach_date) for b in batch.breaches] == [
        ("max_senior_leverage", datetime.date(2026, 6, 30)),
        ("max_total_leverage", datetime.date(2026, 6, 30)),
    ]
    assert covenants.breaches_table(batch.breaches).to_pandas()["breach_date"].tolist() == ["2026-06-30", "2026-06-30"]
    assert covenants.breaches_table([]).column_names()[0] == "covenant_id"


def test_window_terms_and_exact_money_comparisons() -> None:
    capex_cov = covenants.Covenant(
        covenants.CovenantType.max_capex(Money.from_decimal(Decimal("1000000.00"), "USD")),
        "max_capex",
        "maintenance",
        "3M",
        True,
        30,
    ).with_consequence(covenants.CovenantConsequence.cash_sweep(Decimal("0.5")))
    spec = covenants.CovenantSpec.with_metric(capex_cov, "capex")
    win = covenants.CovenantWindow("2026-01-01", "2026-12-31", [spec])
    engine = covenants.CovenantEngine().add_window(win)
    assert engine.windows == [win]
    passed = engine.evaluate({"capex": Money.from_decimal(Decimal("999999.99"), "USD")}, "2026-03-31", "maintenance")[
        "max_capex"
    ]
    assert passed.outcome == "passed"
    assert passed.headroom_raw == Money.from_decimal(Decimal("0.01"), "USD")
    breached = engine.evaluate(
        {"capex": Money.from_decimal(Decimal("1000000.01"), "USD")}, "2026-03-31", "maintenance"
    )["max_capex"]
    assert breached.outcome == "breached"
    assert breached.headroom_raw == Money.from_decimal(Decimal("-0.01"), "USD")


def test_net_cash_and_negative_earnings_have_distinct_outcomes() -> None:
    spec = covenants.CovenantSpec.with_metric(
        covenants.Covenant(covenants.CovenantType.max_net_debt_to_ebitda(4.5), "net", "maintenance", "3M", True, None),
        "net_ratio",
    ).with_denominator_metric("adjusted_ebitda")
    assert spec.denominator_metric_id == "adjusted_ebitda"
    engine = covenants.CovenantEngine([spec])
    det = covenants.CovenantForecastConfig.deterministic("maintenance")
    for earnings in (50.0, -50.0, 0.0):
        metrics = {"net_ratio": -1.0, "adjusted_ebitda": earnings}
        spot = engine.evaluate(metrics, "2026-03-31", "maintenance")["net"]
        if earnings > 0:
            assert spot.outcome == "passed"
            assert spot.headroom is not None
        else:
            assert spot.outcome == "indeterminate"
            assert spot.indeterminate_reason == "non_positive_denominator"
            assert spot.headroom is None
        assert _evaluate(engine.to_json(), metrics, "2026-03-31", "maintenance")["net"] == spot
        forecast = covenants.forecast_covenant(spec, pd.DataFrame([metrics], index=pd.to_datetime(["2026-03-31"])), det)
        assert forecast.outcomes == ["passed" if earnings > 0 else "indeterminate"]


def test_forecast_rejects_odd_antithetic_and_supports_ten_schemas() -> None:
    with pytest.raises(ValueError, match="even num_paths"):
        covenants.CovenantForecastConfig.monte_carlo("incurrence", 0.2, "2025-12-31", 3, 7, True, 0.05)

    index = json.loads(covenants.schema.index())
    assert len(index["artifacts"]) == 10
    doc = json.loads(covenants.schema.get("covenant_engine.schema.json"))
    assert doc["title"] == "CovenantEngine"
    assert json.loads(covenants.schema.validate("covenant_engine.schema.json", "{}"))["has_errors"]
