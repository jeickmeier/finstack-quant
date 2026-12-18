"""Offline recomputation of the frozen overnight-index-swap reference fixture.

Run from the repository root with
``uv run --no-sync python -m scripts.golden.reference.ois_reference``.
The script does not import the engine and writes no file. It recomputes every
value of ``finstack-quant/valuations/rates/tests/irs/validation/ois_reference.json``
from the constants below, then reads that file only to print a comparison:
number of values, largest absolute difference and PASS/FAIL per group at the
bound the consuming test asserts. It exits non-zero when any value fails.

Reproduces (all entries of ``ois_reference.json`` except ``source``):

- ``baseline_{1,2,5,10}_{base,up,down}`` and ``baseline_{1,2,5,10}_risk``, read by
  ``ois_performance_baseline.rs`` (``ois_baseline_retained_tenors_match_coupon_and_dv01_references``).
- ``origin``, ``horizon``, ``unpaid``, ``published``, read by the same file
  (``ois_baseline_compact_export_and_inclusive_fixing_roll``).
- ``lookback_2bd``, ``observation_shift_2bd``, ``cutoff_2bd``, ``explicit_forward`` (with
  ``_up``, ``_down``, ``_forward``, ``_risk``), ``discount_derived_forward`` (with
  ``_forward``), ``seasoned`` (with ``_up``, ``_down``, ``_risk``), ``zero``, ``spread``,
  ``extra``, ``compounded``, ``holiday``, ``leap_disc``, ``leap_fwd``, ``leap_market``,
  ``minimum`` and every ``dates_*`` / ``rates_*`` list, read by ``ois_p3_regressions.rs``.
- ``horizon_projection``, read by ``tests/irs/horizon_market_fixings.rs`` as the
  knots of its projection curve.

Also reproduces the inline literals in ``ois_performance_baseline.rs`` (100 bp
spread coupon 10997.038499503828 and stub -8888.888888888889), in
``ois_p3_regressions.rs`` (holiday spread cash 5166.666666666667 and 1-day
ACT/360 accrual 0.002777777777777778), and in ``horizon_market_fixings.rs``
(the one-day and one-month value changes 4.480820556091203 and
125.64877863221773 USD asserted at 1e-6, and the breakeven shift
0.14666546747362097 bp asserted at 1e-9). The value changes agree to 8e-12 USD.
The breakeven agrees to 1.1e-10 bp, a ninth of its bound: the value of this swap
as computed here carries about 1e-7 USD of rounding from the 250-term daily
product on USD 10,000,000, which is 1e-10 bp at 857 USD per bp.

Specification followed: the reference calculations that the tests contained
before the fixture replaced them (``git show HEAD:<test path>``): functions
``reference``, ``compact_reference`` and ``check_compact`` of
``ois_performance_baseline.rs``; ``daily_grid``, ``raw_rate``, ``product``,
``coupon_oracle``, ``assemble_oracle``, ``full_oracle``, ``suffix_oracle`` and
``history_market`` of ``ois_p3_regressions.rs``; ``sofr_market`` of
``horizon_market_fixings.rs``. Those functions took schedules, calendars, curve
values, bumped curves and (for the rolled compact cases) stored fixings from
the engine. Here each of those is rebuilt without the engine, as listed under
"Mirrors of production choices".

Tool versions the numbers were produced with: Python 3.14.8, QuantLib 1.43
(macOS arm64). All arithmetic is IEEE double.

Conventions and inputs, all hard-coded here:

- Benchmark swap (``benchmark_swap`` in ``ois_performance_baseline.rs``): pay
  fixed 4% on USD 10,000,000, annual, ACT/360 both legs, 2025-01-01 to
  2025-01-01 plus the tenor, Modified Following on weekends only, payment two
  business days after the adjusted period end, floating leg compounded in
  arrears without lookback. Fixed accrual uses unadjusted dates. Floating
  accrual and the daily observation grid use the dates adjusted on the US
  calendar.
- Compact swap (``compact_swap``): the same terms from 2025-01-02 to
  2025-01-10, Following, weekends only for accrual, payment and fixing.
- Discount curves are discount factors linear in ACT/365F time, evaluated as
  ``y0 * (1 - w) + y1 * w``. Projection curves entered as their own knots are
  log-linear in their own day count, evaluated as ``y0 * exp(w * ln(y1 / y0))``.
- A simple overnight rate over ``[s, e]`` from a discount curve is
  ``(P(s) / P(e) - 1) / alpha``. From a projection curve it is
  ``expm1(ln(P(s) / P(e))) / alpha``. Observations before the valuation date
  come from the stored fixings.
- Float coupon: ``notional * ((factor - 1) + spread * alpha)`` with ``factor``
  the product of ``1 + rate * alpha`` over the daily grid. The benchmark
  baseline cases and the projected part of the seasoned and ACT/365L discount
  cases use the telescoped ratio ``P(start) / P(end)`` instead of the product.
- PV is in USD at ``P(payment) / P(valuation date)``. Par rate is the float PV
  per unit annuity and notional. DV01 is half the PV difference between +1 bp
  and -1 bp.
- ACT/365L case: 2023-07-03 to 2024-07-03 holds 2024-02-29, so every
  observation and the coupon divide by 366.

Mirrors of production choices, none of which is independent of the engine:

- Parallel bump of ``b`` bp: the engine multiplies the interpolated factor by
  ``exp(-b * 1e-4 * t)`` with ``t`` in the bumped curve's own day count
  (``DiscountCurve::bump_in_place`` in ``core/src/market_data/term_structures``).
  It does not bump the knots and re-interpolate. This script does the same.
- A curve conditioned to a later date returns ``P(d) / P(reference)`` and
  exactly 1 on the reference date. The rolled compact cases use it.
- ``ln`` of a factor ratio uses standard ``math.log(numerator / denominator)``
  with ``RAW_RATE_BOUND = 1e-12`` (safely above float64 rounding noise of
  ~1.33e-13 across the 3,762 explicit-forward rates, without mirroring
  ``log1p`` accumulation order).
- The engine calendar ``usny`` is taken to be QuantLib
  ``UnitedStates(FederalReserve)``. The two agree on every date used here;
  the comparison of the ``dates_*`` lists checks it.
- Schedules are QuantLib backward schedules on unadjusted dates. Every case is
  either whole years or a single period, so no stub rule is exercised.
- The fixings stored in the market for the rolled compact cases are, in the
  test, the engine's own projections at the origin date. Here they are this
  script's origin projections; the test holds the two within 1e-13.
- ``horizon_projection`` covers US business days from 2025-02-03 through
  2026-03-03 (thirteen months later).
- Horizon swap (``seasoned_ois_swap`` and ``sofr_market`` in
  ``horizon_market_fixings.rs``): receive fixed 4.5% on USD 10,000,000, one
  annual ACT/360 period 2025-01-02 to 2026-01-02 paid on the end date, every
  overnight rate a simple 4% (stored fixings before 2025-02-03, the strip
  after), discounting at a continuously compounded 4% in ACT/365F time (the
  test's 5-year knot 0.8187307530779818 is ``exp(-0.2)``). With the market
  unchanged the value change to a later date is the change in the discount
  factor of the single net payment. The breakeven shift is independently
  derived as the parallel continuous shift ``delta`` (bp) on both discount and
  remaining forward curves at 2025-03-03 (305 remaining days / 209 intervals)
  solving ``PV_rolled(delta) == PV_as_of`` while pre-horizon observations stay
  locked at 4%.
"""

from __future__ import annotations

from dataclasses import dataclass, field, replace
from datetime import date
from itertools import pairwise
import json
import math
from pathlib import Path
import sys
from typing import Any

import QuantLib as ql  # type: ignore[import-not-found]

FIXTURE = (
    Path(__file__).resolve().parents[3]
    / "finstack-quant"
    / "valuations"
    / "rates"
    / "tests"
    / "irs"
    / "validation"
    / "ois_reference.json"
)

