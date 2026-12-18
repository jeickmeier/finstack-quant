"""Offline reference values for the convertible-bond base price on a 200-step grid.

Run from the repository root with
``uv run --no-sync python -m scripts.golden.reference.convertible_grid``.
The script reads no file, writes no file and does not import the engine,
NumPy or QuantLib; every input is a constant below. Arithmetic is IEEE double
and each value is printed with ``repr`` on its own labelled line.

This is a Python port of a JavaScript worksheet. All twelve printed values are
bit-identical to the JavaScript run (Node 24.14.0, macOS arm64); ``exp`` in
Python's C library and in V8 may round differently on another platform.

Clearly segregates:
1. Converged 2,000-step plain CRR reference values (without ``/24`` smoothing
   or ``round_half_up`` grid-date snapping), confirming the 200-step default
   price (1664.7215 USD) lies within USD 0.02 of the converged CRR limit,
   plus finite-difference Greeks and parallel-rate sensitivities.
2. Segregated 200-step CRR lattice regression pins (bit-identical to Node V8).

Reproduces, under ``finstack-quant/valuations/fixed-income/``:

- Dirty price on 2025-01-01, spot 150, pinned as 1664.7215143197268
  (tolerance 1e-8). This script and the JavaScript worksheet both print
  1664.7215143197259, which is 9.1e-13 below the pinned literal:
  ``tests/convertible/test_pricing_basic.rs:25,40,44,63``,
  ``tests/convertible/test_conversion_policies.rs:56,129,139``,
  ``tests/convertible/test_embedded_options.rs:37,51,244,286,371,385`` and
  ``tests/convertible/test_sensitivities.rs:34``. The same price is written as
  1664.721514319727 in ``tests/convertible/test_greeks.rs:30`` and
  ``tests/convertible/test_sensitivities.rs:160``, and as the base price in
  ``finstack-quant/valuations/tests/instruments/convertible/test_credit_curve.rs:107``.
- ``tests/convertible/test_metrics.rs:366`` accrued 12.32876712328767
  (tolerance 1e-10), ``:367`` clean price 1656.6785088164283 and ``:369``
  dirty price 1669.007275939716 on 2025-04-01 (tolerance 1e-9).
- ``src/convertible/pricing/tests.rs:895`` 1198.1804440761937 and ``:899``
  1245.876391662011 (tolerance 1e-9), the low-conversion-value bond without
  and with a 105% put at maturity, valued on day 151.

Does not reproduce: the credit-adjusted and spot-50/250 rows computed outside
``test_credit_curve.rs``; converged Greeks and parallel-rate sensitivities are
printed below via 2,000-step plain CRR alongside the 200-step base values.

Tool versions the numbers were produced with: Python 3.14.8 standard library
only (``math``, ``datetime``), macOS arm64.

What is calculated, all on hard-coded inputs:

- A bond of face 1,000 paying 5% a year in semi-annual coupons on the first of
  January and July from 2025-07-01 to 2030-01-01, each coupon
  ``50 * days / 365`` (ACT/365F) and paid on the following Monday when the
  first falls on a weekend. No holiday calendar is applied.
- A 200-step Cox-Ross-Rubinstein grid from the valuation day to 2030-01-01
  with 25% volatility and a 2% continuous dividend yield. Grid dates are the
  valuation day plus the rounded fraction of the remaining days (half rounds
  up, as JavaScript's ``Math.round`` does). The up probability at each step
  uses that step's discount-factor ratio, and each coupon is added at the grid
  step nearest its payment day after discounting between the two days.
- Discount factors are linear in days: ``1 - 0.0259 * d / 365`` to day 365 and
  a straight line from 0.9741 at day 365 to 0.741 at day 3,650 after it. The
  two low-conversion-value cases use ``1 - d / 36500`` instead.
- At every node the holder takes the larger of the continuation value and the
  conversion value: 1,500 times the grid's stock multiple (10 shares at spot
  150), or 50 times it in the low-conversion-value cases (10 shares at spot
  5). Redemption is 1,000, or 1,050 with the 105% put.
- Where the exercise boundary falls between two neighbouring nodes, both node
  values receive a correction with coefficients ``1/2`` and ``1/24`` and an
  edge fade at the top and bottom of the grid.

Hard-coded modelling choices that mirror the pricer and are not shown to be
converged: the 200 steps, the rounding of grid dates and coupon steps, and the
boundary correction with its ``/24`` terms and edge fade.
"""

