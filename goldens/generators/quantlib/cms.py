"""CMS option and CMS swap golden builders against QuantLib's Hagan replication.

QuantLib's ``NumericHaganPricer`` with the ``Standard`` yield-curve model
replicates a CMS payoff with swaptions under Hagan's (2003) annuity mapping
``h(s) = (1 + s/m)^(-delta) / A(s)``, the mapping Finstack's
``static_replication`` model uses, on the same reference swap: both accrue on
adjusted schedule dates. Two conventions still differ:

- Normalization. QuantLib divides by the mapping at the forward, ``h(F)``
  (Hagan's equation 2.17); Finstack divides by its expectation ``E[h(S)]``,
  which reprices a zero-coupon bond exactly. Option prices differ by the
  factor ``E[h]/h(F)``, 1.00043 for a one-year fixing paid at swap start; a
  CMS rate, priced by parity at the forward, differs only through its
  convexity adjustment.
- Payment delay. QuantLib's exponent is ``(pay - start) / (first fixed
  payment - start)``; Finstack's is ``m`` times the Act/365F years from
  swap start to payment.

Each fixture predicts the gap those two conventions open between the
libraries with an independent Gauss-Legendre integral over the lognormal
swap-rate density (``_convention_gap``), and its band is twice that
prediction plus 0.01 for QuantLib's integration precision. On 2026-12-05 the
integral reproduced QuantLib's ``h(F)`` replication to 4e-6 relative, and with
Finstack's unadjusted accrual of the time it explained the whole residual.
"""

from __future__ import annotations

from collections.abc import Callable
import math
from typing import Any

import numpy as np
import QuantLib as ql  # type: ignore[import-not-found]  # noqa: N813

from .common import (
    SCHEMA,
    VALUATION_DATE,
    central_difference,
    constant_vol_surface,
    flat_discount_curve,
    market_snapshot,
    metadata,
    par_swap_rate_coupons,
    ql_date,
    ql_date_to_iso,
)

CAPTURED_ON = "2026-12-05"
RATE = 0.04
VOLATILITY = 0.20
NOTIONAL = 10_000_000.0
CMS_TENOR_YEARS = 10
SURFACE_ID = "USD-CMS10Y-VOL"
SURFACE_STRIKES = [0.001, 0.01, 0.02, 0.03, 0.04, 0.05, 0.06, 0.08, 0.1, 0.15, 0.2]
# One QuantLib date convention throughout: the CMS index calendar.
CALENDAR = ql.UnitedStates(ql.UnitedStates.GovernmentBond)
DAY_COUNT = ql.Actual365Fixed()


def _swap_index(curve: ql.YieldTermStructureHandle) -> ql.SwapIndex:
    """10Y reference swap: two settlement days, semiannual Act/365F fixed, 3M float."""
    ibor = ql.IborIndex(
        "USD-3M", ql.Period(3, ql.Months), 2, ql.USDCurrency(), CALENDAR, ql.ModifiedFollowing, False, DAY_COUNT, curve
    )
    return ql.SwapIndex(
        "USD-CMS",
        ql.Period(CMS_TENOR_YEARS, ql.Years),
        2,
        ql.USDCurrency(),
        CALENDAR,
        ql.Period(6, ql.Months),
        ql.ModifiedFollowing,
        DAY_COUNT,
        ibor,
        curve,
    )


# Gauss-Legendre nodes on [-12, 12] standard deviations, weighted by the normal density.
_NODES, _WEIGHTS = np.polynomial.legendre.leggauss(2000)
_Z = 12.0 * _NODES
_DENSITY_WEIGHTS = 12.0 * _WEIGHTS * np.exp(-0.5 * _Z * _Z) / math.sqrt(2.0 * math.pi)
FIXED_PAYMENTS_PER_YEAR = 2.0


def _mapping(rate: Any, exponent: float) -> Any:
    """Hagan's standard annuity mapping ``(1 + s/m)^(-exponent) / A(s)``."""
    m = FIXED_PAYMENTS_PER_YEAR
    annuity = (1.0 - (1.0 + rate / m) ** (-m * CMS_TENOR_YEARS)) / rate
    return (1.0 + rate / m) ** (-exponent) / annuity


