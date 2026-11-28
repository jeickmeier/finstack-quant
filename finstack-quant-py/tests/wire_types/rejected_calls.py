"""Calls the bindings reject; the stubs must reject them too.

Each function makes one call that raises. ``tests/test_wire_types.py`` checks that the type checker reports
every function and that every function raises, so a parameter annotated wider than its binding fails there.
"""

from __future__ import annotations

from finstack_quant.core.market_data import MarketContext
from finstack_quant.core.money import Money
from finstack_quant.statements import ModelBuilder
from finstack_quant.statements_analytics import (
    ScenarioSet,
    compute_multiple,
    evaluate_scenario_set_with_market,
    render_check_report_text,
)
from finstack_quant.valuations.instruments import FxSwap, Repo


def call_with_a_number_for_a_date() -> None:
    builder = ModelBuilder("scenarios")
    builder.periods("2025Q1..Q2", None)
    builder.value("revenue", [("2025Q1", 100.0), ("2025Q2", 110.0)])
    evaluate_scenario_set_with_market(builder.build(), ScenarioSet({"base": {}}), MarketContext(), 20250101)


def call_with_a_report_that_lacks_its_keys() -> None:
    render_check_report_text({"outcome": "pass"})


def call_with_text_for_a_metric() -> None:
    compute_multiple({"enterprise_value": 8500.0, "ebitda": "1000"}, "ev_ebitda")


def call_with_a_misspelt_fx_swap_key() -> None:
    FxSwap.from_trade_date({
        "id": "EURUSD-SWAP-6M",
        "base_currency": "EUR",
        "quote_currency": "USD",
        "trade_date": "2025-01-15",
        "far_tenorr": {"count": 6, "unit": "months"},
        "notional": {"amount": "1000000", "currency": "EUR"},
        "domestic_discount_curve_id": "USD-OIS",
        "foreign_discount_curve_id": "EUR-OIS",
        "base_calendar_id": "target2",
        "quote_calendar_id": "usny",
        "settlement_days": 2,
        "business_day_convention": "modified_following",
        "preserve_business_eom": False,
    })


def call_with_a_repo_collateral_that_lacks_its_type() -> None:
    Repo.term(
        "REPO-GC-7D",
        Money(10_000_000, "USD"),
        {"instrument_id": "UST-10Y", "quantity": 10000.0, "market_value_id": "UST_10Y_PRICE"},
        0.0525,
        "2024-01-02",
        "2024-01-09",
        "USD-OIS",
    )
