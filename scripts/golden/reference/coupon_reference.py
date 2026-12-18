"""Offline reference values for the coupon, strike and inflation pricing-catalogue pins.

Run from the repository root with
``uv run --no-sync python -m scripts.golden.reference.coupon_reference``.
The script reads no file, writes no file and does not import the engine; every
input is a constant below. It prints each value at full precision (48-digit
``Decimal`` or ``repr`` of a float) on its own labelled line.

Reproduces (USD member of each pin, test tolerance 1e-7 USD), in
``finstack-quant/valuations/tests/instruments/coupon_strike_inflation_wire_keys.rs``
table ``PINNED_PV``:

- ``coupon_strike_inflation_wire_keys.rs:34`` ``cap_floor`` 493124.8984430618
- ``coupon_strike_inflation_wire_keys.rs:39`` ``cms_option`` 147741.20117384333
- ``coupon_strike_inflation_wire_keys.rs:44`` ``cms_spread_option`` 14331.773027743122
  (converged 256-point Gauss-Legendre; 20-point Gauss-Hermite is 1.35e-7 below)
- ``coupon_strike_inflation_wire_keys.rs:48`` ``cms_swap`` -99609.73751908017
- ``coupon_strike_inflation_wire_keys.rs:54`` ``commodity_swap`` 57241.77910939285
- ``coupon_strike_inflation_wire_keys.rs:58`` ``deposit`` 725.2194690658459
- ``coupon_strike_inflation_wire_keys.rs:62`` ``forward_rate_agreement`` 13774.892753729828
- ``coupon_strike_inflation_wire_keys.rs:68`` ``inflation_cap_floor`` 3742.8532069162974
- ``coupon_strike_inflation_wire_keys.rs:79`` ``inflation_swap`` -4080.8032
- ``coupon_strike_inflation_wire_keys.rs:85`` ``quanto_option`` 257243.97126877715
- ``coupon_strike_inflation_wire_keys.rs:98`` ``yoy_inflation_swap`` -13354.31626472641

and, in ``rescaled_inputs_reprice_to_reference`` of the same file:

- ``coupon_strike_inflation_wire_keys.rs:128`` rescaled ``cap_floor`` (15 bp spread) 550838.2435477807
- ``coupon_strike_inflation_wire_keys.rs:151`` rescaled ``cms_swap`` -19229.841495358967

It does NOT produce the ``inflation_linked_bond`` (see ``facility_reference.py``),
``snowball`` or ``tarn`` (see ``note_reference.py``) pins of that table, nor the
wire-string member of any ``WireAndUsd``.

Tool versions the numbers were produced with: Python 3.14.8, QuantLib 1.43,
NumPy 2.5.1 (macOS arm64). ``decimal`` precision is 48 digits.

Conventions and inputs, all hard-coded here:

- Valuation date 2023-12-28; all curve and volatility times are ACT/365F from it.
- Discount factor ``0.97 ** t`` to one year, then log-linear in time from 0.97
  at 1y to 0.30 at 40y.
- Deposit: 100,000 at 4.5% simple ACT/360, 2024-01-03 to 2024-07-01, valued as
  the discounted redemption less the discounted initial payment.
- Commodity swap: twelve settlements of 5,000 on unadjusted dates (the first
  of each month February to December 2025, then 2025-12-31).
- Quanto option: Black call, strike and spot 35,000, 20% volatility, expiry
  2030-06-21, carry ``0.01 + (-0.2 * 0.2 * 0.10)``, scaled by 4,000 units and
  the FX constant 0.007142857142857143.
- Inflation: CPI 300 at 2023-10-01 rising 7.5 per ACT/365F year for four
  years, then from 330 at slope 170/36; each January index is 17/31 of the
  prior October value plus 14/31 of the prior November value (the first is
  entered as 300 + 14/31). Zero-coupon swap is ``1e6 * (330/300 - 1.02**5)``
  undiscounted. Year-on-year legs pay on January 15 adjusted Modified
  Following on QuantLib ``WeekendsOnly``, accrue ACT/365F on unadjusted
  dates, fixed rate 2.5%; caplets are Black at 20% on the annualized growth,
  strike 3%, expiry the prior October 15.
- CMS: QuantLib ``UnitedStates(FederalReserve)`` calendar, swap start two
  business days after fixing, annual Backward schedule, Modified Following,
  ACT/360 accruals, each period discounted two business days after its end.
  Projection growth over ``days`` is ``0.20149247013311578 ** (-days/365/40.25) - 1``.
  Convexity adjustment is the first-order form
  ``f * f * 0.04 * t * (duration - delay) / (1 + f)`` with 0.04 = 20% squared.
- CMS option, swap and floating-funded swap: notional-times-accrual 2,500,000
  per coupon on four coupons; Black call at 20% struck 2.5%; fixed rate 3%;
  rescaled swap with 25 bp over CMS and a funding leg of four times the
  92/92/91/90-day projection growth plus 10 bp.
- FRA: USD 10,000,000, 4.5% fixed, receive fixed, 2024-04-03 to 2024-07-03,
  ACT/360, discounted to 2024-04-03 settlement via ``(0.045 - fwd) * acc / (1 + fwd * acc) * df(start)``.
- Cap/Floor: USD 10,000,000, 20 quarterly ACT/360 periods 2024-01-03 to 2029-01-03,
  2-business-day SOFR reset lag, 2-business-day SOFR spot lag to 3M index
  maturity (Modified Following), Federal Reserve payment dates, 20% Black vol,
  strike 3% (base) and effective strike ``3% - 15 bp`` (+15 bp spread).
- CMS spread option: 10y minus 2y, strike 50 bp, 85% correlation, 20%
  lognormal volatilities, fixing 2027-03-29, payment 2027-03-31, scale 1e7.

Converged quadrature note: the test pins the converged 256-point Gauss-Legendre
``cms_spread_option`` integral (14331.773027743122 USD; 128/256/512 GL and
40/80 GH all agree to ~3e-11) with a 5e-7 USD quadrature tolerance so the test
is decoupled from production's 20-point Gauss-Hermite truncation order (which
sits ~1.35e-7 below the converged limit).
"""

