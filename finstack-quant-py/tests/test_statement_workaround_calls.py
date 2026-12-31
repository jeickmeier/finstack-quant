"""Statement-modelling library calls that replace notebook workarounds."""

from __future__ import annotations

import pandas as pd
import pytest

from finstack_quant import statements_analytics as sa
from finstack_quant.core.market_data import MarketContext
from finstack_quant.statements import Evaluator, ModelBuilder, MonteCarloBreachResult, SourceMapping, SourceTable


def _two_year_accounts(currency: str | None) -> ModelBuilder:
    """Ohlson inputs in USD: the test's own fixed figures, not market data."""
    frame = pd.DataFrame(
        {
            "2024": [1_000.0, 600.0, 100.0, 300.0, 200.0, 80.0, 30.0],
            "2025": [1_000.0, 600.0, 100.0, 300.0, 200.0, 80.0, 50.0],
        },
        index=[
            "total_assets",
            "total_liabilities",
            "working_capital",
            "current_assets",
            "current_liabilities",
            "funds_from_operations",
            "net_income",
        ],
    )
    builder = ModelBuilder("accounts").periods("2024..2025", "2025")
    return builder.from_dataframe(frame, currency=currency, scale=1_000)


def test_from_dataframe_currency_imports_money_and_ohlson_scores_it() -> None:
    """Ohlson scores a two-year statement imported as money.

    Expected O = -2.03589186472764 from Ohlson's (1980) coefficients, computed outside the test:
    SIZE ln(1,000,000/100), TL/TA 0.6, WC/TA 0.1, CL/CA 2/3, NI/TA 0.05, FFO/TL 0.1333, CHIN 0.25.
    """
    results = Evaluator().evaluate(_two_year_accounts("USD").build())
    long = results.to_pandas()
    assert set(long.loc[long.node_id == "total_assets", "currency"]) == {"USD"}
    score = sa.score_statement(results, "2025", sa.CreditScoringModel.ohlson_o(100.0))
    assert score.score == pytest.approx(-2.03589186472764, abs=1e-12)
    assert score.model_probability == pytest.approx(0.11548571055142277, abs=1e-12)


def test_from_dataframe_without_currency_stays_scalar_and_ohlson_refuses_it() -> None:
    results = Evaluator().evaluate(_two_year_accounts(None).build())
    with pytest.raises(ValueError, match="monetary"):
        sa.score_statement(results, "2025", sa.CreditScoringModel.ohlson_o(100.0))
    with pytest.raises(ValueError, match="scale"):
        ModelBuilder("x").periods("2024..2025", "2025").from_dataframe(
            pd.DataFrame({"2024": [1.0]}, index=["a"]), scale=0.0
        )


def test_breach_result_to_pandas_is_period_indexed() -> None:
    payload = (
        '{"metric":"ebitda","overall_probability":0.3,"by_period":{"2025":0.1,"2026":0.25},'
        '"breached_paths":30,"undefined_base_paths":0,"n_paths":100}'
    )
    frame = MonteCarloBreachResult.from_json(payload).to_pandas()
    assert frame.index.name == "period"
    assert frame["breach_probability"].to_dict() == {"2025": 0.1, "2026": 0.25}


def test_source_mapping_constructor_matches_from_json() -> None:
    document = {
        "taxonomy": "corporate",
        "scale": 1000,
        "currency": "USD",
        "columns": [{"header": "FY2024", "period": "2024"}],
        "rows": [{"source": "Total net sales", "section": "income", "to": "revenue"}],
    }
    import json

    assert SourceMapping(mapping=document).to_json() == SourceMapping.from_json(json.dumps(document)).to_json()
    with pytest.raises(ValueError, match="bogus"):
        SourceMapping({**document, "bogus": 1})


def test_dcf_reports_the_exit_multiple_its_terminal_value_implies() -> None:
    """With the exit-multiple node elected, terminal_value / trailing EBITDA is reported directly."""
    builder = ModelBuilder("dcf").periods("2024..2026", "2024").currency("USD").source_snapshot("fixture")
    builder.from_dataframe(
        pd.DataFrame(
            {"2024": [100.0, 150.0], "2025": [110.0, 160.0], "2026": [120.0, 170.0]}, index=["ufcf", "ebitda"]
        ),
        currency="USD",
    )
    for node in ("ufcf", "ebitda"):
        builder.availability_dates(node, [("2024", "2024-12-31")])
    model = builder.build()
    results = Evaluator().evaluate_with_market(model, MarketContext(), "2024-12-31", "2024-12-31")
    request = sa.CorporateDcfRequest(
        cut=sa.StatementValuationCut("2024-12-31", "2024-12-31", "USD"),
        inputs=sa.DcfInputs(
            wacc=0.10, terminal_value=sa.TerminalValueSpec.exit_multiple(8.0), ufcf_node="ufcf", net_debt_override=0.0
        ),
        projection=sa.DcfProjection(terminal_date="2026-12-31"),
        options=sa.DcfOptions(exit_multiple_metric_node="ebitda"),
    )
    valuation = sa.evaluate_dcf_from_results(model, results, request)
    assert valuation.implied_exit_multiple == pytest.approx(8.0, abs=1e-12)


