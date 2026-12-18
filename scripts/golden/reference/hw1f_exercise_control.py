"""Hull-White finite-difference worksheet for the five single-factor exercise-window bonds.

Run from the repository root with
``uv run --no-sync python -m scripts.golden.reference.hw1f_exercise_control``
(about 2 seconds). The script reads no file, imports nothing from the engine
and writes nothing. QuantLib is used only for the calendar roll and the
30/360 day count. Values are in USD per 100 of face.

Reproduces (finstack-quant/valuations/fixed-income/tests/bond/exercise_grid.rs, tolerance 0.01 each;
the pin is the 16-steps-per-day column, the 4-steps-per-day column is a step-size recheck and is not pinned):

- :147  ``109.541_931_086_627_29`` = PAR-CALL-WINDOW (this script prints 109.54193108662723, 5.7e-14 below)
- :156  ``109.598_694_234_889_31`` = STEP-DOWN-CALLS (printed value identical)
- :165  ``105.008_874_183_037_4`` = PUT-WINDOW (this script prints 105.00887418303735, 5.7e-14 below)
- :174  ``101.783_640_359_773_86`` = MOIC-FLOOR (printed value identical)
- :183  ``105.025_288_658_209_75`` = XIRR-FLOOR (this script prints 105.02528865820976, 1.4e-14 above)

Three of the five literals therefore differ from this script's output in the
last digit or two. The original worksheet printed the same digits as
this script on the same machine, so the literals were not taken from this
exact run; the gaps are far inside the 0.01 tolerance.

Does not reproduce: the sixth case of the same table (RATES-CREDIT-CALL, :192),
which is ``credit_grid_reference``, and the ``strike`` and ``yield_rate``
columns of the table.

Model, as written in this file:

- Valuation date 2025-03-17. Discount curve ``USD-OIS`` of ``market()`` in the
  test file: knots (0, 1), (1, 0.98), (2, 0.96), (5, 0.88), (10, 0.70),
  (30, 0.40) from 2025-01-01 in ACT/365 time, monotone-convex (Hagan-West)
  interpolation with the forward adjustment integrated in closed form. Node
  forwards are the interval-weighted averages of the adjacent segment
  forwards, extrapolated at the two ends, with no positivity clamp.
- Hull-White volatility 0.01 and mean reversion 0.03 (``bond()`` in the test
  file). The short rate is ``x + f(0, t) + sigma^2 * (1 - exp(-k * t))^2 / (2 * k^2)``.
  The deterministic part is applied once per day by exact integration; the
  remaining Ornstein-Uhlenbeck pricing equation is stepped explicitly with
  centred differences on a grid of half-width 0.225 in ``x`` and spacing
  ``sigma * sqrt(2 * dt)``, with the edge values copied from their neighbours.
- Bonds: fixed semiannual coupons on 1 January and 1 July from 2025-01-01,
  30/360 US accrual, paid Modified Following on the QuantLib Federal Reserve
  calendar. Exercise is tested every calendar day in the window: the value is
  capped at the strike for a call or a return floor and floored for the put.
  The strike is par plus accrued, plus the step-down premium (2 before 2028,
  1 in 2028), or for the two return floors the larger of par plus accrued and
  the amount that lifts the holder to 1.10 times face (MOIC, less coupons
  paid) or to a 6% annually compounded ACT/365 return from issue (XIRR, less
  coupons compounded at 6%).
- A final payment rolled past the contractual maturity is carried back to the
  maturity date by the curve's forward discount factor between the two dates.

Hard-coded here, not derived:

- 16 (and 4) explicit steps per day and the 0.225 grid half-width, which are
  this script's own choices; the two columns differ by up to 1.3e-4 and
  neither is claimed to be converged;
- the daily discount ratio ``D[j + 1] / D[j]`` is taken from the curve at
  ``j`` days from its 2025-01-01 base, not at ``j`` days from the valuation
  date (75 days later), while the Hull-White convexity term and the rolled
  final payment are measured from the valuation date;
- between a coupon date and its rolled payment date the full unpaid coupon
  stays in the accrued part of the strike, next to the new period's accrual.

Produced with Python 3.14.8, numpy 2.5.1 and QuantLib 1.43 (float64 throughout).
"""

from dataclasses import dataclass
from datetime import date, timedelta
from itertools import pairwise
import math

import numpy as np
import QuantLib as ql  # type: ignore[import-not-found]  # noqa: N813

