"""Checked host APIs must reject corrupt quotes before deterministic limits."""

import math

import pytest

from finstack_quant.models import (
    bachelier_greeks,
    bachelier_price,
    black76_greeks,
    black76_price,
    black_shifted_greeks,
    black_shifted_price,
)

# Rust `closed_form::forward` names the model and the rejected argument.
NEGATIVE_INPUT = (
    r"Invalid (?:Black-76|Bachelier|shifted Black|Shifted Black)[\w -]* "
    r"(?:vol|normal_vol|expiry): must be finite and non-negative"
)


@pytest.mark.parametrize("invalid", [math.nan, math.inf, -math.inf])
@pytest.mark.parametrize("expiry", [0.0, 1.0])
def test_invalid_quotes_raise_before_intrinsic(invalid: float, expiry: float) -> None:
    with pytest.raises(ValueError, match="forward: must be finite"):
        black76_price(invalid, 100.0, 0.2, expiry, True)
    with pytest.raises(ValueError, match="forward: must be finite"):
        black76_greeks(invalid, 100.0, 0.2, expiry, True)
    with pytest.raises(ValueError, match="forward: must be finite"):
        bachelier_price(invalid, 100.0, 0.2, expiry, True)
    with pytest.raises(ValueError, match="forward: must be finite"):
        bachelier_greeks(invalid, 100.0, 0.2, expiry, True)
    with pytest.raises(ValueError, match="shift: must be finite"):
        black_shifted_price(-0.01, -0.01, 0.2, expiry, invalid, True)
    with pytest.raises(ValueError, match="shift: must be finite"):
        black_shifted_greeks(-0.01, -0.01, 0.2, expiry, invalid, True)


def test_shifted_deterministic_payoff_preserves_original_moneyness() -> None:
    forward = math.nextafter(0.01, 1.0)
    assert black_shifted_price(forward, 0.01, 0.0, 1.0, 0.03, True) == 1.734723475976807e-18
    assert black_shifted_greeks(forward, 0.01, 0.0, 1.0, 0.03, True) is None


@pytest.mark.parametrize(("vol", "expiry"), [(-0.2, 1.0), (0.2, -1.0)])
def test_negative_volatility_or_expiry_raises(vol: float, expiry: float) -> None:
    with pytest.raises(ValueError, match=NEGATIVE_INPUT):
        black76_price(100.0, 100.0, vol, expiry, True)
    with pytest.raises(ValueError, match=NEGATIVE_INPUT):
        black76_greeks(100.0, 100.0, vol, expiry, True)
    with pytest.raises(ValueError, match=NEGATIVE_INPUT):
        bachelier_price(100.0, 100.0, vol, expiry, True)
    with pytest.raises(ValueError, match=NEGATIVE_INPUT):
        bachelier_greeks(100.0, 100.0, vol, expiry, True)
    with pytest.raises(ValueError, match=NEGATIVE_INPUT):
        black_shifted_price(-0.01, -0.01, vol, expiry, 0.02, True)
    with pytest.raises(ValueError, match=NEGATIVE_INPUT):
        black_shifted_greeks(-0.01, -0.01, vol, expiry, 0.02, True)


def test_valid_deterministic_limits_and_negative_normal_rates() -> None:
    assert black76_price(110.0, 100.0, 0.0, 1.0, True) == pytest.approx(10.0)
    assert bachelier_price(-0.01, -0.02, 0.0, 1.0, True) == pytest.approx(0.01)
    assert black_shifted_price(-0.01, -0.02, 0.0, 1.0, 0.03, True) == pytest.approx(0.01)
    assert bachelier_price(-0.01, -0.01, 0.005, 1.0, True) > 0.0


def test_atm_zero_vol_exposes_no_greek_bundle_but_prices_the_bump() -> None:
    assert bachelier_greeks(0.03, 0.03, 0.0, 1.0, True) is None
    assert black76_greeks(100.0, 100.0, 0.2, 0.0, True) is None
    bumped = bachelier_price(0.03, 0.03, 0.0001, 1.0, True)
    assert bumped == pytest.approx(0.00003989422804014327, abs=1e-16)  # ATM Bachelier, per unit
