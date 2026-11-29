"""Behavioral tests for the typed and text credit assessment bindings."""

from __future__ import annotations

import pytest

from finstack_quant import statements
from finstack_quant.statements import StatementResult
from finstack_quant.statements_analytics import credit_assessment, credit_assessment_report_text


def _results() -> StatementResult:
    """A StatementResult with a clean 4-quarter TTM window at 2025Q4.

    Built by evaluating a real model (the canonical way to obtain a
    StatementResult; hand-written JSON would omit the required ``meta`` field).
    """
    b = statements.ModelBuilder("credit_demo")
    b.periods("2025Q1..Q4", None)
    b.value("ebitda", [("2025Q1", 10.0), ("2025Q2", 20.0), ("2025Q3", 30.0), ("2025Q4", 40.0)])
    b.value(
        "interest_expense",
        [("2025Q1", 1.0), ("2025Q2", 2.0), ("2025Q3", 3.0), ("2025Q4", 4.0)],
    )
    b.value(
        "total_debt",
        [("2025Q1", 300.0), ("2025Q2", 300.0), ("2025Q3", 300.0), ("2025Q4", 300.0)],
    )
    return statements.Evaluator().evaluate(b.build())


def test_credit_assessment_returns_structured_scalars() -> None:
    # Pass the StatementResult object (exercises the object-input path).
    out = credit_assessment(_results(), "2025Q4")
    assert out.period == "2025Q4"
    assert out.leverage_ratio == 300.0 / 100.0  # debt / TTM EBITDA(=100)
    assert out.interest_coverage == 100.0 / 10.0  # TTM EBITDA / TTM interest(=10)
    assert out.free_cash_flow is None  # node absent


def test_credit_assessment_accepts_loaded_results_and_series_ascending() -> None:
    # Result JSON goes through the loader; the function refuses the text itself.
    out = credit_assessment(StatementResult.from_json(_results().to_json()), "2025Q4")
    with pytest.raises(TypeError, match="StatementResult"):
        credit_assessment(_results().to_json(), "2025Q4")
    periods = [pt.period for pt in out.series]
    assert periods == sorted(periods)
    q4 = next(pt for pt in out.series if pt.period == "2025Q4")
    assert q4.leverage_ratio == 3.0
    q1 = next(pt for pt in out.series if pt.period == "2025Q1")
    assert q1.leverage_ratio is None  # incomplete TTM window


def test_credit_assessment_text_uses_the_same_point_and_omits_incomplete_ratios() -> None:
    results = _results()
    assessment = credit_assessment(results, "2025Q4")
    report = credit_assessment_report_text(results, "2025Q4")

    assert f"Total Debt / TTM EBITDA:    {assessment.leverage_ratio:.2f}x" in report
    assert f"TTM EBITDA / TTM Interest:  {assessment.interest_coverage:.2f}x" in report
    assert credit_assessment_report_text(results, "2025Q1") == "Credit Assessment as of 2025Q1\n\n"


@pytest.mark.parametrize("period", ["2030Q1", "2025"])
def test_credit_assessments_reject_period_outside_results_without_credit_nodes(period: str) -> None:
    builder = statements.ModelBuilder("revenue_only")
    builder.periods("2025Q1..Q1", None)
    builder.value("revenue", [("2025Q1", 100.0)])
    results = statements.Evaluator().evaluate(builder.build())

    for assessment in (credit_assessment, credit_assessment_report_text):
        with pytest.raises(ValueError, match="not a period of the statement results"):
            assessment(results, period)
