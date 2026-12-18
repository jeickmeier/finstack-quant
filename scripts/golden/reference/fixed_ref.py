"""Bisected yield, spread and duration worksheet for the fixed-income plot tests.

Run from the repository root with
``uv run --no-sync python -m scripts.golden.reference.fixed_ref``.
The script reads no file, imports nothing from the engine and writes nothing.

Reproduces (all in finstack-quant-py/tests/test_plots_fixed_income.py):

- :51   ``street_yield`` of ``treas`` at clean 105, 100, 95
- :55   ``z_spread_bp`` of ``treas`` at clean 105, 100, 95
- :82   ``discount_margin_bp`` of the loan at 105, 100, 95
- :85   ``yield`` of the loan at 105, 100, 95
- :125  ``spread_duration`` and ``z_spread_bp`` of ``treas`` at 104 and ``amort`` at 97
- :137  ``modified_duration`` and ``i_spread_bp`` of ``treas`` at 104 and ``amort`` at 97
- :166  ``street_yield`` of ``call`` at clean 92 for 4, 8, 12, 18 periods
- :167  ``i_spread_bp`` of ``call`` at clean 92 for 4, 8, 12, 18 periods
- :170  ``street_yield`` of ``call`` at clean 108 for 4, 8, 12, 18 periods
- :171  ``i_spread_bp`` of ``call`` at clean 108 for 4, 8, 12, 18 periods

No pin was found in the plot tests for the other printed values: spread duration,
modified duration and i-spread of ``treas`` at 105, 100, 95; the street yield of
``treas`` at 104 and of ``amort``; and z-spread, spread duration and modified
duration of every ``call`` row.

Conventions, all written into this file rather than read from the instruments
(the terms mirror the example bonds and loan the tests price; none is parsed):

- Curve: flat 4% continuously compounded. ``z_spread_bp`` and
  ``discount_margin_bp`` are the solved periodic yield on ACT/365F dated times less
  the curve rate restated at that compounding (``2 * expm1(0.02)`` semiannual,
  ``4 * expm1(0.01)`` quarterly), in basis points.
- ``treas``: 4.25% semiannual, 18 coupons of 2.125 per 100 on the 15th of January
  and July from July 2025, settlement 2025-03-18, accrued ``0.0425 * 50 * 62 / 181``
  and yield times ``(index + 119/181) / 2`` years. Payment dates roll forward over
  weekends and the third Monday of January.
- ``call``: 5% semiannual, settlement 2025-03-19, accrued ``0.05 * 100 * 64 / 360``;
  workout after 4, 8, 12 or 18 periods at 103, 101, 100, 100. Yield times are 30/360
  from settlement to the weekend-rolled payment dates, except the 18-period row,
  which uses ``(index + 116/180) / 2``.
- ``amort``: 4% on the outstanding balance, eight periods repaying 8 per original
  100 with 84 outstanding and 20 repaid at the end; dirty price is clean plus 0.84
  of the 64-day 30/360 accrued on 100; 30/360 yield times.
- ``i_spread_bp`` is the street yield less a par rate on the flat curve, in basis
  points: ``(1 - df(end)) / annuity`` with ACT/365F discount times from settlement
  and a schedule stepped back from the end date (semiannual; annual for ``amort``).
  Accrual fractions are 30/360 (semiannual), a year-by-year actual/actual split
  (annual), and for the 2025-03-18 settlement a fixed 0.5 per period with
  ``0.5 * 119 / 181`` for the first.
- ``spread_duration`` is ``10000 * (1 - pv(yield + 1bp) / dirty)`` on the ACT/365F
  times; ``modified_duration`` is the analytic derivative on the street-yield times.
- Loan: USD 14.6 (millions; ``15 - 0.1 - 0.15 * 2``) outstanding, quarterly periods
  on the 15th from January 2025, 0.15 repaid per period and the balance in period 24,
  coupon rate 4.25% plus the index rate on ACT/360. The first period's index rate is
  0.04; later periods use ``expm1(0.04 * tenor) / tenor`` where ``tenor`` is the
  ACT/360 length of the three-month deposit from the modified-following spot date on
  QuantLib's ``UnitedStates.SOFR`` calendar. Dirty price is the quote plus
  ``0.08 * 63 / 360`` per unit of balance, settlement 2025-03-19. The margin is solved
  with quarterly compounding on ACT/365F times, the yield with annual compounding on
  ACT/360 times, to weekend-rolled payment dates.
- Every root is the last midpoint of 65 bisections on [-0.2, 0.5]; the iteration
  count and bracket are hard-coded.

Produced with Python 3.14.8 and QuantLib 1.43 (QuantLib supplies the SOFR calendar only).
"""

