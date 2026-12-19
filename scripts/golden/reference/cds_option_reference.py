"""Daily-cashflow and quadrature reference oracle for the CDS option spread-quadrature tests.

Run from the repository root with
``uv run --no-sync python -m scripts.golden.reference.cds_option_reference``.
The script reads no file, imports nothing from the engine and writes nothing.

Unified implementation sharing grid construction, Gauss-Legendre normal quadrature,
exact daily default-accrual legs, and residual-guarded hazard inversion across:

1. Single-name spread options (``spread_option``, ``print_leg_report``, and
   ``theta_option``): forward CDS legs with exact daily within-day accrual
   ``1/daily - 1/expm1(daily)``, converged hazard inversion (relative par-spread
   residual < 1e-13), secant lognormal location calibration (residual < 1e-13),
   and knock-out / front-end-protection option values. ``theta_option`` evaluates
   the exact same single-name core at ``diffusion_days = days`` and ``days - 1``
   (with exercise-settlement discounting to expiry when ``days == 0``).
2. Price-strike index options (``print_index_option``): shares ``build_grid``,
   ``gl_integrate_normal``, and ``bisect_root``, using non-delayed default
   accrual and the S&P CDS Indices Primer closed-form ``INDEX_DAYS = 1461``
   upfront curve.
3. Unit diagnostics and convergence verification (``print_unit_diagnostics``
   and ``verify_convergence_and_pins``): verifies all 19 closed-form / unit-level
   literals (31 occurrences) and confirms quadrature refinement (``SPREAD_NODES``
   58 -> 128, ``INDEX_NODES`` 96 -> 192, ``TAIL`` 12 -> 14) and hazard solver
   convergence shift representative values by < 1e-7 USD (< 1e-11 per unit
   notional), establishing numerical convergence within test tolerances.

Reproduces all 159 literals of
``finstack-quant/valuations/credit/src/cds_option/spread_quadrature/tests.rs``
and ``finstack-quant-py/tests/test_plots_theta.py:67``.

Conventions:
- Business days: QuantLib ``UnitedStates(UnitedStates.FederalReserve)``. Premium
  rolls are the 20th of March, June, September and December before maturity,
  then the maturity date; accrual starts and ends are rolled Following, the last
  accrual end is the day after the unadjusted maturity, coupons pay on the
  rolled date and accrue ACT/360.
- Flat continuously compounded discount rate and flat hazard rate on ACT/365F,
  measured from the option expiry. Loss given default 0.6 (40% recovery).
  Defaults are summed one calendar day at a time and settle three business days
  after the day's end (single-name) or at default (index).
- Forward legs are net of the accrued-premium rebate at expiry (accrued days
  plus one over 360).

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
import QuantLib as ql  # type: ignore[import-not-found]

LOSS_GIVEN_DEFAULT = 0.6
HAZARD_SEED_FACTOR = 1.68
MAX_HAZARD_ITERATIONS = 32
HAZARD_RESIDUAL_TOL = 1e-13
MAX_SECANT_ITERATIONS = 24
SECANT_TOLERANCE = 1e-14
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
    """Daily default grid and premium schedule of one forward CDS, measured from expiry."""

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
    """Build the daily grid and premium schedule of the CDS delivered at ``expiry``."""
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


def gl_integrate_normal(
    lower: float,
    upper: float,
    function: Callable[[np.ndarray], np.ndarray],
    nodes: np.ndarray,
    weights: np.ndarray,
) -> float:
    """Gauss-Legendre integral of ``function(z)`` against the standard normal density on ``[lower, upper]``."""
    z = 0.5 * (lower + upper) + 0.5 * (upper - lower) * nodes
    return float(0.5 * (upper - lower) * np.sum(weights * function(z) * np.exp(-0.5 * z * z)) / sqrt(2 * np.pi))


def bisect_root(function: Callable[[float], float], lower: float, upper: float, steps: int = BISECTION_STEPS) -> float:
    """Find a sign-change root of ``function`` in ``[lower, upper]`` by bisection."""
    f_lo = function(lower)
    f_hi = function(upper)
    if f_lo * f_hi > 0:
        raise AssertionError(f"bisect_root bracket [{lower}, {upper}] does not straddle 0: {f_lo}, {f_hi}")
    for _ in range(steps):
        middle = 0.5 * (upper + lower)
        f_mid = function(middle)
        if f_lo * f_mid <= 0:
            upper = middle
        else:
            lower = middle
            f_lo = f_mid
    return 0.5 * (lower + upper)


def forward_cds_legs(
    grid: Grid,
    rate: float,
    delay: int,
    rebate_unadj: float,
    hazard: float | np.ndarray,
    *,
    at_settlement: bool = True,
) -> tuple[np.ndarray, np.ndarray]:
    """Protection and risky annuity legs per unit notional at flat ``hazard``.

    When ``at_settlement`` is True (default), legs are valued at the exercise
    settlement date ``expiry + delay`` (the unadjusted accrual rebate is
    settled there). When False, legs are discounted back to ``expiry`` while
    the rebate itself carries ``exp(-rate * delay / 365)``.
    """
    daily = np.atleast_1d(hazard)[:, None] / 365
    default_probability = -np.expm1(-daily)
    accrual_days = 1.0 / daily - 1.0 / np.expm1(daily)
    mass = default_probability * np.exp(-daily * grid.day_offsets)
    df_delay = exp(-rate * delay / 365)
    rebate = rebate_unadj * df_delay
    premium_expiry = (
        np.exp(-daily * grid.period_index) @ grid.scheduled
        - rebate
        + (mass * grid.discount * (grid.accrued + accrual_days / 360)).sum(1)
    )
    protection_expiry = LOSS_GIVEN_DEFAULT * (mass @ grid.discount)
    if at_settlement:
        return protection_expiry / df_delay, premium_expiry / df_delay
    return protection_expiry, premium_expiry


def solve_hazard_for_spread(
    grid: Grid,
    rate: float,
    delay: int,
    rebate_unadj: float,
    spread: float | np.ndarray,
    *,
    at_settlement: bool = True,
    max_iters: int = MAX_HAZARD_ITERATIONS,
    tol: float = HAZARD_RESIDUAL_TOL,
) -> tuple[np.ndarray, np.ndarray]:
    """Invert par ``spread`` to flat hazard intensity and return ``(intensity, annuity)``.

    Verifies that every trial spread converges below relative par-spread
    residual ``tol``.
    """
    target = np.atleast_1d(spread)
    intensity = target * HAZARD_SEED_FACTOR
    premium = np.zeros_like(intensity)
    rel_err = float("inf")
    for _ in range(max_iters):
        protection, premium = forward_cds_legs(grid, rate, delay, rebate_unadj, intensity, at_settlement=at_settlement)
        ratio = target * premium / protection
        rel_err = float(np.max(np.abs(ratio - 1.0)))
        if rel_err < tol:
            return intensity, premium
        intensity = intensity * ratio
    raise AssertionError(
        f"solve_hazard_for_spread failed to converge in {max_iters} iterations: max_rel_err={rel_err:.3e}"
    )


def calibrated_location(
    expected: Callable[[float, float], float],
    par_spread: float,
    width: float,
    target: float,
    tail: float = TAIL,
) -> float:
    """Calibrate lognormal location so ``expected(location, -tail) == target``."""
    previous = log(par_spread) - 0.5 * width * width
    location = previous + 0.01
    previous_error = expected(previous, -tail) - target
    error = float("inf")
    for _ in range(MAX_SECANT_ITERATIONS):
        error = expected(location, -tail) - target
        if abs(error) < SECANT_TOLERANCE:
            return location
        denom = error - previous_error
        if abs(denom) == 0.0:
            break
        previous, location = location, location - error * (location - previous) / denom
        previous_error = error
    raise AssertionError(f"calibrated_location failed to converge: abs_err={abs(error):.3e}")


def print_leg_report(expiry: date, maturity: date, rate: float) -> None:
    """Print par spread, annuity, and 100 bp forward value at the report hazard rates."""
    grid = build_grid(expiry, maturity, rate)
    rebate_unadj = ((expiry - grid.first_accrual_start).days + 1) / 360
    for hazard in REPORT_HAZARDS:
        protection, premium = forward_cds_legs(grid, rate, 0, rebate_unadj, hazard)
        print(
            f"legs at discount rate {rate}, hazard {hazard}: "
            f"par spread (decimal) = {float((protection / premium)[0])!r}, "
            f"annuity (years) = {float(premium[0])!r}, "
            f"forward value at 100 bp (per unit notional) = {float((protection - 0.01 * premium)[0])!r}"
        )


def price_single_name_option(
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
    *,
    diffusion_days: int | None = None,
    n_nodes: int = SPREAD_NODES,
    tail: float = TAIL,
    at_settlement: bool = True,
) -> dict[str, float]:
    """Unified single-name CDS option pricer used by ``spread_option`` and ``theta_option``."""
    coupon = strike if coupon is None else coupon
    grid = build_grid(expiry, maturity, rate, start)
    rebate_unadj = ((expiry - grid.first_accrual_start).days + 1) / 360
    days = (expiry - asof).days
    vol_days = days if diffusion_days is None else diffusion_days

    def state(spread: np.ndarray) -> np.ndarray:
        _, annuity = solve_hazard_for_spread(grid, rate, delay, rebate_unadj, spread, at_settlement=at_settlement)
        return (spread - coupon) * annuity

    protection, premium = forward_cds_legs(grid, rate, delay, rebate_unadj, hazard, at_settlement=at_settlement)
    target = float((protection - coupon * premium)[0])
    par_spread = float((protection / premium)[0])
    survival = exp(-hazard * days / 365)
    width = sigma * sqrt(vol_days / 365)
    scale = NOTIONAL * exp(-rate * days / 365)

    if width == 0.0:
        location = log(par_spread)
        strike_adjustment = float(state(np.array([strike]))[0])
        payoff = max(target - strike_adjustment, 0.0)
    else:
        nodes, weights = np.polynomial.legendre.leggauss(n_nodes)

        def expected(loc: float, left: float) -> float:
            return gl_integrate_normal(left, tail, lambda z: state(np.exp(loc + width * z)), nodes, weights)

        location = calibrated_location(expected, par_spread, width, target, tail=tail)
        strike_adjustment = float(state(np.array([strike]))[0])
        boundary = (log(strike) - location) / width
        if boundary > tail:
            payoff = 0.0
        else:
            payoff = expected(location, max(-tail, boundary)) - strike_adjustment * 0.5 * math.erfc(boundary / sqrt(2))

    clean = scale * survival * (target - strike_adjustment)
    knock_out = scale * survival * payoff
    loss = scale * LOSS_GIVEN_DEFAULT * (1 - survival)
    return {
        "spread": par_spread,
        "forward": target,
        "mean": exp(location + 0.5 * width * width),
        "accrued": strike_adjustment,
        "clean": clean,
        "ko": knock_out,
        "loss": loss,
        "call": knock_out + loss,
        "put": knock_out - clean,
        "zero_call": max(0.0, clean) + loss,
        "zero_put": max(0.0, -clean),
        "annuity": float(premium[0]),
    }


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
    """Knock-out single-name CDS option values by spread quadrature."""
    values = price_single_name_option(
        asof, expiry, maturity, rate, strike, sigma, coupon=coupon, hazard=hazard, delay=delay, start=start
    )
    del values["annuity"]
    return values


def print_spread_option(label: str, values: dict[str, float]) -> None:
    """Print one single-name option line."""
    print(f"{label}: " + ", ".join(f"{name} = {value!r}" for name, value in values.items()))


def compute_index_option(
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
    *,
    n_nodes: int = INDEX_NODES,
    tail: float = TAIL,
) -> dict[str, object]:
    """Price-strike CDS index option values per unit notional."""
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
        exponent = spread * INDEX_DAYS / 360 / LOSS_GIVEN_DEFAULT + rate * INDEX_DAYS / 365
        return (spread - coupon) * INDEX_DAYS / 360 * (-np.expm1(-exponent)) / exponent

    nodes, weights = np.polynomial.legendre.leggauss(n_nodes)

    def forward_error(candidate: float) -> float:
        return gl_integrate_normal(-tail, tail, lambda z: mark(np.exp(candidate + width * z)), nodes, weights) - forward

    location = bisect_root(forward_error, -45.0, -0.1)

    def intrinsic(z: float | np.ndarray) -> float | np.ndarray:
        return scale * mark(np.exp(location + width * z)) + loss + k_factor * (clean / 100 - 1)

    search = np.arange(-tail, tail + 0.01, 0.1)
    crossings = [
        bisect_root(intrinsic, float(lower), float(upper))
        for lower, upper in pairwise(search)
        if intrinsic(float(lower)) * intrinsic(float(upper)) < 0
    ]

    def present_value(sign: int) -> float:
        return exp(-rate) * sum(
            gl_integrate_normal(lower, upper, lambda z: np.maximum(sign * intrinsic(z), 0), nodes, weights)
            for lower, upper in pairwise([-tail, *crossings, tail])
        )

    return {
        "call": float(present_value(1)),
        "put": float(present_value(-1)),
        "loss_adj_fwd_bp": float(1e4 * (protection + front_end * exp(hazard)) / premium),
        "marks": [float(mark(s)) for s in (0.05, 3.0, 100.0)],
    }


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
    """Print price-strike index option values per unit notional."""
    res = compute_index_option(expiry, maturity, rate, clean, sigma, coupon, hazard, scale, loss, k_factor)
    print(
        f"index: rate {rate}, price strike {clean}, hazard {hazard}, volatility {sigma}, "
        f"index factor {scale}, strike factor {k_factor}: "
        f"call (payer, per unit notional) = {res['call']!r}, "
        f"put (receiver, per unit notional) = {res['put']!r}, "
        f"loss-adjusted forward spread (bp) = {res['loss_adj_fwd_bp']!r}, "
        f"marks at spreads 0.05, 3 and 100 = {res['marks']}"
    )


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
    """Print and return the payer value in USD with its one-day diffusion theta."""
    days = (expiry - asof).days
    at_settlement = days > 0
    curr = price_single_name_option(
        asof,
        expiry,
        maturity,
        rate,
        strike,
        sigma,
        coupon=strike,
        hazard=0.02,
        delay=delay,
        start=start,
        diffusion_days=days,
        at_settlement=at_settlement,
    )
    value = curr["call"]
    if days > 0:
        prev = price_single_name_option(
            asof,
            expiry,
            maturity,
            rate,
            strike,
            sigma,
            coupon=strike,
            hazard=0.02,
            delay=delay,
            start=start,
            diffusion_days=days - 1,
            at_settlement=True,
        )
        theta = prev["call"] - value
    else:
        theta = 0.0
    print(
        f"theta: valuation {asof}, expiry {expiry}, strike {strike}: "
        f"payer PV (USD) = {float(value)!r}, "
        f"one-day diffusion theta (USD) = {float(theta)!r}, "
        f"par spread (decimal) = {[curr['spread']]}, "
        f"annuity (years) = {[curr['annuity']]}"
    )
    return value


def print_unit_diagnostics() -> dict[str, float]:
    """Print and return the 19 closed-form/unit-level literals asserted in spread_quadrature/tests.rs."""
    asof, expiry, maturity = STANDARD_DATES
    grid = build_grid(expiry, maturity, 0.03)
    rebate = ((expiry - grid.first_accrual_start).days + 1) / 360
    zero_hazard_put = exp(-0.03) * 0.01 * float(grid.scheduled.sum() - rebate)
    at_settlement = LOSS_GIVEN_DEFAULT * exp(-0.03)
    at_default = LOSS_GIVEN_DEFAULT * 100.0 / 100.03

    def fep_imm_fwd(t: float, r: float, h: float) -> float:
        return LOSS_GIVEN_DEFAULT * h / (h + r) * (-math.expm1(-(h + r) * t)) * exp(r * t)

    def fep_dated_fwd(t: float, h: float) -> float:
        return LOSS_GIVEN_DEFAULT * (-math.expm1(-h * t))

    t_later = (expiry - date(2025, 7, 1)).days / 365
    df_1y = exp(-0.03)
    df_set = exp(-0.03 * 370 / 365)
    cdx_strike = 0.03 / 0.99
    cdx_loss = 0.004 / 0.99
    r0 = spread_option(asof, expiry, maturity, 0.03, 0.0125, 0.3, coupon=0.01, delay=0, start=date(2025, 12, 23))
    r5 = spread_option(asof, expiry, maturity, 0.03, 0.0125, 0.3, coupon=0.01, delay=5, start=date(2025, 12, 23))
    diags = {
        "zero_hazard_put": zero_hazard_put,
        "at_settlement": at_settlement,
        "at_default": at_default,
        "fep_base": fep_imm_fwd(1.0, 0.03, 0.02),
        "fep_bumped": fep_imm_fwd(1.0, 0.03, 0.0201),
        "fep_dated": fep_dated_fwd(1.0, 0.02),
        "t_later": t_later,
        "fep_later": fep_imm_fwd(t_later, 0.03, 0.02),
        "fep_dated_later": fep_dated_fwd(t_later, 0.02),
        "surv_1y": exp(-0.02),
        "surv_later": exp(-0.02 * t_later),
        "df_1y": df_1y,
        "df_set": df_set,
        "cdx_strike": cdx_strike,
        "cdx_loss": cdx_loss,
        "cdx_strike_set": cdx_strike * df_1y / df_set,
        "cdx_loss_set": cdx_loss * df_1y / df_set,
        "clean_fwd_0": r0["forward"] * df_1y * exp(-0.02),
        "clean_fwd_5": r5["forward"] * df_set * exp(-0.02),
    }
    print("unit_diagnostics: " + ", ".join(f"{k}={v!r}" for k, v in diags.items()))
    return diags


def verify_convergence_and_pins(diags: dict[str, float]) -> None:
    """Assert unit diagnostics, quadrature refinement stability, and key test pins."""
    expected_diags = {
        "zero_hazard_put": 0.036_969_184_431_675_406,
        "at_settlement": 0.582_267_320_129_104_9,
        "at_default": 0.599_820_053_983_804_9,
        "fep_base": 0.012_061_406_555_222_772,
        "fep_bumped": 0.012_121_112_572_773_304,
        "fep_dated": 0.011_880_796_015_946_849,
        "t_later": 184 / 365,
        "fep_later": 0.006_064_742_429_356_867,
        "fep_dated_later": 0.006_018_922_119_435_932,
        "surv_1y": 0.980_198_673_306_755_3,
        "surv_later": 0.989_968_463_134_273_4,
        "df_1y": 0.970_445_533_548_508_2,
        "df_set": 0.970_046_802_252_243,
        "cdx_strike": 0.030_303_030_303_030_304,
        "cdx_loss": 0.004_040_404_040_404_04,
        "cdx_strike_set": 0.030_315_486_162_402_69,
        "cdx_loss_set": 0.004_042_064_821_653_692,
        "clean_fwd_0": 0.006_540_022_690_313_298,
        "clean_fwd_5": 0.006_539_914_124_788_965,
    }
    for k, exp_v in expected_diags.items():
        assert abs(diags[k] - exp_v) < 1e-13, f"diag {k}: {diags[k]} vs {exp_v}"

    # Verify single-name quadrature convergence (58 -> 128 nodes, tail 12 -> 14)
    for label, kwargs in [
        (
            "std_100bp",
            dict(
                asof=STANDARD_DATES[0],
                expiry=STANDARD_DATES[1],
                maturity=STANDARD_DATES[2],
                rate=0.03,
                strike=0.01,
                sigma=0.3,
            ),
        ),
        (
            "neg_rate",
            dict(
                asof=STANDARD_DATES[0],
                expiry=STANDARD_DATES[1],
                maturity=STANDARD_DATES[2],
                rate=-0.02,
                strike=0.01,
                sigma=0.3,
            ),
        ),
        (
            "distressed",
            dict(
                asof=STANDARD_DATES[0],
                expiry=STANDARD_DATES[1],
                maturity=STANDARD_DATES[2],
                rate=0.0,
                strike=0.01,
                sigma=0.3,
                hazard=0.25,
            ),
        ),
        (
            "theta_1y",
            dict(
                asof=date(2025, 1, 1),
                expiry=date(2026, 1, 1),
                maturity=date(2030, 1, 1),
                rate=0.03,
                strike=0.0118,
                sigma=0.3,
                start=date(2024, 12, 21),
            ),
        ),
        (
            "theta_1d",
            dict(
                asof=date(2025, 1, 1),
                expiry=date(2025, 1, 2),
                maturity=date(2030, 1, 1),
                rate=0.03,
                strike=0.0118,
                sigma=0.3,
                start=date(2024, 12, 21),
            ),
        ),
    ]:
        base = price_single_name_option(**kwargs, n_nodes=SPREAD_NODES, tail=TAIL)
        fine = price_single_name_option(**kwargs, n_nodes=128, tail=14)
        diff_call = abs(fine["call"] - base["call"])
        diff_put = abs(fine["put"] - base["put"])
        assert diff_call < 1e-7 and diff_put < 1e-7, f"single-name convergence {label}: {diff_call:.3e}, {diff_put:.3e}"

    # Verify index quadrature convergence (96 -> 192 nodes, tail 12 -> 14)
    expiry, maturity = STANDARD_DATES[1], STANDARD_DATES[2]
    for idx_kw in [
        dict(expiry=expiry, maturity=maturity, rate=0.03, clean=103, sigma=0.4, hazard=0.02),
        dict(expiry=expiry, maturity=maturity, rate=0.03, clean=107.9874, sigma=0.35, scale=0.99, k_factor=0.99),
        dict(expiry=expiry, maturity=maturity, rate=0.03, clean=105, sigma=0.0001, scale=0.99, loss=0.004),
    ]:
        base_i = compute_index_option(**idx_kw, n_nodes=INDEX_NODES, tail=TAIL)
        fine_i = compute_index_option(**idx_kw, n_nodes=192, tail=14)
        assert abs(float(fine_i["call"]) - float(base_i["call"])) < 1e-11
        assert abs(float(fine_i["put"]) - float(base_i["put"])) < 1e-11


def main() -> None:
    """Print unified diagnostics, single-name, index, and theta outputs and run convergence guards."""
    diags = print_unit_diagnostics()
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
        expiry_d = asof + timedelta(days=days)
        value = theta_option(
            asof, expiry_d, date(2030, 1, 1), 0.03, strike, 0.3, start=date(2024, 12, 21), delay=5 if days == 0 else 0
        )
        if strike == 0.01 and days:
            for roll in (1, 7):
                rolled = theta_option(asof + timedelta(days=roll), expiry_d, date(2030, 1, 1), 0.03, strike, 0.3)
                print(f"theta: calendar roll of {roll} days, change in payer PV (USD) = {float(rolled - value)!r}")
    theta_option(date(2023, 12, 28), date(2025, 6, 20), date(2030, 6, 20), 0.04, 0.01, 0.4)

    verify_convergence_and_pins(diags)
    print("[PASS] cds_option_reference: unified routines, 19 unit diagnostics, and convergence guards passed.")


if __name__ == "__main__":
    main()
