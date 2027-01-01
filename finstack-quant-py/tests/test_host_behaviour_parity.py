"""Behaviour the Python host shares with WASM.

Covers the fluent mutators (``ScheduleBuilder``, ``MarketContext``) and the
portfolio members that compute or validate in Rust.

The same cases are asserted in
``finstack-quant-wasm/tests/facade/host_behaviour_parity.test.mjs``.
"""

from __future__ import annotations

import datetime as dt
import json

import pytest

from finstack_quant.core.dates import Schedule
from finstack_quant.core.market_data import DiscountCurve, FxMatrix, MarketContext
from finstack_quant.core.math import Compounding
from finstack_quant.models.factor import SensitivityMatrix
from finstack_quant.portfolio import (
    Constraint,
    Portfolio,
    PortfolioMetrics,
    Position,
    PositionFilter,
    aggregate_metrics,
    value_portfolio,
)
from finstack_quant.valuations.instruments import Equity

# Shared with host_behaviour_parity.test.mjs.
MATRIX = {
    "base_currency": "USD",
    "position_ids": ["A", "B"],
    "factor_ids": ["F1", "F2", "F3"],
    "data": [[1.0, 2.0, 3.0], [4.0, 5.0, 6.0]],
}


def test_schedule_builder_setters_update_the_builder_in_place_and_return_it() -> None:
    builder = Schedule.builder("2025-01-15", "2025-07-15")
    assert builder.frequency("1M") is builder
    # Statement style (no chaining) applies the setting, as in WASM.
    builder.grid("end_of_month")
    assert builder.stub_rule("short_front").adjust_with("following", "nyse") is builder
    assert builder.payment_lag_days(2).fixing_lag_business_days(1) is builder
    assert builder.grid("natural").frequency("3M").stub_rule("short_back") is builder
    assert builder.unadjusted().adjust_with("following", "nyse") is builder
    spec = builder.to_spec()
    assert spec["frequency"] == {"count": 3, "unit": "months"}
    assert spec["stub"] == "short_back"
    assert spec["grid"] == "natural"
    assert spec["business_day_convention"] == "following"
    assert spec["calendar_id"] == "nyse"
    assert spec["payment_lag_days"] == 2
    assert spec["fixing_lag_business_days"] == 1
    assert "cds_imm_mode" not in spec

    with pytest.raises(ValueError, match="nope"):
        builder.frequency("nope")
    assert builder.to_spec() == spec


def test_market_context_inserts_update_the_context_in_place_and_return_it() -> None:
    market = MarketContext()
    curve = DiscountCurve.flat("USD-OIS", dt.date(2025, 1, 2), 0.04, "act_365f")
    assert market.insert(curve) is market
    assert market.insert_price("SPX", 5900.0).insert_price("SPOT", 185.25, "USD") is market
    assert "USD-OIS" in market.curve_ids()


def test_compounding_periodic_validates_positive_integers() -> None:
    assert json.loads(Compounding.periodic(2).to_json()) == {"periodic": 2}
    assert json.loads(Compounding.periodic(12).to_json()) == {"periodic": 12}
    assert Compounding.annual() == Compounding.periodic(1)
    with pytest.raises(ValueError, match="strictly positive"):
        Compounding.periodic(0)
    with pytest.raises(OverflowError):
        Compounding.periodic(-1)


def test_sensitivity_matrix_accessors_reject_out_of_range_indices() -> None:
    matrix = SensitivityMatrix.from_json(json.dumps(MATRIX))
    assert matrix.delta(1, 2) == 6.0
    assert matrix.position_deltas(1) == [4.0, 5.0, 6.0]
    assert matrix.factor_deltas(1) == [2.0, 5.0]
    # Row-major storage: (0, 3) would read (1, 0) without the Rust bounds check.
    with pytest.raises(ValueError, match="factor_idx 3 out of bounds for 3 factors"):
        matrix.delta(0, 3)
    with pytest.raises(ValueError, match="position_idx 2 out of bounds for 2 positions"):
        matrix.delta(2, 0)
    with pytest.raises(ValueError, match="position_idx 2 out of bounds"):
        matrix.position_deltas(2)
    with pytest.raises(ValueError, match="factor_idx 3 out of bounds"):
        matrix.factor_deltas(3)


def test_constraint_constructors_serialize_to_the_wire_object() -> None:
    assert json.loads(Constraint.budget(1.0).to_json()) == {"budget": {"rhs": 1.0}}
    assert json.loads(Constraint.max_turnover(0.25, label="turnover").to_json()) == {
        "max_turnover": {"label": "turnover", "max_turnover": 0.25}
    }
    assert json.loads(Constraint.weight_bounds(PositionFilter.all(), 0.0, 0.1).to_json()) == {
        "weight_bounds": {"label": None, "filter": "all", "min": 0.0, "max": 0.1}
    }
    limit = json.loads(Constraint.exposure_limit("rating", "CCC", 0.1, label="ccc cap").to_json())
    minimum = json.loads(Constraint.exposure_minimum("rating", "CCC", 0.1, label="ccc cap").to_json())
    assert limit["metric_bound"]["op"] == "le"
    assert limit["metric_bound"]["rhs"] == 0.1
    assert limit["metric_bound"]["label"] == "ccc cap"
    assert {**minimum["metric_bound"], "op": "le"} == limit["metric_bound"]

    # Plain variants are literals; their inputs are validated when optimized.
    assert json.loads(Constraint.budget(-1.0).to_json()) == {"budget": {"rhs": -1.0}}
    with pytest.raises(ValueError, match="max_share must be in"):
        Constraint.exposure_limit("rating", "CCC", 1.5)
    with pytest.raises(ValueError, match="min_share must be in"):
        Constraint.exposure_minimum("rating", "CCC", -0.5)


