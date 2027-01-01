"""CMS option and CMS swap golden builders under the Rec 12 chord law with QuantLib cross-checks.

The accepted model (VALUATIONS-RATES-12-CMS-REPLICATION, Decision #18 Option A
/ Decision #20 Option A) uses the finite-support ``[L, U]`` piecewise-linear
call-price chord law over the fixture's authored quoted strike strip (Davis and
Hobson, 2007), with discrete annuity-measure atom masses ``p_i = s_right - s_left``
and dated flat-yield Hagan (2003) payment weights ``h_i = w(r_i) / w(F)``
normalized by ``Z = sum(p_i * h_i)``. DV01 is the central +/-1bp parallel
difference of the same discrete chord law with volatility and support fixed.

QuantLib's ``NumericHaganPricer`` (``GFunctionFactory.Standard``, zero mean
reversion, normalizing by ``h(F)`` rather than ``E[h(S)]``) is evaluated as an
independent cross-check and recorded in ``metadata.source_detail``.
"""

from __future__ import annotations

from collections.abc import Callable
from itertools import pairwise
import math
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
    par_swap_rate_coupons,
    ql_date,
    ql_date_to_iso,
)

CAPTURED_ON = "2026-12-31"
RATE = 0.04
VOLATILITY = 0.20
NOTIONAL = 10_000_000.0
CMS_TENOR_YEARS = 10
SURFACE_ID = "USD-CMS10Y-VOL"
SURFACE_STRIKES = [0.001, 0.01, 0.02, 0.03, 0.04, 0.05, 0.06, 0.08, 0.1, 0.15, 0.2]
SUPPORT_LOWER = 0.0005
SUPPORT_UPPER = 0.5
FIXED_PAYMENTS_PER_YEAR = 2.0
CHORD_LAW_REL_TOL = 1e-7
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


def _norm_cdf(x: float) -> float:
    """Standard normal cumulative distribution function."""
    return 0.5 * math.erfc(-x / math.sqrt(2.0))


def _black_call(forward: float, strike: float, time: float, vol: float) -> float:
    """Undiscounted Black-76 unit call price."""
    stddev = vol * math.sqrt(time)
    d1 = (math.log(forward / strike) + 0.5 * stddev * stddev) / stddev
    d2 = d1 - stddev
    return forward * _norm_cdf(d1) - strike * _norm_cdf(d2)


def _chord_law_rate_or_caplet(
    fixing: ql.Date,
    pay: ql.Date,
    shift: float,
    strike: float | None,
) -> tuple[float, float]:
    """Return ``(discount_pay, expected_value)`` under the Rec 12 finite-support chord law."""
    evaluation_date = ql_date(VALUATION_DATE)
    rate = RATE + shift

    def discount(date: ql.Date) -> float:
        return math.exp(-rate * DAY_COUNT.yearFraction(evaluation_date, date))

    start = CALENDAR.advance(fixing, 2, ql.Days)
    end = start + ql.Period(CMS_TENOR_YEARS, ql.Years)
    schedule = list(
        ql.Schedule(
            start,
            end,
            ql.Period(6, ql.Months),
            CALENDAR,
            ql.ModifiedFollowing,
            ql.ModifiedFollowing,
            ql.DateGeneration.Backward,
            False,
        )
    )
    periods = [(DAY_COUNT.yearFraction(a, b), DAY_COUNT.yearFraction(start, b)) for a, b in pairwise(schedule)]
    annuity = sum(DAY_COUNT.yearFraction(a, b) * discount(b) for a, b in pairwise(schedule))
    forward = (discount(schedule[0]) - discount(schedule[-1])) / annuity
    time = DAY_COUNT.yearFraction(evaluation_date, fixing)
    delta = DAY_COUNT.yearFraction(start, pay)

    if not (SUPPORT_LOWER < forward < SUPPORT_UPPER):
        raise ValueError(f"forward {forward} outside support ({SUPPORT_LOWER}, {SUPPORT_UPPER})")
    if any(not (SUPPORT_LOWER < k < SUPPORT_UPPER) for k in SURFACE_STRIKES):
        raise ValueError("quoted strikes must lie strictly inside replication support")

    nodes = [(SUPPORT_LOWER, forward - SUPPORT_LOWER)]
    nodes.extend((k, _black_call(forward, k, time, VOLATILITY)) for k in SURFACE_STRIKES)
    nodes.append((SUPPORT_UPPER, 0.0))

    slopes = [(c1 - c0) / (k1 - k0) for (k0, c0), (k1, c1) in pairwise(nodes)]
    if any(s < -1.0 - 1e-12 or s > 1e-12 for s in slopes):
        raise ValueError("secant slope violates [-1, 0]")
    if any(b < a - 1e-12 for a, b in pairwise(slopes)):
        raise ValueError("secant slopes are not nondecreasing")

    left_slopes = [-1.0, *slopes]
    right_slopes = [*slopes, 0.0]
    atoms = [(nodes[i][0], right_slopes[i] - left_slopes[i]) for i in range(len(nodes))]
    mass_sum = sum(p for _, p in atoms)
    mean_check = sum(r * p for r, p in atoms)
    if abs(mass_sum - 1.0) > 1e-12 or abs(mean_check - forward) > 1e-12:
        raise ValueError(f"atom moments failed: mass={mass_sum}, mean={mean_check} vs F={forward}")

    def weight(s: float) -> float:
        q = 1.0 + s / FIXED_PAYMENTS_PER_YEAR
        a_flat = sum(alpha * q ** (-FIXED_PAYMENTS_PER_YEAR * u) for alpha, u in periods)
        return (q ** (-FIXED_PAYMENTS_PER_YEAR * delta)) / a_flat

    w_fwd = weight(forward)
    norm = sum(p * (weight(r) / w_fwd) for r, p in atoms)
    if strike is None:
        payoff = sum(p * (weight(r) / w_fwd) * r for r, p in atoms)
    else:
        payoff = sum(p * (weight(r) / w_fwd) * max(r - strike, 0.0) for r, p in atoms)
    return discount(pay), payoff / norm