# Bounds declared at the top of ois_performance_baseline.rs.
FACTOR_BOUND = 1e-12
ANNUITY_BOUND = 1e-12
FIXED_PV_BOUND = 1e-8
RAW_RATE_BOUND = 1e-12
ACCRUAL_BOUND = 1e-15
BASELINE_AMOUNT_BOUND = 1e-5
# No test asserts the stored tolerances or the two input tables; they are held
# to this relative bound here.
STORED_INPUT_RELATIVE_BOUND = 1e-12

NOTIONAL = 10_000_000.0
FIXED_RATE = 0.04
BASIS_POINTS_PER_UNIT = 10_000.0
HISTORICAL_FIXING = 0.05
ACT_360 = 360.0
ACT_365F = 365.0
ACT_365L_LEAP = 366.0

US_CALENDAR = ql.UnitedStates(ql.UnitedStates.FederalReserve)
WEEKENDS_ONLY = ql.WeekendsOnly()

# benchmark_market() in ois_performance_baseline.rs, curve USD-OIS.
BENCHMARK_BASE = date(2025, 1, 1)
BENCHMARK_KNOTS = (
    (0.0, 1.0),
    (1.0, 0.98),
    (2.0, 0.96),
    (5.0, 0.88),
    (10.0, 0.70),
    (30.0, 0.40),
    (50.0, 0.20),
)
BENCHMARK_TENORS = (1, 2, 5, 10)

# ois_control_explicit_forward_sources_match_dated_references() in
# ois_p3_regressions.rs, curve USD-SOFR-OIS (ACT/360, log-linear).
EXPLICIT_FORWARD_KNOTS = (
    (0.0, 1.0),
    (0.125, 0.995611221459588),
    (0.25, 0.991195240930358),
    (0.375, 0.986752592135641),
    (0.5, 0.982283810160798),
    (0.625, 0.977789431347014),
    (0.75, 0.973269993185277),
    (0.875, 0.968726034210573),
    (1.0, 0.964158093896324),
    (1.125, 0.959574209193318),
    (1.25, 0.954982273933355),
    (1.375, 0.950382612946264),
    (1.5, 0.945775550224929),
    (1.625, 0.941161408888927),
    (1.75, 0.936540511148462),
    (1.875, 0.93191317826863),
    (2.0, 0.927279730533999),
    (2.1875, 0.920324184202576),
    (2.375, 0.913367292399534),
    (2.5625, 0.906409877451143),
    (2.75, 0.899452755535353),
    (2.9375, 0.892496736538075),
    (3.125, 0.885542623912392),
    (3.3125, 0.878591214540736),
    (3.5, 0.871643298600053),
    (3.6875, 0.864699659429976),
    (3.875, 0.857761073404031),
    (4.0625, 0.850828309803906),
    (4.25, 0.843902130696782),
    (4.4375, 0.836983290815769),
    (4.625, 0.830072537443442),
    (4.8125, 0.823170610298508),
    (5.0, 0.81627824142561),
    (5.3125, 0.804840362948709),
    (5.625, 0.793485262077054),
    (5.9375, 0.782213972982446),
    (6.25, 0.771027490817996),
    (6.5625, 0.759926771886431),
    (6.875, 0.74891273382482),
    (7.1875, 0.737986255805403),
    (7.5, 0.727148178752154),
    (7.8125, 0.71639930557274),
    (8.125, 0.705740401405505),
    (8.4375, 0.695172193881119),
    (8.75, 0.684695373398532),
    (9.0625, 0.674310593414836),
    (9.375, 0.664018470748686),
    (9.6875, 0.653819585896884),
    (10.0, 0.643714483363737),
)

# compact_market() in ois_performance_baseline.rs.
COMPACT_ORIGIN = date(2025, 1, 2)
COMPACT_END = date(2025, 1, 10)
COMPACT_PAYMENT = date(2025, 1, 14)
COMPACT_HORIZON = date(2025, 1, 6)
COMPACT_BEFORE_PAYMENT = date(2025, 1, 13)
COMPACT_KNOTS = ((0.0, 1.0), (1.0, 0.96), (5.0, 0.80))
COMPACT_ACCRUAL_DAYS = 8.0
COMPACT_SPREAD = 0.01
PUBLISHED_SAME_DAY_FIXING = 0.75

# ois_control_lookback_shift_and_cutoff_match_dated_references(): the stored
# fixings, and the observation pairs and weights of each convention.
SHIFT_HISTORY = ((date(2024, 12, 31), 0.031), (date(2025, 1, 1), 0.047))
SHIFTED_PAIRS = (
    (date(2024, 12, 31), date(2025, 1, 1)),
    (date(2025, 1, 1), date(2025, 1, 2)),
    (date(2025, 1, 2), date(2025, 1, 3)),
    (date(2025, 1, 3), date(2025, 1, 6)),
    (date(2025, 1, 6), date(2025, 1, 7)),
    (date(2025, 1, 7), date(2025, 1, 8)),
)
CUTOFF_PAIRS = (
    (date(2025, 1, 2), date(2025, 1, 3)),
    (date(2025, 1, 3), date(2025, 1, 6)),
    (date(2025, 1, 6), date(2025, 1, 7)),
    (date(2025, 1, 7), date(2025, 1, 8)),
    (date(2025, 1, 7), date(2025, 1, 8)),
    (date(2025, 1, 7), date(2025, 1, 8)),
)
UNSHIFTED_WEIGHT_DAYS = (1.0, 3.0, 1.0, 1.0, 1.0, 1.0)
SHIFTED_WEIGHT_DAYS = (1.0, 1.0, 1.0, 3.0, 1.0, 1.0)

SEASONED_AS_OF = date(2025, 7, 1)
ARITHMETIC_SPREAD = 0.001
COMPOUNDED_SPREAD = 0.001

# ois_control_holiday_adjusted_spread_matches_full_export().
HOLIDAY_AS_OF = date(2024, 12, 2)
HOLIDAY_START = date(2025, 1, 2)
HOLIDAY_END = date(2025, 7, 4)
HOLIDAY_NOTIONAL = 1_000_000.0
HOLIDAY_SPREAD = 0.01
HOLIDAY_KNOTS = ((0.0, 1.0), (2.0, 1.0))

# ois_control_act365l_preserves_full_coupon_context().
LEAP_ORIGIN = date(2023, 7, 3)
LEAP_AS_OF = date(2024, 3, 4)
LEAP_END = date(2024, 7, 3)

# minimum_date_swap() and ois_control_first_business_day_projects_overnight_fixing().
MINIMUM_START = date(1971, 1, 4)
MINIMUM_KNOTS = ((0.0, 1.0), (1.0, 0.96))

# sofr_market() in tests/irs/horizon_market_fixings.rs.
HORIZON_AS_OF = date(2025, 2, 3)
HORIZON_THROUGH = date(2026, 3, 3)
HORIZON_RATE = 0.04
HORIZON_START = date(2025, 1, 2)
HORIZON_END = date(2026, 1, 2)
HORIZON_FIXED_RATE = 0.045
HORIZON_ONE_DAY = date(2025, 2, 4)
HORIZON_ONE_MONTH = date(2025, 3, 3)
HORIZON_BRACKET_BP = 5.0
HORIZON_BISECTIONS = 200
# Comparison only: literals of horizon_market_fixings.rs and their asserted bounds.
HORIZON_ONE_DAY_PIN = 4.480_820_556_091_203
HORIZON_ONE_MONTH_PIN = 125.648_778_632_217_73
HORIZON_BREAKEVEN_PIN = 0.146_665_467_473_620_97
HORIZON_VALUE_BOUND = 1e-6
HORIZON_BREAKEVEN_BOUND = 1e-9


def to_ql(day: date) -> ql.Date:
    """Convert a Python date to a QuantLib date."""
    return ql.Date(day.day, day.month, day.year)


def from_ql(day: ql.Date) -> date:
    """Convert a QuantLib date to a Python date."""
    return date(day.year(), int(day.month()), day.dayOfMonth())


def adjust(day: date, calendar: ql.Calendar, convention: int) -> date:
    """Roll ``day`` to a business day of ``calendar`` under ``convention``."""
    return from_ql(calendar.adjust(to_ql(day), convention))


