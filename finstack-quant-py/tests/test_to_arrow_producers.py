"""Structural tests for the `to_arrow_*` producer methods added in task 6.

Covers `StatementResult.to_arrow(orient="long" | "wide")` and
`PortfolioValuation.to_arrow`. These assert the returned object is
an `ArrowTable` exposing the same columns/row-count as the corresponding
`to_table_*` / `positions_to_table` Rust producers (and their existing
`to_pandas_*` bindings). Behavioral pyarrow/polars round-trip coverage lands
in task 7.
"""

from __future__ import annotations

from datetime import date
import json

import pandas as pd
import pytest

from finstack_quant import analytics, statements
from finstack_quant.core.market_data import DiscountCurve, MarketContext
from finstack_quant.core.table import ArrowTable
from finstack_quant.portfolio import Portfolio, value_portfolio

AS_OF = date(2025, 1, 15)


def _statement_result() -> object:
    b = statements.ModelBuilder("demo")
    b.periods("2025Q1..Q2", None)
    b.value("revenue", [("2025Q1", 100.0), ("2025Q2", 110.0)])
    b.value("ebitda", [("2025Q1", 27.0), ("2025Q2", 31.0)])
    return statements.Evaluator().evaluate(b.build())


def test_to_arrow_long_matches_pandas_long_columns() -> None:
    res = _statement_result()
    at = res.to_arrow("long")

    assert isinstance(at, ArrowTable)
    assert at.column_names() == [
        "node_id",
        "period_id",
        "status",
        "value",
        "amount",
        "currency",
        "value_type",
        "reason",
        "source",
    ]

    df = res.to_pandas(orient="long")
    assert at.num_rows == len(df)


def test_to_arrow_wide_matches_pandas_wide_shape() -> None:
    res = _statement_result()
    at = res.to_arrow("wide")

    assert isinstance(at, ArrowTable)
    assert set(at.column_names()) == {"period_id", "revenue", "ebitda"}
    assert at.num_rows == 2  # two periods: 2025Q1, 2025Q2


def _portfolio_spec_json() -> str:
    return json.dumps({
        "id": "arrow-test",
        "as_of": AS_OF.isoformat(),
        "base_currency": "USD",
        "entities": {"FUND": {"id": "FUND"}},
        "positions": [
            {
                "position_id": "POS-0",
                "entity_id": "FUND",
                "instrument_id": "DEP-0",
                "instrument_spec": {
                    "type": "deposit",
                    "spec": {
                        "id": "DEP-0",
                        "notional": {"amount": "1000000", "currency": "USD"},
                        "start_date": AS_OF.isoformat(),
                        "maturity": "2025-07-15",
                        "day_count": "act_360",
                        "business_day_convention": "modified_following",
                        "fixed_rate": "0.04",
                        "discount_curve_id": "USD-OIS",
                        "attributes": {},
                    },
                },
                "quantity": 1.0,
                "unit": "units",
            }
        ],
    })


def _market() -> MarketContext:
    knots = [(0.0, 1.0), (0.5, 0.98), (1.0, 0.96), (2.0, 0.92)]
    return MarketContext().insert(
        DiscountCurve("USD-OIS", AS_OF, knots, interp="monotone_convex", extrapolation="extend", day_count="act_365f")
    )


def test_to_arrow_matches_positions_columns() -> None:
    portfolio = Portfolio.from_json(_portfolio_spec_json())
    valuation = value_portfolio(portfolio, _market())

    at = valuation.to_arrow()

    assert isinstance(at, ArrowTable)
    assert at.column_names() == [
        "position_id",
        "entity_id",
        "value_native",
        "value_base",
        "currency_native",
        "currency_base",
        "fx_rate",
        "fx_triangulated",
        "risk_metrics_complete",
        "risk_error",
        "risk_error_kind",
        "failed_metric",
        "withheld_metrics",
        "inapplicable_metrics",
    ]
    assert at.num_rows == len(valuation)


def test_performance_to_arrow_matches_summary_columns_and_rejects_missing_context() -> None:
    dates = [date(2025, 1, 2), date(2025, 1, 3), date(2025, 1, 4)]
    perf = analytics.Performance.from_returns(
        pd.DataFrame({"FUND": [0.10, -0.20, 0.05], "BENCH": [0.02, -0.03, 0.01]}, index=dates),
        initial_date=date(2025, 1, 1),
        frequency="daily",
        benchmark_ticker="BENCH",
    )
    at = perf.to_arrow(0.0, 0.0, 0.0, 0.95)
    assert isinstance(at, ArrowTable)
    assert at.num_rows == 2
    assert at.num_columns == 24
    df = perf.to_pandas(0.0, 0.0, 0.0, 0.95)
    assert at.column_names() == ["ticker", *df.columns]
    assert perf.to_polars(0.0, 0.0, 0.0, 0.95).columns == ["ticker", *df.columns]
    assert perf.to_pyarrow(0.0, 0.0, 0.0, 0.95).column_names == ["ticker", *df.columns]

    no_context = analytics.Performance.from_returns(
        pd.DataFrame({"FUND": [0.10, -0.20, 0.05]}, index=dates),
        initial_date=date(2025, 1, 1),
    )
    with pytest.raises(analytics.AnalyticsError):
        no_context.to_arrow(0.0, 0.0, 0.0, 0.95)
