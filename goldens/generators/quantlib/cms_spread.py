"""CMS spread option golden builder against QuantLib's ``LognormalCmsSpreadPricer``.

Both libraries price a call on the spread of two CMS rates with lognormal
marginals coupled by a Gaussian copula, integrated as a Black price
conditional on one rate. They differ only in each marginal's mean, the
convexity-adjusted CMS rate. QuantLib takes it from a CMS coupon pricer, here
``AnalyticHaganPricer`` with the standard yield-curve model; Finstack uses its
first-order Hagan adjustment ``F^2 sigma^2 T d ln h(F)/dF`` with
``h(s) = (1 + s/m)^(-m * delay) / A(s)``.

The builder predicts the gap those means open with its own conditional-Black
integral (``_spread_call``), once with each library's means, and sets the band
to twice that prediction plus 0.01 for QuantLib's 64-point Gauss-Hermite
integration. Rates are flat on a single continuous Act/365F curve and each
tenor has a flat swaption volatility, the only smile Finstack's spread pricer
accepts.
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
NOTIONAL = 10_000_000.0
STRIKE = 0.0025
CORRELATION = 0.85
VOLS = {2: 0.25, 10: 0.20}
FIXING = ql.Date(12, 5, 2027)
CALENDAR = ql.UnitedStates(ql.UnitedStates.GovernmentBond)
DAY_COUNT = ql.Actual365Fixed()
PAYMENTS_PER_YEAR = 2.0
INTEGRATION_POINTS = 64
SURFACE_STRIKES = [0.001, 0.01, 0.02, 0.03, 0.04, 0.05, 0.06, 0.08, 0.1, 0.15, 0.2]


def _curve(shift: float = 0.0) -> ql.YieldTermStructureHandle:
    return ql.YieldTermStructureHandle(ql.FlatForward(ql_date(VALUATION_DATE), RATE + shift, DAY_COUNT, ql.Continuous))


def _swap_index(years: int, curve: ql.YieldTermStructureHandle) -> ql.SwapIndex:
    ibor = ql.IborIndex(
        "USD-3M", ql.Period(3, ql.Months), 2, ql.USDCurrency(), CALENDAR, ql.ModifiedFollowing, False, DAY_COUNT, curve
    )
    return ql.SwapIndex(
        f"USD-CMS{years}Y",
        ql.Period(years, ql.Years),
        2,
        ql.USDCurrency(),
        CALENDAR,
        ql.Period(6, ql.Months),
        ql.ModifiedFollowing,
        DAY_COUNT,
        ibor,
        curve,
    )


def _vol() -> ql.SwaptionVolatilityStructureHandle:
    """Flat volatility per swap tenor, held across option tenors."""
    option_tenors = [ql.Period(6, ql.Months), ql.Period(1, ql.Years), ql.Period(2, ql.Years)]
    swap_tenors = [ql.Period(2, ql.Years), ql.Period(10, ql.Years)]
    matrix = ql.Matrix(len(option_tenors), len(swap_tenors))
    for i in range(len(option_tenors)):
        matrix[i][0], matrix[i][1] = VOLS[2], VOLS[10]
    reference = ql_date(VALUATION_DATE)
    option_dates = [CALENDAR.advance(reference, tenor, ql.ModifiedFollowing) for tenor in option_tenors]
    structure = ql.SwaptionVolatilityMatrix(
        reference, CALENDAR, ql.ModifiedFollowing, option_dates, swap_tenors, matrix, DAY_COUNT
    )
    return ql.SwaptionVolatilityStructureHandle(structure)


def _finstack_mean(forward: float, years: int, time: float, delay: float) -> float:
    """Finstack's first-order convexity-adjusted CMS rate."""
    m = PAYMENTS_PER_YEAR
    exponent = m * delay

    def log_h(rate: float) -> float:
        annuity = (1.0 - (1.0 + rate / m) ** (-m * years)) / rate
        return -exponent * math.log(1.0 + rate / m) - math.log(annuity)

    bump = 1e-6
    slope = (log_h(forward + bump) - log_h(forward - bump)) / (2.0 * bump)
    return forward + forward**2 * VOLS[years] ** 2 * time * slope