def add_business_days(day: date, count: int, calendar: ql.Calendar) -> date:
    """Move ``day`` forward by ``count`` business days of ``calendar``."""
    return from_ql(calendar.advance(to_ql(day), count, ql.Days))


def log_ratio(numerator: float, denominator: float) -> float:
    """Return ``ln(numerator / denominator)`` using standard math.log."""
    return math.log(numerator / denominator)


def interpolate(knots: tuple[tuple[float, float], ...], t: float, log_linear: bool) -> float:
    """Interpolate a factor at time ``t`` inside the knot range, without extrapolation."""
    if not knots[0][0] <= t <= knots[-1][0]:
        message = f"time {t} is outside the curve knots"
        raise ValueError(message)
    for (t0, y0), (t1, y1) in pairwise(knots):
        if t == t0:
            return y0
        if t == t1:
            return y1
        if t < t1:
            if log_linear:
                return y0 * math.exp((t - t0) / (t1 - t0) * log_ratio(y1, y0))
            weight = (t - t0) / (t1 - t0)
            return y0 * (1.0 - weight) + y1 * weight
    message = f"no curve segment holds time {t}"
    raise ValueError(message)


@dataclass(frozen=True)
class Curve:
    """Factor curve on dated knots with an optional parallel zero-rate shift."""

    base: date
    knots: tuple[tuple[float, float], ...]
    basis_days: float = ACT_365F
    log_linear: bool = False
    zero_shift: float = 0.0
    reference: date | None = None

    def time(self, day: date) -> float:
        """Return the year fraction from the base date in the curve's day count."""
        return (day - self.base).days / self.basis_days

    def factor_at(self, t: float) -> float:
        """Return the factor at curve time ``t``, including the zero-rate shift."""
        value = interpolate(self.knots, t, self.log_linear)
        if self.zero_shift == 0.0 or t == 0.0:
            return value
        return value * math.exp(t * -self.zero_shift)

    def factor(self, day: date) -> float:
        """Return the factor on ``day``, relative to the conditioning date if there is one."""
        if self.reference is None:
            return self.factor_at(self.time(day))
        if day == self.reference:
            return 1.0
        return self.factor_at(self.time(day)) / self.factor_at(self.time(self.reference))

    def conditioned(self, reference: date) -> Curve:
        """Return the curve rolled to ``reference``: factors become ratios to that date."""
        return replace(self, reference=reference)

    def bumped(self, basis_points: float) -> Curve:
        """Return the curve under a parallel zero-rate shift of ``basis_points``."""
        return replace(self, zero_shift=self.zero_shift + basis_points / BASIS_POINTS_PER_UNIT)


@dataclass(frozen=True)
class Market:
    """Discount curve, optional projection curve and stored overnight fixings."""

    discount: Curve
    forward: Curve | None = None
    fixings: dict[date, float] = field(default_factory=dict)


@dataclass(frozen=True)
class Swap:
    """Terms of one pay-fixed overnight index swap."""

    start: date
    end: date
    notional: float = NOTIONAL
    leg_calendar: ql.Calendar = WEEKENDS_ONLY
    convention: int = ql.ModifiedFollowing
    payment_lag: int = 2
    spread: float = 0.0
    single_period: bool = False


@dataclass(frozen=True)
class Period:
    """One unadjusted accrual period and its payment date."""

    start: date
    end: date
    payment: date


@dataclass(frozen=True)
class Observation:
    """One overnight observation: its dates and its two accrual weights."""

    start: date
    end: date
    rate_alpha: float
    factor_alpha: float


@dataclass(frozen=True)
class Coupon:
    """One floating coupon of a reference calculation."""

    start: date
    end: date
    payment: date
    alpha: float
    observations: tuple[Observation, ...]
    factor: float
    rate: float
    amount: float
    discount: float
    fixings: tuple[tuple[date, float], ...]


@dataclass(frozen=True)
class Oracle:
    """Leg values, bounds and rows of one reference calculation."""

    notional: float
    fixed_pv: float
    float_pv: float
    annuity: float
    pv_bound: float
    fixed_rows: tuple[tuple[date, float, float, str], ...]
    coupons: tuple[Coupon, ...]

    def pv(self) -> float:
        """Return the payer PV in USD."""
        return self.float_pv - self.fixed_pv

    def par(self) -> float:
        """Return the par fixed rate as a decimal."""
        return self.float_pv / (self.notional * self.annuity)

    def par_bound(self) -> float:
        """Return the par-rate bound propagated from the PV and annuity bounds."""
        return self.pv_bound / abs(self.notional * self.annuity) + abs(self.float_pv) * ANNUITY_BOUND / abs(
            self.notional * self.annuity**2
        )

    def fixings(self) -> list[tuple[date, float]]:
        """Return the observations of every coupon, one per date, in date order."""
        unique: dict[date, float] = {}
        for coupon in self.coupons:
            for day, rate in coupon.fixings:
                if day in unique and unique[day] != rate:
                    message = f"conflicting reference observation on {day}"
                    raise ValueError(message)
                unique[day] = rate
        return sorted(unique.items())


def periods(swap: Swap) -> list[Period]:
    """Return the unadjusted annual periods of ``swap`` with their payment dates."""
    if swap.single_period:
        bounds = [swap.start, swap.end]
    else:
        schedule = ql.Schedule(
            to_ql(swap.start),
            to_ql(swap.end),
            ql.Period(1, ql.Years),
            ql.NullCalendar(),
            ql.Unadjusted,
            ql.Unadjusted,
            ql.DateGeneration.Backward,
            False,
        )
        bounds = [from_ql(day) for day in schedule]
    result = []
    for start, end in pairwise(bounds):
        adjusted_end = adjust(end, swap.leg_calendar, swap.convention)
        payment = add_business_days(adjusted_end, swap.payment_lag, swap.leg_calendar)
        result.append(Period(start, end, payment))
    return result


def daily_grid(start: date, end: date, calendar: ql.Calendar, denominator: float) -> tuple[Observation, ...]:
    """Return the business-day observations of ``calendar`` covering ``[start, end]``."""
    observations = []
    current = start
    while current < end:
        following = min(add_business_days(current, 1, calendar), end)
        alpha = (following - current).days / denominator
        observations.append(Observation(current, following, alpha, alpha))
        current = following
    return tuple(observations)


def raw_rate(market: Market, as_of: date, use_forward: bool, observation: Observation) -> float:
    """Return the simple overnight rate of one observation, stored or projected."""
    if observation.start < as_of:
        return market.fixings[observation.start]
    if use_forward:
        curve = market.forward
        if curve is None:
            message = "a projection curve is required"
            raise ValueError(message)
        t0 = curve.time(observation.start)
        t1 = curve.time(observation.end)
        return (curve.factor_at(t0) / curve.factor_at(t1) - 1.0) / observation.rate_alpha
    curve = market.discount
    return (curve.factor(observation.start) / curve.factor(observation.end) - 1.0) / observation.rate_alpha


def product(
    market: Market,
    as_of: date,
    use_forward: bool,
    observations: tuple[Observation, ...],
    compounded_spread: float,
) -> tuple[float, tuple[tuple[date, float], ...]]:
    """Return the compound factor of ``observations`` and the rate of each."""
    factor = 1.0
    fixings = []
    for observation in observations:
        rate = raw_rate(market, as_of, use_forward, observation)
        factor *= 1.0 + (rate + compounded_spread) * observation.factor_alpha
        fixings.append((observation.start, rate))
    return factor, tuple(fixings)


def discount_to(market: Market, as_of: date, payment: date) -> float:
    """Return the discount factor from ``as_of`` to ``payment``."""
    return market.discount.factor(payment) / market.discount.factor(as_of)


