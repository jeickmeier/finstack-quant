"""Variance swap golden builder backed by the QuantLib C++ library.

QuantLib's Python package has no variance swap; ``cpp/variance_reference.cpp``
prices one with the C++ ``ReplicatingVarianceSwapEngine``, the Demeterfi-
Derman-Kamal-Zou strip of out-of-the-money options. Finstack replicates the
same fair variance with a trapezoidal Carr-Madan integral over the vol
surface's strike nodes (``carr_madan_forward_variance``).

Both read the surface only at their strike nodes, so the fixture's smile is a
function of log-moneyness sampled on a grid, and the reference runs the strip
on a grid sixteen times finer than the fixture's surface (strike step
0.0625 against 1.0), where it has converged. The smile is bounded (14% to
30%) and the grid spans 10 to 600 on a forward of 104, 7 to 10 standard
deviations, so neither library's treatment of the wings beyond the grid
(QuantLib truncates, Finstack extends the edge vol flat) contributes. The
dividend yield is zero: QuantLib's strip takes the forward as spot over the
discount factor.

The tolerance follows the rule of ``pde.py``: twice the change in Finstack's
own fair variance when its strike step halves, recorded in ``REFINEMENT``
from the two Finstack values alone.
"""

from __future__ import annotations

from collections.abc import Callable
import math
from typing import Any

import QuantLib as ql  # type: ignore[import-not-found]  # noqa: N813

from . import cpp_reference
from .common import SCHEMA, VALUATION_DATE, flat_discount_curve, market_snapshot, metadata

CAPTURED_ON = "2026-12-05"
FX_CAPTURED_ON = "2026-12-18"
MATURITY = "2027-04-30"
SPOT = 100.0
RATE = 0.04
LOW_STRIKE = 10.0
HIGH_STRIKE = 600.0
FIXTURE_STEP = 1.0
REFERENCE_STEP = 0.0625

# (fair variance with strike step 1.0, fair variance with strike step 0.5), from Finstack.
REFINEMENT: tuple[float, float] = (0.0507319083556158, 0.05072033378495271)

FX_SPOT = 1.10
FX_DOMESTIC_RATE = 0.04
FX_STRIKE_VARIANCE = 0.0144
FX_NOTIONAL = 1_000_000.0
FX_LOW_STRIKE = 0.40
FX_HIGH_STRIKE = 3.00
FX_FIXTURE_STEP = 0.01
FX_REFERENCE_STEP = 0.000625
# (expected variance with strike step 0.01, expected variance with strike step 0.005), from Finstack.
FX_REFINEMENT: tuple[float, float] = (0.016384735252, 0.016375035369)


def smile(strike: float) -> float:
    """Bounded skewed smile in log-moneyness against the one-year forward."""
    forward = SPOT * math.exp(RATE * 1.0)
    x = math.tanh(math.log(strike / forward) / 0.25)
    return 0.20 - 0.06 * x + 0.04 * x * x


def strikes(step: float) -> list[float]:
    """Strike grid from LOW_STRIKE to HIGH_STRIKE with spacing ``step``."""
    count = round((HIGH_STRIKE - LOW_STRIKE) / step)
    return [LOW_STRIKE + i * step for i in range(count + 1)]


def surface(step: float) -> dict[str, Any]:
    """Finstack vol surface holding the smile at every expiry on the given strike grid."""
    grid = strikes(step)
    expiries = [0.5, 1.0, 2.0]
    return {
        "id": "SPX-VOL-SMILE",
        "expiries": expiries,
        "secondary_values": grid,
        "secondary_axis": "strike",
        "quote_type": "black_lognormal",
        "interpolation_mode": "vol",
        "vols_row_major": [smile(k) for _ in expiries for k in grid],
        "expiry_clock": {"reference_date": VALUATION_DATE, "day_count": "act_365f", "context": {}},
    }


