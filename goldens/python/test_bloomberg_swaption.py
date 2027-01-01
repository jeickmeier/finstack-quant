"""Check SWPM ticket inputs, forward rates and underlying cashflows with Finstack valuations."""

from __future__ import annotations

import json
from typing import TYPE_CHECKING, Literal

import pytest

from finstack_quant.calibration import calibrate
from finstack_quant.valuations.instruments import InterestRateSwap, Swaption, instrument_cashflows, price_instrument

from .fixtures import load

if TYPE_CHECKING:
    from finstack_quant.core.market_data import MarketContext
    from finstack_quant.valuations.instruments import InterestRateSwapBuilder

MAY = "1y_into_5y_receiver_atm_20260502"
RECEIVER = "1y_into_5y_receiver_atm_20261216"
LATE_RECEIVER = "1y_into_5y_receiver_20261216_2144"
PAYER = "1y_into_5y_payer_atm_20261216"
OTM = "1y_into_5y_payer_5pct_20261216"
TWO_YEAR = "2y_into_5y_receiver_atm_20261216"


def _fixture(name: str) -> dict:
    return load(f"pricing/bloomberg/swaption/usd_swaption_{name}.json")


def _load(name: str) -> tuple[Swaption, MarketContext, str]:
    fixture = _fixture(name)
    ticket = Swaption.from_json(json.dumps(fixture["instrument"]))
    market = calibrate(fixture["market"]["envelope"]).market
    return ticket, market, fixture["metadata"]["valuation_date"]


@pytest.mark.parametrize(
    ("name", "option_type", "expiry", "start", "end", "strike", "normal_vol", "atm"),
    [
        (MAY, "put", "2027-05-03", "2027-05-05", "2032-05-05", 0.03766225, 0.008880, 0.03766225),
        (RECEIVER, "put", "2027-12-16", "2027-12-20", "2032-12-20", 0.04410123, 0.010273, 0.04410123),
        (LATE_RECEIVER, "put", "2027-12-16", "2027-12-20", "2032-12-20", 0.04410123, 0.010277, 0.04419721),
        (PAYER, "call", "2027-12-16", "2027-12-20", "2032-12-20", 0.04410123, 0.010273, 0.04410123),
        (OTM, "call", "2027-12-16", "2027-12-20", "2032-12-20", 0.05, 0.010397, 0.04410123),
        (TWO_YEAR, "put", "2028-12-18", "2028-12-20", "2033-12-20", 0.04411965, 0.009894, 0.04411965),
    ],
)
def test_swpm_terms_and_forward_rate(
    name: str, option_type: str, expiry: str, start: str, end: str, strike: float, normal_vol: float, atm: float
) -> None:
    """Compare ticket terms, strike-specific normal quotes and ATM rates in decimal units."""
    ticket, market, today = _load(name)
    assert ticket.option_type == option_type
    assert ticket.notional.amount == 10_000_000
    assert str(ticket.notional.currency) == "USD"
    assert ticket.settlement == "cash"
    assert ticket.expiry.isoformat() == expiry
    assert ticket.get_underlying_start_date().isoformat() == start
    assert ticket.get_underlying_maturity().isoformat() == end
    assert ticket.get_strike() == strike
    surface = market.get_surface(ticket.vol_surface_id)
    assert surface.quote_type == ticket.vol_model == "normal"
    assert surface.secondary_axis == "strike"
    (quotes,) = surface.vols
    assert quotes[surface.secondary_values.index(strike)] == normal_vol
    assert ticket.forward_swap_rate(market, today) == pytest.approx(atm, abs=1e-7)


def test_swpm_market_snapshots() -> None:
    """Only the earlier December tickets share the same Curve 490 quotes."""
    receiver, payer, higher = map(_fixture, (RECEIVER, PAYER, OTM))
    assert receiver["market"] == payer["market"] == higher["market"]
    one_year = payer["market"]["envelope"]
    two_year = _fixture(TWO_YEAR)["market"]["envelope"]
    assert one_year["market_data"] == two_year["market_data"]
    assert one_year["plan"] == two_year["plan"]
    assert one_year["market_data"] != _fixture(LATE_RECEIVER)["market"]["envelope"]["market_data"]


def _underlying_builder(ticket: Swaption, side: Literal["pay", "receive"]) -> InterestRateSwapBuilder:
    return (
        InterestRateSwap
        .builder()
        .id("SWPM-UNDERLYING")
        .notional(ticket.notional)
        .side(side)
        .fixed_leg(ticket.underlying_fixed_leg)
        .float_leg(ticket.underlying_float_leg)
        .adjust_fixed_accrual_dates(True)
        .adjust_float_accrual_dates(True)
    )


def test_swpm_receiver_underlying_dv01() -> None:
    """Use the 21:44 Curve 490 snapshot and the Risk screen's 10 bp quote shift."""
    ticket, market, today = _load(LATE_RECEIVER)
    swap = (
        _underlying_builder(ticket, "receive")
        .metric_pricing_overrides({"bump_config": {"rate_bump_bp": 10.0, "use_rate_quote_replay": True}})
        .build()
    )
    result = price_instrument(swap, market, today, model="discounting", metrics=["dv01"])
    # The engine reports USD per bp up. SWPM displays USD per bp down.
    assert result.metrics["dv01"] == pytest.approx(-4245.99, abs=0.005)


def test_swpm_five_percent_underlying_cashflows() -> None:
    """Compare the pay-fixed swap to SWPM's underlying NPV and annual coupons."""
    ticket, market, today = _load(OTM)
    assert ticket.cash_settlement_method == "collateralized_cash_price"
    swap = _underlying_builder(ticket, "pay").build()
    result = price_instrument(swap, market, today, model="discounting", metrics=["par_rate"])
    assert result.price == pytest.approx(-250938.59, abs=2)
    assert result.metrics["par_rate"] == pytest.approx(0.04410123, abs=1e-7)

    # Coupons exclude offsetting principal. Each floating coupon depends on two
    # curve endpoints. A half-tick in a displayed par quote (0.000005%) is
    # about $3 over six years on $10 million, allowing $6 for both endpoints.
    rows = [
        ("2028-12-22", -508333.33, 457993.78, 0.912493),
        ("2029-12-24", -506944.44, 441141.05, 0.873736),
        ("2030-12-24", -506944.44, 439901.06, 0.836917),
        ("2031-12-24", -509722.22, 447941.72, 0.801223),
        ("2032-12-22", -505555.56, 450902.81, 0.766651),
    ]
    flows = instrument_cashflows(swap, market, today, "discounting").flows
    for pay, receive, (day, fixed, floating, discount) in zip(flows[::2], flows[1::2], rows, strict=True):
        assert (pay["kind"], receive["kind"]) == ("fixed", "floating")
        assert pay["date"] == receive["date"] == day
        assert pay["amount"] == pytest.approx(fixed, abs=0.005)
        assert receive["amount"] == pytest.approx(floating, abs=6)
        assert pay["discount_factor"] == pytest.approx(discount, abs=1e-6)
        assert receive["discount_factor"] == pytest.approx(discount, abs=1e-6)
