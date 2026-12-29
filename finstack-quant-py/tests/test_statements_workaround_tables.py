"""Tables and calls that replace notebook reshaping in the statements, statements-analytics and portfolio examples."""

from __future__ import annotations

import pickle

import pytest

from finstack_quant.core.money import Money
from finstack_quant.portfolio import mwr_xirr, mwr_xirr_from_period
from finstack_quant.statements import (
    Adjustment,
    Evaluator,
    FinancialModelSpec,
    ModelBuilder,
    NormalizationConfig,
    NormalizationResult,
    SourceTable,
    Taxonomy,
    normalization_adjustments_table,
    normalization_table,
    normalize,
    suggestions_table,
)
from finstack_quant.statements_analytics import (
    CorporateDcfRequest,
    DcfInputs,
    DcfProjection,
    DcfScenarioResults,
    Exposure,
    ImpairedEclScenario,
    ImpairedExposure,
    RecoveryEvidence,
    ScenarioSet,
    StatementValuationCut,
    TerminalFcffBasis,
    TerminalValueSpec,
    compute_ecl,
    compute_impaired_ecl_weighted,
    credit_downside,
    credit_downside_table,
    evaluate_dcf,
    evaluate_dcf_scenarios,
    financial_review,
    financial_review_flags_table,
    financial_review_table,
    financial_review_variance_table,
)


def _walk() -> list[NormalizationResult]:
    builder = ModelBuilder("demo")
    builder.periods("2025Q1..Q2")
    builder.value("ebitda", [("2025Q1", 100.0), ("2025Q2", 120.0)])
    result = Evaluator().evaluate(builder.build())
    config = NormalizationConfig("ebitda", "adjusted_ebitda")
    cap = {"type": "reference", "base_node": "ebitda", "fraction": 0.30}
    config.add_adjustment(Adjustment.fixed("a", "Add-back", {"2025Q1": 40.0, "2025Q2": 10.0}).with_cap(cap))
    return normalize(result, config)


def test_normalization_tables_cover_the_whole_walk() -> None:
    walk = _walk()
    periods = normalization_table(walk).to_pandas()
    # 30% caps: 30 of the 40 asked on 100, all 10 asked on 120.
    assert periods[["period", "base_value", "final_value"]].values.tolist() == [
        ["2025Q1", 100.0, 130.0],
        ["2025Q2", 120.0, 130.0],
    ]
    rows = normalization_adjustments_table(walk).to_pandas()
    assert rows[["period", "raw_amount", "capped_amount", "is_capped"]].values.tolist() == [
        ["2025Q1", 40.0, 30.0, True],
        ["2025Q2", 10.0, 10.0, False],
    ]


def test_suggestions_table_reads_suggest_output() -> None:
    source = SourceTable.from_rows("income", ["FY2024"], [("Revenues, net", [1200.0]), ("Goodwill", [50.0])])
    table = suggestions_table(Taxonomy.load("corporate").suggest(source)).to_pandas()
    assert table["status"].tolist() == ["exact", "none"]
    assert table["to"][0] == "revenue"
    assert table["to"].isna().tolist() == [False, True]


def _dcf_model(ufcf: float) -> FinancialModelSpec:
    builder = ModelBuilder("qualified-dcf")
    builder.periods("2025..2025")
    builder.source_snapshot("forecast-2024-12-31")
    builder.currency("USD")
    builder.value_money("ufcf", [("2025", Money(ufcf, "USD"))])
    return builder.build()


def test_dcf_scenarios_match_direct_valuations() -> None:
    request = CorporateDcfRequest(
        cut=StatementValuationCut("2024-12-31", "2024-12-31", "USD"),
        inputs=DcfInputs(wacc=0.10, terminal_value=TerminalValueSpec.gordon_growth(0.02), net_debt_override=50.0),
        projection=DcfProjection(
            terminal_date="2026-01-01", normalized_annual_fcff=TerminalFcffBasis.authored(Money(100, "USD"))
        ),
    )
    scenarios = ScenarioSet({"base": {}, "upside": {"ufcf": Money(120, "USD")}})
    results = evaluate_dcf_scenarios(_dcf_model(100), scenarios, request)
    table = results.to_pandas()
    assert table["scenario"].tolist() == ["base", "upside"]
    direct = [evaluate_dcf(_dcf_model(v), request).equity_value.amount for v in (100, 120)]
    assert table["equity_value"].tolist() == direct
    restored = pickle.loads(pickle.dumps(results))  # noqa: S301 - round trip of our own object
    assert isinstance(restored, DcfScenarioResults)
    assert restored.to_pandas()["scenario"].tolist() == ["base", "upside"]


def test_weighted_ecl_scenarios_table() -> None:
    exposure = Exposure(id="loan", currency="USD", ead=1_000_000.0, lgd=0.45, eir=0.06, remaining_maturity_years=3.0)
    result = compute_ecl(exposure, [(1.0, 0.02), (3.0, 0.06)], stage="stage2")
    table = result.to_scenarios_table().to_pandas()
    assert table[["scenario", "weight", "status"]].values.tolist() == [["base", 1.0, "measured"]]
    assert table["ecl"].tolist() == [result.ecl]