from datetime import date, timedelta
from itertools import pairwise
from math import exp, expm1

import QuantLib as ql  # type: ignore[import-not-found]  # noqa: N813

BISECTIONS = 65
TREASURY_CLEAN_PRICES = [105, 100, 95, 104]
CALLABLE_CLEAN_PRICES = [92, 108]
CALL_SCHEDULE = [(4, 103), (8, 101), (12, 100), (18, 100)]
LOAN_PRICES = [105, 100, 95]
LOAN_SETTLEMENT = date(2025, 3, 19)


def business_day(day: date, treasury: bool = False) -> date:
    """Roll ``day`` forward over weekends and, for the Treasury, the third Monday of January."""
    while day.weekday() > 4 or (treasury and day.month == 1 and day.weekday() == 0 and 15 <= day.day <= 21):
        day += timedelta(1)
    return day


def discounted(rate: float, cashflows: list[float], times: list[float], frequency: int) -> float:
    """PV of ``cashflows`` at year ``times`` under a periodic ``rate`` compounded ``frequency`` times a year."""
    return sum(
        cashflow * (1 + rate / frequency) ** (-frequency * time)
        for time, cashflow in zip(times, cashflows, strict=True)
    )


def solve(cashflows: list[float], times: list[float], frequency: int, dirty: float) -> tuple[float, float, float]:
    """Return the bisected yield, the 1 bp spread duration and the modified duration at that yield."""
    low, high = -0.2, 0.5
    rate = low
    for _ in range(BISECTIONS):
        rate = (low + high) / 2
        if discounted(rate, cashflows, times, frequency) > dirty:
            low = rate
        else:
            high = rate
    spread_duration = 10000 * (1 - discounted(rate + 0.0001, cashflows, times, frequency) / dirty)
    modified_duration = (
        sum(
            cashflow * time * (1 + rate / frequency) ** (-frequency * time - 1)
            for time, cashflow in zip(times, cashflows, strict=True)
        )
        / dirty
    )
    return rate, spread_duration, modified_duration


def accrual_fraction(left: date, right: date, start: date, frequency: int) -> float:
    """Year fraction of one par-swap period: fixed halves for the 18th, actual/actual annual, else 30/360."""
    if start.day == 18:
        return 0.5 * 119 / 181 if left == start else 0.5
    if frequency == 1:
        return sum(
            (min(right, date(year + 1, 1, 1)) - max(left, date(year, 1, 1))).days
            / (date(year + 1, 1, 1) - date(year, 1, 1)).days
            for year in range(left.year, right.year + 1)
        )
    return ((right.year - left.year) * 360 + (right.month - left.month) * 30 + right.day - left.day) / 360


def par_rate(start: date, end: date, frequency: int) -> float:
    """Par rate (decimal) from ``start`` to ``end`` on the flat 4% curve, schedule stepped back from ``end``."""
    dates = [end]
    for _ in range(30):
        first = dates[0]
        previous = date(
            first.year - 1 if first.month == 1 else first.year,
            7 if frequency == 2 and first.month == 1 else 1,
            first.day,
        )
        if previous <= start:
            break
        dates.insert(0, previous)
    return (1 - exp(-0.04 * (end - start).days / 365)) / sum(
        accrual_fraction(left, right, start, frequency) * exp(-0.04 * (right - start).days / 365)
        for left, right in pairwise([start, *dates])
    )


def bond_cashflows(kind: str, periods: int, call: float) -> list[float]:
    """Cashflows per 100 of original face: level coupons plus redemption, or the amortizing ledger."""
    if kind == "amort":
        cashflows = [(8 + 0.02 * (84 - 8 * index)) for index in range(8)]
        cashflows[-1] += 20
        return cashflows
    cashflows = [2.125] * periods if kind == "treas" else [2.5] * periods
    cashflows[-1] += call
    return cashflows


