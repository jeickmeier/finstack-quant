"""Smoke tests for ``FxDeltaVolSurface`` and ``MarketContext`` integration."""

from __future__ import annotations

import datetime as dt
import json
import math

import pytest

from finstack_quant.core.currency import Currency
from finstack_quant.core.dates import DayCount, DayCountContext, VolatilityClock
from finstack_quant.core.market_data import FxDeltaVolSurface, MarketContext, VolSurface
from finstack_quant.models.volatility import (
    delta_to_strike,
    get_fx_delta_pillar_vols,
    get_fx_delta_vol,
    materialize_fx_delta_surface,
    strike_to_delta,
)


def _example_surface(*, with_10d: bool = False) -> FxDeltaVolSurface:
    expiries = [0.25, 0.5, 1.0]
    atm = [0.08, 0.085, 0.09]
    rr_25d = [0.01, 0.012, 0.015]
    bf_25d = [0.005, 0.006, 0.007]
    if with_10d:
        return FxDeltaVolSurface(
            "EURUSD-DELTA-VOL",
            "EUR/USD",
            expiries,
            atm,
            rr_25d,
            bf_25d,
            rr_10d=[0.018, 0.020, 0.024],
            bf_10d=[0.010, 0.011, 0.013],
        )
    return FxDeltaVolSurface(
        "EURUSD-DELTA-VOL",
        "EUR/USD",
        expiries,
        atm,
        rr_25d,
        bf_25d,
    )


@pytest.mark.parametrize("field", ["delta_convention", "atm_convention", "butterfly_convention"])
def test_constructor_rejects_removed_convention_keywords(field: str) -> None:
    with pytest.raises(TypeError, match=field):
        FxDeltaVolSurface("FX", "EUR/USD", [1.0], [0.10], [0.01], [0.002], **{field: "x"})  # type: ignore[arg-type]


def test_construction_and_accessors() -> None:
    surface = _example_surface()
    assert surface.id == "EURUSD-DELTA-VOL"
    assert surface.pair == "EUR/USD"
    assert surface.quote_type == "black_lognormal"
    assert surface.expiry_clock is None
    assert surface.expiries == [0.25, 0.5, 1.0]
    assert len(surface.expiries) == 3
    pillars = get_fx_delta_pillar_vols(surface, 0)
    assert len(pillars) == 3
    atm, put_25, call_25 = pillars["atm"], pillars["put_25d"], pillars["call_25d"]
    assert math.isclose(atm, 0.08, abs_tol=1e-12)
    # 25D wings recovered from ATM + RR + BF — values should bracket ATM
    assert put_25 != call_25
    assert min(put_25, call_25) <= atm <= max(put_25, call_25)

    pair_surface = FxDeltaVolSurface(
        "EURUSD-TUPLE",
        (Currency("EUR"), "USD"),
        [1.0],
        [0.09],
        [0.01],
        [0.002],
        expiry_clock=VolatilityClock(dt.date(2025, 1, 15), DayCount.ACT_365F, DayCountContext()),
    )
    assert pair_surface.pair == "EUR/USD"
    assert pair_surface.expiry_clock is not None
    assert pair_surface.expiry_clock.reference_date == dt.date(2025, 1, 15)


def test_pillar_vols_out_of_range_raises_value_error() -> None:
    surface = _example_surface()
    with pytest.raises(ValueError, match="out of range for the FX delta surface"):
        get_fx_delta_pillar_vols(surface, 99)


def test_rr_bf_10d_consistency_required() -> None:
    # Supplying only one of rr_10d / bf_10d must error (the Rust wrapper guards).
    with pytest.raises(ValueError, match="rr_10d and bf_10d"):
        FxDeltaVolSurface(
            "BAD",
            "EUR/USD",
            [0.25, 0.5],
            [0.08, 0.085],
            [0.01, 0.012],
            [0.005, 0.006],
            rr_10d=[0.018, 0.020],
        )


def test_rejects_unknown_kwarg() -> None:
    with pytest.raises(TypeError, match="unexpected keyword argument"):
        FxDeltaVolSurface(
            "BAD",
            "EUR/USD",
            [0.25],
            [0.08],
            [0.01],
            [0.005],
            unknown_option=123,  # type: ignore[call-arg]
        )


def test_implied_vol_lookup_recovers_atm_at_atm_strike() -> None:
    # At expiry=1.0 and a strike that maps to the ATM DNS, the lookup should
    # return the ATM vol exactly (up to interpolation rounding).
    surface = _example_surface()
    forward = 1.20
    atm_vol = 0.09  # pillar at expiry 1.0
    # QuantLib BlackDeltaCalculator, delta-neutral straddle at 9%.
    k_atm = 1.204869854799488
    vol = get_fx_delta_vol(surface, 1.0, k_atm, forward, "flat", 1e-3)["sigma"]
    assert math.isclose(vol, atm_vol, abs_tol=1e-9)


