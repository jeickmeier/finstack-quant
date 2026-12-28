"""Point-in-time covenant assessment and forecast over stated metric bindings."""

from __future__ import annotations

import json

import pytest

from finstack_quant.core.market_data import MarketContext
from finstack_quant.covenants import CovenantEngine, CovenantForecastConfig
from finstack_quant.statements import (
    Evaluator,
    FinancialModelSpec,
    ModelBuilder,
    StatementResult,
)
from finstack_quant.statements_analytics import (
    StatementCovenantSpec,
    assess_statement_covenants,
    forecast_statement_covenants,
)

CUTOFF = "2023-12-31"
PERIODS = ["2024Q1", "2024Q2", "2024Q3", "2024Q4"]


def _covenant(
    covenant_type: dict[str, object],
    label: str,
    metric_id: str | None,
    denominator_metric_id: str | None = None,
) -> dict[str, object]:
    spec: dict[str, object] = {
        "covenant": {
            "covenant_type": covenant_type,
            "test_frequency": {"count": 3, "unit": "months"},
            "consequences": [],
            "is_active": True,
            "scope": "maintenance",
            "label": label,
            "cure_period_days": None,
        },
    }
    if metric_id is not None:
        spec["metric_id"] = metric_id
    if denominator_metric_id is not None:
        spec["denominator_metric_id"] = denominator_metric_id
    return spec


COVERAGE = _covenant(
    {"kind": "min_interest_coverage", "threshold": 3.0},
    "min_interest_coverage",
    "interest_coverage",
    "interest_expense",
)
LEVERAGE = _covenant(
    {"kind": "max_debt_to_ebitda", "threshold": 3.5},
    "max_debt_to_ebitda",
    "leverage",
    "ebitda",
)


def _engine(window_start: str) -> CovenantEngine:
    return CovenantEngine.from_json(
        json.dumps({
            "specs": [COVERAGE],
            "windows": [
                {
                    "start": window_start,
                    "end": "2024-12-31",
                    "covenants": [LEVERAGE, COVERAGE],
                }
            ],
        })
    )


def _statement() -> tuple[FinancialModelSpec, StatementResult]:
    b = ModelBuilder("borrower")
    b.periods("2024Q1..Q4", None)
    b.source_snapshot("approved-forecast")
    b.value("interest_coverage", list(zip(PERIODS, [5.0, 5.0, 5.0, 2.5], strict=True)))
    b.value("interest_expense", list(zip(PERIODS, [10.0, 10.0, 10.0, 10.0], strict=True)))
    b.value("ebitda", list(zip(PERIODS, [50.0, 50.0, 50.0, 50.0], strict=True)))
    b.value("leverage", [("2024Q4", 3.0)])
    model = b.build()
    return model, Evaluator().evaluate_with_market(model, MarketContext(), CUTOFF, CUTOFF)


def _spec(*, leverage_node: str = "leverage", periods: list[str] | None = None) -> StatementCovenantSpec:
    return StatementCovenantSpec(
        scope="maintenance",
        covenant_ids=["min_interest_coverage", "max_debt_to_ebitda"],
        periods=PERIODS if periods is None else periods,
        observed_through=CUTOFF,
        bindings={
            "interest_coverage": {
                "node": "interest_coverage",
                "unit": {"kind": "ratio"},
            },
            "interest_expense": {"node": "interest_expense", "unit": {"kind": "ratio"}},
            "leverage": {"node": leverage_node, "unit": {"kind": "ratio"}},
            "ebitda": {"node": "ebitda", "unit": {"kind": "ratio"}},
        },
    )


def test_windows_and_unavailable_observations_remain_visible() -> None:
    model, results = _statement()
    engine = _engine("2024-07-01")
    report = assess_statement_covenants(engine, model, results, _spec())
    frame = report.to_pandas()
    assert frame["date"].unique().tolist() == [
        "2024-03-31",
        "2024-06-30",
        "2024-09-30",
        "2024-12-31",
    ]
    leverage = frame.loc[frame["covenant_id"] == "max_debt_to_ebitda"]
    assert leverage["outcome"].tolist() == [
        "inactive",
        "inactive",
        "incomplete",
        "passed",
    ]
    assert leverage.iloc[2]["missing_metric"] == "leverage"
    assert bool(leverage.iloc[3]["passed"])


def test_headroom_preserves_dated_covenant_evidence() -> None:
    from matplotlib.figure import Figure
    import numpy as np

    model, results = _statement()
    report = assess_statement_covenants(_engine("2024-07-01"), model, results, _spec())
    frame = report.to_pandas()
    leverage, coverage = Figure().subplots(2)
    for ax, covenant in [(leverage, "max_debt_to_ebitda"), (coverage, "min_interest_coverage")]:
        report.plot(covenant_id=covenant, ax=ax)
        rows = frame.loc[frame["covenant_id"] == covenant]
        np.testing.assert_array_equal(ax.lines[0].get_xdata(), rows["date"].to_numpy(dtype="datetime64[D]"))
        np.testing.assert_allclose(ax.lines[0].get_ydata(), rows["headroom_raw"].to_numpy(dtype=float, na_value=np.nan))
    assert np.isnan(leverage.lines[0].get_ydata()[:3]).all()
    assert coverage.lines[0].get_ydata()[-1] == pytest.approx(-0.5)


