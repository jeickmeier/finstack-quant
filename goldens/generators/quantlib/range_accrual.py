"""Native QuantLib range accrual golden builder.

Finstack's standalone ``RangeAccrual`` prices an equity/FX GBM payoff that
accrues a single coupon proportional to the fraction of discrete observation
dates landing inside ``[lower_bound, upper_bound]``, discounted once from the
payment date. Under flat volatility each observation's accrual probability is
an undiscounted European digital corridor priced by QuantLib's
``CashOrNothingPayoff`` with ``AnalyticEuropeanEngine``.

Finstack's ``StaticReplication`` pricer approximates each digital with a
finite-width 1 bp call spread (``DIGITAL_SPREAD_REL = 1e-4``) rather than an
exact ``N(d2)`` step. The tolerance is computed directly in QuantLib as a
multiple of the difference between ``CashOrNothingPayoff`` and that 1 bp call
spread on the same flat-volatility surface.
"""

from __future__ import annotations

from collections.abc import Callable
from typing import Any

import QuantLib as ql  # type: ignore[import-not-found]  # noqa: N813

from .common import (
    SCHEMA,
    VALUATION_DATE,
    central_difference,
    constant_vol_surface,
    flat_discount_curve,
    market_snapshot,
    metadata,
    ql_date,
    tolerance,
)

CAPTURED_ON = "2026-12-18"
SPOT = 100.0
DIV_YIELD = 0.02
RATE = 0.04
VOL = 0.20
LOWER_BOUND = 90.0
UPPER_BOUND = 110.0
COUPON_RATE = 0.08
NOTIONAL = 100_000.0
OBSERVATION_DATES = ["2026-07-30", "2026-10-30", "2027-01-30", "2027-04-30"]
DIGITAL_SPREAD_REL = 1e-4


def _bsm_engine(rate: float) -> tuple[ql.FlatForward, ql.AnalyticEuropeanEngine]:
    """Build a flat-curve Black-Scholes-Merton engine for one rate level."""
    evaluation_date = ql_date(VALUATION_DATE)
    day_count = ql.Actual365Fixed()
    curve = ql.FlatForward(evaluation_date, rate, day_count, ql.Continuous)
    process = ql.BlackScholesMertonProcess(
        ql.QuoteHandle(ql.SimpleQuote(SPOT)),
        ql.YieldTermStructureHandle(ql.FlatForward(evaluation_date, DIV_YIELD, day_count, ql.Continuous)),
        ql.YieldTermStructureHandle(curve),
        ql.BlackVolTermStructureHandle(ql.BlackConstantVol(evaluation_date, ql.NullCalendar(), VOL, day_count)),
    )
    return curve, ql.AnalyticEuropeanEngine(process)


def _range_accrual_npv(rate: float, *, mode: str = "outer_call_spread") -> float:
    """Price the quarterly range accrual in QuantLib with exact digitals or call spreads.

    ``mode`` selects:
    - ``"outer_call_spread"``: super-replicating outer call spreads ``[L(1-b), L]`` and
      ``[U, U(1+b)]`` at relative bandwidth ``b = DIGITAL_SPREAD_REL`` (matches Finstack
      ``StaticReplication``).
    - ``"centered_call_spread"``: centered 1 bp call spreads ``[K(1-b/2), K(1+b/2)]``.
    - ``"exact_digital"``: analytical ``CashOrNothingPayoff`` step digitals.
    """
    evaluation_date = ql_date(VALUATION_DATE)
    day_count = ql.Actual365Fixed()
    ql.Settings.instance().evaluationDate = evaluation_date
    curve, engine = _bsm_engine(rate)
    obs_dates = [ql_date(iso) for iso in OBSERVATION_DATES]
    payment_date = obs_dates[-1]

    expected_in_range = 0.0
    for obs_date in obs_dates:
        obs_df = curve.discount(obs_date)
        exercise = ql.EuropeanExercise(obs_date)

        def call_undiscounted(strike: float, exercise: ql.EuropeanExercise = exercise, obs_df: float = obs_df) -> float:
            opt = ql.VanillaOption(ql.PlainVanillaPayoff(ql.Option.Call, strike), exercise)
            opt.setPricingEngine(engine)
            return opt.NPV() / obs_df

        def prob_above(strike: float, exercise: ql.EuropeanExercise = exercise, obs_df: float = obs_df) -> float:
            if mode == "exact_digital":
                digital = ql.VanillaOption(ql.CashOrNothingPayoff(ql.Option.Call, strike, 1.0), exercise)
                digital.setPricingEngine(engine)
                return digital.NPV() / obs_df
            width = strike * DIGITAL_SPREAD_REL
            low = ql.VanillaOption(ql.PlainVanillaPayoff(ql.Option.Call, strike - 0.5 * width), exercise)
            high = ql.VanillaOption(ql.PlainVanillaPayoff(ql.Option.Call, strike + 0.5 * width), exercise)
            low.setPricingEngine(engine)
            high.setPricingEngine(engine)
            return ((low.NPV() - high.NPV()) / width) / obs_df

        if mode in {"exact_digital", "centered_call_spread"}:
            expected_in_range += prob_above(LOWER_BOUND) - prob_above(UPPER_BOUND)
        elif mode == "outer_call_spread":
            k0, k1 = LOWER_BOUND * (1.0 - DIGITAL_SPREAD_REL), LOWER_BOUND
            k2, k3 = UPPER_BOUND, UPPER_BOUND * (1.0 + DIGITAL_SPREAD_REL)
            p_low = (call_undiscounted(k0) - call_undiscounted(k1)) / (k1 - k0)
            p_high = (call_undiscounted(k2) - call_undiscounted(k3)) / (k3 - k2)
            expected_in_range += p_low - p_high
        else:
            msg = f"Unknown mode {mode!r}"
            raise ValueError(msg)

    accrual_yf = day_count.yearFraction(evaluation_date, payment_date)
    expected_fraction = expected_in_range / len(obs_dates)
    return NOTIONAL * COUPON_RATE * accrual_yf * expected_fraction * curve.discount(payment_date)


