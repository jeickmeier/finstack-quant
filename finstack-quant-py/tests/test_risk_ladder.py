"""Verify the public risk ladder against independent equity and bond valuations."""

from datetime import date

import pytest

from finstack_quant.core.dates import StubKind
from finstack_quant.core.market_data import DiscountCurve, MarketContext
from finstack_quant.core.money import Money
from finstack_quant.core.table import ArrowTable
from finstack_quant.core.types import Rate
from finstack_quant.valuations import ValuationResult
from finstack_quant.valuations.instruments import Bond, Equity, price_instrument, risk_ladder

_AS_OF = date(2024, 1, 15)


def _stock(pct: float) -> ValuationResult:
    market = MarketContext().insert_price("AAPL-SPOT", 200 * (1 + pct / 100), "USD")
    return price_instrument(Equity.example(), market, _AS_OF)


def test_percent_shocks_and_per_share_derivatives() -> None:
    table = risk_ladder(_stock, spot=200, shocks=(5, -5))
    assert isinstance(table, ArrowTable)
    rows = table.to_dict()
    assert rows["instrument_id"] == [Equity.example().id] * 2
    assert rows["as_of"] == [_AS_OF.isoformat()] * 2
    assert rows["currency"] == ["USD"] * 2
    assert rows["shock_unit"] == ["percent"] * 2
    assert rows["shock"] == [-5, 5]
    assert rows["step"] == [0.1, 0.1]
    assert rows["spot"] == pytest.approx([190, 210])
    assert rows["pv"] == pytest.approx([19_000, 21_000])
    assert rows["pnl"] == pytest.approx([-1000, 1000])
    assert rows["delta"] == pytest.approx([100, 100])
    assert rows["gamma"] == pytest.approx([0, 0], abs=1e-8)


def test_basis_point_shocks_use_signed_slope_and_full_curvature() -> None:
    bond = Bond.fixed("B", Money(1_000_000, "USD"), Rate(0.05), _AS_OF, date(2029, 1, 15), StubKind.NONE, "USD-OIS")

    def reprice(bp: float) -> ValuationResult:
        curve = DiscountCurve.flat("USD-OIS", _AS_OF, 0.04 + bp / 10_000, "act_365f")
        return price_instrument(bond, MarketContext().insert(curve), _AS_OF)

    rows = risk_ladder(reprice).to_dict()
    assert rows["shock"] == [-50, -25, -10, -5, 0, 5, 10, 25, 50]
    assert rows["shock_unit"] == ["bp"] * 9
    assert rows["spot"] == [None] * 9
    assert rows["step"] == [1] * 9
    lo, base, hi = (reprice(bp).price for bp in (-1, 0, 1))
    assert rows["delta"][4] == pytest.approx((hi - lo) / 2)
    assert rows["gamma"][4] == pytest.approx(hi - 2 * base + lo)
    assert rows["pnl"][0] == pytest.approx(reprice(-50).price - base)


def test_callback_visits_each_distinct_shift_once() -> None:
    seen = []

    def reprice(pct: float) -> ValuationResult:
        seen.append(pct)
        return _stock(pct)

    table = risk_ladder(reprice, spot=200, shocks=[-2, 0, 2], step=2)
    assert table.to_dict()["step"] == [2, 2, 2]
    assert sorted(seen) == [-4, -2, 0, 2, 4]


def test_callback_preserves_the_original_exception() -> None:
    missing = KeyError("missing quote on a bumped market")

    def reprice(pct: float) -> ValuationResult:
        if pct != 0:
            raise missing
        return _stock(pct)

    with pytest.raises(KeyError) as caught:
        risk_ladder(reprice, spot=200, shocks=[0])
    assert caught.value is missing


@pytest.mark.parametrize("attribute", ["id", "date", "currency"])
def test_inconsistent_callback_mark_is_rejected(attribute: str) -> None:
    currency = "CAD" if attribute == "currency" else "USD"
    identifier = "OTHER" if attribute == "id" else Equity.example().id
    as_of = date(2024, 1, 16) if attribute == "date" else _AS_OF
    equity = Equity.example().to_builder().id(identifier).currency(currency).build()
    other = price_instrument(equity, MarketContext().insert_price("AAPL-SPOT", 200, currency), as_of)
    with pytest.raises(ValueError, match="instrument_id, as_of and currency"):
        risk_ladder(lambda pct: _stock(0) if pct == 0 else other, spot=200, shocks=[0])


def test_invalid_callback_and_grid_are_rejected() -> None:
    with pytest.raises(TypeError, match="ValuationResult"):
        risk_ladder(lambda _bp: 42.0)
    with pytest.raises(TypeError):
        risk_ladder(_stock, 200)
    with pytest.raises(ValueError, match="step"):
        risk_ladder(_stock, spot=200, step=0)
    with pytest.raises(ValueError, match="distinct"):
        risk_ladder(_stock, spot=200, shocks=[1, 1])
    with pytest.raises(ValueError, match="positive stressed spots"):
        risk_ladder(_stock, spot=200, shocks=[-99.9])
