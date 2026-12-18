"""Daily-cashflow and quadrature worksheets for the CDS option spread-quadrature tests.

Run from the repository root with
``uv run --no-sync python -m scripts.golden.reference.cds_option_reference``.
The script reads no file, imports nothing from the engine and writes nothing.

This file holds three worksheets that were written separately and are kept
separate here, because their arithmetic differs in details that change the last
digits (see "Differences between the three sections"):

1. ``single-name`` (functions ``spread_option`` and ``print_leg_report``):
   forward CDS legs, the calibrated lognormal mean and knock-out payer and
   receiver values, per unit notional for the leg report and in USD on
   USD 10,000,000 for the option lines.
2. ``index`` (function ``print_index_option``): price-strike index options with
   front-end protection, per unit notional.
3. ``theta`` (function ``theta_option``): payer values with a one-day shorter
   diffusion clock and calendar rolls, in USD on USD 10,000,000.

Reproduces 140 literals of
finstack-quant/valuations/credit/src/cds_option/spread_quadrature/tests.rs
(literals of seven or more significant digits; 117 equal a computed value
exactly, 7 with the opposite sign, 16 after scaling by the USD 10,000,000
notional or by 1e4 for basis points, to 1e-12 relative). Two further literals,
the price strike ``107.9874`` at :775 and :782, are an input that the ``index``
lines echo in their label. By test, with the span of matching lines:

- ``dated_state_reprices_the_delivered_legs_at_their_par_quote`` :120-234 (48): the leg report
- ``negative_rate_iv_round_trip_does_not_require_extreme_spreads`` :255: the ``negative rates`` line
- ``zero_vol_limit_matches_deterministic_payoff`` :332-333, ``intrinsic_lower_bound_holds``
  :344-368 (14) and ``put_call_parity_holds_with_distinct_coupon_and_strike`` :430-491 (32, five
  with the opposite sign): the ``strike ... standard`` and ``strike ... 100 bp`` lines
- ``calibration_mean_is_option_type_invariant`` :395-396: the ``mean`` line
- ``distressed_calibration_reproduces_the_forward_cash_target`` :404-413 (two scaled by 1e7): the
  ``distressed`` line
- ``non_knockout_single_name_pays_front_end_protection_only_to_payer`` :508-538 (6): the
  ``strike 0.01`` lines (``ko``, ``call``, ``put`` and ``loss``)
- ``exercise_payment_date_changes_the_rebate_and_strike`` :862, :868 (opposite sign): ``accrued``
  of the two ``exercise delay`` lines
- ``daily_theta_uses_the_instrument_diffusion_clock_through_the_last_day`` :548-549,
  ``theta_components_stop_at_cash_expiry`` :628-629,
  ``theta_components_use_the_calendar_roll_for_a_weekly_request`` :651 and
  ``theta_does_not_advance_curves_with_as_of_shift`` :687: the ``theta`` lines
- ``index_spread_and_price_strikes_agree_at_par`` :699-702 (scaled by 1e7),
  ``price_strike_matches_the_adjusted_strike_in_the_sp_primer`` :771-786 (6),
  ``price_strike_monotonicity_in_strike_and_spread`` :818-821 (8, scaled by 1e7),
  ``price_strike_small_vol_limit_matches_deterministic_payoff`` :839 and
  ``index_forward_includes_front_end_protection_until_knockout`` :933-947 (two exact, :940 in
  basis points, :947 scaled by 1e7): the ``index`` lines and the ``strike 0.01`` line

and finstack-quant-py/tests/test_plots_theta.py:67, the one-day diffusion theta
``-69.9329908148502`` of the last ``theta`` line (valuation 2023-12-28).

Does not reproduce: 19 distinct literals of tests.rs (31 occurrences) that no
line of this script prints in any sign or scale. Several are inputs or simple
closed forms, but none is printed here:

- :93, :99    ``0.036_969_184_431_675_406``
- :298, :299  ``0.582_267_320_129_104_9`` and ``0.599_820_053_983_804_9``
- :320, :905, :930  ``0.012061406555222772``; :321 ``0.012121112572773304``
- :512, :519, :908  ``0.011880796015946849``
- :736, :860  ``0.9704455335485082``; :742, :748, :866 ``0.970046802252243``
- :737, :749  ``0.030303030303030304``; :738, :750 ``0.00404040404040404``
- :743  ``0.03031548616240269``; :744 ``0.004042064821653692``
- :861  ``0.006540022690313298``; :867 ``0.006539914124788965``
- :877, :917, :939  ``0.9801986733067553``; :918 ``0.9899684631342734``
- :893  ``0.5041095890410959``
- :905  ``0.006064742429356867``; :909 ``0.006018922119435932``

Conventions shared by the three sections, all written into this file:

- Business days: QuantLib ``UnitedStates(UnitedStates.FederalReserve)``. Premium
  rolls are the 20th of March, June, September and December before maturity,
  then the maturity date; accrual starts and ends are rolled Following, the last
  accrual end is the day after the unadjusted maturity, coupons pay on the
  rolled date and accrue ACT/360.
- Flat continuously compounded discount rate and flat hazard rate on ACT/365F,
  measured from the option expiry. Loss given default 0.6 (40% recovery).
  Defaults are summed one calendar day at a time and settle three business days
  after the day's end.
- The forward legs are net of the accrued-premium rebate at expiry (accrued days
  plus one over 360).

Differences between the three sections (kept exactly as the worksheets had them):

- Within-day accrual on default: section 1 uses the closed form
  ``1/x - 1/expm1(x)`` days; section 3 uses the series ``0.5 - x/12 + x^3/720``;
  section 2 uses half a day plus the closed form on the combined hazard and
  discount rate and does not use the three-day settlement lag.
- Exercise settlement delay: section 1 multiplies the rebate by the delay
  discount factor on the right and grosses both legs up by the delay; section 3
  multiplies on the left and does not gross up.
- Section 2 sums the daily protection with Python's sequential ``sum``; the
  other sections use NumPy matrix products.

Hard-coded numerical choices of the worksheets (they are choices, not converged
limits, the pins depend on them, and they were not checked against the constants
of the production pricer):

- 58 Gauss-Legendre nodes on a standard normal variable truncated at plus and
  minus 12 for sections 1 and 3; 96 nodes per sub-interval for section 2.
- Spread-to-hazard inversion: five fixed-point iterations from the seed
  ``spread x 1.68`` (about 1/0.6), with no convergence test.
- Mean calibration: at most eight secant iterations from the par spread and
  a 0.01 step, stopping at an absolute residual of 1e-15.
- Section 2: 65 bisection steps for the mean on [-45, -0.1] and for each
  exercise boundary, boundaries searched on a 0.1 grid; the underlying is
  marked with a flat-curve closed form over a hard-coded 1,461 days from expiry
  to maturity, one year to expiry (``exp(-rate)``, ``exp(-hazard)``) and a
  volatility clock of 365/360 years. Its ``asof`` is therefore not an input.
- Section 3 holds the hazard rate at 0.02 and, in the theta difference, shortens
  only the volatility clock by one day; discounting and survival to expiry are
  not rolled.

Produced with Python 3.14.8, NumPy 2.5.1 and QuantLib 1.43 on macOS arm64.
QuantLib supplies the business-day calendar only.
"""

