"""Model prices against closed forms, through the Python API.

The Rust suite reads the same file and also covers the cases with no binding.
"""

from __future__ import annotations

import datetime as dt
from typing import Any

import pytest

from finstack_quant.core.market_data import DiscountCurve
from finstack_quant.models import OptionContractParams, vg_cos_price
from finstack_quant.models.rates.hull_white import HullWhiteParams, hw1f_cap_floor_price

from .fixtures import load


def _cases(model: str) -> list[dict[str, Any]]:
    return [case for case in load("models/model_prices.json")["cases"] if case["model"] == model]


def test_hull_white_cap_and_floor_strips() -> None:
    """A 20-year quarterly strip under scheduled volatility."""
    [case] = _cases("hull_white_cap_floor")
    curve = DiscountCurve(
        "USD-OIS",
        dt.date(2025, 1, 1),
        [tuple(knot) for knot in case["discount_knots"]],
        interp="log_linear",
        extrapolation="extend",
        day_count="act_365f",
    )
    params = HullWhiteParams.piecewise(case["kappa"], case["vol_times"], case["vols"])
    step = case["accrual"]
    # Fixing, start, end and payment times, and the accrual.
    periods = [(i * step, i * step, (i + 1) * step, (i + 1) * step, step) for i in range(1, case["periods"] + 1)]
    for name in ("cap", "floor"):
        price = hw1f_cap_floor_price(params, periods, case["strike"], name == "cap", curve, curve)
        assert price == pytest.approx(case[name], abs=case["tolerance"], rel=0)


def test_variance_gamma_at_small_nu() -> None:
    """A clock that is almost deterministic, with and without skew."""
    cases = _cases("variance_gamma")
    assert len(cases) == 2
    config = {"initial_terms": 64, "initial_l": 10.0, "price_abs_tol": 1e-8}
    for case in cases:
        contract = OptionContractParams(
            spot=case["spot"],
            strike=case["strike"],
            rate=case["rate"],
            dividend_yield=case["dividend_yield"],
            time_to_expiry=case["expiry"],
            option_type="call",
        )
        price = vg_cos_price(contract, case["vol"], case["theta"], case["nu"], config)
        assert price == pytest.approx(case["expected"], abs=case["tolerance"], rel=0)
