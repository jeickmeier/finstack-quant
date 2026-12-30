"""Instruments built with typed Python calls against QuantLib."""

from __future__ import annotations

import datetime
import json

import pytest

from finstack_quant.core.currency import Currency
from finstack_quant.core.dates import DayCount, VolatilityClock
from finstack_quant.core.market_data import MarketContext, SabrParameterData, VolCube
from finstack_quant.core.money import Money
from finstack_quant.valuations import ValuationResult
from finstack_quant.valuations.instruments import FxForward, Swaption, price_instrument

from .fixtures import load


def test_typed_fx_forward_matches_quantlib_npv() -> None:
    """A typed FxForward reproduces the QuantLib NPV on the fixture's market.

    The tolerance is far tighter than the fixture's own ``abs=0.01``. This test
    and the golden runner use the same Rust discounting engine, one through the
    typed builder and one through the JSON loader. The two NPVs differ only by
    float64 JSON round-trip noise, about 3.6e-11.
    """
    fixture = load("pricing/quantlib/fx_forward/eurusd_1y_forward_quantlib.json")
    spec = fixture["instrument"]["instrument"]["spec"]
    market = MarketContext.from_json(json.dumps(fixture["market"]["data"]))

    forward = (
        FxForward
        .builder()
        .spot_basis({"type": "cash"})
        .id(spec["id"])
        .base_currency(Currency(spec["base_currency"]))
        .quote_currency(Currency(spec["quote_currency"]))
        .maturity(datetime.date.fromisoformat(spec["maturity"]))
        .notional(Money(float(spec["notional"]["amount"]), Currency(spec["notional"]["currency"])))
        .contract_rate(spec["contract_rate"])
        .domestic_discount_curve_id(spec["domestic_discount_curve_id"])
        .foreign_discount_curve_id(spec["foreign_discount_curve_id"])
        .build()
    )

    result = price_instrument(forward, market, fixture["metadata"]["valuation_date"], model=fixture["model"])
    assert isinstance(result, ValuationResult)
    actual_npv = float(result.price)
    expected_npv = fixture["expected"]["npv"]
    assert actual_npv == pytest.approx(expected_npv, abs=1e-6)


def test_dated_sabr_cube_matches_quantlib_after_market_roundtrip() -> None:
    golden = load("pricing/quantlib/swaption/usd_black_1y1y_payer_swaption_quantlib.json")
    state = golden["market"]["data"]
    as_of = datetime.date.fromisoformat(golden["metadata"]["valuation_date"])
    swaption = Swaption.from_json(json.dumps(golden["instrument"]))
    metrics = ["delta", "gamma", "vega", "dv01"]
    reference = price_instrument(swaption, MarketContext.from_json(json.dumps(state)), as_of, golden["model"], metrics)

    # At beta=1 and nu=0, SABR gives the fixture's flat 20% Black volatility.
    surface = state["surfaces"].pop()
    node = SabrParameterData(0.2, 1.0, 0.0, 0.0)
    cube = VolCube(surface["id"], [0.5, 2.0], [0.5, 2.0], [node] * 4, [0.04] * 4)
    clock = VolatilityClock(as_of, DayCount.ACT_365F)
    dated = cube.with_expiry_clock(clock)
    assert cube.expiry_clock is None
    market = MarketContext.from_json(json.dumps(state)).insert(cube)
    with pytest.raises(ValueError, match="expiry_clock"):
        price_instrument(swaption, market, as_of, golden["model"], metrics)
    market.insert(dated)
    for context in [market, MarketContext.from_json(market.to_json())]:
        stored_clock = context.get_vol_cube(cube.id).expiry_clock
        assert stored_clock is not None
        assert stored_clock.to_json() == clock.to_json()
        result = price_instrument(swaption, context, as_of, golden["model"], metrics)
        for name, actual in [("npv", float(result.price)), ("vega", result["vega"]), ("dv01", result["dv01"])]:
            assert actual == pytest.approx(golden["expected"][name], abs=golden["tolerances"][name]["abs"])
        assert result["delta"] == pytest.approx(reference["delta"], rel=1e-12)
        assert result["gamma"] == pytest.approx(reference["gamma"], rel=1e-12)