def build_variance_swap() -> dict[str, Any]:
    """Build a one-year spot-starting variance swap on a skewed smile."""
    pairs = "\n".join(f"{k!r} {smile(k)!r}" for k in strikes(REFERENCE_STEP))
    reference = cpp_reference.run("variance_reference", [VALUATION_DATE, MATURITY, SPOT, RATE, 0.0], pairs)
    production, doubled = REFINEMENT
    meta = metadata(
        name="spx_variance_swap_1y_skew_quantlib",
        domain="equity.variance_swap",
        description="One-year spot-starting variance swap replicated from a bounded skewed smile.",
        product="variance_swap",
        source_detail=(
            f"QuantLib C++ {reference['quantlib_version']} ReplicatingVarianceSwapEngine on strikes "
            f"{LOW_STRIKE}..{HIGH_STRIKE} step {REFERENCE_STEP}, flat {RATE:.0%} continuous Act/365F rate, no "
            f"dividends, forward {reference['forward']!r}. Finstack refinement: {production!r} at strike step "
            f"{FIXTURE_STEP}, {doubled!r} at step {FIXTURE_STEP / 2}. Built by "
            "scripts/golden/quantlib/cpp/variance_reference.cpp."
        ),
    )
    meta["captured_on"] = meta["last_reviewed_on"] = CAPTURED_ON
    return {
        "schema": SCHEMA,
        "metadata": meta,
        "kind": "pricing",
        "model": "discounting",
        "market": market_snapshot(
            [flat_discount_curve("USD-OIS", RATE)],
            prices={"SPX-SPOT": {"price": {"amount": str(SPOT), "currency": "USD"}}},
            surfaces=[surface(FIXTURE_STEP)],
        ),
        "instrument": {
            "schema": "finstack_quant.instrument/1",
            "instrument": {
                "type": "variance_swap",
                "spec": {
                    "id": "SPX-VARIANCE-SWAP-1Y-SKEW-QUANTLIB",
                    "underlying_ticker": "SPX",
                    "notional": {"amount": "1000000", "currency": "USD"},
                    "strike_variance": 0.04,
                    "start_date": VALUATION_DATE,
                    "maturity": MATURITY,
                    "observation_frequency": {"count": 1, "unit": "days"},
                    "observation_calendar_id": "usny",
                    "observation_business_day_convention": "following",
                    "observation_end_of_month": False,
                    "realized_var_method": "close_to_close",
                    "trading_days_per_year": 252.0,
                    "side": "receive",
                    "day_count": "act_365f",
                    "discount_curve_id": "USD-OIS",
                    "spot_id": "SPX-SPOT",
                    "vol_surface_id": "SPX-VOL-SMILE",
                    "div_yield_id": None,
                    "close_series_id": None,
                    "open_series_id": None,
                    "high_series_id": None,
                    "low_series_id": None,
                    "settlement_date": None,
                    "attributes": {"tags": ["golden", "quantlib"], "meta": {}},
                },
            },
        },
        "expected": {"variance_expected": reference["fair_variance"]},
        "tolerances": {
            "variance_expected": {
                "abs": 2.0 * abs(production - doubled),
                "tolerance_reason": (
                    "Twice the change in Finstack's own fair variance when its strike step halves; the "
                    "trapezoidal rule's error at the fixture step is about 4/3 of that change."
                ),
            }
        },
    }


def _fx_smile(strike: float) -> float:
    """Bounded skewed FX smile in log-moneyness against the one-year forward."""
    forward = FX_SPOT * math.exp(FX_DOMESTIC_RATE * 1.0)
    x = math.tanh(math.log(strike / forward) / 0.15)
    return 0.12 - 0.025 * x + 0.015 * x * x


def _fx_strikes(step: float) -> list[float]:
    """FX strike grid from FX_LOW_STRIKE to FX_HIGH_STRIKE with spacing ``step``."""
    count = round((FX_HIGH_STRIKE - FX_LOW_STRIKE) / step)
    return [FX_LOW_STRIKE + i * step for i in range(count + 1)]


def _fx_surface(step: float) -> dict[str, Any]:
    """Finstack FX vol surface holding the smile at every expiry on the given strike grid."""
    grid = _fx_strikes(step)
    expiries = [0.5, 1.0, 2.0]
    return {
        "id": "EURUSD-VOL-SMILE",
        "expiries": expiries,
        "secondary_values": grid,
        "secondary_axis": "strike",
        "quote_type": "black_lognormal",
        "interpolation_mode": "vol",
        "vols_row_major": [_fx_smile(k) for _ in expiries for k in grid],
        "expiry_clock": {"reference_date": VALUATION_DATE, "day_count": "act_365f", "context": {}},
    }