from datetime import date
from decimal import Decimal, getcontext
from itertools import pairwise
from math import exp, pi, sqrt

import numpy as np
import QuantLib as ql  # type: ignore[import-not-found]

getcontext().prec = 48

BASE = date(2023, 12, 28)
BLACK_VOLATILITY = 0.2
KINK_YEARS = 1
CPI_KINK_YEARS = 4
CPI_ENTERED_YEAR = 2024
CMS_TENOR_YEARS = 10
SHORT_TENOR_YEARS = 2
FED = ql.UnitedStates(ql.UnitedStates.FederalReserve)
CMS_FIXINGS = [date(2025, 3, 20), date(2025, 6, 20), date(2025, 9, 22), date(2025, 12, 22), date(2026, 3, 20)]
FUNDING_SPANS = [92, 92, 91, 90]
SPREAD_FIXING = date(2027, 3, 29)
SPREAD_PAYMENT = date(2027, 3, 31)
SPREAD_STRIKE = 0.005
CORRELATION = 0.85
LEGENDRE_HALF_WIDTH = 12
LEGENDRE_ORDERS = (128, 256, 512)
HERMITE_ORDERS = [20, 40, 80]


def discount(day: date) -> Decimal:
    """Discount factor to ``day`` on the ACT/365F clock from ``BASE``."""
    years = Decimal((day - BASE).days) / 365
    if years <= KINK_YEARS:
        return Decimal("0.97") ** years
    return Decimal("0.97") * (Decimal(".3") / Decimal(".97")) ** ((years - 1) / 39)


def black_call(forward: Decimal, strike: Decimal | int, years: Decimal, sigma: float = BLACK_VOLATILITY) -> Decimal:
    """Undiscounted Black call from QuantLib ``blackFormula``, returned through its decimal string."""
    return Decimal(
        str(ql.blackFormula(ql.Option.Call, float(strike), float(forward), float(sigma) * sqrt(float(years))))
    )


