"""Offline QuantLib controls for continuous replication and scheduled variance.

The C++ engine replicates a continuous log contract. The SPX payoff also
requires a dated close schedule and a second moment for each return. See
goldens/reconciliation/variance.md for the two independent calculations.
"""

from __future__ import annotations

from collections.abc import Callable
import csv
from itertools import pairwise
import math
import sys
from typing import Any

from numpy.polynomial.legendre import leggauss
import QuantLib as ql  # type: ignore[import-not-found]  # noqa: N813

from . import cpp_reference
from .common import SCHEMA, VALUATION_DATE, flat_discount_curve, market_snapshot, metadata, ql_date

CAPTURED_ON = "2026-12-20"
FX_CAPTURED_ON = "2026-12-18"
MATURITY = "2027-04-30"
SPOT = 100.0
RATE = 0.04
LOW_STRIKE = 10.0
HIGH_STRIKE = 600.0
FIXTURE_STEP = 1.0
REFERENCE_STEP = 0.0625

# The original absolute limit applies independently to both SPX comparisons.
SPX_VARIANCE_TOLERANCE = 0.000023149141326173073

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
    expiries = [0.001, 0.5, 1.0, 2.0]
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


def _spot_start_terms() -> dict[str, Any]:
    """Match the QuantLib spot-start strip with no past fixings and payment at maturity."""
    return {
        "publication": {
            "as_of": VALUATION_DATE,
            "phase": "before_close",
            "source": "official",
            "version": "final",
            "basis": "raw",
        },
        "payment": {"status": "unpaid"},
        "settlement_date": MATURITY,
    }


def _spx_intervals(order: int = 128) -> list[tuple[str, str, float, float, float, float]]:
    """Integrate the authored smile independently of the engine's trapezoidal strike grid."""
    start = ql_date(VALUATION_DATE)
    end = ql_date(MATURITY)
    calendar = ql.UnitedStates(ql.UnitedStates.FederalReserve)
    closes = [start + i for i in range(end - start + 1) if calendar.isBusinessDay(start + i)]
    nodes, weights = leggauss(order)

    def cumulative(t: float) -> float:
        # Log strike relative to this date's forward. The smile itself is
        # anchored to the original one-year forward for every maturity.
        forward = SPOT * math.exp(RATE * t)

        def weighted_option(x: float) -> float:
            strike = forward * math.exp(x)
            side = ql.Option.Put if x < 0.0 else ql.Option.Call
            premium = ql.blackFormula(side, strike, forward, smile(strike) * math.sqrt(t))
            return 2.0 * premium / strike

        bounds = (math.log(LOW_STRIKE / forward), 0.0, math.log(HIGH_STRIKE / forward))
        return math.fsum(
            float(weight) * half * weighted_option(mid + float(node) * half)
            for left, right in pairwise(bounds)
            for half, mid in [((right - left) / 2.0, (right + left) / 2.0)]
            for node, weight in zip(nodes, weights, strict=True)
        )

    rows = []
    previous = 0.0
    for left, right in pairwise(closes):
        total = cumulative((right - start) / 365.0)
        variation = total - previous
        carry = RATE * (right - left) / 365.0
        moment = variation + (carry - 0.5 * variation) ** 2
        rows.append((left.ISO(), right.ISO(), total, variation, carry, moment))
        previous = total
    return rows


def build_variance_swap() -> dict[str, Any]:
    """Build a one-year spot-starting variance swap on a skewed smile."""
    pairs = "\n".join(f"{k!r} {smile(k)!r}" for k in strikes(REFERENCE_STEP))
    reference = cpp_reference.run("variance_reference", [VALUATION_DATE, MATURITY, SPOT, RATE, 0.0], pairs)
    intervals = _spx_intervals()
    # Publish only the digits supported by the independent refinement study.
    discrete = round(math.fsum(row[-1] for row in intervals) * 252 / len(intervals), 14)
    meta = metadata(
        name="spx_variance_swap_1y_skew_quantlib",
        domain="equity.variance_swap",
        description="One-year spot-starting variance swap replicated from a bounded skewed smile.",
        product="variance_swap",
        source_detail=(
            f"QuantLib {ql.__version__} Federal Reserve calendar, {len(intervals)} close intervals, "
            "252 annualization. ACT/365F, 4% continuous, zero dividends. QuantLib Black forward "
            "premiums integrated with 128 Gauss-Legendre nodes on each side of the forward in "
            "log strike over strikes 10 to 600. See goldens/reconciliation/variance.md. "
            f"Separate continuous strip control from QuantLib C++ {reference['quantlib_version']} "
            f"ReplicatingVarianceSwapEngine at step {REFERENCE_STEP}: {reference['fair_variance']!r}."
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
                    **_spot_start_terms(),
                    "attributes": {"tags": ["golden", "quantlib"], "meta": {}},
                },
            },
        },
        "expected": {"variance_expected": discrete},
        "tolerances": {
            "variance_expected": {
                "abs": SPX_VARIANCE_TOLERANCE,
                "tolerance_reason": (
                    "Original absolute strike quadrature allowance retained for the unit strike grid. "
                    "The reference includes the discrete return convention and actual observation dates."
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
    expiries = [0.001, 0.5, 1.0, 2.0]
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
            "goldens/generators/quantlib/cpp/variance_reference.cpp."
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
                    **_spot_start_terms(),
                    "observation_frequency": {"count": 1, "unit": "days"},
                    "fixing_value_lag_days": 0,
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

if __name__ == "__main__":
    writer = csv.writer(sys.stdout, lineterminator="\n")
    writer.writerow((
        "start",
        "end",
        "cumulative_variation",
        "interval_variation",
        "log_carry",
        "expected_squared_return",
    ))
    writer.writerows(_spx_intervals())