def _replicated(forward: float, time: float, exponent: float, *, by_expectation: bool, strike: float | None) -> float:
    """Payment-measure CMS rate (``strike`` None, by parity at the forward) or caplet, per unit accrual and DF."""
    rates = forward * np.exp(-0.5 * VOLATILITY**2 * time + VOLATILITY * math.sqrt(time) * _Z)
    weights = _mapping(rates, exponent)
    norm = float(np.sum(_DENSITY_WEIGHTS * weights)) if by_expectation else float(_mapping(forward, exponent))
    if strike is None:
        return forward + float(np.sum(_DENSITY_WEIGHTS * weights * (rates - forward))) / norm
    return float(np.sum(_DENSITY_WEIGHTS * weights * np.maximum(rates - strike, 0.0))) / norm


def _convention_gap(coupons: list[tuple[ql.Date, ql.Date, ql.Date, float, float | None]], shift: float) -> float:
    """Finstack-convention value less QuantLib-convention value of ``coupons``, in currency.

    Each coupon is ``(fixing, start, pay, accrual, strike)``; ``strike`` None is a CMS rate.
    """
    evaluation_date = ql_date(VALUATION_DATE)
    ql.Settings.instance().evaluationDate = evaluation_date
    curve = _curve(shift)
    index = _swap_index(curve)
    gap = 0.0
    for fixing, start, pay, accrual, strike in coupons:
        forward = index.fixing(fixing)
        time = DAY_COUNT.yearFraction(evaluation_date, fixing)
        first_fixed_payment = CALENDAR.adjust(start + ql.Period(6, ql.Months), ql.ModifiedFollowing)
        delay = DAY_COUNT.yearFraction(start, pay)
        quantlib_exponent = delay / DAY_COUNT.yearFraction(start, first_fixed_payment)
        finstack_exponent = FIXED_PAYMENTS_PER_YEAR * delay
        finstack = _replicated(forward, time, finstack_exponent, by_expectation=True, strike=strike)
        quantlib = _replicated(forward, time, quantlib_exponent, by_expectation=False, strike=strike)
        gap += NOTIONAL * accrual * curve.discount(pay) * (finstack - quantlib)
    return gap


def _bands(coupons: list[tuple[ql.Date, ql.Date, ql.Date, float, float | None]]) -> dict[str, Any]:
    """Twice the predicted convention gap in NPV and DV01, plus QuantLib's integration precision."""
    gaps = {
        "dv01": central_difference(lambda shift: _convention_gap(coupons, shift), 0.0),
        "npv": _convention_gap(coupons, 0.0),
    }
    return {
        metric: {
            "abs": 2.0 * abs(gap) + 0.01,
            "tolerance_reason": (
                f"Convention gap, predicted {gap:+.4f} by an independent integral: Finstack normalizes the "
                "replication by E[h(S)] and takes the payment-delay exponent as m x Act/365F years, QuantLib "
                "by h(F) and in fixed-leg periods. Band is twice the prediction plus 0.01 for QuantLib's "
                "integration precision."
            ),
        }
        for metric, gap in gaps.items()
    }


def _pricer() -> ql.NumericHaganPricer:
    vol = ql.SwaptionVolatilityStructureHandle(
        ql.ConstantSwaptionVolatility(0, CALENDAR, ql.ModifiedFollowing, VOLATILITY, DAY_COUNT)
    )
    mean_reversion = ql.QuoteHandle(ql.SimpleQuote(0.0))
    # Integration bounds 0 to 100% and an absolute precision of 1e-10.
    return ql.NumericHaganPricer(vol, ql.GFunctionFactory.Standard, mean_reversion, 0.0, 1.0, 1e-10)


def _curve(shift: float) -> ql.YieldTermStructureHandle:
    return ql.YieldTermStructureHandle(ql.FlatForward(ql_date(VALUATION_DATE), RATE + shift, DAY_COUNT, ql.Continuous))


def _cms_period(fixing: ql.Date, end: ql.Date) -> tuple[ql.Date, ql.Date, ql.Date]:
    """Accrual start (two business days after fixing), accrual end and adjusted payment date."""
    start = CALENDAR.advance(fixing, 2, ql.Days)
    return start, end, CALENDAR.adjust(end, ql.ModifiedFollowing)