def deposit_value() -> Decimal:
    """PV in USD of the ACT/360 deposit: discounted redemption less discounted initial payment."""
    start, end = date(2024, 1, 3), date(2024, 7, 1)
    return 100000 * ((1 + Decimal(".045") * (end - start).days / 360) * discount(end) - discount(start))


def commodity_swap_value() -> Decimal:
    """PV in USD of twelve settlements of 5,000 on unadjusted dates."""
    pays = [date(2025, month, 1) for month in range(2, 13)] + [date(2025, 12, 31)]
    return sum(5000 * discount(day) for day in pays)


def quanto_value() -> Decimal:
    """PV in USD of the quanto call."""
    end = date(2030, 6, 21)
    years = Decimal((end - BASE).days) / 365
    carry = Decimal(".01") + Decimal("-.2") * Decimal(".2") * Decimal(".10")
    forward = 35000 * (-carry * years).exp() / discount(end)
    return 4000 * Decimal("0.007142857142857143") * black_call(forward, 35000, years) * discount(end)


def zero_coupon_inflation_value() -> Decimal:
    """Zero-coupon inflation swap value in USD, as entered (no discounting)."""
    return Decimal("1e6") * (Decimal("330") / 300 - Decimal("1.02") ** 5)


def project_cpi(month: date) -> Decimal:
    """Projected CPI for the month starting on ``month``."""
    years = Decimal((month - date(2023, 10, 1)).days) / 365
    if years < CPI_KINK_YEARS:
        return 300 + Decimal("7.5") * years
    return 330 + (years - 4) * Decimal(170) / 36


def january_cpi(year: int) -> Decimal:
    """Lagged, interpolated CPI applying to January 15 of ``year``."""
    if year == CPI_ENTERED_YEAR:
        return 300 + Decimal(14) / 31
    return (17 * project_cpi(date(year - 1, 10, 1)) + 14 * project_cpi(date(year - 1, 11, 1))) / 31


def year_on_year_values() -> tuple[Decimal, Decimal]:
    """PVs in USD of the year-on-year inflation swap and of the inflation cap."""
    swap = cap = 0
    for year in range(2025, 2030):
        pay = ql.WeekendsOnly().adjust(ql.Date(15, 1, year), ql.ModifiedFollowing).to_date()
        accrual = Decimal((date(year, 1, 15) - date(year - 1, 1, 15)).days) / 365
        growth = january_cpi(year) / january_cpi(year - 1) - 1
        years = Decimal((date(year - 1, 10, 15) - BASE).days) / 365
        swap += Decimal("1e6") * (growth - Decimal(".025") * accrual) * discount(pay)
        cap += Decimal("1e6") * accrual * black_call(growth / accrual, Decimal(".03"), years) * discount(pay)
    return swap, cap


def projection_growth(days: int) -> Decimal:
    """Simple projection growth over ``days`` calendar days."""
    return Decimal("0.20149247013311578") ** (-Decimal(days) / 365 / Decimal("40.25")) - 1


def cms_rate(fixing: date, pay: date, tenor_years: int) -> tuple[Decimal, Decimal]:
    """Forward par swap rate and its first-order convexity adjustment, both as decimals."""
    start = FED.advance(ql.Date(fixing.day, fixing.month, fixing.year), 2, ql.Days)
    end = start + ql.Period(tenor_years, ql.Years)
    schedule = list(
        ql.Schedule(
            start,
            end,
            ql.Period(1, ql.Years),
            FED,
            ql.ModifiedFollowing,
            ql.ModifiedFollowing,
            ql.DateGeneration.Backward,
            False,
        )
    )
    cash = [
        (period_end - period_start, discount(FED.advance(period_end, 2, ql.Days).to_date()))
        for period_start, period_end in pairwise(schedule)
    ]
    forward = sum(projection_growth(days) * factor for days, factor in cash) / sum(
        days * factor / 360 for days, factor in cash
    )
    delay = Decimal((pay - start.to_date()).days) / 365
    years = Decimal((fixing - BASE).days) / 365
    # Hagan first-order measure change from the annuity-weighted duration.
    weights = [(1 + forward) ** (-index) for index in range(1, tenor_years + 1)]
    duration = sum(index * weight for index, weight in enumerate(weights, 1)) / sum(weights)
    adjustment = forward * forward * Decimal(".04") * years * (duration - delay) / (1 + forward)
    return forward, adjustment


