"""Goldens for ``finstack_quant.portfolio``."""

from __future__ import annotations

from datetime import date
import json

import pytest

from finstack_quant.core.market_data import DiscountCurve, MarketContext
from finstack_quant.portfolio import (
    Portfolio,
    PortfolioValuation,
    aggregate_by_book,
    aggregate_metrics,
    brinson_linked,
    revalue_affected,
    value_portfolio,
)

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


def test_linked_sector_effects_match_a_decimal_calculation() -> None:
    fixture = load("portfolio/brinson_link.json")
    expected, tolerance = fixture["expected"], fixture["tolerance"]
    linked = json.loads(brinson_linked(fixture["periods"]).to_json())
    for sector, reference in zip(linked["linked_sectors"], expected.pop("linked_sectors"), strict=True):
        assert sector.pop("sector") == reference.pop("sector")
        assert sector == pytest.approx(reference, rel=0, abs=tolerance)
    assert {key: linked[key] for key in expected} == pytest.approx(expected, rel=0, abs=tolerance)


def test_zero_coupon_spread_risk_in_native_and_base_currency() -> None:
    fixture = load("portfolio/zero_spread_risk.json")
    market = MarketContext.from_json(json.dumps(fixture["market"]))
    valuation = value_portfolio(Portfolio.from_json(json.dumps(fixture["portfolio"])), market, metrics=["cs01"])
    metrics = json.loads(aggregate_metrics(valuation).to_json())
    for position_id, expected in fixture["expected"].items():
        key = f"cs01::{position_id.replace('POS', 'ZERO')}"
        native = metrics["by_position"][position_id]["metrics"][key]
        assert native == pytest.approx(expected["native"], rel=0, abs=fixture["tolerance"])
        assert metrics["aggregated"][key]["total"] == pytest.approx(expected["usd"], rel=0, abs=fixture["tolerance"])