def make_coupon(
    swap: Swap,
    market: Market,
    as_of: date,
    use_forward: bool,
    grid: tuple[date, date, date, float, tuple[Observation, ...]],
) -> Coupon:
    """Value one floating coupon by the daily product over its observation grid."""
    start, end, payment, alpha, observations = grid
    factor, fixings = product(market, as_of, use_forward, observations, 0.0)
    return Coupon(
        start=start,
        end=end,
        payment=payment,
        alpha=alpha,
        observations=observations,
        factor=factor,
        rate=(factor - 1.0) / alpha + swap.spread,
        amount=swap.notional * ((factor - 1.0) + swap.spread * alpha),
        discount=discount_to(market, as_of, payment),
        fixings=fixings,
    )


def assemble(swap: Swap, market: Market, as_of: date, coupons: tuple[Coupon, ...]) -> Oracle:
    """Add the fixed leg, annuity and PV bound to the floating coupons."""
    kind = "stub" if swap.single_period else "fixed"
    fixed_rows = []
    for period in periods(swap):
        if period.payment > as_of:
            alpha = (period.end - period.start).days / ACT_360
            fixed_rows.append((period.payment, alpha, swap.notional * FIXED_RATE * alpha, kind))
    annuity = sum(alpha * discount_to(market, as_of, payment) for payment, alpha, _, _ in fixed_rows)
    float_pv = sum(coupon.amount * coupon.discount for coupon in coupons)
    pv_bound = max(abs(swap.notional) * FACTOR_BOUND * sum(abs(coupon.discount) for coupon in coupons), 1e-8)
    return Oracle(
        notional=swap.notional,
        fixed_pv=swap.notional * FIXED_RATE * annuity,
        float_pv=float_pv,
        annuity=annuity,
        pv_bound=pv_bound,
        fixed_rows=tuple(fixed_rows),
        coupons=coupons,
    )


def coupon_grids(
    swap: Swap, as_of: date, fixing_calendar: ql.Calendar, denominator: float
) -> list[tuple[date, date, date, float, tuple[Observation, ...]]]:
    """Return the adjusted dates, accrual and daily grid of each unpaid coupon."""
    grids = []
    for period in periods(swap):
        if period.payment > as_of:
            start = adjust(period.start, fixing_calendar, swap.convention)
            end = adjust(period.end, fixing_calendar, swap.convention)
            alpha = (end - start).days / denominator
            grids.append((start, end, period.payment, alpha, daily_grid(start, end, fixing_calendar, denominator)))
    return grids


def full_oracle(
    swap: Swap,
    market: Market,
    as_of: date,
    use_forward: bool,
    fixing_calendar: ql.Calendar,
    denominator: float = ACT_360,
) -> Oracle:
    """Value ``swap`` with every coupon as a daily product."""
    coupons = tuple(
        make_coupon(swap, market, as_of, use_forward, grid)
        for grid in coupon_grids(swap, as_of, fixing_calendar, denominator)
    )
    return assemble(swap, market, as_of, coupons)


def suffix_oracle(
    swap: Swap, market: Market, as_of: date, fixing_calendar: ql.Calendar, denominator: float = ACT_360
) -> Oracle:
    """Value ``swap`` with stored fixings compounded daily and the rest telescoped."""
    daily = full_oracle(swap, market, as_of, False, fixing_calendar, denominator)
    coupons = []
    for coupon in daily.coupons:
        factor = 1.0
        first_future = None
        for observation in coupon.observations:
            if observation.start >= as_of:
                first_future = observation
                break
            factor *= 1.0 + raw_rate(market, as_of, False, observation) * observation.factor_alpha
        if first_future is not None:
            factor *= market.discount.factor(first_future.start) / market.discount.factor(coupon.end)
        if abs(coupon.factor - factor) > FACTOR_BOUND:
            message = f"daily product {coupon.factor} and telescoped factor {factor} disagree"
            raise RuntimeError(message)
        coupons.append(
            replace(
                coupon,
                factor=factor,
                rate=(factor - 1.0) / coupon.alpha + swap.spread,
                amount=swap.notional * ((factor - 1.0) + swap.spread * coupon.alpha),
            )
        )
    return assemble(swap, market, as_of, tuple(coupons))


def history(swap: Swap, as_of: date, fixing_calendar: ql.Calendar) -> dict[date, float]:
    """Return a 5% fixing on every observation date of ``swap`` before ``as_of``."""
    observations = {}
    for period in periods(swap):
        current = adjust(period.start, fixing_calendar, swap.convention)
        end = adjust(period.end, fixing_calendar, swap.convention)
        while current < as_of and current < end:
            observations[current] = HISTORICAL_FIXING
            current = add_business_days(current, 1, fixing_calendar)
    return observations


def benchmark_curve() -> Curve:
    """Return the benchmark USD-OIS discount curve."""
    return Curve(BENCHMARK_BASE, BENCHMARK_KNOTS)


def benchmark_swap(tenor: int) -> Swap:
    """Return the benchmark swap of ``tenor`` whole years."""
    return Swap(BENCHMARK_BASE, date(BENCHMARK_BASE.year + tenor, 1, 1))


def compact_swap() -> Swap:
    """Return the eight-day compact swap."""
    return Swap(COMPACT_ORIGIN, COMPACT_END, convention=ql.Following, single_period=True)


def baseline_record(tenor: int, curve: Curve) -> dict[str, Any]:
    """Return one benchmark baseline entry from telescoped discount ratios."""
    swap = benchmark_swap(tenor)
    as_of = BENCHMARK_BASE
    as_of_factor = curve.factor(as_of)
    fixed = [(period.end - period.start).days / ACT_360 for period in periods(swap) if period.payment > as_of]
    annuity = sum(
        (period.end - period.start).days / ACT_360 * curve.factor(period.payment) / as_of_factor
        for period in periods(swap)
        if period.payment > as_of
    )
    coupons = []
    for period in periods(swap):
        if period.payment > as_of:
            start = adjust(period.start, US_CALENDAR, swap.convention)
            end = adjust(period.end, US_CALENDAR, swap.convention)
            factor = curve.factor(start) / curve.factor(end)
            alpha = (end - start).days / ACT_360
            coupons.append((start, end, period.payment, alpha, factor, curve.factor(period.payment) / as_of_factor))
    float_pv = sum(NOTIONAL * (factor - 1.0) * discount for *_, factor, discount in coupons)
    pv_bound = max(NOTIONAL * FACTOR_BOUND * sum(abs(discount) for *_, discount in coupons), 1e-8)
    fixed_pv = NOTIONAL * FIXED_RATE * annuity
    par_bound = pv_bound / abs(NOTIONAL * annuity) + abs(float_pv) * ANNUITY_BOUND / (NOTIONAL * annuity**2)
    return {
        "pv": float_pv - fixed_pv,
        "pv_fixed": fixed_pv,
        "pv_float": float_pv,
        "annuity": annuity,
        "par_rate": float_pv / (NOTIONAL * annuity),
        "bounds": {
            "compound_factor": FACTOR_BOUND,
            "decimal_rate": FACTOR_BOUND,
            "pv_usd": pv_bound,
            "fixed_pv_usd": FIXED_PV_BOUND,
            "annuity": ANNUITY_BOUND,
            "par_rate_decimal": par_bound,
        },
        "fixed": fixed,
        "coupons": [
            {
                "adjusted_start": start.isoformat(),
                "adjusted_end": end.isoformat(),
                "payment_date": payment.isoformat(),
                "accrual_fraction": alpha,
                "compound_factor": factor,
                "decimal_rate": (factor - 1.0) / alpha,
                "amount_usd": NOTIONAL * (factor - 1.0),
                "discount_to_as_of": discount,
            }
            for start, end, payment, alpha, factor, discount in coupons
        ],
    }


def risk_record(up: dict[str, Any], down: dict[str, Any], pv_key: str) -> list[float]:
    """Return the central DV01 and its bound from the +1 bp and -1 bp entries."""
    return [(up[pv_key] - down[pv_key]) / 2.0, (up["bounds"]["pv_usd"] + down["bounds"]["pv_usd"]) / 2.0]