def _market() -> dict[str, Any]:
    return market_snapshot(
        [flat_discount_curve("USD-OIS", RATE)],
        surfaces=[constant_vol_surface(SURFACE_ID, VOLATILITY, strikes=SURFACE_STRIKES)],
    )


def _reference_swap_spec() -> dict[str, Any]:
    return {
        "index_id": "USD-LIBOR-3M",
        "cms_tenor": {"count": CMS_TENOR_YEARS, "unit": "years"},
        "swap_fixed_frequency": {"count": 6, "unit": "months"},
        "swap_float_frequency": {"count": 3, "unit": "months"},
        "swap_fixed_day_count": "act_365f",
        "swap_float_day_count": "act_365f",
        "discount_curve_id": "USD-OIS",
        "forward_curve_id": "USD-OIS",
        "vol_surface_id": SURFACE_ID,
    }


def _meta(*, name: str, domain: str, description: str, product: str, detail: str) -> dict[str, Any]:
    meta = metadata(
        name=name,
        domain=domain,
        description=description,
        product=product,
        source_detail=(
            f"QuantLib {ql.__version__} NumericHaganPricer, GFunctionFactory.Standard, zero mean reversion, "
            f"flat {VOLATILITY:.0%} lognormal swaption vol, flat {RATE:.0%} continuous Act/365F single curve. " + detail
        ),
    )
    meta["captured_on"] = meta["last_reviewed_on"] = CAPTURED_ON
    return meta


@par_swap_rate_coupons
def build_cms_caplet() -> dict[str, Any]:
    """Build a 10Y CMS caplet fixing in one year, paid at the end of a six-month accrual."""
    evaluation_date = ql_date(VALUATION_DATE)
    fixing = ql.Date(12, 5, 2027)
    strike = 0.0425
    start, end, pay = _cms_period(fixing, ql.Date(14, 11, 2027))
    accrual = DAY_COUNT.yearFraction(start, end)

    def npv(shift: float) -> float:
        ql.Settings.instance().evaluationDate = evaluation_date
        curve = _curve(shift)
        coupon = ql.CmsCoupon(
            pay, NOTIONAL, start, end, 2, _swap_index(curve), 1.0, 0.0, ql.Date(), ql.Date(), DAY_COUNT
        )
        pricer = _pricer()
        coupon.setPricer(pricer)
        coupon.rate()  # initializes the pricer on this coupon
        # Hagan's caplet: accrual x discount x replicated payoff, per unit notional.
        return NOTIONAL * pricer.capletPrice(strike)

    expected = {"dv01": central_difference(npv, 0.0), "npv": npv(0.0)}
    tolerances = _bands([(fixing, start, pay, accrual, strike)])
    return {
        "schema": SCHEMA,
        "metadata": _meta(
            name="usd_cms10y_caplet_1y_quantlib",
            domain="rates.cms_option",
            description="10Y CMS caplet struck at 4.25%, fixing in one year, paid after a six-month accrual.",
            product="cms_caplet",
            detail=(
                f"Fixing {ql_date_to_iso(fixing)}, accrual {ql_date_to_iso(start)} to {ql_date_to_iso(end)}, "
                f"paid {ql_date_to_iso(pay)}. DV01: central +/-1bp parallel move of the single curve, vol fixed."
            ),
        ),
        "kind": "pricing",
        "model": "static_replication",
        "market": _market(),
        "instrument": {
            "schema": "finstack_quant.instrument/1",
            "instrument": {
                "type": "cms_option",
                "spec": {
                    "id": "USD-CMS10Y-CAPLET-1Y-QUANTLIB",
                    "strike": str(strike),
                    "fixing_dates": [ql_date_to_iso(fixing)],
                    "payment_dates": [ql_date_to_iso(pay)],
                    "accrual_fractions": [accrual],
                    "option_type": "call",
                    "notional": {"amount": str(int(NOTIONAL)), "currency": "USD"},
                    "day_count": "act_365f",
                    "replication_support": {"lower": 0.0005, "upper": 0.5},
                    **_reference_swap_spec(),
                    "attributes": {"tags": ["golden", "quantlib"], "meta": {}},
                },
            },
        },
        "expected": expected,
        "tolerances": tolerances,
    }