from collections.abc import Callable
from dataclasses import dataclass
from datetime import date, timedelta
from itertools import pairwise
import math
from math import exp, log, sqrt

import numpy as np
import QuantLib as ql  # type: ignore[import-not-found]  # noqa: N813

LOSS_GIVEN_DEFAULT = 0.6
HAZARD_SEED_FACTOR = 1.68
HAZARD_ITERATIONS = 5
SECANT_ITERATIONS = 8
SECANT_TOLERANCE = 1e-15
SPREAD_NODES = 58
INDEX_NODES = 96
BISECTION_STEPS = 65
TAIL = 12
SETTLEMENT_LAG = 3
NOTIONAL = 1e7
INDEX_DAYS = 1461
REPORT_HAZARDS = [1e-18, 1e-6, 0.02, 0.4, 5.0, 1000.0]
STANDARD_DATES = (date(2025, 1, 1), date(2026, 1, 1), date(2030, 1, 1))


@dataclass(frozen=True)
class Grid:
    """Daily default grid and premium schedule of one forward CDS, measured from expiry.

    Attributes:
        first_accrual_start: Start of the accrual period that contains the expiry.
        day_offsets: 0, 1, ... one entry per calendar day from expiry to maturity.
        discount: Discount factor from expiry to three business days after each day's end.
        period_index: Day offset of the last day of each accrual period.
        scheduled: ACT/360 accrual fraction times the payment discount factor of each period.
        accrued: ACT/360 accrual from the period start to the end of each day.
    """

    first_accrual_start: date
    day_offsets: np.ndarray
    discount: np.ndarray
    period_index: np.ndarray
    scheduled: np.ndarray
    accrued: np.ndarray