def bond_case(kind: str, periods: int, clean: float, call: float = 100) -> None:
    """Print yield, z-spread, spread duration, modified duration and i-spread for one bond quote."""
    treasury = kind == "treas"
    settlement = date(2025, 3, 18 if treasury else 19)
    end = date(2025 + periods // 2, 1, 15)
    pay = [
        business_day(date(2025 + (index + 1) // 2, 7 if index % 2 == 0 else 1, 15), treasury)
        for index in range(periods)
    ]
    accrued = 0.0425 * 50 * 62 / 181 if treasury else (0.04 if kind == "amort" else 0.05) * 100 * 64 / 360
    cashflows = bond_cashflows(kind, periods, call)
    dirty = clean + 0.84 * accrued if kind == "amort" else clean + accrued
    yield_times = [(index + (119 / 181 if treasury else 116 / 180)) / 2 for index in range(periods)]
    if kind == "amort" or (kind == "call" and periods != 18):
        yield_times = [
            ((day.year - settlement.year) * 360 + (day.month - settlement.month) * 30 + day.day - settlement.day) / 360
            for day in pay
        ]
    curve_times = [(day - settlement).days / 365 for day in pay]
    street_yield, _, modified_duration = solve(cashflows, yield_times, 2, dirty)
    par = par_rate(settlement, pay[-1] if kind == "call" else end, 1 if kind == "amort" else 2)
    curve_yield, spread_duration, _ = solve(cashflows, curve_times, 2, dirty)
    prefix = f"{kind} clean={clean} periods={periods}"
    print(f"{prefix} street_yield (decimal, semiannual) = {street_yield!r}")
    print(f"{prefix} z_spread_bp (over flat 4% continuous) = {(curve_yield - 2 * expm1(0.02)) * 10000!r}")
    print(f"{prefix} spread_duration (years; 10000 * relative PV fall for +1 bp) = {spread_duration!r}")
    print(f"{prefix} modified_duration (years) = {modified_duration!r}")
    print(f"{prefix} i_spread_bp (street yield less par rate) = {(street_yield - par) * 10000!r}")


def deposit_tenor(start: date) -> float:
    """ACT/360 length of the three-month deposit from the modified-following spot date, SOFR calendar."""
    calendar = ql.UnitedStates(ql.UnitedStates.SOFR)
    spot = calendar.adjust(ql.Date(start.day, start.month, start.year), ql.ModifiedFollowing)
    end = calendar.advance(spot, ql.Period(3, ql.Months), ql.ModifiedFollowing)
    return (end - spot) / 360


def loan_cases() -> None:
    """Print the discount margin and yield of the floating term loan at each quoted price."""
    dates = [date(2025 + index // 4, 1 + 3 * (index % 4), 15) for index in range(25)]
    balance = 15 - 0.1 - 0.15 * 2
    amount = balance
    cashflows = []
    curve_times = []
    yield_times = []
    for index, (left, right) in enumerate(pairwise(dates)):
        index_rate = 0.04 if index == 0 else expm1(0.04 * deposit_tenor(left)) / deposit_tenor(left)
        coupon = balance * (0.0425 + index_rate) * (right - left).days / 360
        principal = 0.15 if index < 23 else balance
        cashflows.append(coupon + principal)
        balance -= principal
        curve_times.append((business_day(right) - LOAN_SETTLEMENT).days / 365)
        yield_times.append((business_day(right) - LOAN_SETTLEMENT).days / 360)
    for price in LOAN_PRICES:
        dirty = amount * (price / 100 + 0.08 * 63 / 360)
        quarterly_yield = solve(cashflows, curve_times, 4, dirty)[0]
        annual_yield = solve(cashflows, yield_times, 1, dirty)[0]
        margin = (quarterly_yield - 4 * expm1(0.01)) * 10000
        print(f"loan price={price} discount_margin_bp (quarterly, over flat 4% continuous) = {margin!r}")
        print(f"loan price={price} yield (decimal, annual compounding on ACT/360 times) = {annual_yield!r}")


def main() -> None:
    """Print every Treasury, amortizing, callable and loan case."""
    for clean in TREASURY_CLEAN_PRICES:
        bond_case("treas", 18, clean)
    bond_case("amort", 8, 97)
    for clean in CALLABLE_CLEAN_PRICES:
        for periods, call in CALL_SCHEDULE:
            bond_case("call", periods, clean, call)
    loan_cases()


if __name__ == "__main__":
    main()
