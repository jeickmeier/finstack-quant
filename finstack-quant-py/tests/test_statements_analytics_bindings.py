"""Binding-level tests for statements / statements_analytics review fixes.

Covers: goal_seek no-update return shape, run_checks formula-check
resolution, credit scorecards, roll-forward opening balance, and the
StatementResult typed accessors (get_money / get_scalar).
"""

from __future__ import annotations

from collections.abc import Callable
import datetime
import json
from typing import Any, ClassVar

import pytest

from finstack_quant import statements
from finstack_quant.core.currency import Currency
from finstack_quant.core.market_data import MarketContext
from finstack_quant.core.money import Money
from finstack_quant.statements_analytics import (
    AccountType,
    CorkscrewAccount,
    CorporateAnalysis,
    CorporateDcfRequest,
    CreditScorecardExtension,
    DcfInputs,
    DcfOptions,
    DcfProjection,
    EquityBridge,
    GoalSeekSpec,
    ScorecardConfig,
    ScorecardReport,
    StatementValuationCut,
    TerminalFcffBasis,
    TerminalValueSpec,
    add_roll_forward,
    evaluate_dcf,
    goal_seek,
    internal_scorecard_template,
    run_checks,
    run_corporate_analysis,
    run_credit_underwriting_checks,
    run_three_statement_checks,
)


def _model() -> statements.FinancialModelSpec:
    b = statements.ModelBuilder("test_model").source_snapshot("goal-seek-test-forecast")
    b.periods("2024Q1..Q2", None)
    b.value("revenue", [("2024Q1", 100_000.0), ("2024Q2", 110_000.0)])
    b.value("cogs", [("2024Q1", 40_000.0), ("2024Q2", 44_000.0)])
    b.compute("gross_profit", "revenue - cogs")
    return b.build()


class TestGoalSeek:
    def test_update_model_false_returns_none(self) -> None:
        outcome = goal_seek(
            _model(),
            GoalSeekSpec(
                target={"kind": "cell", "node": "gross_profit", "period": "2024Q1"},
                target_value=70_000.0,
                target_tolerance=1e-7,
                driver={"kind": "cell", "node": "revenue", "period": "2024Q1"},
                driver_tolerance=1e-10,
                max_iterations=100,
                search={"kind": "bracket", "lower": 0.0, "upper": 200_000.0},
                as_of="2023-12-31",
                observed_through="2023-12-31",
                update_model=False,
            ),
        )
        assert outcome.solved_value == pytest.approx(110_000.0, abs=1e-7)
        assert outcome.model is None

    def test_update_model_true_returns_model(self) -> None:
        outcome = goal_seek(
            _model(),
            GoalSeekSpec(
                target={"kind": "cell", "node": "gross_profit", "period": "2024Q1"},
                target_value=70_000.0,
                target_tolerance=1e-7,
                driver={"kind": "cell", "node": "revenue", "period": "2024Q1"},
                driver_tolerance=1e-10,
                max_iterations=100,
                search={"kind": "bracket", "lower": 0.0, "upper": 200_000.0},
                as_of="2023-12-31",
                observed_through="2023-12-31",
                update_model=True,
            ),
        )
        assert outcome.solved_value == pytest.approx(110_000.0, abs=1e-7)
        assert isinstance(outcome.model, statements.FinancialModelSpec)
        json.loads(outcome.model.to_json())