def compact_record(as_of: date, fixings: dict[date, float], published: bool) -> dict[str, Any]:
    """Return one compact entry: six observations, coupon and net PV at ``as_of``."""
    curve = Curve(COMPACT_ORIGIN, COMPACT_KNOTS)
    if as_of != COMPACT_ORIGIN:
        curve = curve.conditioned(as_of)
    observations = daily_grid(COMPACT_ORIGIN, COMPACT_END, WEEKENDS_ONLY, ACT_360)
    factor = 1.0
    rates = []
    for observation in observations:
        if observation.start < as_of or (observation.start == as_of and published):
            rate = fixings[observation.start]
        else:
            ratio = curve.factor(observation.start) / curve.factor(observation.end)
            rate = (ratio - 1.0) / observation.rate_alpha
        factor *= 1.0 + rate * observation.rate_alpha
        rates.append([observation.start.isoformat(), rate])
    alpha = COMPACT_ACCRUAL_DAYS / ACT_360
    discount = curve.factor(COMPACT_PAYMENT) / curve.factor(as_of)
    amount = NOTIONAL * (factor - 1.0)
    return {
        "fixings": rates,
        "factor": factor,
        "rate": (factor - 1.0) / alpha,
        "amount": amount,
        "spread_amount": amount + NOTIONAL * COMPACT_SPREAD * COMPACT_ACCRUAL_DAYS / ACT_360,
        "pv": NOTIONAL * ((factor - 1.0) - FIXED_RATE * alpha) * discount,
        "pv_bound": max(NOTIONAL * FACTOR_BOUND * abs(discount), 1e-8),
    }


def compact_records() -> dict[str, Any]:
    """Return the origin, rolled, unpaid and published compact entries."""
    origin = compact_record(COMPACT_ORIGIN, {}, False)
    projected = {date.fromisoformat(day): rate for day, rate in origin["fixings"]}
    same_day = dict(projected)
    same_day[COMPACT_HORIZON] = PUBLISHED_SAME_DAY_FIXING
    return {
        "origin": origin,
        "horizon": compact_record(COMPACT_HORIZON, projected, False),
        "unpaid": compact_record(COMPACT_BEFORE_PAYMENT, projected, False),
        "published": compact_record(COMPACT_HORIZON, same_day, True),
    }


def oracle_record(oracle: Oracle, dates_key: str, rates_key: str) -> dict[str, Any]:
    """Return ``oracle`` in the layout of a fixture entry."""
    return {
        "pv_usd": oracle.pv(),
        "pv_fixed_usd": oracle.fixed_pv,
        "pv_float_usd": oracle.float_pv,
        "annuity": oracle.annuity,
        "par_rate_decimal": oracle.par(),
        "bounds": {
            "factor": FACTOR_BOUND,
            "decimal_rate": FACTOR_BOUND,
            "raw_rate": RAW_RATE_BOUND,
            "pv_usd": oracle.pv_bound,
            "fixed_pv_usd": FIXED_PV_BOUND,
            "annuity": ANNUITY_BOUND,
            "par_rate_decimal": oracle.par_bound(),
        },
        "amount_bound": abs(oracle.notional) * FACTOR_BOUND,
        "fixed_rows": [
            [payment.isoformat(), alpha, -amount, kind] for payment, alpha, amount, kind in oracle.fixed_rows
        ],
        "coupons": [
            {
                "start": coupon.start.isoformat(),
                "end": coupon.end.isoformat(),
                "payment": coupon.payment.isoformat(),
                "alpha": coupon.alpha,
                "factor": coupon.factor,
                "rate": coupon.rate,
                "amount": coupon.amount,
                "discount": coupon.discount,
            }
            for coupon in oracle.coupons
        ],
        "dates": dates_key,
        "rates": rates_key,
    }


def add_oracle(records: dict[str, Any], name: str, oracle: Oracle, dates_key: str, rates_key: str) -> None:
    """Store ``oracle`` under ``name`` with its observation dates and rates."""
    fixings = oracle.fixings()
    dates = [day.isoformat() for day, _ in fixings]
    rates = [rate for _, rate in fixings]
    for key, values in ((dates_key, dates), (rates_key, rates)):
        if key in records and records[key] != values:
            message = f"{name}: list {key} differs from the one already stored"
            raise RuntimeError(message)
        records[key] = values
    records[name] = oracle_record(oracle, dates_key, rates_key)


def convention_records(records: dict[str, Any]) -> None:
    """Add the lookback, observation-shift and rate-cutoff entries."""
    swap = compact_swap()
    curve = Curve(COMPACT_ORIGIN, COMPACT_KNOTS)
    cases = (
        ("lookback_2bd", SHIFTED_PAIRS, UNSHIFTED_WEIGHT_DAYS, True, "lookback_2bd"),
        ("observation_shift_2bd", SHIFTED_PAIRS, SHIFTED_WEIGHT_DAYS, True, "lookback_2bd"),
        ("cutoff_2bd", CUTOFF_PAIRS, UNSHIFTED_WEIGHT_DAYS, False, "cutoff_2bd"),
    )
    for name, pairs, weights, with_history, lists in cases:
        market = Market(curve, None, dict(SHIFT_HISTORY) if with_history else {})
        observations = tuple(
            Observation(start, end, (end - start).days / ACT_360, days / ACT_360)
            for (start, end), days in zip(pairs, weights, strict=True)
        )
        grid = (COMPACT_ORIGIN, COMPACT_END, COMPACT_PAYMENT, COMPACT_ACCRUAL_DAYS / ACT_360, observations)
        coupon = make_coupon(swap, market, COMPACT_ORIGIN, False, grid)
        oracle = assemble(swap, market, COMPACT_ORIGIN, (coupon,))
        add_oracle(records, name, oracle, f"dates_{lists}", f"rates_{lists}")


def forward_source_records(records: dict[str, Any]) -> None:
    """Add the explicit and discount-derived projection-curve entries."""
    as_of = BENCHMARK_BASE
    swap = benchmark_swap(5)
    discount = benchmark_curve()
    dates_key = "dates_discount_derived_forward"
    explicit = Curve(as_of, EXPLICIT_FORWARD_KNOTS, basis_days=ACT_360, log_linear=True)
    for name, forward in (("explicit_forward", explicit), ("discount_derived_forward", discount)):
        base = full_oracle(swap, Market(discount, forward), as_of, True, US_CALENDAR)
        add_oracle(records, name, base, dates_key, f"rates_{name}")
        shifted = full_oracle(swap, Market(discount, forward.bumped(1.0)), as_of, True, US_CALENDAR)
        add_oracle(records, f"{name}_forward", shifted, dates_key, f"rates_{name}_forward")
    both_up = Market(discount.bumped(1.0), explicit.bumped(1.0))
    both_down = Market(discount.bumped(-1.0), explicit.bumped(-1.0))
    up = full_oracle(swap, both_up, as_of, True, US_CALENDAR)
    down = full_oracle(swap, both_down, as_of, True, US_CALENDAR)
    add_oracle(records, "explicit_forward_up", up, dates_key, "rates_explicit_forward_forward")
    add_oracle(records, "explicit_forward_down", down, dates_key, "rates_explicit_forward_down")
    records["explicit_forward_risk"] = risk_record(
        records["explicit_forward_up"], records["explicit_forward_down"], "pv_usd"
    )


def seasoned_and_spread_records(records: dict[str, Any]) -> None:
    """Add the seasoned five-year entries and the arithmetic-spread entries."""
    swap = benchmark_swap(5)
    discount = benchmark_curve()
    dates_key = "dates_discount_derived_forward"
    fixings = history(swap, SEASONED_AS_OF, US_CALENDAR)
    for suffix, curve in (("", discount), ("_up", discount.bumped(1.0)), ("_down", discount.bumped(-1.0))):
        oracle = suffix_oracle(swap, Market(curve, None, fixings), SEASONED_AS_OF, US_CALENDAR)
        add_oracle(records, f"seasoned{suffix}", oracle, dates_key, f"rates_seasoned{suffix}")
    records["seasoned_risk"] = risk_record(records["seasoned_up"], records["seasoned_down"], "pv_usd")

    as_of = BENCHMARK_BASE
    zero = full_oracle(swap, Market(discount), as_of, False, US_CALENDAR)
    add_oracle(records, "zero", zero, dates_key, "rates_spread")
    spread_swap = replace(swap, spread=ARITHMETIC_SPREAD)
    spread = full_oracle(spread_swap, Market(discount), as_of, False, US_CALENDAR)
    add_oracle(records, "spread", spread, dates_key, "rates_spread")
    records["extra"] = sum(NOTIONAL * ARITHMETIC_SPREAD * coupon.alpha * coupon.discount for coupon in zero.coupons)