CALENDAR = ql.UnitedStates(ql.UnitedStates.FederalReserve)
DAY_COUNT = ql.Thirty360(ql.Thirty360.USA)
ISSUE = date(2025, 1, 1)
TRADE = date(2025, 3, 17)
OFFSET = (TRADE - ISSUE).days
SIGMA = 0.01
MEAN_REVERSION = 0.03
HALF_WIDTH = 0.225
STEPS_PER_DAY = (4, 16)
PAR = 100
MOIC_TARGET = 110
XIRR_GROWTH = 1.06
STEP_DOWN_YEAR = 2029
BALANCED = 2
KNOT_TIMES = np.array([0.0, 1.0, 2.0, 5.0, 10.0, 30.0])
KNOT_DISCOUNTS = np.array([1.0, 0.98, 0.96, 0.88, 0.70, 0.40])
INTERVALS = np.diff(KNOT_TIMES)
SEGMENT_FORWARDS = -np.diff(np.log(KNOT_DISCOUNTS)) / INTERVALS
INTERIOR_NODES = (INTERVALS[1:] * SEGMENT_FORWARDS[:-1] + INTERVALS[:-1] * SEGMENT_FORWARDS[1:]) / (
    INTERVALS[1:] + INTERVALS[:-1]
)
NODE_FORWARDS = np.r_[
    1.5 * SEGMENT_FORWARDS[0] - 0.5 * INTERIOR_NODES[0],
    INTERIOR_NODES,
    1.5 * SEGMENT_FORWARDS[-1] - 0.5 * INTERIOR_NODES[-1],
]


@dataclass(frozen=True)
class ExerciseCase:
    """Contract terms of one exercise-window bond; ``rule`` selects the strike and the exercise side."""

    name: str
    rule: str
    maturity_year: int
    semiannual_coupon: float
    window_start_year: int
    window_end_year: int


@dataclass(frozen=True)
class Schedule:
    """Maturity, accrual dates and rolled coupon payments of one bond."""

    maturity: date
    accrual: list[date]
    coupons: list[tuple[date, float]]
    payment: dict[date, float]


CASES = (
    ExerciseCase("PAR-CALL-WINDOW", "par_call", 2035, 2.5, 2030, 2035),
    ExerciseCase("STEP-DOWN-CALLS", "step_down", 2035, 3.0, 2027, 2035),
    ExerciseCase("PUT-WINDOW", "put", 2035, 1.5, 2028, 2030),
    ExerciseCase("MOIC-FLOOR", "moic", 2030, 1.5, 2026, 2029),
    ExerciseCase("XIRR-FLOOR", "xirr", 2032, 2.0, 2027, 2032),
)


def ql_date(day: date) -> ql.Date:
    """Convert a ``datetime.date`` to a QuantLib date."""
    return ql.Date(day.day, day.month, day.year)


def roll(day: date) -> date:
    """Payment date: ``day`` rolled Modified Following on the Federal Reserve calendar."""
    return CALENDAR.adjust(ql_date(day), ql.ModifiedFollowing).to_date()


def build_schedule(case: ExerciseCase) -> Schedule:
    """Semiannual accrual dates from issue to maturity with the coupon paid on each rolled date."""
    maturity = date(case.maturity_year, 1, 1)
    accrual = (
        [ISSUE]
        + [date(year, 7, 1) for year in range(2025, maturity.year)]
        + [date(year, 1, 1) for year in range(2026, maturity.year + 1)]
    )
    accrual.sort()
    coupons = [(roll(day), case.semiannual_coupon) for day in accrual[1:]]
    return Schedule(maturity=maturity, accrual=accrual, coupons=coupons, payment=dict(coupons))


def strike(case: ExerciseCase, schedule: Schedule, day: date) -> float | None:
    """Exercise amount per 100 face on ``day``, or ``None`` outside the exercise window."""
    if not (date(case.window_start_year, 1, 1) <= day <= date(case.window_end_year, 1, 1)):
        return None
    interest = case.semiannual_coupon
    accrued = sum(
        interest * DAY_COUNT.dayCount(ql_date(start), ql_date(min(day, end))) / 180
        for start, end in pairwise(schedule.accrual)
        if start <= day < roll(end)
    )
    if case.rule == "moic":
        return max(PAR + accrued, MOIC_TARGET - sum(amount for paid, amount in schedule.coupons if paid <= day))
    if case.rule == "xirr":
        return max(
            PAR + accrued,
            PAR * (XIRR_GROWTH) ** ((day - ISSUE).days / 365)
            - sum(
                amount * XIRR_GROWTH ** ((day - paid).days / 365) for paid, amount in schedule.coupons if paid <= day
            ),
        )
    return PAR + accrued + (max(0, STEP_DOWN_YEAR - day.year) if case.rule == "step_down" else 0)