def _issuer(currency: str | None) -> tuple[object, object]:
    """Two-year issuer with one bond: the test's own fixed figures in USD millions."""
    from datetime import date

    from finstack_quant.core.money import Money
    from finstack_quant.valuations.instruments import Bond

    lines = pd.DataFrame({"2024": [120.0, 30.0], "2025": [130.0, 30.0]}, index=["cfads", "interest_expense"])
    builder = ModelBuilder("issuer").periods("2024..2025", "2024").source_snapshot("fixture")
    builder.from_dataframe(lines, currency=currency, scale=1_000_000)
    for node in lines.index:
        builder.availability_dates(node, [("2024", "2024-12-31")])
    bond = Bond.fixed(
        "Bond A", Money(500_000_000, "USD"), 0.06, date(2022, 1, 1), date(2029, 6, 1), "short_front", "USD-OIS"
    )
    builder.add_debt("Bond A", bond)
    model = builder.build()
    results = Evaluator().evaluate_with_market(model, MarketContext(), "2024-12-31", "2024-12-31")
    spec = sa.CreditContextSpec(
        borrowing_id="Bond A",
        run_id=results.provenance["run_id"],
        currency="USD",
        periods=["2024", "2025"],
        measures=["cash_dscr"],
        cfads_node="cfads",
        reference_values=[],
    )
    return results, spec


def test_credit_context_accepts_money_nodes_loaded_from_a_frame() -> None:
    """A frame imported with a currency is monetary data; without one it is refused as before."""
    results, spec = _issuer("USD")
    report = sa.evaluate_credit_context(results, spec)
    assert list(report.to_pandas()["period"]) == ["2024", "2025"]
    scalar_results, scalar_spec = _issuer(None)
    with pytest.raises(ValueError, match="monetary"):
        sa.evaluate_credit_context(scalar_results, scalar_spec)


def test_dated_table_feeds_a_quarter_end_covenant_test() -> None:
    """Quarterly periods land on their last day, the dates the covenant engine tests."""
    from finstack_quant.covenants import Covenant, CovenantEngine, CovenantSpec, CovenantType

    model = (
        ModelBuilder("borrower")
        .periods("2025Q1..Q2", None)
        .value("net_leverage", [("2025Q1", 4.0), ("2025Q2", 5.0)])
        .value("ebitda", [("2025Q1", 10.0), ("2025Q2", 9.0)])
        .build()
    )
    dated = Evaluator().evaluate(model).to_arrow_dated(["net_leverage", "ebitda"]).to_pandas()
    assert [str(day) for day in dated["as_of"]] == ["2025-03-31", "2025-06-30"]
    engine = CovenantEngine([
        CovenantSpec.with_metric(
            Covenant(CovenantType.max_net_debt_to_ebitda(4.5), "lev", "maintenance", "3M", True, None),
            "net_leverage",
        ).with_denominator_metric("ebitda")
    ])
    tests = engine.evaluate_series(dated, "maintenance", date_col="as_of").to_pandas()
    assert list(tests["as_of"]) == ["2025-03-31", "2025-06-30"]
    assert list(tests["passed"]) == [True, False]
    with pytest.raises(ValueError, match="not in the result"):
        Evaluator().evaluate(model).to_arrow_dated(["missing"])


def test_source_table_and_mapping_diff_tabulate() -> None:
    table = SourceTable.from_rows("income", ["FY25", "FY24"], [("Revenue", [10.0, 9.0]), ("Costs", [-4.0, -3.0])])
    assert table.to_pandas().to_dict("records") == [{"section": "income", "columns": "FY25, FY24", "rows": 2}]
    mapping = SourceMapping({
        "taxonomy": "corporate",
        "columns": [{"header": "FY25", "period": "2025"}, {"header": "FY24", "period": "2024"}],
        "rows": [
            {"source": "Revenue", "section": "income", "to": "revenue"},
            {"source": "Costs", "section": "income", "to": "cogs", "sign": -1},
        ],
    })
    later = SourceTable.from_rows("income", ["FY26", "FY25"], [("Revenue", [11.0, 10.0]), ("Leases", [1.0, 1.0])])
    changes = mapping.diff(later).to_pandas()
    assert changes[["change", "label", "was"]].to_dict("records") == [
        {"change": "new column", "label": "FY26", "was": None},
        {"change": "column gone", "label": "FY24", "was": None},
        {"change": "new row", "label": "Leases", "was": None},
        {"change": "row gone", "label": "Costs", "was": "cogs"},
    ]


def test_ecl_results_carry_the_exposure_currency() -> None:
    exposure = sa.Exposure(id="loan", currency="EUR", ead=100.0, lgd=0.4, eir=0.0, remaining_maturity_years=1.0)
    assert exposure.currency == "EUR"
    assert exposure.to_pandas()["currency"].tolist() == ["EUR"]
    with pytest.raises(ValueError, match="currency"):
        sa.Exposure(id="loan", ead=100.0, lgd=0.4, eir=0.0, remaining_maturity_years=1.0)
    stage = sa.classify_stage(exposure, 0.02, 0.015).stage
    assert sa.compute_ecl(exposure, [(1.0, 0.02)], stage).currency == "EUR"