class TestRunChecks:
    @pytest.mark.parametrize(
        ("run_suite", "missing_check", "missing_node"),
        [
            (run_three_statement_checks, "balance_sheet_articulation", "total_assets"),
            (run_credit_underwriting_checks, "leverage_range", "total_debt"),
        ],
    )
    def test_incomplete_model_returns_typed_findings(
        self,
        run_suite: Callable[[statements.FinancialModelSpec, str], statements.CheckReport],
        missing_check: str,
        missing_node: str,
    ) -> None:
        report = run_suite(_model(), "full_snapshot")
        assert isinstance(report, statements.CheckReport)
        assert report.outcome == "incomplete"
        assert any(f.check_id == missing_check and missing_node in f.nodes for f in report.findings)

    def test_formula_checks_are_resolved(self) -> None:
        spec = {
            "name": "formula suite",
            "builtin_checks": [],
            "formula_checks": [
                {
                    "id": "revenue_positive",
                    "name": "Revenue must be positive",
                    "category": "internal_consistency",
                    "severity": "error",
                    "mode": "predicate",
                    "scope": "all_periods",
                    "formula": "revenue > 0",
                    "message_template": "Revenue not positive in {period}",
                }
            ],
        }
        report = run_checks(_model(), "full_snapshot", spec)
        assert isinstance(report, statements.CheckReport)
        assert report.total_checks == 1
        assert "revenue_positive" in report.to_json()

    def test_precomputed_results_are_not_recomputed(self) -> None:
        spec = {
            "name": "formula suite",
            "builtin_checks": [],
            "formula_checks": [
                {
                    "id": "revenue_positive",
                    "name": "Revenue must be positive",
                    "category": "internal_consistency",
                    "severity": "error",
                    "mode": "predicate",
                    "scope": "all_periods",
                    "formula": "revenue > 0",
                    "message_template": "Revenue not positive in {period}",
                }
            ],
        }
        builder = statements.ModelBuilder("negative")
        builder.periods("2024Q1..Q2", None)
        builder.value("revenue", [("2024Q1", -1.0), ("2024Q2", -1.0)])
        negative = builder.build()
        results = statements.Evaluator().evaluate(negative)

        # Supplied results are used as they are, for the model they came from.
        report = run_checks(negative, "full_snapshot", spec, results)
        assert report.has_errors()
        assert report.outcome == "fail"

        # Results of another model are not a verified run of this one.
        with pytest.raises(ValueError, match="not a verified run"):
            run_checks(_model(), "full_snapshot", spec, results)

    def test_dated_check_replays_only_available_observations(self) -> None:
        builder = statements.ModelBuilder("check-replay")
        builder.periods("2025Q1..Q2", "2025Q2")
        builder.value("revenue", [("2025Q1", 100.0), ("2025Q2", 125.0)])
        builder.availability_dates("revenue", [("2025Q1", "2025-04-25"), ("2025Q2", "2025-07-25")])
        builder.source_snapshot("quarterly-releases")
        model = builder.build()
        spec = {
            "name": "dated check",
            "formula_checks": [
                {
                    "id": "revenue_positive",
                    "name": "Revenue must be positive",
                    "category": "internal_consistency",
                    "severity": "error",
                    "mode": "predicate",
                    "scope": "all_periods",
                    "formula": "revenue > 0",
                    "message_template": "Revenue not positive in {period}",
                }
            ],
        }
        report = run_checks(model, "2025-04-25", spec)
        assert report.outcome == "incomplete"
        assert [finding.period for finding in report.findings] == ["2025Q2"]
        assert run_checks(model, "2025-07-25", spec).outcome == "pass"

        full = statements.Evaluator().evaluate(model)
        with pytest.raises(ValueError, match="cutoff"):
            run_checks(model, "2025-04-25", spec, full)


class TestCorporateAnalysis:
    def test_corporate_analysis_without_dcf_returns_statement_result(self) -> None:
        result = run_corporate_analysis(_model())
        assert isinstance(result.statement, statements.StatementResult)
        assert result.equity is None
        assert isinstance(result.credit, dict)

    def test_corporate_analysis_arrow_keeps_unavailable_credit_rows_and_ltv(self) -> None:
        payload = json.loads(run_corporate_analysis(_model()).to_json())
        payload["credit"] = {
            "A": {
                "borrowing_id": "A",
                "run": payload["statement"]["provenance"],
                "currency": "USD",
                "rows": [
                    {
                        "period": "2024Q1",
                        "date": "2024-03-31",
                        "measure": "cash_dscr",
                        "reference_source_id": None,
                        "value": {"status": "unavailable", "reason": "Missing evidence"},
                    },
                    {
                        "period": "2024Q2",
                        "date": "2024-06-30",
                        "measure": "loan_to_value",
                        "reference_source_id": "collateral-appraisal",
                        "value": {
                            "status": "measured",
                            "numerator": {"amount": "4", "currency": "USD"},
                            "denominator": {"amount": "5", "currency": "USD"},
                            "ratio": 0.8,
                        },
                    },
                ],
                "coverage": [],
            },
        }
        analysis = CorporateAnalysis.from_json(json.dumps(payload))
        assert analysis.credit["A"].rows[1].ratio == 0.8
        table = analysis.to_arrow().to_pyarrow()
        assert table["period"].to_pylist() == ["2024Q1", "2024Q2"]
        assert table["measure"].to_pylist() == ["cash_dscr", "loan_to_value"]
        assert table["ratio"].to_pylist() == [None, 0.8]
        assert table["source_id"].to_pylist() == [None, "collateral-appraisal"]
        assert table["reason"].to_pylist() == ["Missing evidence", None]