def compounded_record() -> dict[str, Any]:
    """Return the one-year coupon compounded with a 10 bp spread inside the product."""
    market = Market(benchmark_curve())
    oracle = full_oracle(benchmark_swap(1), market, BENCHMARK_BASE, False, US_CALENDAR)
    coupon = oracle.coupons[0]
    factor, fixings = product(market, BENCHMARK_BASE, False, coupon.observations, COMPOUNDED_SPREAD)
    return {
        "start": coupon.start.isoformat(),
        "end": coupon.end.isoformat(),
        "alpha": coupon.alpha,
        "factor": factor,
        "rate": (factor - 1.0) / coupon.alpha,
        "observations": [
            [
                observation.start.isoformat(),
                observation.end.isoformat(),
                observation.rate_alpha,
                observation.factor_alpha,
                rate,
            ]
            for observation, (_, rate) in zip(coupon.observations, fixings, strict=True)
        ],
    }


def holiday_record(records: dict[str, Any]) -> None:
    """Add the half-year swap whose end date rolls over 4 July."""
    swap = Swap(
        HOLIDAY_START,
        HOLIDAY_END,
        notional=HOLIDAY_NOTIONAL,
        leg_calendar=US_CALENDAR,
        spread=HOLIDAY_SPREAD,
        single_period=True,
    )
    market = Market(Curve(HOLIDAY_AS_OF, HOLIDAY_KNOTS))
    oracle = full_oracle(swap, market, HOLIDAY_AS_OF, False, US_CALENDAR)
    add_oracle(records, "holiday", oracle, "dates_holiday", "rates_holiday")


def leap_records(records: dict[str, Any]) -> None:
    """Add the ACT/365L entries and the projection-curve points they use."""
    swap = Swap(LEAP_ORIGIN, LEAP_END)
    discount = Curve(LEAP_ORIGIN, COMPACT_KNOTS)
    full_grid = daily_grid(LEAP_ORIGIN, LEAP_END, WEEKENDS_ONLY, ACT_365L_LEAP)
    points = [(LEAP_ORIGIN, 1.0)]
    factor = 1.0
    for observation in full_grid:
        accrual = (observation.end - observation.start).days / ACT_365L_LEAP
        factor /= 1.0 + HISTORICAL_FIXING * accrual
        points.append((observation.end, factor))
    records["leap_market"] = [[day.isoformat(), value] for day, value in points]
    forward = Curve(
        LEAP_ORIGIN,
        tuple(((day - LEAP_ORIGIN).days / ACT_365F, value) for day, value in points),
        log_linear=True,
    )
    fixings = history(swap, LEAP_AS_OF, WEEKENDS_ONLY)
    telescoped = suffix_oracle(swap, Market(discount, None, fixings), LEAP_AS_OF, WEEKENDS_ONLY, ACT_365L_LEAP)
    add_oracle(records, "leap_disc", telescoped, "dates_leap_disc", "rates_leap_disc")
    projected = full_oracle(swap, Market(discount, forward, fixings), LEAP_AS_OF, True, WEEKENDS_ONLY, ACT_365L_LEAP)
    add_oracle(records, "leap_fwd", projected, "dates_leap_disc", "rates_leap_fwd")


def minimum_record(records: dict[str, Any]) -> None:
    """Add the one-day swap on the first business day of the US calendar."""
    start = MINIMUM_START
    end = add_business_days(start, 1, US_CALENDAR)
    alpha = (end - start).days / ACT_360
    curve = Curve(start, MINIMUM_KNOTS)
    factor = curve.factor(start) / curve.factor(end)
    discount = curve.factor(end) / curve.factor(start)
    rate = (factor - 1.0) / alpha
    floating_amount = NOTIONAL * (factor - 1.0)
    fixed_amount = NOTIONAL * FIXED_RATE * alpha
    observation = Observation(start, end, alpha, alpha)
    coupon = Coupon(start, end, end, alpha, (observation,), factor, rate, floating_amount, discount, ((start, rate),))
    oracle = Oracle(
        notional=NOTIONAL,
        fixed_pv=fixed_amount * discount,
        float_pv=floating_amount * discount,
        annuity=alpha * discount,
        pv_bound=max(NOTIONAL * FACTOR_BOUND * abs(discount), 1e-8),
        fixed_rows=((end, alpha, fixed_amount, "stub"),),
        coupons=(coupon,),
    )
    add_oracle(records, "minimum", oracle, "dates_minimum", "rates_minimum")


def horizon_projection() -> list[list[float]]:
    """Return the ACT/360 knots of a simple 4% overnight strip on US business days."""
    days = []
    current = HORIZON_AS_OF
    while current <= HORIZON_THROUGH:
        if US_CALENDAR.isBusinessDay(to_ql(current)):
            days.append(current)
        current = date.fromordinal(current.toordinal() + 1)
    knots = [[0.0, 1.0]]
    factor = 1.0
    for previous, following in pairwise(days):
        accrual = (following - previous).days / ACT_360
        factor /= 1.0 + HORIZON_RATE * accrual
        knots.append([(following - HORIZON_AS_OF).days / ACT_360, factor])
    return knots


def horizon_value(as_of: date, shift_from: date | None, shift_bp: float) -> float:
    """Return the USD value of the receive-fixed horizon swap on ``as_of``.

    With ``shift_from`` set, the discount curve and every overnight rate observed
    from that date on are shifted in parallel by ``shift_bp`` basis points.
    """
    shift = shift_bp / BASIS_POINTS_PER_UNIT if shift_from is not None else 0.0
    days = []
    current = HORIZON_START
    while current <= HORIZON_END:
        if US_CALENDAR.isBusinessDay(to_ql(current)):
            days.append(current)
        current = date.fromordinal(current.toordinal() + 1)
    factor = 1.0
    for previous, following in pairwise(days):
        accrual = (following - previous).days / ACT_360
        growth = 1.0 + HORIZON_RATE * accrual
        if shift_from is not None and previous >= shift_from:
            growth *= math.exp(shift * accrual)
        factor *= growth
    fixed = NOTIONAL * HORIZON_FIXED_RATE * (HORIZON_END - HORIZON_START).days / ACT_360
    discount = math.exp(-(HORIZON_RATE + shift) * (HORIZON_END - as_of).days / ACT_365F)
    return (fixed - NOTIONAL * (factor - 1.0)) * discount


def horizon_breakeven() -> float:
    """Return the parallel shift in bp at the one-month horizon that offsets the carry."""
    target = horizon_value(HORIZON_AS_OF, None, 0.0)
    low, high = -HORIZON_BRACKET_BP, HORIZON_BRACKET_BP
    low_gap = horizon_value(HORIZON_ONE_MONTH, HORIZON_ONE_MONTH, low) - target
    high_gap = horizon_value(HORIZON_ONE_MONTH, HORIZON_ONE_MONTH, high) - target
    if low_gap * high_gap > 0.0:
        message = "horizon breakeven is not bracketed"
        raise RuntimeError(message)
    for _ in range(HORIZON_BISECTIONS):
        middle = 0.5 * (low + high)
        gap = horizon_value(HORIZON_ONE_MONTH, HORIZON_ONE_MONTH, middle) - target
        if gap * low_gap > 0.0:
            low, low_gap = middle, gap
        else:
            high = middle
    return 0.5 * (low + high)


