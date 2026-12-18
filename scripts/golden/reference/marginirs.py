"""Swap delta and SIMM interest-rate margin worksheet for the bilateral margin tests.

Run from the repository root with
``uv run --no-sync python -m scripts.golden.reference.marginirs``.
The script reads no file, imports nothing from the engine and writes nothing.

Reproduces:

- finstack-quant/portfolio/tests/portfolio/margin_bilateral_irs.rs:85 and :86  ``simm_dv01`` of the
  first case, as rounded to six decimals in the comment
- finstack-quant/portfolio/tests/portfolio/margin_bilateral_irs.rs:90  ``twice_initial_margin`` of the
  first case (two netting sets)
- finstack-quant/portfolio/tests/portfolio/margin_bilateral_irs.rs:99  ``initial_margin`` of the
  first case
- finstack-quant/portfolio/src/margin/tests/aggregator.rs:48 and :49  ``simm_dv01`` of the second
  case, as rounded to six decimals in the comment
- finstack-quant/portfolio/src/margin/tests/aggregator.rs:357  ``initial_margin`` and
  ``twice_initial_margin`` of the second case (the 40-day charge)
- finstack-quant-py/tests/test_analyst_margin.py:47  ``initial_margin`` of the second case
- finstack-quant-wasm/tests/facade/margin_parity.test.mjs:924  ``initial_margin`` of the second case

No pin was found in those files for the swap present values or for the separate
discount-curve and projection-curve deltas. The schedule rows are inputs to the
calculation, not pins.

Conventions, all written into this file rather than read from the instrument:

- Swap: USD 10,000,000, accrual dates quarterly from 2024-01-02 to 2029-01-02
  (unadjusted, generated backward). Payment dates are modified-following on
  QuantLib's ``UnitedStates.FederalReserve`` calendar; fixings are two business days
  before the accrual start on that calendar; the index value date is two business days
  after the fixing on ``UnitedStates.SOFR`` and the index end date three months later,
  modified-following on the SOFR calendar. The test comments name the first calendar
  as the instrument's; this script does not read the instrument.
- Floating coupons are simple forwards over the index period on ACT/360, paid on the
  ACT/360 accrual of the unadjusted period. The fixed leg is a flat USD 200,000 every
  second period, with no day count. The value is floating less fixed.
- Curves are flat and continuously compounded: discounting at 4% on ACT/365F to the
  payment date, projection at the case's forward rate with ACT/360 times. Times run
  from the case's reference date.
- Deltas are central differences of plus and minus 1 bp triangular zero-rate bumps
  (``numpy.interp``) at 3M, 6M, 1Y, 2Y, 3Y, 5Y, 7Y and 10Y, halved, on each curve. The
  two curves are netted, 60% of the 7Y delta is added to 5Y and 40% to 10Y.
- Margin: the hard-coded risk weights and tenor correlations below, which the test
  comments describe as ISDA SIMM v2.6 section D.2 regular-volatility USD values. They
  were not traced to the ISDA document here. No concentration or curvature term.

Produced with Python 3.14.8, QuantLib 1.43 and NumPy 2.5.1.
"""

from typing import NamedTuple

import numpy as np
import QuantLib as ql  # type: ignore[import-not-found]  # noqa: N813

PAYMENT_CALENDAR = ql.UnitedStates(ql.UnitedStates.FederalReserve)
INDEX_CALENDAR = ql.UnitedStates(ql.UnitedStates.SOFR)
PERIOD = ql.Period(3, ql.Months)
BUCKETS = [0.25, 0.5, 1, 2, 3, 5, 7, 10]
RISK_WEIGHTS = [90, 71, 66, 66, 64, 60, 60]
CORRELATIONS = [
    0.88,
    0.69,
    0.55,
    0.47,
    0.40,
    0.34,
    0.86,
    0.73,
    0.65,
    0.57,
    0.49,
    0.94,
    0.87,
    0.79,
    0.68,
    0.96,
    0.91,
    0.80,
    0.97,
    0.88,
    0.95,
]
CASES = [(28, 0.04), (20, 0.045)]


class Schedule(NamedTuple):
    """Dates of the swap, one entry per period except ``accrual``, which has the end date as well."""

    accrual: list[ql.Date]
    fixing: list[ql.Date]
    value_start: list[ql.Date]
    value_end: list[ql.Date]
    payment: list[ql.Date]


class Times(NamedTuple):
    """Year fractions of one case and the two accrual vectors shared by both cases."""

    payment: np.ndarray
    value_start: np.ndarray
    value_end: np.ndarray
    accrual: np.ndarray
    index_accrual: np.ndarray


