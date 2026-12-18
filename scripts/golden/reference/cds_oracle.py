"""Decimal daily integration of single-name CDS protection and premium legs.

Run from the repository root with
``uv run --no-sync python -m scripts.golden.reference.cds_oracle``.
The script reads no file, imports nothing from the engine and writes nothing; it
prints five values per case at 44 significant Decimal digits.

Reproduces:

- finstack-quant/valuations/credit/src/cds/pricing/tests.rs:193  seasoned clean NPV
  ``362_184.718_805_898_6`` (case ``seasoned``)
- finstack-quant/valuations/credit/src/cds/pricing/tests.rs:197  seasoned clean PV01
  ``4_213.026_061_388_004`` (case ``seasoned``)
- finstack-quant/valuations/credit/src/cds/pricing/tests.rs:237  protection
  ``783_487.324_944_699`` and clean NPV ``362_150.278_430_852_4`` (case ``spot``)
- finstack-quant/valuations/credit/src/cds/pricing/tests.rs:238  protection
  ``780_705.627_360_463_8`` and clean NPV ``359_374.468_925_585_1`` with a
  20-business-day settlement delay (case ``delay20``)
- finstack-quant/valuations/credit/src/cds/marginable.rs:451  risky PV01
  ``4_490.447_768_978_201`` (case ``simm``)
- finstack-quant/valuations/credit/src/cds/marginable.rs:455-456  the 5Y and 10Y
  shares ``4_487.987_249_652_733`` and ``2.460_519_325_467_507_3`` (case ``simm``)

Does not reproduce: the dirty PV01 ``4_229.828_742_594_729`` at
finstack-quant/valuations/credit/src/cds/pricing/tests.rs:203. This script has
no dirty (scheduled-coupon-only, unadjusted-roll) premium leg and prints no such
value.

Calendar choice and history. Business days come from QuantLib
``UnitedStates(UnitedStates.FederalReserve)``, the calendar the comment above
the ``delay20`` pin names. The worksheet this file was rewritten from used
``UnitedStates(UnitedStates.Settlement)``. With that calendar the ``delay20``
case printed protection 780693.78136909... and NPV 359362.65498147..., about
USD 11.8 away from the two pins at tests.rs:238, and PV01 4213.31126387...
The two calendars differ in how a Saturday holiday is observed (Settlement
closes the preceding Friday, FederalReserve leaves it open; inside this
contract's life that is 2026-07-03, 2027-06-18, 2027-12-24, 2027-12-31 and
2028-11-10), which moves some default-settlement dates. With FederalReserve the
``delay20`` protection and NPV match the pins and its PV01 is
4213.31158434...; no pin was matched against that PV01 or its split. The other
three cases print the same 44 digits under either calendar. The comments above the pins at
tests.rs:193 and marginable.rs:451 say "US settlement dates"; those cases do not
depend on the choice.

Conventions, all written into this file:

- Notional USD 10,000,000, recovery 40% (protection is scaled by 6,000,000),
  coupon 100 bp (NPV is protection minus 100,000 times the annuity; PV01 is
  1,000 times the annuity, USD per bp).
- Cases ``seasoned``, ``spot`` and ``delay20``: valuation 2025-01-01, maturity
  2030-01-01. Discounting is the monotone-convex (Hagan-West) curve through
  discount factors 1, 0.95, 0.80, 0.65 at 0, 1, 5 and 10 years on ACT/365F,
  written out in closed form on the log discount factor. The hazard rate is
  piecewise constant on ACT/365F days: 2% to day 365, 3% to day 1095, 4% to day
  1825, then 5%.
- Case ``simm``: valuation 2024-03-20, maturity 2029-03-20, flat 3% continuously
  compounded ACT/365F discounting, hazard 1.5% to day 365 and 2% after.
- Premium rolls are the 20th of March, June, September and December strictly
  inside the life, then the maturity date. Each accrual period ends on the
  roll adjusted Following (maturity: the day after the unadjusted maturity),
  accrues ACT/360 and pays on the adjusted date.
- Defaults are integrated one calendar day at a time with a constant hazard and
  a constant forward rate inside the day. With a settlement delay the default
  payment is discounted to the date that many business days after the day's
  end; without one it is discounted inside the day. Accrual on default counts
  the days since the period start plus half a day at the day's start, plus the
  within-day first moment.
- The clean annuity subtracts a rebate of accrued days over 360 discounted to
  three business days after the valuation date: 1 day, or 13 days for
  ``seasoned`` whose current coupon started on 2024-12-20.
- The second pair of numbers splits the PV01 by 1824/1825 and 1/1825.
  marginable.rs describes this as the split of the delta between the 5Y and
  10Y tenors for a 1,826-day maturity.

Arithmetic is ``decimal`` at 44 significant digits. Produced with Python 3.14.8
and QuantLib 1.43 (QuantLib supplies the business-day calendar only).
"""

import datetime as dt
from decimal import Decimal, getcontext
from functools import cache
from itertools import pairwise

import QuantLib as ql  # type: ignore[import-not-found]  # noqa: N813

getcontext().prec = 44

CURVE_TIMES = [0, 1, 5, 10]
CURVE_DISCOUNT_FACTORS = ("1", ".95", ".80", ".65")
ONE_DAY = dt.timedelta(days=1)
REBATE_SETTLEMENT_DAYS = 3
SEASONED_COUPON_START = dt.date(2024, 12, 20)
# (label, SIMM case, settlement delay in business days, seasoned)
CASES = [
    ("seasoned", False, 0, True),
    ("spot", False, 0, False),
    ("delay20", False, 20, False),
    ("simm", True, 0, False),
]