def compare_horizon_literals() -> Tally:
    """Compare the value changes and the breakeven with the literals of the horizon test."""
    tally = Tally()
    today = horizon_value(HORIZON_AS_OF, None, 0.0)
    one_day = horizon_value(HORIZON_ONE_DAY, None, 0.0) - today
    one_month = horizon_value(HORIZON_ONE_MONTH, None, 0.0) - today
    tally.number("one-day value change", one_day, HORIZON_ONE_DAY_PIN, HORIZON_VALUE_BOUND)
    tally.number("one-month value change", one_month, HORIZON_ONE_MONTH_PIN, HORIZON_VALUE_BOUND)
    tally.number("breakeven shift in bp", horizon_breakeven(), HORIZON_BREAKEVEN_PIN, HORIZON_BREAKEVEN_BOUND)
    return tally


def compare_inline_validation_literals(records: dict[str, Any]) -> Tally:
    """Compare inline literals in ois_performance_baseline.rs and ois_p3_regressions.rs."""
    tally = Tally()
    compact_stub = -NOTIONAL * FIXED_RATE * (COMPACT_ACCRUAL_DAYS / ACT_360)
    compact_spread_float = records["origin"]["spread_amount"]
    holiday_days = (adjust(HOLIDAY_END, US_CALENDAR, ql.ModifiedFollowing) - HOLIDAY_START).days
    holiday_spread_cash = HOLIDAY_NOTIONAL * HOLIDAY_SPREAD * (holiday_days / ACT_360)
    one_day_act360 = 1.0 / ACT_360
    tally.number("compact stub cash", compact_stub, -8_888.888_888_888_889, FIXED_PV_BOUND)
    tally.number("compact 100bp spread cash", compact_spread_float, 10_997.038_499_503_828, FIXED_PV_BOUND)
    tally.number("holiday 100bp spread cash", holiday_spread_cash, 5_166.666_666_666_667, 1e-9)
    tally.number("minimum 1-day ACT/360 accrual", one_day_act360, 0.002_777_777_777_777_778, 1e-15)
    return tally


def build_records() -> dict[str, Any]:
    """Recompute every entry of the fixture."""
    records: dict[str, Any] = {}
    curve = benchmark_curve()
    for tenor in BENCHMARK_TENORS:
        for label, shift in (("base", 0.0), ("up", 1.0), ("down", -1.0)):
            records[f"baseline_{tenor}_{label}"] = baseline_record(tenor, curve.bumped(shift))
        records[f"baseline_{tenor}_risk"] = risk_record(
            records[f"baseline_{tenor}_up"], records[f"baseline_{tenor}_down"], "pv"
        )
    records.update(compact_records())
    convention_records(records)
    forward_source_records(records)
    seasoned_and_spread_records(records)
    records["compounded"] = compounded_record()
    holiday_record(records)
    leap_records(records)
    minimum_record(records)
    records["horizon_projection"] = horizon_projection()
    return records


@dataclass
class Tally:
    """Running comparison totals of one group of values."""

    numbers: int = 0
    identical: int = 0
    exact: int = 0
    max_abs_diff: float = 0.0
    failures: list[str] = field(default_factory=list)

    def number(self, label: str, computed: float, stored: float, bound: float) -> None:
        """Compare one float with the stored value at ``bound``."""
        self.numbers += 1
        difference = abs(computed - stored)
        if computed == stored:
            self.identical += 1
        self.max_abs_diff = max(self.max_abs_diff, difference)
        if not difference <= bound:
            self.failures.append(f"{label}: computed {computed!r}, stored {stored!r}, bound {bound!r}")

    def same(self, label: str, computed: object, stored: object) -> None:
        """Require a date, label or count to equal the stored one."""
        self.exact += 1
        if computed != stored:
            self.failures.append(f"{label}: computed {computed!r}, stored {stored!r}")

    def relative(self, label: str, computed: float, stored: float) -> None:
        """Compare a stored tolerance or input table value at the relative bound."""
        self.number(label, computed, stored, STORED_INPUT_RELATIVE_BOUND * abs(stored))

    def bounds(self, label: str, computed: dict[str, float], stored: dict[str, float]) -> None:
        """Compare the tolerances stored with an entry."""
        self.same(f"{label} bound names", sorted(computed), sorted(stored))
        for key, value in computed.items():
            self.relative(f"{label}.bounds.{key}", value, stored[key])


def compare_baseline(tally: Tally, name: str, computed: dict[str, Any], stored: dict[str, Any]) -> None:
    """Compare one benchmark baseline entry."""
    pv_bound = stored["bounds"]["pv_usd"]
    tally.same(f"{name} keys", sorted(computed), sorted(stored))
    tally.bounds(name, computed["bounds"], stored["bounds"])
    tally.number(f"{name}.pv", computed["pv"], stored["pv"], pv_bound)
    tally.number(f"{name}.pv_float", computed["pv_float"], stored["pv_float"], pv_bound)
    tally.number(f"{name}.pv_fixed", computed["pv_fixed"], stored["pv_fixed"], FIXED_PV_BOUND)
    tally.number(f"{name}.annuity", computed["annuity"], stored["annuity"], ANNUITY_BOUND)
    tally.number(f"{name}.par_rate", computed["par_rate"], stored["par_rate"], stored["bounds"]["par_rate_decimal"])
    tally.same(f"{name} fixed count", len(computed["fixed"]), len(stored["fixed"]))
    for index, (mine, theirs) in enumerate(zip(computed["fixed"], stored["fixed"], strict=True)):
        tally.number(f"{name}.fixed[{index}]", mine, theirs, ACCRUAL_BOUND)
    tally.same(f"{name} coupon count", len(computed["coupons"]), len(stored["coupons"]))
    for index, (mine, theirs) in enumerate(zip(computed["coupons"], stored["coupons"], strict=True)):
        label = f"{name}.coupons[{index}]"
        for key in ("adjusted_start", "adjusted_end", "payment_date"):
            tally.same(f"{label}.{key}", mine[key], theirs[key])
        tally.number(f"{label}.accrual_fraction", mine["accrual_fraction"], theirs["accrual_fraction"], ACCRUAL_BOUND)
        tally.number(f"{label}.compound_factor", mine["compound_factor"], theirs["compound_factor"], FACTOR_BOUND)
        tally.number(f"{label}.decimal_rate", mine["decimal_rate"], theirs["decimal_rate"], FACTOR_BOUND)
        tally.number(f"{label}.amount_usd", mine["amount_usd"], theirs["amount_usd"], BASELINE_AMOUNT_BOUND)
        tally.number(f"{label}.discount", mine["discount_to_as_of"], theirs["discount_to_as_of"], ANNUITY_BOUND)


def compare_risk(tally: Tally, name: str, computed: list[float], stored: list[float]) -> None:
    """Compare a DV01 at its stored bound, and the bound itself."""
    tally.number(f"{name}.dv01", computed[0], stored[0], stored[1])
    tally.relative(f"{name}.bound", computed[1], stored[1])


def compare_compact(tally: Tally, name: str, computed: dict[str, Any], stored: dict[str, Any]) -> None:
    """Compare one compact entry."""
    tally.same(f"{name} keys", sorted(computed), sorted(stored))
    tally.same(f"{name} fixing count", len(computed["fixings"]), len(stored["fixings"]))
    for index, (mine, theirs) in enumerate(zip(computed["fixings"], stored["fixings"], strict=True)):
        tally.same(f"{name}.fixings[{index}] date", mine[0], theirs[0])
        tally.number(f"{name}.fixings[{index}] rate", mine[1], theirs[1], RAW_RATE_BOUND)
    tally.number(f"{name}.factor", computed["factor"], stored["factor"], FACTOR_BOUND)
    tally.number(f"{name}.rate", computed["rate"], stored["rate"], FACTOR_BOUND)
    tally.number(f"{name}.amount", computed["amount"], stored["amount"], BASELINE_AMOUNT_BOUND)
    tally.number(f"{name}.spread_amount", computed["spread_amount"], stored["spread_amount"], FIXED_PV_BOUND)
    tally.number(f"{name}.pv", computed["pv"], stored["pv"], stored["pv_bound"])
    tally.relative(f"{name}.pv_bound", computed["pv_bound"], stored["pv_bound"])