@par_swap_rate_coupons
def build_cms_swap() -> dict[str, Any]:
    """Build a two-year swap receiving four semiannual 10Y CMS coupons against a fixed leg."""
    evaluation_date = ql_date(VALUATION_DATE)
    fixed_rate = 0.041
    first_fixing = ql.Date(12, 5, 2026)
    periods = []
    start = CALENDAR.advance(first_fixing, 2, ql.Days)
    for _ in range(4):
        # Adjusted accrual dates, paid at the accrual end, as a QuantLib schedule.
        end = CALENDAR.adjust(start + ql.Period(6, ql.Months), ql.ModifiedFollowing)
        fixing = CALENDAR.advance(start, -2, ql.Days)
        periods.append((fixing, start, end, end, DAY_COUNT.yearFraction(start, end)))
        start = end

    def npv(shift: float) -> float:
        ql.Settings.instance().evaluationDate = evaluation_date
        curve = _curve(shift)
        total = 0.0
        for _, start, end, pay, accrual in periods:
            cms = ql.CmsCoupon(
                pay, NOTIONAL, start, end, 2, _swap_index(curve), 1.0, 0.0, ql.Date(), ql.Date(), DAY_COUNT
            )
            cms.setPricer(_pricer())
            total += (cms.amount() - NOTIONAL * fixed_rate * accrual) * curve.discount(pay)
        return total

    expected = {"dv01": central_difference(npv, 0.0), "npv": npv(0.0)}
    tolerances = _bands([(fixing, start, pay, accrual, None) for fixing, start, _, pay, accrual in periods])
    funding_periods = [
        {
            "accrual_start": ql_date_to_iso(start),
            "accrual_end": ql_date_to_iso(end),
            "payment_date": ql_date_to_iso(pay),
            "reset_date": ql_date_to_iso(start),
            "accrual_year_fraction": accrual,
        }
        for _, start, end, pay, accrual in periods
    ]
    return {
        "schema": SCHEMA,
        "metadata": _meta(
            name="usd_cms10y_swap_2y_quantlib",
            domain="rates.cms_swap",
            description="Two-year swap receiving semiannual 10Y CMS coupons against 4.10% fixed.",
            product="cms_swap",
            detail=(
                "Four CMS coupons fixing two business days before each accrual start, paid at the adjusted "
                "accrual end; fixed leg on the same periods. DV01: central +/-1bp parallel move, vol fixed."
            ),
        ),
        "kind": "pricing",
        "model": "static_replication",
        "market": _market(),
        "instrument": {
            "schema": "finstack_quant.instrument/1",
            "instrument": {
                "type": "cms_swap",
                "spec": {
                    "id": "USD-CMS10Y-SWAP-2Y-QUANTLIB",
                    "cms_fixing_index_id": "USD-CMS-10Y",
                    "notional": {"amount": str(int(NOTIONAL)), "currency": "USD"},
                    # Receive the CMS leg, pay the fixed funding leg.
                    "side": "receive",
                    "fixing_dates": [ql_date_to_iso(p[0]) for p in periods],
                    "payment_dates": [ql_date_to_iso(p[3]) for p in periods],
                    "accrual_fractions": [p[4] for p in periods],
                    "day_count": "act_365f",
                    "cms_spread_bp": "0",
                    "funding_leg": {
                        "type": "fixed",
                        "rate": str(fixed_rate),
                        "periods": funding_periods,
                        "day_count": "act_365f",
                    },
                    "replication_support": {"lower": 0.0005, "upper": 0.5},
                    **_reference_swap_spec(),
                    "attributes": {"tags": ["golden", "quantlib"], "meta": {}},
                },
            },
        },
        "expected": expected,
        "tolerances": tolerances,
    }


CMS_BUILDERS: dict[str, tuple[str, Callable[[], dict[str, Any]]]] = {
    "cms_caplet": ("cms_option/usd_cms10y_caplet_1y_quantlib.json", build_cms_caplet),
    "cms_swap": ("cms_swap/usd_cms10y_swap_2y_quantlib.json", build_cms_swap),
}
