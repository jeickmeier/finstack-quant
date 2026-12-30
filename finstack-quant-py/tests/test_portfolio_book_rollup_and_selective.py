"""Book-hierarchy rollup and selective revaluation bindings.

``goldens/python/test_portfolio.py`` checks the values of the same two deposits.
"""

from __future__ import annotations

from datetime import date
import json
from pathlib import Path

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

FIXTURE = json.loads((Path(__file__).parent / "data" / "book_rollup_inputs.json").read_text())
AS_OF = FIXTURE["portfolio"]["as_of"]
OPENING = FIXTURE["opening"]
SHIFTED = FIXTURE["shifted"]


def _curve(curve_id: str, rate: float) -> DiscountCurve:
    return DiscountCurve.flat(curve_id, date.fromisoformat(AS_OF), rate, "act_365f")


def _market(ois: float, sofr: float) -> MarketContext:
    return MarketContext().insert(_curve("USD-OIS", ois)).insert(_curve("USD-SOFR", sofr))


def test_aggregate_by_book_rolls_children_into_parents() -> None:
    portfolio = Portfolio.from_json(json.dumps(FIXTURE["portfolio"]))
    valuation = value_portfolio(portfolio, _market(OPENING["ois"], OPENING["sofr"]), metrics=[])
    totals = aggregate_by_book(valuation, portfolio)

    assert list(totals) == ["ROOT", "CHILD"]
    assert [str(total.currency) for total in totals.values()] == ["USD", "USD"]
    assert totals["ROOT"].amount == valuation.total_value
    assert totals["CHILD"].amount == valuation.position_values["POS-1"].value_base.amount


def test_aggregate_by_book_rejects_a_valuation_of_another_portfolio() -> None:
    portfolio = Portfolio.from_json(json.dumps(FIXTURE["portfolio"]))
    empty = Portfolio.from_json(
        json.dumps({"id": "E", "base_currency": "USD", "as_of": AS_OF, "entities": {}, "positions": []})
    )
    foreign = value_portfolio(empty, _market(OPENING["ois"], OPENING["sofr"]), metrics=[])
    with pytest.raises(PortfolioError, match="missing book position"):
        aggregate_by_book(foreign, portfolio)


def test_revalue_affected_equals_a_full_revaluation() -> None:
    portfolio = Portfolio.from_json(json.dumps(FIXTURE["portfolio"]))
    opening = _market(OPENING["ois"], OPENING["sofr"])
    prior = value_portfolio(portfolio, opening, metrics=[])
    # Deriving the bumped market keeps USD-SOFR the same curve object, so POS-1 is reused.
    bumped = opening.insert(_curve("USD-OIS", SHIFTED["ois"]))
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
    fresh = _market(SHIFTED["ois"], SHIFTED["sofr"])
    assert revalue_affected(portfolio, fresh, prior, changed, metrics=[]).total_value == full.total_value


def test_revalue_affected_rejects_malformed_factor_keys() -> None:
    portfolio = Portfolio.from_json(json.dumps(FIXTURE["portfolio"]))
    prior = value_portfolio(portfolio, _market(OPENING["ois"], OPENING["sofr"]), metrics=[])
    with pytest.raises(ValueError, match="changed"):
        revalue_affected(portfolio, _market(OPENING["ois"], OPENING["sofr"]), prior, [{"curve": "USD-OIS"}], metrics=[])
    with pytest.raises(ValueError, match="not_a_metric"):
        revalue_affected(portfolio, _market(OPENING["ois"], OPENING["sofr"]), prior, [], metrics=["not_a_metric"])
