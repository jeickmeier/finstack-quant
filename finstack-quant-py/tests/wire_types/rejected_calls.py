"""Calls the bindings reject; the stubs must reject them too.

Each function makes one call that raises. ``tests/test_wire_types.py`` checks that the type checker reports
every function and that every function raises, so a parameter annotated wider than its binding fails there.
"""

from __future__ import annotations

from finstack_quant.core.market_data import MarketContext
from finstack_quant.statements import ModelBuilder
from finstack_quant.statements_analytics import (
    ScenarioSet,
    compute_multiple,
    evaluate_scenario_set_with_market,
    render_check_report_text,
)


def call_with_a_number_for_a_date() -> None:
    builder = ModelBuilder("scenarios")
    builder.periods("2025Q1..Q2", None)
    builder.value("revenue", [("2025Q1", 100.0), ("2025Q2", 110.0)])
    evaluate_scenario_set_with_market(builder.build(), ScenarioSet({"base": {}}), MarketContext(), 20250101)


def call_with_a_report_that_lacks_its_keys() -> None:
    render_check_report_text({"outcome": "pass"})


def call_with_text_for_a_metric() -> None:
    compute_multiple({"enterprise_value": 8500.0, "ebitda": "1000"}, "ev_ebitda")