def print_cms_rate(fixing: date, tenor_years: int, forward: Decimal, adjustment: Decimal) -> None:
    """Print one CMS forward rate and its convexity adjustment."""
    print(f"cms {tenor_years}y fixing {fixing} forward par rate (decimal): {forward}")
    print(f"cms {tenor_years}y fixing {fixing} convexity adjustment (decimal): {adjustment}")


def cms_coupon_values() -> tuple[Decimal, Decimal, Decimal]:
    """Print the four CMS rates; return the option, swap and floating-funded swap PVs in USD."""
    option = swap = floating = 0
    for (fixing, pay), span in zip(pairwise(CMS_FIXINGS), FUNDING_SPANS, strict=True):
        delta = Decimal("25e5") * discount(pay)
        forward, adjustment = cms_rate(fixing, pay, CMS_TENOR_YEARS)
        print_cms_rate(fixing, CMS_TENOR_YEARS, forward, adjustment)
        rate = forward + adjustment
        option += delta * black_call(rate, Decimal(".025"), Decimal((fixing - BASE).days) / 365)
        swap += delta * (Decimal(".03") - rate)
        floating += delta * (projection_growth(span) * 4 + Decimal(".001") - rate - Decimal(".0025"))
    return option, swap, floating


def legendre_integrand(driver: float, long_rate: float, short_rate: float, sigma: float) -> float:
    """Conditional Black call on the long rate times the Gaussian density of the short rate's driver."""
    forward = long_rate * exp(CORRELATION * sigma * driver - 0.5 * (CORRELATION * sigma) ** 2)
    strike = SPREAD_STRIKE + short_rate * exp(sigma * driver - 0.5 * sigma * sigma)
    return (
        ql.blackFormula(ql.Option.Call, strike, forward, sigma * sqrt(1 - CORRELATION**2))
        * exp(-0.5 * driver * driver)
        / sqrt(2 * pi)
    )


def hermite_integrand(driver: float, long_rate: float, short_rate: float, sigma: float) -> float:
    """Conditional Black put on the short rate given the long rate's driver; zero when the strike is not positive."""
    short_forward = short_rate * exp(CORRELATION * sigma * driver - 0.5 * (CORRELATION * sigma) ** 2)
    strike = long_rate * exp(sigma * driver - 0.5 * sigma * sigma) - SPREAD_STRIKE
    if strike <= 0:
        return 0
    return ql.blackFormula(ql.Option.Put, strike, short_forward, sigma * sqrt(1 - CORRELATION**2))


def print_spread_option_values() -> None:
    """Print the two CMS rates of the spread option and its PV in USD under each quadrature."""
    long_forward, long_adjustment = cms_rate(SPREAD_FIXING, SPREAD_PAYMENT, CMS_TENOR_YEARS)
    print_cms_rate(SPREAD_FIXING, CMS_TENOR_YEARS, long_forward, long_adjustment)
    short_forward, short_adjustment = cms_rate(SPREAD_FIXING, SPREAD_PAYMENT, SHORT_TENOR_YEARS)
    print_cms_rate(SPREAD_FIXING, SHORT_TENOR_YEARS, short_forward, short_adjustment)
    long_rate = float(long_forward + long_adjustment)
    short_rate = float(short_forward + short_adjustment)
    sigma = 0.2 * sqrt((SPREAD_FIXING - BASE).days / 365)

    # Condition on the short rate and integrate over its standard Gaussian
    # driver with Gauss-Legendre on [-12, +12].
    for order in LEGENDRE_ORDERS:
        points, weights = np.polynomial.legendre.leggauss(order)
        value = (
            sum(
                weight
                * legendre_integrand(point * LEGENDRE_HALF_WIDTH, long_rate, short_rate, sigma)
                * LEGENDRE_HALF_WIDTH
                for point, weight in zip(points, weights, strict=True)
            )
            * 1e7
            * float(discount(SPREAD_PAYMENT))
        )
        print(f"cms_spread_option PV, Gauss-Legendre {order} points, short-rate conditioning (USD): {float(value)!r}")

    # Condition on the long rate and integrate with Gauss-Hermite. The
    # 20-point line is the production quadrature order and is the pinned value.
    for order in HERMITE_ORDERS:
        points, weights = np.polynomial.hermite_e.hermegauss(order)
        value = (
            sum(
                weight * hermite_integrand(point, long_rate, short_rate, sigma)
                for point, weight in zip(points, weights, strict=True)
            )
            / sqrt(2 * pi)
            * 1e7
            * float(discount(SPREAD_PAYMENT))
        )
        print(f"cms_spread_option PV, Gauss-Hermite {order} points, long-rate conditioning (USD): {float(value)!r}")