def test_json_result_requires_its_typed_loader_and_matching_cut() -> None:
    model, results = _statement()
    engine = _engine("2024-10-01")
    spec = _spec()
    from_wire = StatementResult.from_json(results.to_json())
    assert (
        assess_statement_covenants(engine, model, from_wire, spec).to_json()
        == assess_statement_covenants(engine, model, results, spec).to_json()
    )
    with pytest.raises(TypeError, match="StatementResult"):
        assess_statement_covenants(engine, model, results.to_json(), spec)
    with pytest.raises(ValueError, match="elected cutoff"):
        assess_statement_covenants(engine, model, Evaluator().evaluate(model), spec)


def test_forecast_preserves_evidence_and_respects_explicit_metric_binding() -> None:
    model, results = _statement()
    engine = _engine("2024-07-01")
    spec = _spec(leverage_node="interest_coverage")
    config = CovenantForecastConfig.deterministic("maintenance")
    forecast = forecast_statement_covenants(engine, model, results, spec, config)
    assert forecast.config == config
    assert forecast.sampling_meta is None
    assert forecast.reference_date is None
    assert forecast.assessment.to_json() == assess_statement_covenants(engine, model, results, spec).to_json()
    assert [(breach.covenant_id, breach.headroom_raw) for breach in forecast.breaches] == [
        ("max_debt_to_ebitda", -1.5),
        ("min_interest_coverage", -0.5),
    ]
    with pytest.raises(ValueError, match="reference_date"):
        CovenantForecastConfig.from_json(
            '{"scope":"maintenance","mode":{"kind":"analytic","volatility":0.2},"breach_probability_cutoff":0.05}'
        )


def test_verified_covenant_forecast_wire_and_table_share_breach_rows() -> None:
    from datetime import date
    import pickle

    from finstack_quant.core.market_data import MarketContext
    from finstack_quant.covenants import ConsequenceConflictPolicy, CovenantTemplate, breaches_table
    from finstack_quant.statements_analytics import StatementCovenantSpec, forecast_statement_covenants

    cutoff = date(2024, 12, 31)
    model = (
        ModelBuilder("borrower")
        .periods("2025Q1..Q2", None)
        .source_snapshot("approved-forecast")
        .value("ratio", [("2025Q1", 3.0), ("2025Q2", 5.0)])
        .value("ebitda", [("2025Q1", 100.0), ("2025Q2", 100.0)])
        .build()
    )
    results = Evaluator().evaluate_with_market(model, MarketContext(), cutoff, cutoff)
    terms = lambda label: {  # noqa: E731
        "label": label,
        "scope": "incurrence",
        "test_frequency": {"count": 3, "unit": "months"},
        "is_active": True,
        "cure_period_days": None,
        "consequences": [],
    }
    policy = ConsequenceConflictPolicy(
        rate_increase="cumulative",
        cash_sweep="max_fraction",
        cash_trap="max_fraction",
        accelerate_maturity="earliest_date",
    )
    engine = CovenantEngine.from_template(
        CovenantTemplate.cov_lite(
            total_leverage={
                "terms": terms("max_total_leverage"),
                "threshold": 4.0,
                "metric_id": "total_leverage",
                "denominator_metric_id": "ebitda",
            },
            senior_leverage={
                "terms": terms("max_senior_leverage"),
                "threshold": 2.5,
                "metric_id": "senior_leverage",
                "denominator_metric_id": "ebitda",
            },
            negative_restriction={"terms": terms("negative"), "description": "No liens"},
            conflict_policy=policy,
        )
    )
    spec = StatementCovenantSpec(
        scope="incurrence",
        covenant_ids=["max_total_leverage"],
        periods=["2025Q1", "2025Q2"],
        observed_through=cutoff,
        bindings={
            "total_leverage": {"node": "ratio", "unit": {"kind": "ratio"}},
            "ebitda": {"node": "ebitda", "unit": {"kind": "ratio"}},
        },
    )
    assert spec.observed_through == cutoff
    config = CovenantForecastConfig.analytic("incurrence", 0.2, cutoff, 0.5)
    forecast = forecast_statement_covenants(engine, model, results, spec, config)
    assert forecast.reference_date == cutoff
    assert forecast.config == config
    restored = pickle.loads(pickle.dumps(forecast))  # noqa: S301 - own serialized result
    assert restored.to_json() == forecast.to_json()
    table = forecast.to_pyarrow()
    assert table.equals(breaches_table(forecast.breaches).to_pyarrow())
    assert "2025-06-30" in table["breach_date"].to_pylist()


def test_covenant_cushions_table_and_requires_external_assessment() -> None:
    from finstack_quant.statements_analytics import compute_covenant_cushions, covenant_cushions_table

    model, results = _statement()
    neg = _covenant({"kind": "negative", "restriction": "no new liens"}, "neg_liens", None)
    engine = CovenantEngine.from_json(json.dumps({"specs": [COVERAGE, neg]}))
    spec = StatementCovenantSpec(
        scope="maintenance",
        covenant_ids=["min_interest_coverage", "neg_liens"],
        periods=["2024Q1"],
        observed_through=CUTOFF,
        bindings={
            "interest_coverage": {"node": "interest_coverage", "unit": {"kind": "ratio"}},
            "interest_expense": {"node": "interest_expense", "unit": {"kind": "ratio"}},
        },
    )
    assessment = assess_statement_covenants(engine, model, results, spec)
    assert assessment.periods[0]["assessments"][1]["outcome"] == "requires_external_assessment"
    frame = assessment.to_pandas()
    assert frame["outcome"].tolist() == ["passed", "requires_external_assessment"]
    cushions = compute_covenant_cushions(assessment, results)
    table = covenant_cushions_table(cushions).to_pyarrow()
    assert table.num_rows == 2
    assert table["covenant_id"].to_pylist() == ["min_interest_coverage", "neg_liens"]
    assert table["ebitda_cushion_fraction"].to_pylist()[1] is None