class TestEvaluateDcf:
    def test_dated_market_run_requires_an_identified_source(self) -> None:
        b = statements.ModelBuilder("dcf")
        b.periods("2025..2026")
        b.value_money(
            "ufcf",
            [("2025", Money(100.0, "USD")), ("2026", Money(110.0, "USD"))],
        )
        b.with_meta("currency", "USD")
        request = CorporateDcfRequest(
            cut=StatementValuationCut("2025-01-01", "2025-01-01", "USD"),
            inputs=DcfInputs(wacc=0.10, terminal_value=TerminalValueSpec.gordon_growth(0.02)),
            options=DcfOptions(equity_bridge=EquityBridge(total_debt=0.0, cash=0.0)),
            projection=DcfProjection(
                terminal_date="2026-12-31", normalized_annual_fcff=TerminalFcffBasis.trailing_additive()
            ),
        )
        with pytest.raises(ValueError, match="source snapshot"):
            evaluate_dcf(b.build(), request, market=MarketContext())


class TestCorkscrewAccount:
    def test_decreases_default_empty_and_round_trip(self) -> None:
        account = CorkscrewAccount(
            "inventory_end",
            AccountType.ASSET,
            ["purchases"],
            ["disposals"],
        )
        assert account.changes == ["purchases"]
        assert account.decreases == ["disposals"]
        restored = CorkscrewAccount.from_json(account.to_json())
        assert restored.decreases == ["disposals"]
        assert CorkscrewAccount("cash", AccountType.ASSET, ["cash_change"]).decreases == []


def _accounts(ebitda: float = 100.0) -> statements.FinancialModelSpec:
    """Debt of 400 and interest of 25 for 2025, all actual."""
    b = statements.ModelBuilder("borrower").source_snapshot("accounts-2025")
    b.periods("2025..2025", "2025")
    b.value("total_debt", [("2025", 400.0)])
    b.value("ebitda", [("2025", ebitda)])
    b.value("interest_expense", [("2025", 25.0)])
    return b.build()