def advance(day: date, business_days: int = 0) -> date:
    """Advance ``day`` by business days on the Federal Reserve calendar (0 rolls Following)."""
    calendar = ql.UnitedStates(ql.UnitedStates.FederalReserve)
    return calendar.advance(ql.Date(day.day, day.month, day.year), business_days, ql.Days).to_date()


def build_grid(expiry: date, maturity: date, rate: float, start: date | None = None) -> Grid:
    """Build the daily grid and premium schedule of the CDS delivered at ``expiry``.

    Args:
        expiry: Option expiry; all times are ACT/365F from this date.
        maturity: Unadjusted CDS maturity.
        rate: Flat continuously compounded discount rate (decimal).
        start: Optional floor on accrual starts (the accrual start of a seasoned contract).

    Returns:
        The grid.
    """
    rolls = [
        date(year, month, 20)
        for year in range(expiry.year - 1, maturity.year + 1)
        for month in (3, 6, 9, 12)
        if date(year, month, 20) < maturity
    ]
    rolls.append(maturity)
    periods = [
        (
            max(advance(left), start) if start else advance(left),
            advance(right) if right != maturity else right + timedelta(days=1),
            advance(right),
        )
        for left, right in pairwise(rolls)
        if right > expiry
    ]
    day_count = (maturity - expiry).days

    def discount_factor(day: date) -> float:
        """Discount factor from expiry to ``day``."""
        return exp(-rate * (day - expiry).days / 365)

    discount = np.array([
        discount_factor(advance(expiry + timedelta(days=offset + 1), SETTLEMENT_LAG)) for offset in range(day_count)
    ])
    period_index = np.array([(accrual_end - expiry).days - 1 for _, accrual_end, _ in periods])
    scheduled = np.array([
        (accrual_end - accrual_start).days / 360 * discount_factor(pay) for accrual_start, accrual_end, pay in periods
    ])
    accrued = np.array([
        ((expiry - accrual_start).days + offset + 1) / 360
        for offset in range(day_count)
        for accrual_start, accrual_end, _ in periods
        if accrual_start <= expiry + timedelta(days=offset + 1) < accrual_end
    ])
    return Grid(periods[0][0], np.arange(day_count), discount, period_index, scheduled, accrued)


def calibrated_location(
    expected: Callable[[float, float], float], par_spread: float, width: float, target: float
) -> float:
    """Location of the lognormal spread whose expected forward value equals ``target``.

    Secant iteration from the par spread, at most eight steps; ``expected(location, left)``
    integrates the forward value over standard normal ``z`` from ``left`` to 12.
    """
    previous = log(par_spread) - width**2 / 2
    location = previous + 0.01
    previous_error = expected(previous, -TAIL) - target
    for _ in range(SECANT_ITERATIONS):
        error = expected(location, -TAIL) - target
        if abs(error) < SECANT_TOLERANCE:
            break
        previous, location = location, location - error * (location - previous) / (error - previous_error)
        previous_error = error
    return location


# --------------------------------------------------------------------------- section 1: single-name


def single_name_legs(
    grid: Grid, rate: float, delay: int, rebate: float, hazard: float | np.ndarray
) -> tuple[np.ndarray, np.ndarray]:
    """Protection and premium legs per unit notional and unit spread at each flat ``hazard`` (section 1)."""
    daily = np.atleast_1d(hazard)[:, None] / 365
    default_probability = -np.expm1(-daily)
    accrual_days = 1 / daily - 1 / np.expm1(daily)
    mass = default_probability * np.exp(-daily * grid.day_offsets)
    premium = (
        np.exp(-daily * grid.period_index) @ grid.scheduled
        - rebate
        + (mass * grid.discount * (grid.accrued + accrual_days / 360)).sum(1)
    )
    protection = LOSS_GIVEN_DEFAULT * (mass @ grid.discount)
    return protection * exp(rate * delay / 365), premium * exp(rate * delay / 365)