def build_fx_variance_swap() -> dict[str, Any]:
    """Build a one-year spot-starting EUR/USD variance swap on a skewed smile.

    QuantLib's ``ReplicatingVarianceSwapEngine`` ignores ``dividendYield``, so
    ``foreign_rate`` is set to zero; Garman-Kohlhagen with zero foreign rate
    matches ``BlackScholesMertonProcess(spot, q=0, r=domestic_rate)``. Setting
    ``trading_days_per_year`` to the exact weekday return count ``N`` removes
    the ``252 / N`` convention factor, leaving only the trapezoidal strike-grid
    error and the discrete daily mean-squared drift sum ``(r_d - 0.5*v)^2 / N``.
    """
    calendar = ql.WeekendsOnly()
    start = ql.Date(30, 4, 2026)
    end = ql.Date(30, 4, 2027)
    schedule = ql.MakeSchedule(
        effectiveDate=start,
        terminationDate=end,
        tenor=ql.Period(1, ql.Days),
        calendar=calendar,
        convention=ql.Following,
        endOfMonth=False,
    )
    return_count = len(schedule) - 1
    df_dom = math.exp(-FX_DOMESTIC_RATE * ql.Actual365Fixed().yearFraction(start, end))

    pairs = "\n".join(f"{k!r} {_fx_smile(k)!r}" for k in _fx_strikes(FX_REFERENCE_STEP))
    reference = cpp_reference.run(
        "variance_reference",
        [VALUATION_DATE, MATURITY, FX_SPOT, FX_DOMESTIC_RATE, 0.0, FX_REFERENCE_STEP],
        pairs,
    )
    fair_var = reference["fair_variance"]
    expected_npv = df_dom * FX_NOTIONAL * (fair_var - FX_STRIKE_VARIANCE)

    production, doubled = FX_REFINEMENT
    grid_tol = 2.0 * abs(production - doubled)
    discrete_drift_tol = 2.0 * ((FX_DOMESTIC_RATE - 0.5 * fair_var) ** 2) / return_count
    var_tol = grid_tol + discrete_drift_tol
    npv_tol = df_dom * FX_NOTIONAL * var_tol

    meta = metadata(
        name="eurusd_variance_swap_1y_skew_quantlib",
        domain="fx.fx_variance_swap",
        description="One-year spot-starting EUR/USD variance swap replicated from a bounded skewed smile.",
        product="fx_variance_swap",
        source_detail=(
            f"QuantLib C++ {reference['quantlib_version']} ReplicatingVarianceSwapEngine on strikes "
            f"{FX_LOW_STRIKE}..{FX_HIGH_STRIKE} step {FX_REFERENCE_STEP} (dk={FX_REFERENCE_STEP}), flat "
            f"{FX_DOMESTIC_RATE:.0%} continuous Act/365F domestic rate, 0% foreign rate, forward "
            f"{reference['forward']!r}. trading_days_per_year={return_count} matches the weekday return "
            f"count so (trading_days_per_year / N) * T = 1. Finstack refinement: {production!r} at strike "
            f"step {FX_FIXTURE_STEP}, {doubled!r} at step {FX_FIXTURE_STEP / 2}. Built by "
            "scripts/golden/quantlib/cpp/variance_reference.cpp."
        ),
    )
    meta["captured_on"] = meta["last_reviewed_on"] = FX_CAPTURED_ON
    return {
        "schema": SCHEMA,
        "metadata": meta,
        "kind": "pricing",
        "model": "discounting",
        "market": market_snapshot(
            [
                flat_discount_curve("USD-OIS", FX_DOMESTIC_RATE),
                flat_discount_curve("EUR-OIS", 0.0),
            ],
            fx={
                "config": {"pivot_currency": "USD", "cache_capacity": 256},
                "quotes": [["EUR", "USD", FX_SPOT]],
                "pinned_quotes": [],
                "provider_quotes": [],
                "provider_pinned_quotes": [],
            },
            surfaces=[_fx_surface(FX_FIXTURE_STEP)],
        ),
        "instrument": {
            "schema": "finstack_quant.instrument/1",
            "instrument": {
                "type": "fx_variance_swap",
                "spec": {
                    "id": "EURUSD-VARIANCE-SWAP-1Y-SKEW-QUANTLIB",
                    "base_currency": "EUR",
                    "quote_currency": "USD",
                    "spot_id": None,
                    "notional": {"amount": str(int(FX_NOTIONAL)), "currency": "USD"},
                    "strike_variance": FX_STRIKE_VARIANCE,
                    "start_date": VALUATION_DATE,
                    "maturity": MATURITY,
                    "settlement_date": None,
                    "observation_frequency": {"count": 1, "unit": "days"},
                    "base_calendar_id": "weekends_only",
                    "quote_calendar_id": "weekends_only",
                    "observation_business_day_convention": "following",
                    "observation_end_of_month": False,
                    "realized_var_method": "close_to_close",
                    "trading_days_per_year": float(return_count),
                    "side": "receive",
                    "domestic_discount_curve_id": "USD-OIS",
                    "foreign_discount_curve_id": "EUR-OIS",
                    "vol_surface_id": "EURUSD-VOL-SMILE",
                    "day_count": "act_365f",
                    "attributes": {"tags": ["golden", "quantlib"], "meta": {}},
                },
            },
        },
        "expected": {"variance_expected": fair_var, "npv": expected_npv},
        "tolerances": {
            "variance_expected": {
                "abs": var_tol,
                "tolerance_reason": (
                    "Sum of twice Finstack's strike-step halving change (trapezoidal Carr-Madan error) "
                    "plus twice the discrete daily mean-squared drift sum (r_d - 0.5 * fair_var)^2 / N."
                ),
            },
            "npv": {
                "abs": npv_tol,
                "tolerance_reason": ("Domestic discount factor times notional times the variance_expected tolerance."),
            },
        },
    }


VARIANCE_BUILDERS: dict[str, tuple[str, Callable[[], dict[str, Any]]]] = {
    "variance_swap": ("variance_swap/spx_variance_swap_1y_skew_quantlib.json", build_variance_swap),
    "fx_variance_swap": (
        "fx_variance_swap/eurusd_variance_swap_1y_skew_quantlib.json",
        build_fx_variance_swap,
    ),
}