def test_portfolio_metrics_total_lookup_matches_the_wasm_twin() -> None:
    metrics = PortfolioMetrics.from_json(
        json.dumps({
            "aggregated": {
                "dv01": {
                    "metric_id": "dv01",
                    "basis": {"aggregation": "native_money", "shock": "direct_rate"},
                    "currency": "USD",
                    "total": 12.5,
                    "by_entity": {},
                }
            },
            "by_position": {},
        })
    )
    assert metrics.get_total("dv01") == 12.5
    assert metrics.get_total("cs01") is None


def test_portfolio_to_json_round_trips_as_canonical_spec() -> None:
    portfolio = Portfolio.builder("book", "USD", dt.date(2025, 1, 15)).build()
    spec = json.loads(portfolio.to_json())
    assert spec["id"] == "book"
    assert Portfolio.from_json(portfolio.to_json()) == portfolio
    assert not hasattr(portfolio, "to_spec")
    assert not hasattr(portfolio, "to_spec_json")


def test_quantity_and_withheld_risk_match_the_wasm_twin() -> None:
    # The example holds 100 shares. One hundredth of the position holds one share.
    book = (
        Portfolio
        .builder("book", "EUR", dt.date(2025, 1, 15))
        .position(Position("holding", Equity.example(), 0.01))
        .build()
    )
    market = MarketContext().insert_price("AAPL-SPOT", 100, "USD")
    fx = FxMatrix(None)
    fx.set_quotes([("USD", "EUR", 0.92)])
    market.insert_fx(fx)
    priced = value_portfolio(book, market, metrics=["delta"])
    row = priced.position_values["holding"]
    assert row.fx_rate == pytest.approx(0.92)
    assert row.metric_bases["delta::AAPL-SPOT"] == {"aggregation": "factor_quantity", "shock": "none"}
    totals = aggregate_metrics(priced)
    assert totals.require_total("delta::AAPL-SPOT") == 1.0
    assert totals.aggregated["delta::AAPL-SPOT"]["currency"] is None
    assert not totals.subtotals

    # Registered equity_forward_price requires an explicit delivery_date (AAPL-FWD_T is retired).
    # The existing spot still admits the same PV.
    menu = ["delta", "equity_forward_price"]
    with pytest.raises(ValueError, match="delivery_date"):
        value_portfolio(book, market, metrics=menu)
    degraded = value_portfolio(book, market, strict_risk=False, metrics=menu)
    assert degraded.total_value == priced.total_value
    assert degraded.degraded_positions == ["holding"]
    failed = degraded.position_values["holding"].valuation_result
    assert failed is not None
    assert "delta" not in failed.metrics
    diagnostic = failed.metric_failure
    assert diagnostic is not None
    result = aggregate_metrics(degraded)
    assert result.by_position["holding"]["metric_failure"] == diagnostic
    for key in ("delta", "equity_forward_price"):
        with pytest.raises(ValueError, match="unavailable"):
            result.require_total(key)
    (record,) = degraded.to_arrow().to_records()
    assert record["failed_metric"] == "equity_forward_price"
    assert record["risk_error_kind"] == "validation"
    assert json.loads(record["withheld_metrics"]) == ["delta"]
    assert json.loads(record["inapplicable_metrics"]) == []
    assert diagnostic["cause"] == "validation"
    assert diagnostic["metric_id"] == "equity_forward_price"
    assert diagnostic["withheld_metrics"] == ["delta"]


def test_partial_and_ambiguous_metrics_do_not_return_key_only_totals() -> None:
    def group(shock: str, value: float) -> dict[str, object]:
        return {
            "metric_id": "dv01",
            "basis": {"aggregation": "native_money", "shock": shock},
            "currency": "USD",
            "total": value,
            "by_entity": {"desk": value},
        }

    curve = group("callable_oas", 346.027595)
    workout = group("workout_yield", -432.662567)
    for groups, reason in [
        ([curve, workout], "ambiguous"),
        ([{**curve, "missing_positions": ["P2"]}], "incomplete"),
    ]:
        metrics = PortfolioMetrics.from_json(
            json.dumps({"aggregated": {}, "by_position": {}, "subtotals": {"dv01": groups}})
        )
        assert metrics.get_total("dv01") is None
        assert metrics.get_metric("dv01") is None
        assert metrics.subtotals["dv01"][0]["total"] == 346.027595
        with pytest.raises(ValueError, match=reason):
            metrics.require_total("dv01")