def print_leg_report(expiry: date, maturity: date, rate: float) -> None:
    """Print the par spread, annuity and 100 bp forward value at the report hazard rates (section 1)."""
    grid = build_grid(expiry, maturity, rate)
    rebate = ((expiry - grid.first_accrual_start).days + 1) / 360 * exp(-rate * 0 / 365)
    for hazard in REPORT_HAZARDS:
        protection, premium = single_name_legs(grid, rate, 0, rebate, hazard)
        print(
            f"legs at discount rate {rate}, hazard {hazard}: "
            f"par spread (decimal) = {float((protection / premium)[0])!r}, "
            f"annuity (years) = {float(premium[0])!r}, "
            f"forward value at 100 bp (per unit notional) = {float((protection - 0.01 * premium)[0])!r}"
        )


def spread_option(
    asof: date,
    expiry: date,
    maturity: date,
    rate: float,
    strike: float,
    sigma: float,
    coupon: float | None = None,
    hazard: float = 0.02,
    delay: int = 0,
    start: date | None = None,
) -> dict[str, float]:
    """Knock-out single-name CDS option values by spread quadrature (section 1).

    Args:
        asof: Valuation date.
        expiry: Option expiry.
        maturity: Unadjusted maturity of the underlying CDS.
        rate: Flat continuously compounded discount rate (decimal).
        strike: Strike spread (decimal).
        sigma: Lognormal spread volatility (decimal, annual, ACT/365F clock).
        coupon: Running coupon of the delivered CDS (decimal); the strike when omitted.
        hazard: Flat hazard rate (decimal).
        delay: Calendar days from expiry to exercise settlement.
        start: Optional floor on accrual starts.

    Returns:
        The printed quantities keyed by name; money amounts are USD on USD 10,000,000.
    """
    coupon = strike if coupon is None else coupon
    grid = build_grid(expiry, maturity, rate, start)
    rebate = ((expiry - grid.first_accrual_start).days + 1) / 360 * exp(-rate * delay / 365)

    def state(spread: np.ndarray) -> np.ndarray:
        """Forward value of the delivered CDS when its par spread is ``spread``."""
        intensity = spread * HAZARD_SEED_FACTOR
        premium = intensity
        for _ in range(HAZARD_ITERATIONS):
            protection, premium = single_name_legs(grid, rate, delay, rebate, intensity)
            intensity = intensity * (spread * premium / protection)
        return (spread - coupon) * premium

    protection, premium = single_name_legs(grid, rate, delay, rebate, hazard)
    target = protection - coupon * premium
    days = (expiry - asof).days
    survival = exp(-hazard * days / 365)
    width = sigma * sqrt(days / 365)
    nodes, weights = np.polynomial.legendre.leggauss(SPREAD_NODES)

    def expected(location: float, left: float) -> float:
        """Integral of the forward value over standard normal ``z`` from ``left`` to 12."""
        z = (TAIL - left) / 2 * nodes + (left + TAIL) / 2
        return (
            (TAIL - left)
            / 2
            * np.sum(weights * state(np.exp(location + width * z)) * np.exp(-z * z / 2) / sqrt(2 * np.pi))
        )

    location = calibrated_location(expected, float((protection / premium)[0]), width, target[0])
    strike_adjustment = state(np.array([strike]))[0]
    boundary = (log(strike) - location) / width
    if boundary > TAIL:
        payoff = 0
    else:
        payoff = expected(location, max(-TAIL, boundary)) - strike_adjustment * 0.5 * math.erfc(boundary / sqrt(2))
    scale = NOTIONAL * exp(-rate * days / 365)
    clean = scale * survival * (target[0] - strike_adjustment)
    knock_out = scale * survival * payoff
    loss = scale * LOSS_GIVEN_DEFAULT * (1 - survival)
    return {
        "spread": float(protection[0] / premium[0]),
        "forward": float(target[0]),
        "mean": exp(location + width**2 / 2),
        "accrued": float(strike_adjustment),
        "clean": float(clean),
        "ko": float(knock_out),
        "loss": loss,
        "call": float(knock_out + loss),
        "put": float(knock_out - clean),
        "zero_call": float(max(0, clean) + loss),
        "zero_put": float(max(0, -clean)),
    }