def build_schedule() -> Schedule:
    """Accrual, fixing, index value and payment dates of the twenty quarterly periods."""
    accrual = list(
        ql.Schedule(
            ql.Date(2, 1, 2024),
            ql.Date(2, 1, 2029),
            PERIOD,
            ql.NullCalendar(),
            ql.Unadjusted,
            ql.Unadjusted,
            ql.DateGeneration.Backward,
            False,
        )
    )
    payment = [PAYMENT_CALENDAR.adjust(day, ql.ModifiedFollowing) for day in accrual[1:]]
    fixing = [PAYMENT_CALENDAR.advance(day, -2, ql.Days) for day in accrual[:-1]]
    value_start = [INDEX_CALENDAR.advance(day, 2, ql.Days) for day in fixing]
    value_end = [INDEX_CALENDAR.advance(day, PERIOD, ql.ModifiedFollowing) for day in value_start]
    return Schedule(accrual, fixing, value_start, value_end, payment)


def swap_pv(discount_bump: np.ndarray, projection_bump: np.ndarray, forward_rate: float, times: Times) -> float:
    """PV in USD of floating less fixed under zero-rate bumps at the eight bucket tenors."""
    start_factor = np.exp(-times.value_start * (forward_rate + np.interp(times.value_start, BUCKETS, projection_bump)))
    end_factor = np.exp(-times.value_end * (forward_rate + np.interp(times.value_end, BUCKETS, projection_bump)))
    forward = (start_factor / end_factor - 1) / times.index_accrual
    coupons = 10e6 * times.accrual * forward
    coupons[1::2] -= 200e3
    return coupons @ np.exp(-times.payment * (0.04 + np.interp(times.payment, BUCKETS, discount_bump)))


def print_case(day: int, forward_rate: float, schedule: Schedule) -> None:
    """Print PV, curve deltas, SIMM tenor deltas and the margin for one reference date and forward rate."""
    reference = ql.Date(day, 12, 2023)
    times = Times(
        payment=np.array([date - reference for date in schedule.payment]) / 365,
        value_start=np.array([date - reference for date in schedule.value_start]) / 360,
        value_end=np.array([date - reference for date in schedule.value_end]) / 360,
        accrual=np.diff([date.serialNumber() for date in schedule.accrual]) / 360,
        index_accrual=np.array([
            end - start for start, end in zip(schedule.value_start, schedule.value_end, strict=True)
        ])
        / 360,
    )
    zeros = np.zeros(8)
    prefix = f"reference={reference.ISO()} forward_rate={forward_rate}"
    print(f"{prefix} swap_pv (USD) = {float(swap_pv(zeros, zeros, forward_rate, times))!r}")
    bumps = 1e-4 * np.eye(8)
    discount_delta = np.array([
        (swap_pv(bump, zeros, forward_rate, times) - swap_pv(-bump, zeros, forward_rate, times)) / 2 for bump in bumps
    ])
    projection_delta = np.array([
        (swap_pv(zeros, bump, forward_rate, times) - swap_pv(zeros, -bump, forward_rate, times)) / 2 for bump in bumps
    ])
    tenors = "3M, 6M, 1Y, 2Y, 3Y, 5Y, 7Y, 10Y"
    print(f"{prefix} discount_dv01 (USD per bp; {tenors}) = {discount_delta.tolist()!r}")
    print(f"{prefix} projection_dv01 (USD per bp; {tenors}) = {projection_delta.tolist()!r}")
    delta = discount_delta + projection_delta
    delta[5] += 0.6 * delta[6]
    delta[6] = delta[7] + 0.4 * delta[6]
    delta = delta[:7]
    print(f"{prefix} simm_dv01 (USD per bp; 3M, 6M, 1Y, 2Y, 3Y, 5Y, 10Y) = {delta.tolist()!r}")
    weighted = delta * RISK_WEIGHTS
    correlation = np.eye(7)
    correlation[np.triu_indices(7, 1)] = CORRELATIONS
    correlation += np.triu(correlation, 1).T
    margin = np.sqrt(weighted @ correlation @ weighted)
    print(f"{prefix} initial_margin (USD) = {float(margin)!r}")
    print(f"{prefix} twice_initial_margin (USD) = {float(2 * margin)!r}")


def main() -> None:
    """Print the schedule and both margin cases."""
    schedule = build_schedule()
    rows = zip(
        schedule.accrual[:-1], schedule.fixing, schedule.value_start, schedule.value_end, schedule.payment, strict=True
    )
    for index, row in enumerate(rows, 1):
        dates = " ".join(date.ISO() for date in row)
        print(f"period {index} (accrual start, fixing, index start, index end, payment) = {dates}")
    for day, forward_rate in CASES:
        print_case(day, forward_rate, schedule)


if __name__ == "__main__":
    main()
