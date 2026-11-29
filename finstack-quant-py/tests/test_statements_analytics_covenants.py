"""Point-in-time covenant assessment and forecast over stated metric bindings."""

from __future__ import annotations

import json

import pytest

from finstack_quant.core.market_data import MarketContext
from finstack_quant.covenants import CovenantEngine, CovenantForecastConfig
from finstack_quant.reporting import credit_tearsheet
from finstack_quant.statements import (
    Evaluator,
    FinancialModelSpec,
    ModelBuilder,
    StatementResult,
)
from finstack_quant.statements_analytics import (
    StatementCovenantSpec,
    assess_statement_covenants,
    credit_assessment,
    forecast_statement_covenants,
)

CUTOFF = "2023-12-31"
PERIODS = ["2024Q1", "2024Q2", "2024Q3", "2024Q4"]


def _covenant(covenant_type: dict[str, object], label: str, metric_id: str) -> dict[str, object]:
    return {
        "covenant": {
            "covenant_type": covenant_type,
            "test_frequency": {"count": 3, "unit": "months"},
            "consequences": [],
            "is_active": True,
            "scope": "maintenance",
            "label": label,
        },
        "metric_id": metric_id,
    }


COVERAGE = _covenant(
    {"min_interest_coverage": {"threshold": 3.0}},
    "min_interest_coverage",
    "interest_coverage",
)
LEVERAGE = _covenant({"max_debt_to_ebitda": {"threshold": 3.5}}, "max_debt_to_ebitda", "leverage")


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
            "leverage": {"node": leverage_node, "unit": {"kind": "ratio"}},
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
    assert leverage["state"].tolist() == [
        "inactive",
        "inactive",
        "incomplete",
        "assessed",
    ]
    assert leverage.iloc[2]["missing_metric"] == "leverage"
    assert bool(leverage.iloc[3]["passed"])


def test_credit_tearsheet_preserves_native_covenant_evidence_on_one_date() -> None:
    model, results = _statement()
    engine = _engine("2024-07-01")
    all_periods = assess_statement_covenants(engine, model, results, _spec())
    with pytest.raises(ValueError, match="one as-of date"):
        credit_tearsheet(credit_assessment(results, "2024Q3"), covenants=all_periods, sections=["covenants"])

    q1 = assess_statement_covenants(engine, model, results, _spec(periods=["2024Q1"]))
    inactive = credit_tearsheet(credit_assessment(results, "2024Q1"), covenants=q1, sections=["covenants"]).to_html()
    assert "2024-03-31" in inactive
    assert "max_debt_to_ebitda" in inactive
    assert ">Inactive</td>" in inactive
    assert ">Breach</td>" not in inactive

    q3 = assess_statement_covenants(engine, model, results, _spec(periods=["2024Q3"]))
    incomplete = credit_tearsheet(
        credit_assessment(results, "2024Q3"), covenants=q3.to_arrow(), sections=["covenants"]
    ).to_html()
    assert "2024-09-30" in incomplete
    assert ">Incomplete</td>" in incomplete
    assert ">leverage</td>" in incomplete
    assert ">Breach</td>" not in incomplete

    q4 = assess_statement_covenants(engine, model, results, _spec(periods=["2024Q4"]))
    assessed = credit_tearsheet(
        credit_assessment(results, "2024Q4"), covenants=q4.to_pandas(), sections=["covenants"]
    ).to_html()
    assert "2024-12-31" in assessed
    assert "min_interest_coverage" in assessed
    assert 'class="neg">-0.50</td>' in assessed
    assert assessed.count(">Breach</td>") == 1
    assert assessed.count(">Pass</td>") == 1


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
    config = CovenantForecastConfig(reference_date=CUTOFF)
    forecast = forecast_statement_covenants(engine, model, results, spec, config)
    assert forecast.assessment.to_json() == assess_statement_covenants(engine, model, results, spec).to_json()
    assert [(breach.covenant_id, breach.headroom_raw) for breach in forecast.breaches] == [
        ("max_debt_to_ebitda", -1.5),
        ("min_interest_coverage", -0.5),
    ]
    with pytest.raises(ValueError, match="reference date"):
        forecast_statement_covenants(engine, model, results, spec, CovenantForecastConfig())


def test_verified_covenant_forecast_wire_and_table_share_breach_rows() -> None:
    from datetime import date
    import pickle

    from finstack_quant.core.market_data import MarketContext
    from finstack_quant.covenants import CovenantTemplate, breaches_table
    from finstack_quant.statements_analytics import StatementCovenantSpec, forecast_statement_covenants

    cutoff = date(2024, 12, 31)
    model = (
        ModelBuilder("borrower")
        .periods("2025Q1..Q2", None)
        .source_snapshot("approved-forecast")
        .value("ratio", [("2025Q1", 3.0), ("2025Q2", 5.0)])
        .build()
    )
    results = Evaluator().evaluate_with_market(model, MarketContext(), cutoff, cutoff)
    engine = CovenantEngine.from_template(CovenantTemplate.cov_lite(4.0, 2.5))
    spec = StatementCovenantSpec(
        scope="incurrence",
        covenant_ids=["max_total_leverage"],
        periods=["2025Q1", "2025Q2"],
        observed_through=cutoff,
        bindings={"total_leverage": {"node": "ratio", "unit": {"kind": "ratio"}}},
    )
    assert spec.observed_through == cutoff
    forecast = forecast_statement_covenants(
        engine, model, results, spec, CovenantForecastConfig(reference_date=cutoff).with_scope("incurrence")
    )
    restored = pickle.loads(pickle.dumps(forecast))  # noqa: S301 - own serialized result
    assert restored.to_json() == forecast.to_json()
    table = forecast.to_pyarrow()
    assert table.equals(breaches_table(forecast.breaches).to_pyarrow())
    assert table["breach_date"].to_pylist() == ["2025-06-30"]
