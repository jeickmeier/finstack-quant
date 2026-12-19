"""Hull-White one-factor Bermudan payer swaption by Gaussian quadrature on a uniform grid.

Run from the repository root with
``uv run --no-sync python -m scripts.golden.reference.rates_gh``.
The script reads no file, imports nothing from the engine and writes nothing.
It prints twelve present values in USD: three parameter sets at 1,501, 3,001,
6,001 and 12,001 grid nodes (showing convergence within USD 0.021 / <1.5e-7
relative between 6,001 and 12,001 nodes).

Reproduces (the pins are two-decimal roundings of the 6,001-node line):

- finstack-quant/valuations/rates/tests/performance/bermudan.rs:25  ``QUADRATURE_USD = 258_351.83``
  (kappa 0.03, sigma 0.01, first exercise month 12, 6,001 nodes prints 258351.8328...); the
  comment at :24 also quotes the 3,001-node value 258351.95
- finstack-quant/valuations/rates/tests/swaption/bermudan_pricing.rs:356  ``HW_5PCT_120BP_USD =
  246_917.60`` (kappa 0.05, sigma 0.012, first exercise month 24, 6,001 nodes prints 246917.5983...)
- finstack-quant/valuations/rates/tests/swaption/bermudan_pricing.rs:357  ``HW_10PCT_50BP_USD =
  134_309.33`` (kappa 0.1, sigma 0.005, first exercise month 24, 6,001 nodes prints 134309.3342...)

The 1,501-node and 3,001-node lines trace grid refinement; comparing 6,001 to
12,001 nodes confirms grid convergence within USD 0.021 (1.5e-7 relative).

Model and conventions, all written into this file:

- Valuation 2025-01-01, time on ACT/365F. Discount factors 1, 0.985, 0.97,
  0.94, 0.85, 0.70 at 0, 0.5, 1, 2, 5 and 10 years, log-linear in time.
- USD 10,000,000 payer swap to 2030-01-01 at a 3% fixed rate. Fixed leg:
  semiannual, 30/360 written as 0.5 per period, less the days from the
  unadjusted to the adjusted exercise date over 360 in the first remaining
  period. Floating leg: quarterly compounded overnight, written as the ratio
  of bond prices over the accrual period, with the convexity factor for
  payment on the adjusted date. Payment and exercise dates are the 1st of the
  month rolled to the following Monday when they fall on a weekend (no
  holidays).
- Exercise on the 1st of every sixth month from the first exercise month up to
  month 54 (eight dates from month 12, six from month 24).
- The state is the Hull-White factor under each exercise date's forward
  measure. The rollback integrates the next date's value against the Gaussian
  transition density with the rectangle rule on a uniform grid of the given
  number of nodes spanning plus and minus nine standard deviations. The grid
  width, the node counts and the rectangle rule are choices of this script.

Produced with Python 3.14.8 and NumPy 2.5.1.
"""

import datetime as dt
import math

import numpy as np

VALUATION_DATE = dt.date(2025, 1, 1)
CURVE_TIMES = [0, 0.5, 1, 2, 5, 10]
CURVE_DISCOUNT_FACTORS = [1, 0.985, 0.97, 0.94, 0.85, 0.70]
FIXED_RATE = 0.03
NOTIONAL = 1e7
FINAL_MONTH = 60
GRID_HALF_WIDTH = 9
CHUNK = 150
# (mean reversion, volatility, first exercise month)
PARAMETER_SETS = [(0.03, 0.01, 12), (0.05, 0.012, 24), (0.1, 0.005, 24)]
NODE_COUNTS = [1501, 3001, 6001, 12001]