class TestScorecard:
    SCORES: ClassVar[dict[str, dict[str, str]]] = {
        "market_position": {"rating": "Strong", "rationale": "Leading share"},
        "diversification": {"rating": "Fair", "rationale": "Two products"},
        "earnings_stability": {"rating": "Strong", "rationale": "Long contracts"},
    }

    def _report(self, model: statements.FinancialModelSpec, **inputs: Any) -> ScorecardReport:
        config = ScorecardConfig(template=internal_scorecard_template(), period="2025", **inputs)
        results = statements.Evaluator().evaluate(model)
        return CreditScorecardExtension(config=config).execute(model=model, results=results)

    def test_matrix_grade_with_a_notch(self) -> None:
        """Strong business risk by Fair financial risk is a 2, and one notch down a 3.

        Business risk is 85 x 70% + 50 x 30% = 74.5. Leverage and coverage are both 4.0x.
        """
        notch = {"name": "liquidity", "notches": -1, "date": "2026-02-01", "rationale": "Thin revolver"}
        report = self._report(_accounts(), analyst_scores=self.SCORES, adjustments=[notch], min_rating="3")

        assert (report.status, report.anchor_rating, report.notches, report.rating) == ("complete", "2", -1, "3")
        assert report.minimum_check == "passed"
        assert report.groups[0]["score"] == pytest.approx(74.5)
        assert report.message == "Internal score: 3"
        assert report.adjustments == [notch]
        assert (report.edition, report.edition_date, report.forecast) == ("1", datetime.date(2026, 12, 29), False)

        factors = report.to_factors_table().to_pandas()
        assert list(factors["factor"]) == [*self.SCORES, "leverage", "interest_coverage"]
        assert factors.loc[3, "value"] == pytest.approx(4.0)
        assert factors.loc[3, "unit"] == "scalar"
        assert factors.loc[0, "rationale"] == "Leading share"
        assert list(report.to_groups_table().to_pandas()["rating"]) == ["Strong", "Fair"]
        assert report.to_pandas().loc[0, "rating"] == "3"
        assert ScorecardReport.from_json(report.to_json()).rating == "3"

    def test_missing_evidence_withholds_the_grade(self) -> None:
        report = self._report(_accounts(), min_rating="7")
        assert (report.status, report.rating, report.coverage) == ("incomplete", None, 0.0)
        assert report.minimum_check == "incomplete"
        assert report.factors[0]["reason"] == "has no analyst score"

        loss_making = self._report(_accounts(-10.0), analyst_scores=self.SCORES)
        assert loss_making.rating is None
        assert "outside the scored range" in loss_making.factors[3]["reason"]

    def test_invalid_settings_name_the_item(self) -> None:
        silent = {**self.SCORES, "diversification": {"rating": "Fair", "rationale": ""}}
        with pytest.raises(ValueError, match="diversification"):
            ScorecardConfig(internal_scorecard_template(), "2025", analyst_scores=silent).validate()
        with pytest.raises(ValueError, match="period"):
            ScorecardConfig(internal_scorecard_template(), "soon")
        card = CreditScorecardExtension(ScorecardConfig(internal_scorecard_template(), "2025", self.SCORES))
        other = statements.Evaluator().evaluate(_accounts(99.0))
        with pytest.raises(ValueError, match="does not match"):
            card.execute(_accounts(), other)


class TestRollForward:
    @pytest.mark.parametrize(("opening", "q1", "q2", "twice"), [(None, 10.0, 20.0, 40.0), (100.0, 110.0, 120.0, 240.0)])
    def test_opening_balance_seeds_first_period(
        self, opening: float | None, q1: float, q2: float, twice: float
    ) -> None:
        b = statements.ModelBuilder("rf")
        b.periods("2024Q1..Q2", None)
        b.value("adds", [("2024Q1", 10.0), ("2024Q2", 10.0)])
        if opening is None:
            add_roll_forward(b, "bal", ["adds"], [])
        else:
            add_roll_forward(b, "bal", ["adds"], [], opening=opening)
        b.compute("twice_balance", "2 * bal_end")
        model = b.build()
        assert isinstance(model, statements.FinancialModelSpec)
        result = statements.Evaluator().evaluate(model)
        assert result.get("bal_end", "2024Q1") == q1
        assert result.get("bal_end", "2024Q2") == q2
        assert result.get("twice_balance", "2024Q2") == twice


class TestStatementResultTypedAccessors:
    def test_get_money_and_get_scalar(self) -> None:
        usd = Currency("USD")
        b = statements.ModelBuilder("money_model")
        b.periods("2025Q1..Q1", None)
        b.value_money("revenue", [("2025Q1", Money(100.0, usd))])
        b.value("margin_pct", [("2025Q1", 0.4)])
        result = statements.Evaluator().evaluate(b.build())

        money = result.get_money("revenue", "2025Q1")
        assert money is not None
        assert str(money.currency) == "USD"
        assert float(money.amount) == pytest.approx(100.0)
        # Scalar node is not monetary.
        assert result.get_money("margin_pct", "2025Q1") is None

        assert result.get_scalar("margin_pct", "2025Q1") == pytest.approx(0.4)
        # Monetary node is not scalar.
        assert result.get_scalar("revenue", "2025Q1") is None
