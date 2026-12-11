"""Book-hierarchy rollup and selective revaluation bindings.

The WASM facade test ``tests/facade/portfolio_book_rollup.test.mjs`` pins the
same book totals on the same deposit fixture.
"""

from __future__ import annotations

from datetime import date
import json
import math
from typing import Any

import pytest

from finstack_quant.core.market_data import DiscountCurve, MarketContext
from finstack_quant.portfolio import (
    Portfolio,
    PortfolioError,
    PortfolioValuation,
    aggregate_by_book,
    revalue_affected,
    value_portfolio,
)

AS_OF = "2025-01-15"


def _deposit(index: int, book: str, curve: str) -> dict[str, Any]:
    instrument_id = f"DEP-{index}"
    return {
        "position_id": f"POS-{index}",
        "entity_id": "FUND",
        "instrument_id": instrument_id,
        "book_id": book,
        "instrument_spec": {
            "type": "deposit",
            "spec": {
                "id": instrument_id,
                "notional": {"amount": str(1_000_000 * (index + 1)), "currency": "USD"},
                "start_date": AS_OF,
                "maturity": "2025-07-15",
                "day_count": "act_360",
                "fixed_rate": "0.04",
                "discount_curve_id": curve,
                "attributes": {},
            },
        },
        "quantity": 1.0,
        "unit": "units",
    }


def _spec() -> dict[str, Any]:
    return {
        "id": "BOOKS",
        "as_of": AS_OF,
        "base_currency": "USD",
        "entities": {"FUND": {"id": "FUND"}},
        "positions": [_deposit(0, "ROOT", "USD-OIS"), _deposit(1, "CHILD", "USD-SOFR")],
        "books": {
            "ROOT": {"id": "ROOT", "child_book_ids": ["CHILD"], "position_ids": ["POS-0"]},
            "CHILD": {"id": "CHILD", "parent_id": "ROOT", "child_book_ids": [], "position_ids": ["POS-1"]},
        },
    }


def _curve(curve_id: str, rate: float) -> DiscountCurve:
    knots = [(year, math.exp(-rate * year)) for year in (0.0, 0.5, 1.0, 2.0)]
    return DiscountCurve(
        curve_id,
        date.fromisoformat(AS_OF),
        knots,
        interp="log_linear",
        extrapolation="extend",
        day_count="act_365f",
    )


def _market(ois: float, sofr: float) -> MarketContext:
    return MarketContext().insert(_curve("USD-OIS", ois)).insert(_curve("USD-SOFR", sofr))


def test_aggregate_by_book_rolls_children_into_parents() -> None:
    portfolio = Portfolio.from_json(json.dumps(_spec()))
    valuation = value_portfolio(portfolio, _market(0.04, 0.05), metrics=[])
    totals = aggregate_by_book(valuation, portfolio)

    assert list(totals) == ["ROOT", "CHILD"]
    pos0 = valuation.position_values["POS-0"].value_base.amount
    pos1 = valuation.position_values["POS-1"].value_base.amount
    assert totals["CHILD"].amount == pytest.approx(pos1, abs=1e-6)
    assert totals["ROOT"].amount == pytest.approx(pos0 + pos1, abs=1e-6)
    assert totals["ROOT"].amount == pytest.approx(valuation.total_value, abs=1e-6)
    assert str(totals["ROOT"].currency) == "USD"
    # Pinned identically in tests/facade/portfolio.test.mjs.
    assert float(totals["ROOT"].amount) == pytest.approx(2_990_333.81142766, abs=1e-6)
    assert float(totals["CHILD"].amount) == pytest.approx(1_990_257.8711573558, abs=1e-6)


def test_aggregate_by_book_rejects_a_valuation_of_another_portfolio() -> None:
    portfolio = Portfolio.from_json(json.dumps(_spec()))
    empty = Portfolio.from_json(
        json.dumps({"id": "E", "base_currency": "USD", "as_of": AS_OF, "entities": {}, "positions": []})
    )
    foreign = value_portfolio(empty, _market(0.04, 0.05), metrics=[])
    with pytest.raises(PortfolioError, match="missing book position"):
        aggregate_by_book(foreign, portfolio)


def test_revalue_affected_equals_a_full_revaluation() -> None:
    portfolio = Portfolio.from_json(json.dumps(_spec()))
    opening = _market(0.04, 0.05)
    prior = value_portfolio(portfolio, opening, metrics=[])
    # Deriving the bumped market keeps USD-SOFR the same curve object, so POS-1 is reused.
    bumped = opening.insert(_curve("USD-OIS", 0.045))
    changed = [{"curve": {"id": "USD-OIS", "kind": "discount"}}]

    selective = revalue_affected(portfolio, bumped, prior, changed, metrics=[])
    full = value_portfolio(portfolio, bumped, metrics=[])

    assert isinstance(selective, PortfolioValuation)
    for position_id in ("POS-0", "POS-1"):
        assert (
            selective.position_values[position_id].value_base.amount
            == full.position_values[position_id].value_base.amount
        )
    assert selective.total_value == full.total_value
    assert selective.position_values["POS-0"].value_base.amount != prior.position_values["POS-0"].value_base.amount
    assert selective.position_values["POS-1"].value_base.amount == prior.position_values["POS-1"].value_base.amount

    rebuilt = PortfolioValuation.from_json(prior.to_json())
    assert revalue_affected(portfolio, bumped, rebuilt, changed, metrics=[]).total_value == full.total_value
    fresh = _market(0.045, 0.05)
    assert revalue_affected(portfolio, fresh, prior, changed, metrics=[]).total_value == full.total_value


def test_revalue_affected_rejects_malformed_factor_keys() -> None:
    portfolio = Portfolio.from_json(json.dumps(_spec()))
    prior = value_portfolio(portfolio, _market(0.04, 0.05), metrics=[])
    with pytest.raises(ValueError, match="changed"):
        revalue_affected(portfolio, _market(0.04, 0.05), prior, [{"curve": "USD-OIS"}], metrics=[])
    with pytest.raises(ValueError, match="not_a_metric"):
        revalue_affected(portfolio, _market(0.04, 0.05), prior, [], metrics=["not_a_metric"])