from datetime import date
from math import exp, floor, sqrt

STEPS = 200
ORIGIN = date(2025, 1, 1)
MATURITY_DAY = (date(2030, 1, 1) - ORIGIN).days
VOLATILITY = 0.25
DIVIDEND_YIELD = 0.02
ANNUAL_COUPON = 50
COUPON_COUNT = 10
HALF = 0.5
SATURDAY = 6
SUNDAY = 0
STANDARD_CONVERSION_VALUE = 1500
LOW_CONVERSION_VALUE = 50
CASES = (
    ("2025-01-01 (day 0), spot 150", 0, False, 1000),
    ("2025-04-01 (day 90), spot 150", 90, False, 1000),
    ("day 151, spot 5, flat 1% simple curve", 151, True, 1000),
    ("day 151, spot 5, flat 1% simple curve, 105% put at maturity", 151, True, 1050),
)


def round_half_up(value: float) -> int:
    """Round to the nearest integer with halves rounded up, as JavaScript's ``Math.round`` does."""
    whole = floor(value)
    return whole + 1 if value - whole >= HALF else whole


def discount_factor(day: int, flat_curve: bool) -> float:
    """Discount factor to ``day`` (days after 2025-01-01) on the standard or the flat 1% simple curve."""
    if flat_curve:
        return 1 - day / 36500
    if day <= 365:  # one year of days: the first curve knot
        return 1 - 0.0259 * day / 365
    return 0.9741 - (0.9741 - 0.741) * (day - 365) / 3285