def test_to_vol_surface_conversion_roundtrip() -> None:
    surface = _example_surface()
    # 5% domestic and 3% foreign continuous rates at 3, 6 and 12 months.
    delivery_forwards = [1.206015025031281, 1.2120602005010015, 1.2242416080321068]
    strike_surface = materialize_fx_delta_surface(surface, delivery_forwards, "total_variance", "FX-STRIKES", 1e-3)
    assert isinstance(strike_surface, VolSurface)
    assert strike_surface.interpolation_mode == "total_variance"
    assert strike_surface.id == "FX-STRIKES"
    state = json.loads(strike_surface.to_json())
    assert state["construction"]["delivery_forwards"] == delivery_forwards
    assert state["construction"]["surface"]["id"] == "EURUSD-DELTA-VOL"
    # The strike-axis surface must expose at least the same expiry count.
    assert len(strike_surface.expiries) >= len(surface.expiries)


def test_static_delta_strike_roundtrip() -> None:
    forward = 1.20
    vol = 0.08
    expiry = 1.0
    # NormalDist inverse CDF, forward delta and unsigned puts at the host boundary.
    strike = delta_to_strike(True, 0.50, forward, vol, expiry, 1e-3)
    assert strike == pytest.approx(1.2038461505588463, abs=1e-12)
    delta = strike_to_delta(True, 1.2038461505588463, forward, vol, expiry)
    assert math.isclose(delta, 0.50, abs_tol=1e-9)

    put_strike = delta_to_strike(False, 0.25, forward, vol, expiry, 1e-3)
    assert put_strike == pytest.approx(1.140609053021432, abs=1e-12)
    put_delta = strike_to_delta(False, 1.140609053021432, forward, vol, expiry)
    assert put_strike < forward
    assert math.isclose(put_delta, 0.25, abs_tol=1e-9)


def test_market_context_insert_and_get() -> None:
    surface = _example_surface()
    ctx = MarketContext().insert(surface)
    retrieved = ctx.get_fx_delta_vol_surface("EURUSD-DELTA-VOL")
    assert retrieved.id == "EURUSD-DELTA-VOL"
    assert retrieved.expiries == surface.expiries


def test_with_10d_wings_smoke() -> None:
    surface = _example_surface(with_10d=True)
    assert len(surface.expiries) == 3
    pillars = get_fx_delta_pillar_vols(surface, 0)
    assert len(pillars) == 5
    # 10D wings produce a 5-point smile in implied_vol; a sanity probe.
    vol = get_fx_delta_vol(surface, 0.5, 1.30, forward=1.20, boundary="flat", delta_rel_tol=1e-3)["sigma"]
    assert vol > 0.0


@pytest.mark.parametrize("field", ["rr_10d", "bf_10d"])
def test_json_rejects_unpaired_wings(field: str) -> None:
    payload = json.loads(_example_surface(with_10d=True).to_json())
    del payload[field]
    with pytest.raises(ValueError, match="must both be provided"):
        FxDeltaVolSurface.from_json(json.dumps(payload))


def test_direct_quote_retains_input_and_effective_strikes() -> None:
    # Independent Decimal/NormalDist 25-delta put for the delivery forward.
    surface = FxDeltaVolSurface("EURUSD", "EUR/USD", [1.0], [0.12], [0.02], [0.005])
    quote = get_fx_delta_vol(surface, 1.0, 0.50, 1.2185567010309278, "flat", 1e-3)
    assert quote["source_id"] == "EURUSD"
    assert quote["expiry_clock"] is None
    assert quote["pair"] == {"base": "EUR", "quote": "USD"}
    assert quote["quote_type"] == "black_lognormal"
    assert quote["forward"] == 1.2185567010309278
    assert quote["requested_strike"] == 0.50
    assert abs(quote["effective_strike"] - 1.1350915462799133) < 1e-12
    assert abs(quote["sigma"] - 0.115) < 1e-14
    with pytest.raises(ValueError, match="out of bounds"):
        get_fx_delta_vol(surface, 1.0, 0.5, 1.2185567010309278, "strict", 1e-3)
    with pytest.raises(ValueError, match="relative tolerance"):
        delta_to_strike(True, 0.25, 1.1, 0.12, 1.0, 0.0)
    with pytest.raises(RuntimeError, match="delta relative error"):
        delta_to_strike(True, 0.25, 1.0, 1e-17, 1.0, 1e-3)