def print_spread_option(label: str, values: dict[str, float]) -> None:
    """Print one section-1 option line.

    ``spread`` is the forward par spread and ``mean`` the calibrated lognormal
    mean (decimal); ``forward`` and ``accrued`` are the forward value at the
    coupon and the strike adjustment per unit notional; ``clean`` is the
    forward value net of the strike adjustment, ``ko`` the knock-out payer,
    ``loss`` the front-end protection, ``call`` and ``put`` the payer with
    front-end protection and the receiver, and ``zero_call`` and ``zero_put``
    their zero-volatility values, all in USD.
    """
    print(f"{label}: " + ", ".join(f"{name} = {value!r}" for name, value in values.items()))


# --------------------------------------------------------------------------- section 2: index


def print_index_option(
    expiry: date,
    maturity: date,
    rate: float = 0.03,
    clean: float = 100,
    sigma: float = 0.3,
    coupon: float = 0.05,
    hazard: float = 0.02,
    scale: float = 1.0,
    loss: float = 0.0,
    k_factor: float = 1.0,
) -> None:
    """Print price-strike index option values per unit notional (section 2).

    Args:
        expiry: Option expiry (one year after valuation is hard-coded in the discounting).
        maturity: Unadjusted index maturity.
        rate: Flat continuously compounded discount rate (decimal).
        clean: Strike as a clean price in percent of notional.
        sigma: Lognormal spread volatility (decimal).
        coupon: Index coupon (decimal).
        hazard: Flat hazard rate (decimal).
        scale: Index factor applied to the underlying mark.
        loss: Realized loss added to the payer's exercise value (fraction of notional).
        k_factor: Index factor applied to the strike.
    """
    grid = build_grid(expiry, maturity, rate)
    rebate = ((expiry - grid.first_accrual_start).days + 1) / 360
    combined = (hazard + rate) / 365
    daily = hazard / 365
    mass = np.exp(-combined * grid.day_offsets) * daily * (np.expm1(-combined) / (-combined) if combined else 1.0)
    premium = (
        np.exp(-daily * grid.period_index) @ grid.scheduled
        - rebate
        + (
            mass * (grid.accrued + (0.5 + (0.5 if combined == 0 else 1 / combined - 1 / np.expm1(combined))) / 360)
        ).sum()
    )
    protection = LOSS_GIVEN_DEFAULT * sum(mass)
    front_end = (
        LOSS_GIVEN_DEFAULT
        * hazard
        * ((-np.expm1(-hazard - rate)) / (hazard + rate) if hazard + rate else 1)
        * exp(rate)
    )
    forward = exp(-hazard) * (protection - coupon * premium) + front_end
    width = sigma * sqrt(365 / 360)

    def mark(spread: float | np.ndarray) -> float | np.ndarray:
        """Flat-curve upfront of the index at ``spread`` over the hard-coded 1,461 days."""
        exponent = spread * INDEX_DAYS / 360 / LOSS_GIVEN_DEFAULT + rate * INDEX_DAYS / 365
        return (spread - coupon) * INDEX_DAYS / 360 * (-np.expm1(-exponent)) / exponent

    nodes, weights = np.polynomial.legendre.leggauss(INDEX_NODES)

    def integral(lower: float, upper: float, function: Callable[[np.ndarray], np.ndarray]) -> float:
        """Gauss-Legendre integral of ``function`` against the standard normal density."""
        z = (lower + upper) / 2 + nodes * (upper - lower) / 2
        return weights @ (np.exp(-z * z / 2) * function(z)) / sqrt(2 * np.pi) * (upper - lower) / 2

    def solve(function: Callable[[float], float], lower: float, upper: float) -> float:
        """Root of ``function`` in the bracket by 65 bisection steps."""
        for _ in range(BISECTION_STEPS):
            middle = (upper + lower) / 2
            if function(lower) * function(middle) < 0:
                upper = middle
            else:
                lower = middle
        return (lower + upper) / 2

    def forward_error(candidate: float) -> float:
        """Expected mark at lognormal location ``candidate`` less the forward value."""

        def marked(z: np.ndarray) -> np.ndarray:
            """Mark at the spread implied by ``z``."""
            return mark(np.exp(candidate + width * z))

        return integral(-TAIL, TAIL, marked) - forward

    location = solve(forward_error, -45, -0.1)

    def intrinsic(z: float | np.ndarray) -> float | np.ndarray:
        """Payer exercise value at standard normal ``z``."""
        return scale * mark(np.exp(location + width * z)) + loss + k_factor * (clean / 100 - 1)

    search = np.arange(-TAIL, 12.01, 0.1)
    crossings = [
        solve(intrinsic, lower, upper) for lower, upper in pairwise(search) if intrinsic(lower) * intrinsic(upper) < 0
    ]

    def present_value(sign: int) -> float:
        """Option value: payer for ``sign`` 1, receiver for -1."""

        def payoff(z: np.ndarray) -> np.ndarray:
            """Exercise value floored at zero."""
            return np.maximum(sign * intrinsic(z), 0)

        return exp(-rate) * sum(integral(lower, upper, payoff) for lower, upper in pairwise([-TAIL, *crossings, TAIL]))

    print(
        f"index: rate {rate}, price strike {clean}, hazard {hazard}, volatility {sigma}, "
        f"index factor {scale}, strike factor {k_factor}: "
        f"call (payer, per unit notional) = {float(present_value(1))!r}, "
        f"put (receiver, per unit notional) = {float(present_value(-1))!r}, "
        f"loss-adjusted forward spread (bp) = {float(1e4 * (protection + front_end * exp(hazard)) / premium)!r}, "
        f"marks at spreads 0.05, 3 and 100 = {[float(mark(spread)) for spread in [0.05, 3.0, 100.0]]}"
    )