def integrated_adjustment(x: float, left: float, right: float) -> float:
    """Integral from 0 to ``x`` of the Hagan-West forward adjustment over a unit segment.

    Args:
        x: fraction of the segment, between 0 and 1.
        left: node forward at the segment start minus the segment forward.
        right: node forward at the segment end minus the segment forward.

    Returns:
        The integrated adjustment, in units of the segment length.
    """
    if left * right < 0 and 1 / BALANCED <= abs(left / right) <= BALANCED:
        return left * x * (1 - x) ** 2 - right * x * x * (1 - x)
    if left * right < 0:
        if abs(left) > abs(right):
            return -integrated_adjustment(1 - x, right, left)
        u = 1 + 3 * left / (right - left)
        return left * x + max(0.0, x - u) ** 3 * (right - left) / (3 * (1 - u) ** 2)
    if left == 0.0 or right == 0.0:
        return 0.0
    u = right / (left + right)
    if x > u:
        return -integrated_adjustment(1 - x, right, left)
    a = -left * u
    return a * x + (left - a) * u * (1 - (1 - x / u) ** 3) / 3


def zero(t: float) -> float:
    """USD-OIS discount factor at ``t`` years from the curve base 2025-01-01."""
    j = np.searchsorted(KNOT_TIMES, t, "right") - 1
    x = (t - KNOT_TIMES[j]) / INTERVALS[j]
    left = NODE_FORWARDS[j] - SEGMENT_FORWARDS[j]
    right = NODE_FORWARDS[j + 1] - SEGMENT_FORWARDS[j]
    return KNOT_DISCOUNTS[j] * math.exp(
        -INTERVALS[j] * (SEGMENT_FORWARDS[j] * x + integrated_adjustment(x, left, right))
    )


def forward_discount(days: float, shift: float) -> float:
    """Discount factor over ``days`` starting ``shift`` days after the curve base, ACT/365."""
    return zero((days + shift) / 365) / zero(shift / 365)


def pde_value(case: ExerciseCase, steps_per_day: int) -> float:
    """Value per 100 face at the valuation date by the explicit scheme with ``steps_per_day`` steps a day."""
    schedule = build_schedule(case)
    payment = schedule.payment
    days = (schedule.maturity - TRADE).days
    dt = 1 / (365 * steps_per_day)
    sigma = SIGMA
    k = MEAN_REVERSION
    dx = sigma * (2 * dt) ** 0.5
    x = dx * np.arange(-int(HALF_WIDTH / dx), int(HALF_WIDTH / dx) + 1)
    z = -x * k * dt / dx
    down = 0.25 - 0.5 * z
    up = 0.25 + 0.5 * z
    curve = np.array([forward_discount(t, 0) for t in range(days + 1)])
    t = np.arange(days + 1) / 365
    convexity = 0.5 * (sigma / k) ** 2 * (t - 2 * (1 - np.exp(-k * t)) / k + (1 - np.exp(-2 * k * t)) / (2 * k))
    term = roll(schedule.maturity)
    lag = forward_discount((term - TRADE).days, OFFSET) / forward_discount(days, OFFSET)
    v = (PAR + payment[term]) * lag * np.ones(len(x))
    half = 0.5 - x * dt
    limit = np.maximum if case.rule == "put" else np.minimum
    for j in range(days - 1, -1, -1):
        day = TRADE + timedelta(days=j)
        for _ in range(steps_per_day):
            v[1:-1] = v[:-2] * down[1:-1] + v[1:-1] * half[1:-1] + v[2:] * up[1:-1]
            v[0] = v[1]
            v[-1] = v[-2]
        v *= np.exp(convexity[j] - convexity[j + 1]) * curve[j + 1] / curve[j]
        barrier = strike(case, schedule, day)
        if barrier is not None:
            v = limit(v, barrier)
        if day in payment:
            v += payment[day]
    return v[len(x) // 2]


def main() -> None:
    """Print each bond's value at 4 and at 16 explicit steps per day."""
    for case in CASES:
        for steps_per_day in STEPS_PER_DAY:
            print(
                f"{case.name}: value at {steps_per_day} steps per day (USD per 100 face) = "
                f"{float(pde_value(case, steps_per_day))!r}"
            )


if __name__ == "__main__":
    main()