def _chord_law_tolerances() -> dict[str, Any]:
    """Tight 1e-7 relative tolerances for the exact Rec 12 discrete chord-law references."""
    return {
        "dv01": {
            "rel": CHORD_LAW_REL_TOL,
            "tolerance_reason": (
                "Independent Python Rec 12 finite-support piecewise-linear call-price chord law "
                "(Decision #18A / #20A) central +/-1bp difference with volatility and support fixed; "
                "tight 1e-7 relative tolerance covers rounding only."
            ),
        },
        "npv": {
            "rel": CHORD_LAW_REL_TOL,
            "tolerance_reason": (
                "Independent Python Rec 12 finite-support piecewise-linear call-price chord law "
                "(Decision #18A / #20A) over the fixture's 11 quoted strikes with exact discrete atom "
                "masses and dated flat-yield payment weights; tight 1e-7 relative tolerance covers "
                "rounding only."
            ),
        },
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


def _market(*, expiries: list[float] | None = None) -> dict[str, Any]:
    return market_snapshot(
        [flat_discount_curve("USD-OIS", RATE)],
        surfaces=[constant_vol_surface(SURFACE_ID, VOLATILITY, expiries=expiries, strikes=SURFACE_STRIKES)],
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


def _meta(
    *,
    name: str,
    domain: str,
    description: str,
    product: str,
    detail: str,
    ql_cross_check_npv: float,
) -> dict[str, Any]:
    meta = metadata(
        name=name,
        domain=domain,
        description=description,
        product=product,
        source_detail=(
            "Independent Python Rec 12 finite-support piecewise-linear call-price chord law "
            f"(Decision #18A / #20A) over [{SUPPORT_LOWER}, {SUPPORT_UPPER}] and 11 quoted strikes, "
            f"flat {VOLATILITY:.0%} lognormal swaption vol, flat {RATE:.0%} continuous Act/365F single curve. "
            f"{detail} Cross-check: QuantLib {ql.__version__} NumericHaganPricer (h(F)-normalized) "
            f"NPV={ql_cross_check_npv:.4f}."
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
        discount_pay, expected_payoff = _chord_law_rate_or_caplet(fixing, pay, shift, strike)
        return NOTIONAL * accrual * discount_pay * expected_payoff

    def ql_cross_check() -> float:
        ql.Settings.instance().evaluationDate = evaluation_date
        curve = _curve(0.0)
        coupon = ql.CmsCoupon(
            pay, NOTIONAL, start, end, 2, _swap_index(curve), 1.0, 0.0, ql.Date(), ql.Date(), DAY_COUNT
        )
        pricer = _pricer()
        coupon.setPricer(pricer)
        coupon.rate()  # initializes the pricer on this coupon
        return NOTIONAL * pricer.capletPrice(strike)

    expected = {"dv01": central_difference(npv, 0.0), "npv": npv(0.0)}
    tolerances = _chord_law_tolerances()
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
            ql_cross_check_npv=ql_cross_check(),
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
                    "replication_support": {"lower": SUPPORT_LOWER, "upper": SUPPORT_UPPER},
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
        total = 0.0
        for fixing, _, _, pay, accrual in periods:
            discount_pay, expected_rate = _chord_law_rate_or_caplet(fixing, pay, shift, None)
            total += NOTIONAL * accrual * discount_pay * (expected_rate - fixed_rate)
        return total

    def ql_cross_check() -> float:
        ql.Settings.instance().evaluationDate = evaluation_date
        curve = _curve(0.0)
        total = 0.0
        for _, start_d, end_d, pay, accrual in periods:
            cms = ql.CmsCoupon(
                pay, NOTIONAL, start_d, end_d, 2, _swap_index(curve), 1.0, 0.0, ql.Date(), ql.Date(), DAY_COUNT
            )
            cms.setPricer(_pricer())
            total += (cms.amount() - NOTIONAL * fixed_rate * accrual) * curve.discount(pay)
        return total

    expected = {"dv01": central_difference(npv, 0.0), "npv": npv(0.0)}
    tolerances = _chord_law_tolerances()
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
            ql_cross_check_npv=ql_cross_check(),
        ),
        "kind": "pricing",
        "model": "static_replication",
        "market": _market(expiries=[0.03, 0.25, 1.0, 2.0]),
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
                    "replication_support": {"lower": SUPPORT_LOWER, "upper": SUPPORT_UPPER},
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