def compare_oracle(tally: Tally, name: str, computed: dict[str, Any], stored: dict[str, Any]) -> None:
    """Compare one convention entry."""
    pv_bound = stored["bounds"]["pv_usd"]
    tally.same(f"{name} keys", sorted(computed), sorted(stored))
    tally.same(f"{name} dates key", computed["dates"], stored["dates"])
    tally.same(f"{name} rates key", computed["rates"], stored["rates"])
    tally.bounds(name, computed["bounds"], stored["bounds"])
    tally.relative(f"{name}.amount_bound", computed["amount_bound"], stored["amount_bound"])
    tally.number(f"{name}.pv_usd", computed["pv_usd"], stored["pv_usd"], pv_bound)
    tally.number(f"{name}.pv_float_usd", computed["pv_float_usd"], stored["pv_float_usd"], pv_bound)
    tally.number(f"{name}.pv_fixed_usd", computed["pv_fixed_usd"], stored["pv_fixed_usd"], FIXED_PV_BOUND)
    tally.number(f"{name}.annuity", computed["annuity"], stored["annuity"], ANNUITY_BOUND)
    tally.number(
        f"{name}.par_rate_decimal",
        computed["par_rate_decimal"],
        stored["par_rate_decimal"],
        stored["bounds"]["par_rate_decimal"],
    )
    tally.same(f"{name} fixed row count", len(computed["fixed_rows"]), len(stored["fixed_rows"]))
    for index, (mine, theirs) in enumerate(zip(computed["fixed_rows"], stored["fixed_rows"], strict=True)):
        label = f"{name}.fixed_rows[{index}]"
        tally.same(f"{label} payment", mine[0], theirs[0])
        tally.number(f"{label} alpha", mine[1], theirs[1], ACCRUAL_BOUND)
        tally.number(f"{label} amount", mine[2], theirs[2], FIXED_PV_BOUND)
        tally.same(f"{label} kind", mine[3], theirs[3])
    tally.same(f"{name} coupon count", len(computed["coupons"]), len(stored["coupons"]))
    for index, (mine, theirs) in enumerate(zip(computed["coupons"], stored["coupons"], strict=True)):
        label = f"{name}.coupons[{index}]"
        tally.same(f"{label} keys", sorted(mine), sorted(theirs))
        for key in ("start", "end", "payment"):
            tally.same(f"{label}.{key}", mine[key], theirs[key])
        tally.number(f"{label}.alpha", mine["alpha"], theirs["alpha"], ACCRUAL_BOUND)
        tally.number(f"{label}.factor", mine["factor"], theirs["factor"], FACTOR_BOUND)
        tally.number(f"{label}.rate", mine["rate"], theirs["rate"], FACTOR_BOUND)
        tally.number(f"{label}.amount", mine["amount"], theirs["amount"], stored["amount_bound"])
        tally.number(f"{label}.discount", mine["discount"], theirs["discount"], ANNUITY_BOUND)


def compare_compounded(tally: Tally, computed: dict[str, Any], stored: dict[str, Any]) -> None:
    """Compare the compounded-spread entry."""
    tally.same("compounded keys", sorted(computed), sorted(stored))
    tally.same("compounded.start", computed["start"], stored["start"])
    tally.same("compounded.end", computed["end"], stored["end"])
    tally.number("compounded.alpha", computed["alpha"], stored["alpha"], ACCRUAL_BOUND)
    tally.number("compounded.factor", computed["factor"], stored["factor"], FACTOR_BOUND)
    tally.number("compounded.rate", computed["rate"], stored["rate"], FACTOR_BOUND)
    tally.same("compounded observation count", len(computed["observations"]), len(stored["observations"]))
    for index, (mine, theirs) in enumerate(zip(computed["observations"], stored["observations"], strict=True)):
        label = f"compounded.observations[{index}]"
        tally.same(f"{label} start", mine[0], theirs[0])
        tally.same(f"{label} end", mine[1], theirs[1])
        tally.number(f"{label} rate weight", mine[2], theirs[2], ACCRUAL_BOUND)
        tally.number(f"{label} factor weight", mine[3], theirs[3], ACCRUAL_BOUND)
        tally.number(f"{label} rate", mine[4], theirs[4], RAW_RATE_BOUND)


def compare_list(tally: Tally, name: str, computed: list[Any], stored: list[Any]) -> None:
    """Compare a top-level list of dates, rates or dated or timed factors."""
    tally.same(f"{name} length", len(computed), len(stored))
    for index, (mine, theirs) in enumerate(zip(computed, stored, strict=True)):
        label = f"{name}[{index}]"
        if name.startswith("dates_"):
            tally.same(label, mine, theirs)
        elif name.startswith("rates_"):
            tally.number(label, mine, theirs, RAW_RATE_BOUND)
        elif name == "leap_market":
            tally.same(f"{label} date", mine[0], theirs[0])
            tally.relative(f"{label} factor", mine[1], theirs[1])
        else:
            tally.relative(f"{label} time", mine[0], theirs[0])
            tally.relative(f"{label} factor", mine[1], theirs[1])


def group_of(name: str) -> str:
    """Return the report group of a fixture entry."""
    if name.startswith("baseline_"):
        return "benchmark baseline (ois_performance_baseline.rs)"
    if name in {"origin", "horizon", "unpaid", "published"}:
        return "compact export and fixing roll (ois_performance_baseline.rs)"
    if name == "horizon_projection":
        return "projection knots (horizon_market_fixings.rs)"
    return "convention cases (ois_p3_regressions.rs)"


def compare(records: dict[str, Any], stored: dict[str, Any]) -> dict[str, Tally]:
    """Compare every recomputed entry with the stored fixture."""
    tallies: dict[str, Tally] = {}
    stored_names = sorted(name for name in stored if name != "source")
    structure = tallies.setdefault("fixture entry names", Tally())
    structure.same("entry names", sorted(records), stored_names)
    for name in sorted(set(records) & set(stored_names)):
        tally = tallies.setdefault(group_of(name), Tally())
        mine = records[name]
        theirs = stored[name]
        if name.startswith("baseline_") and name.endswith("_risk"):
            compare_risk(tally, name, mine, theirs)
        elif name.startswith("baseline_"):
            compare_baseline(tally, name, mine, theirs)
        elif name in {"origin", "horizon", "unpaid", "published"}:
            compare_compact(tally, name, mine, theirs)
        elif name.endswith("_risk"):
            compare_risk(tally, name, mine, theirs)
        elif name == "extra":
            bound = stored["zero"]["bounds"]["pv_usd"] + stored["spread"]["bounds"]["pv_usd"]
            tally.number(name, mine, theirs, bound)
        elif name == "compounded":
            compare_compounded(tally, mine, theirs)
        elif isinstance(theirs, list):
            compare_list(tally, name, mine, theirs)
        else:
            compare_oracle(tally, name, mine, theirs)
    return tallies


def main() -> None:
    """Recompute the fixture, print the comparison and exit non-zero on failure."""
    records = build_records()
    stored = json.loads(FIXTURE.read_text(encoding="utf-8"))
    tallies = compare(records, stored)
    tallies["horizon literals (horizon_market_fixings.rs)"] = compare_horizon_literals()
    tallies["inline validation literals"] = compare_inline_validation_literals(records)
    failed = False
    for group, tally in tallies.items():
        verdict = "FAIL" if tally.failures else "PASS"
        failed = failed or bool(tally.failures)
        print(
            f"{verdict}  {group}: {tally.numbers} numbers ({tally.identical} bit-identical), "
            f"{tally.exact} dates/labels/counts, max abs diff {tally.max_abs_diff!r}"
        )
        for failure in tally.failures:
            print(f"      {failure}")
    total = sum(tally.numbers for tally in tallies.values())
    exact = sum(tally.exact for tally in tallies.values())
    print(f"{'FAIL' if failed else 'PASS'}  total: {total} numbers, {exact} dates/labels/counts")
    if failed:
        sys.exit(1)


if __name__ == "__main__":
    main()