def _spread_call(long_mean: float, short_mean: float, time: float) -> float:
    """E[max(S_long - S_short - K, 0)] for correlated lognormals, by conditional Black on the long rate."""
    nodes, weights = np.polynomial.hermite_e.hermegauss(200)
    weights = weights / math.sqrt(2.0 * math.pi)
    sl, ss = VOLS[10] * math.sqrt(time), VOLS[2] * math.sqrt(time)
    long_rates = long_mean * np.exp(-0.5 * sl * sl + sl * nodes)
    # Short rate given the long factor: lognormal with the residual variance.
    residual = ss * math.sqrt(1.0 - CORRELATION**2)
    short_forward = short_mean * np.exp(-0.5 * ss * ss * CORRELATION**2 + ss * CORRELATION * nodes)
    # Call on long - short - K is a put on the short rate struck at long - K.
    strikes = long_rates - STRIKE
    values = np.zeros_like(strikes)
    positive = strikes > 0.0
    d1 = (np.log(short_forward[positive] / strikes[positive]) + 0.5 * residual**2) / residual
    d2 = d1 - residual
    cdf = np.vectorize(lambda x: 0.5 * (1.0 + math.erf(x / math.sqrt(2.0))))
    values[positive] = strikes[positive] * cdf(-d2) - short_forward[positive] * cdf(-d1)
    return float(np.sum(weights * values))


def _value(shift: float) -> tuple[float, float, dict[int, float], dict[int, float]]:
    """QuantLib NPV, predicted Finstack-less-QuantLib gap, and both libraries' means, under a parallel shift."""
    evaluation_date = ql_date(VALUATION_DATE)
    ql.Settings.instance().evaluationDate = evaluation_date
    curve = _curve(shift)
    start = CALENDAR.advance(FIXING, 2, ql.Days)
    end = pay = start + 365
    long_index, short_index = _swap_index(10, curve), _swap_index(2, curve)
    spread_index = ql.SwapSpreadIndex("USD-CMS10Y2Y", long_index, short_index)
    cms_pricer = ql.AnalyticHaganPricer(_vol(), ql.GFunctionFactory.Standard, ql.QuoteHandle(ql.SimpleQuote(0.0)))
    pricer = ql.LognormalCmsSpreadPricer(
        cms_pricer, ql.QuoteHandle(ql.SimpleQuote(CORRELATION)), curve, INTEGRATION_POINTS
    )
    coupon = ql.CmsSpreadCoupon(pay, 1.0, start, end, 2, spread_index, 1.0, 0.0, ql.Date(), ql.Date(), DAY_COUNT)
    coupon.setPricer(pricer)
    coupon.rate()
    # Accrual is one Act/365F year, so the caplet is the discounted expected payoff per unit notional.
    npv = NOTIONAL * pricer.capletPrice(STRIKE)

    time = DAY_COUNT.yearFraction(evaluation_date, FIXING)
    delay = DAY_COUNT.yearFraction(start, pay)
    means_quantlib, means_finstack = {}, {}
    for years, index in ((10, long_index), (2, short_index)):
        cms = ql.CmsCoupon(pay, 1.0, start, end, 2, index, 1.0, 0.0, ql.Date(), ql.Date(), DAY_COUNT)
        cms.setPricer(cms_pricer)
        means_quantlib[years] = cms.rate()
        means_finstack[years] = _finstack_mean(index.fixing(FIXING), years, time, delay)
    gap = (
        NOTIONAL
        * curve.discount(pay)
        * (
            _spread_call(means_finstack[10], means_finstack[2], time)
            - _spread_call(means_quantlib[10], means_quantlib[2], time)
        )
    )
    return npv, gap, means_quantlib, means_finstack