def hagan_log_discount(years: Decimal) -> Decimal:
    """Minus the log discount factor at ``years`` (ACT/365F) on the monotone-convex test curve."""
    logs = [-Decimal(factor).ln() for factor in CURVE_DISCOUNT_FACTORS]
    first, second, third = [
        (upper - lower) / (right - left)
        for (lower, upper), (left, right) in zip(pairwise(logs), pairwise(CURVE_TIMES), strict=True)
    ]
    first_node = (4 * first + second) / 5
    second_node = (5 * second + 4 * third) / 9
    if years <= 1:
        return first * years + (first - first_node) * (years - years**3) / 2
    if years >= 5:
        remaining = (10 - years) / 5
        return logs[-1] - 5 * (third * remaining + (third - second_node) * (remaining - remaining**3) / 2)
    fraction = (years - 1) / 4
    left_offset = first_node - second
    right_offset = second_node - second
    kink = 3 * right_offset / (right_offset - left_offset)
    return logs[1] + 4 * (
        fraction * second
        - right_offset * (1 - fraction)
        - (left_offset - right_offset) * max(kink - fraction, Decimal(0)) ** 3 / (3 * kink**2)
    )


def integrate(simm: bool, lag: int, seasoned: bool) -> tuple[Decimal, Decimal]:
    """Return the unit protection integral and the clean ACT/360 annuity of one case.

    Args:
        simm: Use the 2024-03-20 flat-curve case instead of the 2025-01-01 test curves.
        lag: Settlement delay of default payments in business days (0 for none).
        seasoned: The current coupon period started on 2024-12-20 (13-day rebate).

    Returns:
        ``(protection, annuity)`` per unit notional and unit loss; the annuity is net of the rebate.
    """
    base = dt.date(2024, 3, 20) if simm else dt.date(2025, 1, 1)
    end = base.replace(year=base.year + 5)
    calendar = ql.UnitedStates(ql.UnitedStates.FederalReserve)

    def add(day: dt.date, business_days: int) -> dt.date:
        """Advance ``day`` by business days on the calendar (0 rolls Following)."""
        return calendar.advance(ql.Date(day.day, day.month, day.year), business_days, ql.Days).to_date()

    @cache
    def log_discount(day: dt.date) -> Decimal:
        """Minus the log discount factor to ``day``."""
        years = Decimal((day - base).days) / 365
        return Decimal(".03") * years if simm else hagan_log_discount(years)

    def hazard(day: dt.date) -> Decimal:
        """Daily hazard (annual rate over 365) in force on ``day``."""
        elapsed = (day - base).days
        if simm:
            return Decimal("0.015") / 365 if elapsed <= 365 else Decimal("0.02") / 365
        if elapsed <= 365:
            return Decimal("0.02") / 365
        if elapsed <= 1095:
            return Decimal("0.03") / 365
        if elapsed <= 1825:
            return Decimal("0.04") / 365
        return Decimal("0.05") / 365

    rebate = Decimal(13 if seasoned else 1) * (-log_discount(add(base, REBATE_SETTLEMENT_DAYS))).exp() / 360
    payments = [
        dt.date(year, month, 20)
        for year in range(base.year, end.year + 1)
        for month in (3, 6, 9, 12)
        if base < dt.date(year, month, 20) < end
    ]
    payments.append(end)
    period_start = SEASONED_COUPON_START if seasoned else base
    survival = Decimal(1)
    day = base + ONE_DAY
    protection = annuity = Decimal(0)
    for roll in payments:
        pay = add(roll, 0)
        stop = pay if roll != end else end + ONE_DAY
        while day < stop:
            if lag > 0:
                opening = closing = log_discount(add(day, lag))
            else:
                opening = log_discount(day - ONE_DAY)
                closing = log_discount(day)
            daily_hazard = hazard(day)
            decay = daily_hazard + closing - opening
            zeroth = (1 - (-decay).exp()) / decay
            first = (zeroth - (-decay).exp()) / decay
            mass = survival * daily_hazard * (-opening).exp()
            protection += mass * zeroth
            annuity += mass * ((Decimal((day - period_start).days) + Decimal("0.5")) * zeroth + first) / 360
            survival *= (-daily_hazard).exp()
            day += ONE_DAY
        annuity += Decimal((stop - period_start).days) * survival * (-log_discount(pay)).exp() / 360
        period_start = stop
    annuity -= rebate
    return protection, annuity


def main() -> None:
    """Print protection, PV01, NPV and the 1824/1825 split of the PV01 for every case."""
    for label, simm, lag, seasoned in CASES:
        protection, annuity = integrate(simm, lag, seasoned)
        print(f"{label}: protection leg PV (USD) = {protection * 6000000}")
        print(f"{label}: clean risky PV01 (USD per bp) = {annuity * 1000}")
        print(f"{label}: clean NPV at 100 bp, protection buyer (USD) = {protection * 6000000 - annuity * 100000}")
        print(f"{label}: PV01 x 1824/1825 (USD per bp) = {annuity * 1000 * 1824 / 1825}")
        print(f"{label}: PV01 / 1825 (USD per bp) = {annuity * 1000 / 1825}")


if __name__ == "__main__":
    main()