def test_weighted_impaired_ecl_table() -> None:
    exposure = ImpairedExposure(
        exposure_id="loan",
        carrying_amount_source="ledger",
        carrying_amount=Money(100, "USD"),
        reporting_date="2025-01-01",
        effective_interest_rate="0",
        recovery_day_count="act_365f",
    )
    recovery = RecoveryEvidence(source_id="workout", amount=Money(80, "USD"), date="2025-01-01")
    result = compute_impaired_ecl_weighted(
        exposure,
        [
            ImpairedEclScenario(id="base", weight="0.70", recovery=recovery),
            ImpairedEclScenario(id="stress", weight="0.30"),
        ],
    )
    table = result.to_pandas()
    assert table[["scenario", "weight", "status"]].values.tolist() == [
        ["base", 0.7, "measured"],
        ["stress", 0.3, "unavailable"],
    ]
    # Same-day recovery of 80 on 100 at a zero rate leaves 20.
    assert float(table["allowance"].iloc[0]) == 20.0
    assert table["reason"].iloc[1] == "missing approved dated recovery evidence"


def _review() -> dict:
    return financial_review({
        "issuer": "Acme",
        "currency": "USD",
        "as_of": "2025-05-01",
        "observations": [
            {
                "period": "2025Q1",
                "period_end": "2025-03-31",
                "available": "2025-04-30",
                "source": "10Q-p5",
                "revenue": 1000,
                "ebitda": 200,
                "free_cash_flow": 120,
            }
        ],
        "plans": [
            {
                "period": "2025Q1",
                "available": "2025-01-10",
                "source": "FY25 budget",
                "kind": "budget",
                "revenue": 900,
                "free_cash_flow": 100,
            }
        ],
    })


def test_financial_review_tables() -> None:
    review = _review()
    quarters = financial_review_table(review).to_pandas()
    assert quarters[["period", "free_cash_flow", "cash_conversion", "ebitda_margin"]].values.tolist() == [
        ["2025Q1", 120.0, 0.6, 0.2]
    ]
    gaps = financial_review_variance_table(review).to_pandas()
    assert gaps[["comparison", "source", "revenue_change", "free_cash_flow_change"]].values.tolist() == [
        ["budget", "FY25 budget", 100.0, 20.0]
    ]
    # One filed quarter cannot make a four-quarter trailing window.
    assert quarters["ttm_revenue"].isna().tolist() == [True]
    flags = financial_review_flags_table(review).to_pandas()
    assert flags.columns.tolist() == ["period", "flag"]
    assert "missing:total_assets" in flags["flag"].tolist()


def test_credit_downside_table() -> None:
    def scenario(run_id: str, ebitda: float) -> dict:
        period = {"date": "2026-03-31", "debt": 400, "ebitda": ebitda, "cash_available": 35}
        period |= {"cash_due": 10, "principal_due": 30, "refinancing": 5}
        return {"run_id": run_id, "pd": 0.02, "estate": 60, "periods": [period]}

    facility = {"facility_id": "RCF", "tranche_id": "R1", "rank": 0, "drawn": 80, "undrawn": 20, "ccf": 0.5, "lgd": 0.4}
    result = credit_downside({
        "obligor_id": "A",
        "as_of": "2025-12-31",
        "currency": "USD",
        "leverage_limit": 5,
        "facilities": [facility],
        "base": scenario("base", 100),
        "downside": scenario("down", 85),
        "severe": scenario("severe", 60),
    })
    table = credit_downside_table(result).to_pandas()
    assert table["path"].tolist() == ["base", "downside", "severe"]
    assert table["breach"].tolist() == [False, False, True]
    # 400 / 100 = 4 turns on the base path.
    assert table["leverage"].iloc[0] == 4.0
    assert table["expected_loss"].tolist() == [result[p]["expected_loss"] for p in ("base", "downside", "severe")]
    assert table["recovery"].tolist() == [
        float(result[p]["recovery"]["total_recovered"]["amount"]) for p in ("base", "downside", "severe")
    ]


def test_mwr_from_period_matches_the_investor_stream() -> None:
    period = {
        "start": "2023-01-01",
        "end": "2024-01-01",
        "beginning_market_value": 100.0,
        "ending_market_value": 170.0,
        "cashflows": [{"date": "2023-07-01", "amount": 50.0}],
    }
    investor = [("2023-01-01", -100.0), ("2023-07-01", -50.0), ("2024-01-01", 170.0)]
    assert mwr_xirr_from_period(period) == mwr_xirr(investor)
    assert mwr_xirr_from_period({**period, "cashflows": []} | {"ending_market_value": 110.0}) == pytest.approx(
        0.1, abs=1e-12
    )
    with pytest.raises(ValueError, match="outside the period"):
        mwr_xirr_from_period({**period, "cashflows": [{"date": "2023-01-01", "amount": 50.0}]})