def build_range_accrual() -> dict[str, Any]:
    """Build a one-year quarterly equity range accrual fixture against QuantLib."""
    outer_npv = _range_accrual_npv(RATE, mode="outer_call_spread")
    outer_dv01 = central_difference(lambda r: _range_accrual_npv(r, mode="outer_call_spread"), RATE)

    # Preserve the existing tight tolerance band unchanged.
    exact_npv = _range_accrual_npv(RATE, mode="exact_digital")
    centered_npv = _range_accrual_npv(RATE, mode="centered_call_spread")
    exact_dv01 = central_difference(lambda r: _range_accrual_npv(r, mode="exact_digital"), RATE)
    centered_dv01 = central_difference(lambda r: _range_accrual_npv(r, mode="centered_call_spread"), RATE)

    npv_gap = abs(exact_npv - centered_npv)
    dv01_gap = abs(exact_dv01 - centered_dv01)
    npv_tol = max(1e-6, 4.0 * npv_gap)
    dv01_tol = max(1e-6, 4.0 * dv01_gap)

    meta = metadata(
        name="spx_range_accrual_1y_quantlib",
        domain="exotics.range_accrual",
        description="QuantLib native one-year quarterly absolute-bound equity range accrual (flat vol).",
        product="range_accrual",
        source_detail=(
            f"QuantLib {ql.__version__} PlainVanillaPayoff super-replicating outer call spreads "
            f"[L(1-b), L] and [U, U(1+b)] at b={DIGITAL_SPREAD_REL:g} with AnalyticEuropeanEngine under flat "
            f"Act/365F continuous rate {RATE}, dividend yield {DIV_YIELD}, and volatility {VOL}. "
            "Each observation probability is undiscounted (dividing out DF(as_of, obs_date)) and the "
            "single accrual coupon is discounted once from the final observation date. "
            f"1 bp call-spread discretization gap in QuantLib: npv={npv_gap:.3e}, dv01={dv01_gap:.3e}."
        ),
    )
    meta["captured_on"] = meta["last_reviewed_on"] = CAPTURED_ON
    return {
        "schema": SCHEMA,
        "metadata": meta,
        "kind": "pricing",
        "model": "static_replication",
        "market": market_snapshot(
            [flat_discount_curve("USD-OIS", RATE)],
            prices={
                "SPX-DIVYIELD": {"unitless": DIV_YIELD},
                "SPX-SPOT": {"price": {"amount": str(SPOT), "currency": "USD"}},
            },
            surfaces=[
                constant_vol_surface(
                    "SPX-VOL-QL",
                    VOL,
                    strikes=[50.0, LOWER_BOUND, SPOT, UPPER_BOUND, 150.0],
                    expiries=[0.20, 0.25, 1.0, 2.0],
                    reference_date=VALUATION_DATE,
                )
            ],
        ),
        "instrument": {
            "schema": "finstack_quant.instrument/1",
            "instrument": {
                "type": "range_accrual",
                "spec": {
                    "id": "SPX-RANGE-ACCRUAL-1Y-QUANTLIB",
                    "underlying_ticker": "SPX",
                    "spot_id": "SPX-SPOT",
                    "div_yield_id": "SPX-DIVYIELD",
                    "discount_curve_id": "USD-OIS",
                    "vol_surface_id": "SPX-VOL-QL",
                    "bounds_type": "absolute",
                    "lower_bound": LOWER_BOUND,
                    "upper_bound": UPPER_BOUND,
                    "coupon_rate": COUPON_RATE,
                    "notional": {"amount": str(int(NOTIONAL)), "currency": "USD"},
                    "day_count": "act_365f",
                    "start_date": VALUATION_DATE,
                    "observation_dates": OBSERVATION_DATES,
                    "payment_date": None,
                    "past_observations_in_range": None,
                    "total_past_observations": None,
                    "position": "long",
                    "static_replication_bandwidth": DIGITAL_SPREAD_REL,
                    "attributes": {"tags": ["golden", "quantlib"], "meta": {}},
                },
            },
        },
        "expected": {"npv": outer_npv, "dv01": outer_dv01},
        "tolerances": {
            "npv": tolerance(
                npv_tol,
                "Four times QuantLib's exact-digital vs. 1 bp finite-width call-spread discretization "
                "gap (Finstack StaticReplication uses DIGITAL_SPREAD_REL = 1e-4).",
            ),
            "dv01": tolerance(
                dv01_tol,
                "Floor of 1e-6 or four times QuantLib's exact-digital vs. 1 bp call-spread central-difference "
                "DV01 gap under parallel USD-OIS shift.",
            ),
        },
    }


RANGE_ACCRUAL_BUILDERS: dict[str, tuple[str, Callable[[], dict[str, Any]]]] = {
    "range_accrual": ("range_accrual/spx_range_accrual_1y_quantlib.json", build_range_accrual),
}