def fra_value() -> Decimal:
    """PV in USD of the 3x6 receive-fixed FRA settled at start date."""
    start, end = date(2024, 4, 3), date(2024, 7, 3)
    days = (end - start).days
    acc = Decimal(days) / 360
    fwd = projection_growth(days) / acc
    return Decimal("1e7") * (Decimal("0.045") - fwd) * acc / (1 + fwd * acc) * discount(start)


def cap_floor_value(spread_decimal: Decimal = Decimal(0)) -> Decimal:
    """PV in USD of the 5Y quarterly 3% SOFR cap with optional additive margin."""
    sofr = ql.UnitedStates(ql.UnitedStates.SOFR)
    unadj = [date(2024 + (1 + 3 * k - 1) // 12, (1 + 3 * k - 1) % 12 + 1, 3) for k in range(21)]
    total = Decimal(0)
    for ds, de in pairwise(unadj):
        acc = Decimal((de - ds).days) / 360
        pay = FED.adjust(ql.Date(de.day, de.month, de.year), ql.ModifiedFollowing).to_date()
        fix = sofr.advance(ql.Date(ds.day, ds.month, ds.year), -2, ql.Days).to_date()
        t_exp = Decimal((fix - BASE).days) / 365
        idx_start = sofr.advance(ql.Date(fix.day, fix.month, fix.year), 2, ql.Days).to_date()
        idx_end = sofr.advance(
            ql.Date(idx_start.day, idx_start.month, idx_start.year),
            3,
            ql.Months,
            ql.ModifiedFollowing,
        ).to_date()
        d_idx = (idx_end - idx_start).days
        fwd = projection_growth(d_idx) / (Decimal(d_idx) / 360)
        total += Decimal("1e7") * acc * black_call(fwd, Decimal("0.03") - spread_decimal, t_exp) * discount(pay)
    return total


def main() -> None:
    """Print every reference value, one labelled line each."""
    print(f"cap_floor PV (USD): {cap_floor_value()}")
    print(f"cap_floor PV, +15 bp spread (USD): {cap_floor_value(Decimal('0.0015'))}")
    print(f"forward_rate_agreement PV (USD): {fra_value()}")
    print(f"deposit PV (USD): {deposit_value()}")
    print(f"commodity_swap PV (USD): {commodity_swap_value()}")
    print(f"quanto_option PV (USD): {quanto_value()}")
    print(f"inflation_swap PV (USD): {zero_coupon_inflation_value()}")
    year_on_year, cap = year_on_year_values()
    print(f"yoy_inflation_swap PV (USD): {year_on_year}")
    print(f"inflation_cap_floor PV (USD): {cap}")
    option, swap, floating = cms_coupon_values()
    print(f"cms_option PV (USD): {option}")
    print(f"cms_swap PV (USD): {swap}")
    print(f"cms_swap PV, rescaled 25 bp CMS spread and 10 bp floating funding (USD): {floating}")
    print_spread_option_values()


if __name__ == "__main__":
    main()