def month_start(months: int) -> dt.date:
    """First day of the month ``months`` after January 2025."""
    return dt.date(2025 + (months // 12), months % 12 + 1, 1)


def following_weekday(day: dt.date) -> dt.date:
    """Roll a Saturday or Sunday to the following Monday."""
    return day + dt.timedelta(days=(7 - day.weekday()) if day.weekday() > 4 else 0)


def year_fraction(day: dt.date) -> float:
    """ACT/365F time from the valuation date to ``day``."""
    return (day - VALUATION_DATE).days / 365


def discount(time: float) -> float:
    """Discount factor at ``time`` years, log-linear between the curve knots."""
    return np.exp(np.interp(time, CURVE_TIMES, np.log(CURVE_DISCOUNT_FACTORS)))


def bond_loading(speed: float, span: float) -> float:
    """Hull-White ``B(s) = (1 - exp(-k s)) / k``."""
    return -math.expm1(-speed * span) / speed


def state_variance(speed: float, volatility: float, span: float) -> float:
    """Variance of the Hull-White factor accumulated over ``span`` years."""
    return -0.5 * math.expm1(-2 * speed * span) * volatility**2 / speed


def density(points: np.ndarray) -> np.ndarray:
    """Standard normal density."""
    return np.exp(-0.5 * points * points) / math.sqrt(2 * math.pi)


def bond_price(maturity: float, exercise: float, state: np.ndarray, speed: float, volatility: float) -> np.ndarray:
    """Zero-coupon bond price at time ``exercise`` for ``maturity`` as a function of the factor ``state``."""
    loading = bond_loading(speed, maturity - exercise)
    return (
        discount(maturity)
        / discount(exercise)
        * np.exp(-loading * state - 0.5 * loading * loading * state_variance(speed, volatility, exercise))
    )


def reference(speed: float, volatility: float, first_exercise_month: int, nodes: int) -> float:
    """Bermudan payer swaption value in USD by backward quadrature.

    Args:
        speed: Hull-White mean reversion per year.
        volatility: Hull-White absolute volatility per square-root year.
        first_exercise_month: Months from January 2025 to the first exercise date.
        nodes: Number of uniform grid nodes over plus and minus nine standard deviations.

    Returns:
        The present value at the valuation date.
    """
    grid = np.linspace(-GRID_HALF_WIDTH, GRID_HALF_WIDTH, nodes)
    step = grid[1] - grid[0]
    values = None
    later = 0.0
    later_state = np.zeros(1)
    for month in [*reversed(range(first_exercise_month, FINAL_MONTH, 6)), 0]:
        exercise_date = following_weekday(month_start(month))
        exercise = year_fraction(exercise_date)
        state = grid * math.sqrt(state_variance(speed, volatility, exercise)) if exercise > 0 else np.zeros(1)
        if values is not None:
            # Under the forward measure of the later date the factor at this date has mean
            # -V(e) * B(u - e) from tilting by P(e, u), and the later factor is centered.
            # Regress the later factor on this one minus that mean with slope exp(-k (u - e)).
            spread = math.sqrt(state_variance(speed, volatility, later - exercise))
            conditional = np.exp(-speed * (later - exercise)) * (
                state + state_variance(speed, volatility, exercise) * bond_loading(speed, later - exercise)
            )
            weight = step * math.sqrt(state_variance(speed, volatility, later)) / spread
            continuation = np.zeros_like(state)
            for offset in range(0, len(state), CHUNK):
                continuation[offset : offset + CHUNK] = (
                    density((later_state[None, :] - conditional[offset : offset + CHUNK, None]) / spread)
                    @ values
                    * weight
                )
            continuation *= bond_price(later, exercise, state, speed, volatility)
        else:
            continuation = np.zeros_like(state)
        if month == 0:
            return continuation.item()
        stub = (exercise_date - month_start(month)).days / 360
        fixed = sum(
            (0.5 - (stub if pay_month == month + 6 else 0))
            * bond_price(year_fraction(following_weekday(month_start(pay_month))), exercise, state, speed, volatility)
            for pay_month in range(month + 6, FINAL_MONTH + 1, 6)
        )
        floating = np.zeros_like(state)
        for pay_month in range(month + 3, FINAL_MONTH + 1, 3):
            accrual_start = year_fraction(max(exercise_date, month_start(pay_month - 3)))
            accrual_end = year_fraction(month_start(pay_month))
            payment = year_fraction(following_weekday(month_start(pay_month)))
            delay = math.exp(
                -bond_loading(speed, payment - accrual_end)
                * (
                    bond_loading(speed, accrual_end - accrual_start)
                    * math.exp(-speed * (accrual_end - accrual_start))
                    * state_variance(speed, volatility, accrual_start - exercise)
                    + 0.5 * volatility**2 * bond_loading(speed, accrual_end - accrual_start) ** 2
                )
            )
            floating += (
                bond_price(accrual_start, exercise, state, speed, volatility)
                / bond_price(accrual_end, exercise, state, speed, volatility)
                * delay
                - 1
            ) * bond_price(payment, exercise, state, speed, volatility)
        values = np.maximum(continuation, NOTIONAL * (floating - FIXED_RATE * fixed))
        later, later_state = exercise, state
    raise RuntimeError("the rollback ended before the valuation date")


def main() -> None:
    """Print the swaption value for every parameter set and node count."""
    for speed, volatility, first_exercise_month in PARAMETER_SETS:
        for nodes in NODE_COUNTS:
            value = reference(speed, volatility, first_exercise_month, nodes)
            print(
                f"kappa {speed}, sigma {volatility}, first exercise month {first_exercise_month}, "
                f"{nodes} nodes: Bermudan payer PV (USD) = {value!r}"
            )


if __name__ == "__main__":
    main()