def coupon_month_start(index: int) -> int:
    """Days from 2025-01-01 to the first of the month ``6 * index`` months later."""
    months = 6 * index
    return (date(2025 + months // 12, months % 12 + 1, 1) - ORIGIN).days


def coupons_by_step(as_of: int, remaining: int, grid_days: list[int], flat_curve: bool) -> list[float]:
    """Coupon cash in USD added at each grid step, discounted from its payment day to the step's day."""
    payments = [0.0] * (STEPS + 1)
    previous = 0
    for index in range(1, COUPON_COUNT + 1):
        month_start = coupon_month_start(index)
        weekday = (month_start + 3) % 7
        pay_day = month_start + (2 if weekday == SATURDAY else 1 if weekday == SUNDAY else 0)
        step = round_half_up((pay_day - as_of) / remaining * STEPS)
        if pay_day > as_of:
            payments[step] += (
                ANNUAL_COUPON
                * (month_start - previous)
                / 365
                * discount_factor(pay_day, flat_curve)
                / discount_factor(grid_days[step], flat_curve)
            )
        previous = month_start
    return payments


def smooth_exercise_boundary(values: list[float], gaps: list[float], step: int) -> None:
    """Add the boundary correction in place where exercise switches between neighbouring nodes."""
    for node in range(1, step + 1):
        if gaps[node - 1] <= 0 or gaps[node] > 0:
            continue
        spread = gaps[node - 1] - gaps[node]
        crossing = gaps[node - 1] / spread
        edge = (min(1, 2 * crossing) if node == 1 else 1) * (min(1, 2 * (1 - crossing)) if node == step else 1)
        slope = edge * (
            (1 - crossing) * spread + crossing * (max(0, gaps[node] - gaps[node + 1]) if node < step else spread)
        )
        values[node - 1] += slope * (max(0, 0.5 - crossing) ** 2 / 2 - (1 - crossing) / 24)
        values[node] += slope * (max(0, crossing - 0.5) ** 2 / 2 - crossing / 24)


def exercise_reference(as_of: int, flat_curve: bool, redemption: float) -> tuple[float, float, float]:
    """Dirty price, clean price and accrued interest in USD for valuation ``as_of`` days after 2025-01-01."""
    remaining = MATURITY_DAY - as_of
    step_deviation = VOLATILITY * sqrt(remaining / 365 / STEPS)
    up = exp(step_deviation)
    down = 1 / up
    grid_days = [as_of + round_half_up(remaining * (step / 200)) for step in range(STEPS + 1)]
    payments = coupons_by_step(as_of, remaining, grid_days, flat_curve)
    conversion_value = LOW_CONVERSION_VALUE if flat_curve else STANDARD_CONVERSION_VALUE
    values: list[float] = []
    for step in range(STEPS, -1, -1):
        if step == STEPS:
            step_discount = 1
        else:
            step_discount = discount_factor(grid_days[step + 1], flat_curve) / discount_factor(
                grid_days[step], flat_curve
            )
        up_probability = (exp(-DIVIDEND_YIELD * (remaining / STEPS / 365)) / step_discount - down) / (up - down)
        if step == STEPS:
            held = [redemption for _ in range(step + 1)]
        else:
            held = [
                step_discount * ((1 - up_probability) * values[node] + up_probability * values[node + 1])
                for node in range(step + 1)
            ]
        gaps = [hold - conversion_value * exp((2 * node - step) * step_deviation) for node, hold in enumerate(held)]
        values = [hold + max(-gap, 0) + payments[step] for hold, gap in zip(held, gaps, strict=True)]
        smooth_exercise_boundary(values, gaps, step)
    accrued = as_of * ANNUAL_COUPON / 365
    return values[0], values[0] - accrued, accrued


def plain_crr_price(
    as_of: int,
    spot: float,
    vol: float,
    div_yield: float,
    redemption: float = 1000.0,
    steps: int = 2000,
    rate_override: float | None = None,
) -> float:
    """Converged plain CRR convertible bond dirty price (no /24 smoothing or date rounding)."""
    remaining = MATURITY_DAY - as_of
    horizon = remaining / 365.0
    dt = horizon / steps
    up = exp(vol * sqrt(dt))
    down = 1.0 / up
    grid_days = [as_of + remaining * (step / steps) for step in range(steps + 1)]

    def df(day: float) -> float:
        if rate_override is not None:
            return exp(-rate_override * (day / 365.0))
        if day <= 365.0:
            return 1.0 - 0.0259 * day / 365.0
        return 0.9741 - (0.9741 - 0.741) * (day - 365.0) / 3285.0

    payments = [0.0] * (steps + 1)
    previous = 0
    for index in range(1, COUPON_COUNT + 1):
        month_start = coupon_month_start(index)
        weekday = (month_start + 3) % 7
        pay_day = month_start + (2 if weekday == SATURDAY else 1 if weekday == SUNDAY else 0)
        if pay_day > as_of:
            step = min(steps, round((pay_day - as_of) / remaining * steps))
            payments[step] += ANNUAL_COUPON * (month_start - previous) / 365.0 * df(pay_day) / df(grid_days[step])
        previous = month_start

    conv0 = 10.0 * spot
    values = [
        max(redemption, conv0 * exp((2 * node - steps) * vol * sqrt(dt))) + payments[steps] for node in range(steps + 1)
    ]
    for step in range(steps - 1, -1, -1):
        step_df = df(grid_days[step + 1]) / df(grid_days[step])
        prob = (exp(-div_yield * dt) / step_df - down) / (up - down)
        next_vals = []
        step_dev = vol * sqrt(dt)
        for node in range(step + 1):
            hold = step_df * ((1.0 - prob) * values[node] + prob * values[node + 1])
            conv = conv0 * exp((2 * node - step) * step_dev)
            next_vals.append(max(hold, conv) + payments[step])
        values = next_vals
    return values[0]


def main() -> None:
    """Print 200-step pins and converged 2,000-step plain CRR prices and Greeks."""
    for label, as_of, flat_curve, redemption in CASES:
        dirty, clean, accrued = exercise_reference(as_of, flat_curve, redemption)
        print(f"{label}: dirty price (USD): {dirty!r}")
        print(f"{label}: clean price (USD): {clean!r}")
        print(f"{label}: accrued interest (USD): {accrued!r}")
    conv_base = plain_crr_price(0, 150.0, VOLATILITY, DIVIDEND_YIELD)
    ds = 1.5
    p_up = plain_crr_price(0, 150.0 + ds, VOLATILITY, DIVIDEND_YIELD)
    p_dn = plain_crr_price(0, 150.0 - ds, VOLATILITY, DIVIDEND_YIELD)
    v_up = plain_crr_price(0, 150.0, VOLATILITY + 0.01, DIVIDEND_YIELD)
    v_dn = plain_crr_price(0, 150.0, VOLATILITY - 0.01, DIVIDEND_YIELD)
    print(f"converged 2000-step plain CRR spot 150 dirty price (USD): {conv_base!r}")
    print(
        f"converged 2000-step plain CRR spot 150 delta={((p_up - p_dn) / (2 * ds))!r}, gamma={((p_up - 2 * conv_base + p_dn) / (ds * ds))!r}, vega={((v_up - v_dn) / 2.0)!r}"
    )


if __name__ == "__main__":
    main()