@par_swap_rate_coupons
def build_cms_spread_call() -> dict[str, Any]:
    """Build a one-year 10Y-2Y CMS spread call struck at 25bp."""
    npv, gap, means_quantlib, means_finstack = _value(0.0)
    up, down = _value(1e-4), _value(-1e-4)
    dv01 = (up[0] - down[0]) / 2.0
    dv01_gap = (up[1] - down[1]) / 2.0
    pay = CALENDAR.advance(FIXING, 2, ql.Days) + 365

    meta = metadata(
        name="usd_cms10y2y_spread_call_1y_quantlib",
        domain="rates.cms_spread_option",
        description="One-year 10Y-2Y CMS spread call struck at 25bp, correlation 0.85.",
        product="cms_spread_call",
        source_detail=(
            f"QuantLib {ql.__version__} LognormalCmsSpreadPricer ({INTEGRATION_POINTS} points) over "
            "AnalyticHaganPricer (standard yield-curve model) marginals; flat 4% continuous Act/365F single "
            f"curve, flat swaption vols {VOLS[10]:.0%} (10Y) and {VOLS[2]:.0%} (2Y). Marginal means: QuantLib "
            f"{means_quantlib[10]!r} and {means_quantlib[2]!r}, Finstack first-order {means_finstack[10]!r} and "
            f"{means_finstack[2]!r}. DV01: central +/-1bp parallel move of the curve, vols fixed."
        ),
    )
    meta["captured_on"] = meta["last_reviewed_on"] = CAPTURED_ON
    swap_spec = {
        "index_id": "USD-LIBOR-3M",
        "swap_fixed_frequency": {"count": 6, "unit": "months"},
        "swap_float_frequency": {"count": 3, "unit": "months"},
        "swap_fixed_day_count": "act_365f",
        "swap_float_day_count": "act_365f",
    }
    return {
        "schema": SCHEMA,
        "metadata": meta,
        "kind": "pricing",
        "model": "cms_spread_lognormal",
        "market": market_snapshot(
            [flat_discount_curve("USD-OIS", RATE)],
            surfaces=[
                constant_vol_surface("USD-SWAPTION-VOL-10Y", VOLS[10], strikes=SURFACE_STRIKES),
                constant_vol_surface("USD-SWAPTION-VOL-2Y", VOLS[2], strikes=SURFACE_STRIKES),
            ],
        ),
        "instrument": {
            "schema": "finstack_quant.instrument/1",
            "instrument": {
                "type": "cms_spread_option",
                "spec": {
                    "id": "USD-CMS10Y2Y-SPREAD-CALL-1Y-QUANTLIB",
                    "long_cms_tenor": {"count": 10, "unit": "years"},
                    "short_cms_tenor": {"count": 2, "unit": "years"},
                    "strike": str(STRIKE),
                    "option_type": "call",
                    "notional": {"amount": str(int(NOTIONAL)), "currency": "USD"},
                    "expiry": ql_date_to_iso(FIXING),
                    "payment_date": ql_date_to_iso(pay),
                    "long_vol_surface_id": "USD-SWAPTION-VOL-10Y",
                    "short_vol_surface_id": "USD-SWAPTION-VOL-2Y",
                    "discount_curve_id": "USD-OIS",
                    "forward_curve_id": "USD-OIS",
                    "correlation": CORRELATION,
                    "day_count": "act_365f",
                    **swap_spec,
                    "attributes": {"tags": ["golden", "quantlib"], "meta": {}},
                },
            },
        },
        "expected": {"dv01": dv01, "npv": npv},
        "tolerances": {metric: _band(predicted) for metric, predicted in (("dv01", dv01_gap), ("npv", gap))},
    }


def _band(gap: float) -> dict[str, Any]:
    return {
        "abs": 2.0 * abs(gap) + 0.01,
        "tolerance_reason": (
            f"Convention gap, predicted {gap:+.4f} by an independent conditional-Black integral: the libraries "
            "share the copula model but QuantLib's marginal means come from AnalyticHaganPricer and Finstack's "
            "from its first-order adjustment. Band is twice the prediction plus 0.01 for QuantLib's integration."
        ),
    }


CMS_SPREAD_BUILDERS: dict[str, tuple[str, Callable[[], dict[str, Any]]]] = {
    "cms_spread_call": ("cms_spread_option/usd_cms10y2y_spread_call_1y_quantlib.json", build_cms_spread_call),
}