# --------------------------------------------------------------------------- section 3: theta


def theta_legs(grid: Grid, rebate: float, hazard: float | np.ndarray) -> tuple[np.ndarray, np.ndarray]:
    """Protection and premium legs per unit notional and unit spread at each flat ``hazard`` (section 3)."""
    daily = np.atleast_1d(hazard)[:, None] / 365
    default_probability = -np.expm1(-daily)
    accrual_days = 0.5 - daily / 12 + daily * daily * daily / 720
    mass = default_probability * np.exp(-daily * grid.day_offsets)
    premium = (
        np.exp(-daily * grid.period_index) @ grid.scheduled
        - rebate
        + (mass * grid.discount * (grid.accrued + accrual_days / 360)).sum(1)
    )
    protection = LOSS_GIVEN_DEFAULT * (mass @ grid.discount)
    return protection, premium


def theta_option(
    asof: date,
    expiry: date,
    maturity: date,
    rate: float,
    strike: float,
    sigma: float,
    start: date | None = None,
    delay: int = 0,
) -> float:
    """Print and return the payer value in USD with its one-day diffusion theta (section 3).

    Args:
        asof: Valuation date.
        expiry: Option expiry.
        maturity: Unadjusted maturity of the underlying CDS.
        rate: Flat continuously compounded discount rate (decimal).
        strike: Strike spread and coupon (decimal).
        sigma: Lognormal spread volatility (decimal).
        start: Optional floor on accrual starts.
        delay: Calendar days from expiry to exercise settlement.

    Returns:
        The payer value in USD on USD 10,000,000, including front-end protection.
    """
    grid = build_grid(expiry, maturity, rate, start)
    rebate = exp(-rate * delay / 365) * ((expiry - grid.first_accrual_start).days + 1) / 360

    def state(spread: np.ndarray) -> np.ndarray:
        """Forward value of the delivered CDS when its par spread is ``spread``."""
        intensity = spread * HAZARD_SEED_FACTOR
        premium = intensity
        for _ in range(HAZARD_ITERATIONS):
            protection, premium = theta_legs(grid, rebate, intensity)
            intensity = intensity * (spread * premium / protection)
        return (spread - strike) * premium

    protection, premium = theta_legs(grid, rebate, 0.02)
    target = protection - strike * premium
    days = (expiry - asof).days
    survival = exp(-0.02 * days / 365)

    def mark(clock_days: int) -> float:
        """Payer value with ``clock_days`` of volatility time and the full ``days`` of discounting."""
        width = sigma * sqrt(clock_days / 365)
        nodes, weights = np.polynomial.legendre.leggauss(SPREAD_NODES)

        def expected(location: float, left: float) -> float:
            """Integral of the forward value over standard normal ``z`` from ``left`` to 12."""
            z = (TAIL - left) / 2 * nodes + (left + TAIL) / 2
            return (
                (TAIL - left)
                / 2
                * np.sum(weights * state(np.exp(location + width * z)) * np.exp(-z * z / 2) / sqrt(2 * np.pi))
            )

        location = calibrated_location(expected, float((protection / premium)[0]), width, target[0])
        payoff = expected(location, (log(strike) - location) / width) if width else max(target[0], 0)
        return NOTIONAL * exp(-rate * days / 365) * (survival * payoff + LOSS_GIVEN_DEFAULT * (1 - survival))

    value = mark(days) if days else NOTIONAL * target[0]
    theta = mark(days - 1) - value if days else 0
    print(
        f"theta: valuation {asof}, expiry {expiry}, strike {strike}: "
        f"payer PV (USD) = {float(value)!r}, "
        f"one-day diffusion theta (USD) = {float(theta)!r}, "
        f"par spread (decimal) = {(protection / premium).tolist()}, "
        f"annuity (years) = {premium.tolist()}"
    )
    return value


