"""Theta for seasoned FX barrier and touch options holds spot fixed.

The roll observes the as-of spot, so the barrier state over the roll is the
one that spot implies. Rust owns the convention; the same cases run in
``finstack-quant-wasm/tests/facade/theta_observed_state.test.mjs``.
"""

from __future__ import annotations

import copy
import json
from pathlib import Path
from typing import Any

import pytest

from finstack_quant.core.market_data import MarketContext
from finstack_quant.valuations.instruments import price_instrument

INPUTS = Path(__file__).resolve().parents[2] / "finstack-quant/valuations/tests/fixtures/fx_barrier_inputs.json"
AS_OF = "2026-04-30"
ROLLED = "2026-05-01"


def _inputs() -> tuple[dict[str, Any], MarketContext]:
    inputs = json.loads(INPUTS.read_text())
    return inputs["instrument"], MarketContext.from_json(json.dumps(inputs["market"]))


def _with_spec(envelope: dict[str, Any], **fields: Any) -> dict[str, Any]:
    copied = copy.deepcopy(envelope)
    copied["instrument"]["spec"].update(fields)
    return copied


def _touch(**fields: Any) -> dict[str, Any]:
    spec = {
        "attributes": {},
        "barrier": 1.25,
        "barrier_direction": "up",
        "base_currency": "EUR",
        "day_count": "act_365f",
        "domestic_discount_curve_id": "USD-OIS",
        "expiry": "2026-07-30",
        "foreign_discount_curve_id": "EUR-OIS",
        "id": "FXTOUCH-EURUSD-UP-THETA",
        "monitoring_start_date": AS_OF,
        "payment_date": "2026-07-30",
        "payout_amount": {"amount": "1000000", "currency": "USD"},
        "payout_timing": "at_expiry",
        "position": "long",
        "quote_currency": "USD",
        "spot_basis": {"type": "cash"},
        "touch_type": "one_touch",
        "vol_surface_id": "EURUSD-BARRIER-VOL-QL",
        "instrument_pricing_overrides": {"model_config": {"vol_surface_extrapolation": "clamp"}},
    }
    spec.update(fields)
    return {"schema": "finstack_quant.instrument/1", "instrument": {"type": "fx_touch_option", "spec": spec}}


def _theta(instrument: dict[str, Any], market: MarketContext) -> float:
    return price_instrument(instrument, market, AS_OF, metrics=["theta"])["theta"]


# Offline 91 to 90 ACT/365F days at 10% volatility, USD 4% and EUR 2.5%.
# QuantLib 1.43 AnalyticBarrierEngine and the lognormal first-passage
# probability for the one-touch. USD tolerance covers subtraction roundoff.
@pytest.mark.parametrize(
    ("case", "expected"),
    [("fx_barrier_option", -69.94057621322281), ("fx_touch_option", -469.97376472822)],
)
def test_theta_observes_the_held_spot(case: str, expected: float) -> None:
    """A live observation and an explicit unbreached state give the same carry."""
    barrier, market = _inputs()
    envelope = barrier if case == "fx_barrier_option" else _touch()
    observed = _with_spec(
        envelope,
        barrier_observation={
            "status": "not_breached",
            "as_of": AS_OF,
            "benchmark": "WMR-4PM",
            "cut": "continuous",
        },
    )
    assert _theta(envelope, market) == pytest.approx(expected, abs=1e-9, rel=0)
    assert _theta(observed, market) == pytest.approx(expected, abs=1e-9, rel=0)


@pytest.mark.parametrize(
    "envelope",
    ["fx_barrier_option", "fx_touch_option"],
)
def test_seasoned_pricing_still_requires_observed_state(envelope: str) -> None:
    """Only theta rolls the observed state; ordinary seasoned pricing still raises ValueError."""
    barrier, market = _inputs()
    instrument = barrier if envelope == "fx_barrier_option" else _touch()
    with pytest.raises(ValueError, match="barrier_observation"):
        price_instrument(instrument, market, ROLLED)


def test_fx_barrier_theta_is_negative() -> None:
    """A long up-and-out call far from its barrier decays."""
    barrier, market = _inputs()
    assert _theta(barrier, market) < 0.0
