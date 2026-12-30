"""Goldens for ``finstack_quant.portfolio``."""

from __future__ import annotations

from datetime import date
import json

import pytest

from finstack_quant.core.market_data import DiscountCurve, MarketContext
from finstack_quant.portfolio import Portfolio, PortfolioValuation, aggregate_by_book, revalue_affected, value_portfolio

from .fixtures import load

BOOKS = load("portfolio/book_rollup.json")
AS_OF = BOOKS["portfolio"]["as_of"]
OPENING = BOOKS["opening"]
SHIFTED = BOOKS["shifted"]


def _curve(curve_id: str, rate: float) -> DiscountCurve:
    return DiscountCurve.flat(curve_id, date.fromisoformat(AS_OF), rate, "act_365f")


def _assert_positions(valuation: PortfolioValuation, expected: dict[str, float]) -> None:
    for position_id, value in expected.items():
        assert valuation.position_values[position_id].value_base.amount == pytest.approx(value, abs=1e-6)


def test_deposit_books_roll_up_and_revalue() -> None:
    portfolio = Portfolio.from_json(json.dumps(BOOKS["portfolio"]))
    market = MarketContext().insert(_curve("USD-OIS", OPENING["ois"])).insert(_curve("USD-SOFR", OPENING["sofr"]))
    valuation = value_portfolio(portfolio, market, metrics=[])
    _assert_positions(valuation, OPENING["positions"])
    totals = aggregate_by_book(valuation, portfolio)
    assert totals.keys() == OPENING["books"].keys()
    for book_id, expected in OPENING["books"].items():
        assert str(totals[book_id].currency) == "USD"
        assert totals[book_id].amount == pytest.approx(expected, abs=1e-6)
    assert valuation.total_value == pytest.approx(OPENING["books"]["ROOT"], abs=1e-6)

    bumped = market.insert(_curve("USD-OIS", SHIFTED["ois"]))
    changed = [{"curve": {"id": "USD-OIS", "kind": "discount"}}]
    selective = revalue_affected(portfolio, bumped, valuation, changed, metrics=[])
    _assert_positions(selective, SHIFTED["positions"])
    assert selective.total_value == pytest.approx(SHIFTED["books"]["ROOT"], abs=1e-6)