def main() -> None:
    """Print the three sections in the order of the original worksheets."""
    for rate in (-0.02, 0.0, 0.05):
        print_leg_report(STANDARD_DATES[1], STANDARD_DATES[2], rate)
    print(
        "single-name option lines: spread and mean are decimal spreads; forward and accrued are per unit "
        "notional; clean, ko, loss, call, put, zero_call and zero_put are USD on a notional of ten million"
    )
    for strike in (0.005, 0.0075, 0.01, 0.0125, 0.02, 0.04):
        print_spread_option(f"strike {strike} standard", spread_option(*STANDARD_DATES, 0.03, strike, 0.3))
        print_spread_option(f"strike {strike} 100 bp", spread_option(*STANDARD_DATES, 0.03, strike, 0.3, coupon=0.01))
    print_spread_option("negative rates", spread_option(*STANDARD_DATES, -0.02, 0.01, 0.3))
    print_spread_option("mean", spread_option(*STANDARD_DATES, 0.03, 0.0125, 0.35))
    for delay in (0, 5):
        values = spread_option(*STANDARD_DATES, 0.03, 0.0125, 0.3, coupon=0.01, delay=delay, start=date(2025, 12, 23))
        print_spread_option(f"exercise delay {delay}", values)
    print_spread_option("distressed", spread_option(*STANDARD_DATES, 0.0, 0.01, 0.3, hazard=0.25))

    expiry, maturity = STANDARD_DATES[1], STANDARD_DATES[2]
    for rate in [0.03, 0.04]:
        print_index_option(expiry, maturity, rate, 100, 0.3, scale=0.96, loss=0.01, k_factor=0.99)
    for clean in [103, 107]:
        for hazard in [0.02, 0.03]:
            print_index_option(expiry, maturity, 0.03, clean, 0.4, hazard=hazard)
    print_index_option(expiry, maturity, 0.03, 107, 0.35, scale=0.99, loss=0.009075)
    print_index_option(expiry, maturity, 0.03, 107.9874, 0.35, scale=0.99, k_factor=0.99)
    print_index_option(expiry, maturity, 0.03, 107.9874, 0.35, scale=0.99, loss=0.009075)
    print_index_option(expiry, maturity, 0.03, 105, 0.0001, scale=0.99, loss=0.004)

    for days, strike in [(365, 0.01), (365, 0.0118), (1, 0.0118), (0, 0.01)]:
        asof = date(2025, 1, 1)
        expiry = asof + timedelta(days=days)
        value = theta_option(
            asof, expiry, date(2030, 1, 1), 0.03, strike, 0.3, start=date(2024, 12, 21), delay=5 if days == 0 else 0
        )
        if strike == 0.01 and days:
            for roll in (1, 7):
                rolled = theta_option(asof + timedelta(days=roll), expiry, date(2030, 1, 1), 0.03, strike, 0.3)
                print(f"theta: calendar roll of {roll} days, change in payer PV (USD) = {float(rolled - value)!r}")
    theta_option(date(2023, 12, 28), date(2025, 6, 20), date(2030, 6, 20), 0.04, 0.01, 0.4)


if __name__ == "__main__":
    main()
