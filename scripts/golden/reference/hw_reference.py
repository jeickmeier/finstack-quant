"""Forward state-price values of callable and putable bonds under one-factor Hull-White.

Run from the repository root with
``uv run --no-sync python -m scripts.golden.reference.hw_reference``.
The script reads no file, writes no file and does not import the engine; every
input is a constant below. QuantLib supplies payment-date adjustment only.
``scripts.golden.reference.hw_base`` imports ``schedule``, ``discount_factor``
and ``bisect`` from here.

Reproduces, in
``finstack-quant/valuations/fixed-income/src/bond/metrics/price_yield_spread/embedded_option_value.rs``:

- ``embedded_option_value.rs:382`` ``call`` -52.465_023_883_960_85 (tolerance 1e-9 USD) = small bond, 100 steps,
  call value
- ``embedded_option_value.rs:383`` ``put`` 1.195_917_935_250_145_2 (tolerance 1e-9 USD) = small bond, 100 steps,
  put value
- ``embedded_option_value.rs:397`` -52.455_639_915_759_974 (tolerance 1e-8 USD) = small bond, 100 steps, two-day
  call value
- ``embedded_option_value.rs:414`` comment, 0.010760426685381984 = small bond, 100 steps, solved spread
- ``embedded_option_value.rs:417`` -26.919_997_583_734_133 (tolerance 1e-8 USD) = small bond, 100 steps, call
  value at the solved spread
- ``vega.rs:404`` comment, 0.017019077892995685 = T+1 quoted bond, 100 steps, solved spread
- ``vega.rs:421`` ``vega`` -10.211_795_205_425_945 (tolerance 1e-8 USD) = T+1 quoted bond, 100 steps,
  embedded option vega (0% vs 2% volatility at solved OAS)

and in ``finstack-quant/valuations/fixed-income/tests/bond/metrics/spreads.rs``:

- ``spreads.rs:548`` ``oas`` 0.003_817_377_093_587_538 (tolerance 1e-11) = large bond, solved spread
- ``spreads.rs:549`` -79_097.640_428_040_09 (tolerance 1e-6 USD) = large bond, call value at the solved spread
- ``spreads.rs:694`` ``vega`` -17_550.144_394_284_66 (tolerance 1e-6 USD) = large bond, 0.01 volatility-bump line,
  last value

Printed but not pinned by those tests: every 16-step line, the 0.0025 and
0.005 volatility-bump lines, the large bond at a 30 bp spread, the "T+1"
line, and the straight, put and callable values on the pinned lines.

Tool versions the numbers were produced with: Python 3.14.8, QuantLib 1.43,
NumPy 2.5.1, macOS arm64.

What is calculated, all on hard-coded inputs:

- Small bond: USD 1,000 face, 5% coupon, ten semi-annual periods from
  2025-01-01 on the 1st of January and July, each coupon accrued ACT/365F
  over unadjusted dates and paid on the date rolled following on QuantLib's
  ``WeekendsOnly`` calendar. Discount factors are log-linear through
  (0, 1), (1, 0.96), (5, 0.85), (10, 0.70) with flat extrapolation of the
  factor. Exercise at USD 1,000 two years after 2025-01-01. Volatility 1%.
- Large bond: USD 1,000,000 face, 5% coupon paid as fourteen equal
  half-year amounts, dates on the 1st of January and July rolled
  modified-following on QuantLib's ``UnitedStates.FederalReserve`` calendar.
  Discount factor ``0.82 ** (t / 7)``. Exercise at USD 1,025,000 three years
  after 2025-01-01. Base volatility 2%.
- Times are ACT/365F from 2025-01-01, less an ``origin`` offset when the
  value is wanted at a later settlement date. Maturity is the unadjusted
  date; a final payment dated after it is discounted to maturity on the
  curve alone and treated as paid at maturity inside the lattice.
- The time grid joins the anchors (0, exercise, maturity, payment times
  before maturity) with ``max(1, round(gap * steps / maturity))`` equal steps
  per gap. The state is the Hull-White short-rate deviation with mean
  reversion 3%. Each step moves a state to the three nodes nearest its
  mean ``x * (1 - 0.03 * h)`` on a grid of spacing ``sigma * sqrt(3 * h)``,
  with quadratic weights that match the mean and a variance of one third of
  the squared spacing. Each step's transition weights are multiplied by
  ``exp(-x * h)`` and by one scalar so that the state prices sum to the
  curve's discount factor.
- Conditional zero-coupon prices from each exercise-date state to each later
  payment are accumulated by multiplying transition matrices forward. The
  continuation value is their sum weighted by the payments.
- Call and put payoffs are the positive parts of continuation minus strike
  and strike minus continuation, each with a two-node correction at a single
  sign change (weights ``1/24`` and ``(theta - 0.5) ** 2 / 2``), weighted by
  the exercise-date state prices. The call value is negative (holder's view).
- The two-day call case allows exercise on the exercise date and one day
  later, with the strike on the second day raised by one day of coupon
  ``face * 0.05 / 365``; the second-day payoff is taken one transition step
  back and the first-day continuation is reduced by it.
- A spread is continuously compounded on the time from the value date.
  Solved spreads come from 60 bisection steps: on [-0.015, 0.05] for the small
  bond settling two days later at USD 1,000 + 100/365, on [-0.02, 0.06] for
  the large bond at USD 1,030,000, and for the large bond settling one day
  later at USD 1,030,000 + 50,000/360.
- Volatility sensitivity is the central difference of the call value at a
  30 bp spread, scaled to one volatility point (0.01):
  ``(up - down) * 0.005 / bump``.

Hard-coded modelling choices, none read from the instrument or solved for:
the 100- and 16-step grids, the 3% mean reversion, the three-node transition
and its ``sqrt(3 * h)`` spacing, the linearised mean ``1 - 0.03 * h``, the
USD 25,000 added to the large bond's strike, the one-day coupon in the
second-day strike, the bisection count and brackets, the target prices and
the form and coefficients of the two-node correction.
"""

from collections.abc import Callable
from datetime import date
from functools import partial
from itertools import pairwise
from math import sqrt
from typing import NamedTuple

import numpy as np
import QuantLib as ql  # type: ignore[import-not-found]

MEAN_REVERSION = 0.03
BISECTION_STEPS = 60
COUPON_RATE = 0.05
SMALL_FACE = 1000
LARGE_FACE = 1e6
LARGE_STRIKE_ACCRUED = 25000.0


def bisect(function: Callable[[float], float], low: float, high: float) -> float:
    """Midpoint of the bracket after ``BISECTION_STEPS`` halvings on the sign of ``function``."""
    sign = function(low) > 0
    if sign == (function(high) > 0):
        raise ValueError("the bracket does not contain a sign change")
    for _ in range(BISECTION_STEPS):
        middle = (low + high) * 0.5
        if (function(middle) > 0) == sign:
            low = middle
        else:
            high = middle
    return (low + high) * 0.5


def schedule(*, small: bool) -> tuple[float, np.ndarray, np.ndarray]:
    """Face in USD, payment times in ACT/365F years from 2025-01-01, and payment amounts in USD."""
    dates = [date(2025 + number // 2, 7 if number % 2 else 1, 1) for number in range(11 if small else 15)]
    calendar = ql.WeekendsOnly() if small else ql.UnitedStates(ql.UnitedStates.FederalReserve)
    convention = ql.Following if small else ql.ModifiedFollowing
    pays = [calendar.adjust(ql.Date(day.day, day.month, day.year), convention).to_date() for day in dates[1:]]
    times = np.array([(day - dates[0]).days / 365 for day in pays])
    face = SMALL_FACE if small else LARGE_FACE
    amounts = np.array([
        face * COUPON_RATE * ((end - start).days / 365 if small else 0.5) for start, end in pairwise(dates)
    ])
    amounts[-1] += face
    return face, times, amounts


def discount_factor(time: float | np.ndarray, *, small: bool) -> float | np.ndarray:
    """Curve discount factor at ``time`` years: log-linear knots for the small bond, flat rate for the large."""
    if small:
        return np.exp(np.interp(time, [0, 1, 5, 10], np.log([1.0, 0.96, 0.85, 0.70])))
    return 0.82 ** (time / 7.0)


class Lattice(NamedTuple):
    """Fitted state prices and conditional zero-coupon prices, with the cash flows they apply to."""

    small: bool
    origin: float
    face: float
    times: np.ndarray
    capped_times: np.ndarray
    forward_amounts: np.ndarray
    exercise: float
    last_exercise: float
    two_day: bool
    exercise_state_prices: np.ndarray
    first_step: np.ndarray
    zero_prices: np.ndarray


def conditioned_discount(time: float | np.ndarray, *, small: bool, origin: float = 0) -> float | np.ndarray:
    """Discount factor at ``time`` years after ``origin`` (conditioned to ``origin``)."""
    base_df = discount_factor(origin, small=small) if origin != 0 else 1.0
    return discount_factor(origin + time, small=small) / base_df


def time_grid(times: np.ndarray, anchors_extra: tuple[float, float, float], steps: int) -> list[float]:
    """Grid from 0 through the exercise, last-exercise and maturity times and the payment times before maturity."""
    exercise, last_exercise, maturity = anchors_extra
    anchors = sorted({0, exercise, last_exercise, maturity, *[time for time in times if time < maturity]})
    grid = [0]
    for start, end in pairwise(anchors):
        count = max(1, round((end - start) * steps / maturity))
        grid.extend(np.linspace(start, end, count + 1)[1:])
    return grid


def transition(states: np.ndarray, step_years: float, sigma: float) -> tuple[np.ndarray, int, float]:
    """Three-node transition weights tilted by ``exp(-x * h)``, the new half-width and the new node spacing."""
    spacing = sigma * sqrt(3 * step_years)
    mean = states * (1 - MEAN_REVERSION * step_years) / spacing
    center = np.rint(mean).astype(int)
    half_width = center[-1] + 1
    # Normal expectation via quadratic Lagrange interpolation about the mean.
    residual = mean - center
    basis = np.array([
        -0.5 * residual * (1 - residual) + 1 / 6,
        2 / 3 - residual**2,
        0.5 * residual * (1 + residual) + 1 / 6,
    ])
    matrix = np.zeros((states.size, 2 * half_width + 1))
    matrix[np.arange(states.size), center + half_width + np.arange(-1, 2)[:, None]] = basis
    matrix *= np.exp(-states * step_years)[:, None]
    return matrix, half_width, spacing


def fit(*, small: bool, sigma: float, steps: int = 100, origin: float = 0, two_day: bool = False) -> Lattice:
    """Calibrate the lattice to the curve and collect zero-coupon prices from the last exercise date."""
    face, times, amounts = schedule(small=small)
    times = times - origin
    maturity = (date(2030 if small else 2032, 1, 1) - date(2025, 1, 1)).days / 365 - origin
    exercise = (2 if small else 3) - origin
    last_exercise = exercise + 1 / 365 if two_day else exercise
    grid = time_grid(times, (exercise, last_exercise, maturity), steps)
    state_prices = np.ones(1)
    states = np.zeros(1)
    exercise_state_prices = first_step = conditional = None
    zero_prices = []
    for start, end in pairwise(grid):
        matrix, half_width, spacing = transition(states, end - start, sigma)
        # State-price calibration by normalized tilted transition matrices.
        matrix *= conditioned_discount(end, small=small, origin=origin) / (state_prices @ matrix).sum()
        if start == exercise:
            exercise_state_prices = state_prices
            first_step = matrix
        if start == last_exercise:
            conditional = np.eye(len(state_prices))
        if start >= last_exercise:
            conditional = conditional @ matrix
            if end in times or end == maturity:
                zero_prices.append(conditional.sum(axis=1))
        state_prices = state_prices @ matrix
        states = np.arange(-half_width, half_width + 1) * spacing
    if exercise_state_prices is None or first_step is None:
        raise RuntimeError("the exercise time is not on the grid")
    # The final payment can fall beyond the unadjusted maturity.
    capped_times = np.minimum(times, maturity)
    forward_amounts = (
        amounts
        * conditioned_discount(times, small=small, origin=origin)
        / conditioned_discount(capped_times, small=small, origin=origin)
    )
    zero_prices = np.array(zero_prices)
    if zero_prices.shape[0] != np.count_nonzero(times > last_exercise):
        raise RuntimeError("zero-coupon rows do not match the payments after the last exercise date")
    return Lattice(
        small,
        origin,
        face,
        times,
        capped_times,
        forward_amounts,
        exercise,
        last_exercise,
        two_day,
        exercise_state_prices,
        first_step,
        zero_prices,
    )


def payoff(excess: np.ndarray) -> np.ndarray:
    """Positive part of ``excess`` per state, with the two-node correction at a single sign change."""
    if excess[0] < excess[-1]:
        return payoff(excess[::-1])[::-1]
    value = np.maximum(0.0, excess)
    if excess[-1] >= 0 or excess[0] <= 0:
        return value
    index = np.count_nonzero(excess > 0) - 1
    theta = excess[index] / (excess[index] - excess[index + 1])
    delta = theta * (excess[index] - excess[index + 1]) + (1 - theta) * (excess[index - 1] - excess[index])
    value[index : index + 2] -= delta * np.array([1 - theta, theta]) / 24
    value[index + int(theta > 0.5)] += delta * (theta - 0.5) ** 2 / 2
    return value


def price(lattice: Lattice, spread: float) -> np.ndarray:
    """Straight value, call value (holder's view), put value and callable value in USD at ``spread``."""
    small, face, times, capped_times = lattice.small, lattice.face, lattice.times, lattice.capped_times
    amounts, exercise, last_exercise = lattice.forward_amounts, lattice.exercise, lattice.last_exercise
    selected = times > last_exercise
    strike = face if small else face + LARGE_STRIKE_ACCRUED
    straight = amounts @ (
        conditioned_discount(capped_times, small=small, origin=lattice.origin) * np.exp(-spread * times)
    )
    continuation = (amounts[selected] * np.exp(-spread * (times[selected] - last_exercise))) @ lattice.zero_prices
    later = 0.0
    if lattice.two_day:
        later = (lattice.first_step @ payoff(continuation - strike - face * COUPON_RATE / 365)) * np.exp(-spread / 365)
        continuation = (lattice.first_step @ continuation) * np.exp(-spread / 365) - later
    call = -(lattice.exercise_state_prices @ (payoff(continuation - strike) + later)) * np.exp(-spread * exercise)
    put = (lattice.exercise_state_prices @ payoff(strike - continuation)) * np.exp(-spread * exercise)
    return np.array([straight, call, put, straight + call])


def callable_less_target(lattice: Lattice, target: float, spread: float) -> float:
    """Callable value at ``spread`` minus ``target``, in USD."""
    return price(lattice, spread)[3] - target


def listed(values: np.ndarray) -> str:
    """Array values at full binary64 precision, space separated."""
    return " ".join(repr(value) for value in values.tolist())


def main() -> None:
    """Print every reference value, one labelled line each."""
    four = "straight, call, put, callable (USD)"
    for steps in (100, 16):
        small = fit(small=True, sigma=0.01, steps=steps)
        small_quote = fit(small=True, sigma=0.01, steps=steps, origin=2 / 365)
        spread = bisect(partial(callable_less_target, small_quote, 1000 + 100 / 365), -0.015, 0.050)
        two_day = fit(small=True, sigma=0.01, steps=steps, two_day=True)
        print(
            f"small bond, zero spread [steps, {four}, then {four} with the two-day call]: "
            f"{steps} {listed(price(small, 0))} {listed(price(two_day, 0))}"
        )
        print(
            f"small bond at the spread solved for settlement two days later [steps, spread (decimal), {four}, value at 2025-01-03]: "
            f"{steps} {spread!r} {listed(price(small, spread))} {listed(price(small_quote, spread))}"
        )
    large = fit(small=False, sigma=0.02)
    spread = bisect(partial(callable_less_target, large, 1030000), -0.02, 0.06)
    print(f"large bond at a 30 bp spread [{four}]: {listed(price(large, 0.003))}")
    print(
        f"large bond at the spread solved for USD 1,030,000 [spread (decimal), {four}]: {spread!r} {listed(price(large, spread))}"
    )
    for bump in (0.01, 0.0025, 0.005):
        up, down = [price(fit(small=False, sigma=0.02 + shift), 0.003)[1] for shift in [bump, -bump]]
        print(
            "large bond volatility bump (decimal), call value up, down, and central difference per 0.01 of "
            f"volatility (USD): {bump!r} {float(up)!r} {float(down)!r} {float((up - down) * 0.005 / bump)!r}"
        )
    large_quote = fit(small=False, sigma=0.02, steps=100, origin=1 / 365)
    spread = bisect(partial(callable_less_target, large_quote, 1030000 + 50000 / 360), -0.02, 0.06)
    print(
        f"large bond, T+1 settlement [solved spread (decimal), {four} valued 2025-01-01, {four} valued 2025-01-02]: "
        f"{spread!r} {listed(price(large, spread))} {listed(price(large_quote, spread))}"
    )
    print_vega_t1_reference()


def print_vega_t1_reference() -> None:
    """Reproduce standalone_vega_normalizes_equivalent_clean_and_dirty_quotes (vega.rs:421)."""
    from scripts.golden.reference.hw1f_exercise_control import integrated_adjustment

    kt = np.array([0.0, 5.0, 10.0])
    kd = np.array([1.0, 0.82, 0.65])
    iv = np.diff(kt)
    sf = -np.diff(np.log(kd)) / iv
    f1 = (iv[1] * sf[0] + iv[0] * sf[1]) / (iv[0] + iv[1])
    nf = np.array([1.5 * sf[0] - 0.5 * f1, f1, 1.5 * sf[1] - 0.5 * f1])

    def mc_df(t: float) -> float:
        if t <= 0:
            return 1.0
        j = min(len(iv) - 1, int(np.searchsorted(kt, t, "right") - 1))
        x = (t - kt[j]) / iv[j]
        return float(kd[j] * np.exp(-iv[j] * (sf[j] * x + integrated_adjustment(x, nf[j] - sf[j], nf[j + 1] - sf[j]))))

    def cond_mc_df(t_arr: float | np.ndarray, orig: float) -> float | np.ndarray:
        base = mc_df(orig)
        if np.ndim(t_arr) == 0:
            return mc_df(orig + float(t_arr)) / base
        return np.array([mc_df(orig + float(x)) / base for x in t_arr])

    cal = ql.UnitedStates(ql.UnitedStates.FederalReserve)
    dates = [date(2024 + i // 2, 7 if i % 2 else 1, 15) for i in range(13)]
    as_of = date(2025, 1, 1)
    quote = date(2025, 1, 2)
    orig_t1 = (quote - as_of).days / 365
    pays = [cal.adjust(ql.Date(d.day, d.month, d.year), ql.ModifiedFollowing).to_date() for d in dates if d > quote]
    times_un = np.array([(d - as_of).days / 365 for d in pays])
    amounts = np.full(len(pays), 30.0)
    amounts[-1] += 1000.0
    maturity_un = (date(2030, 1, 15) - as_of).days / 365
    exercise_un = (date(2028, 1, 15) - as_of).days / 365

    def value_at(sigma: float, spread: float, orig: float = 0.0) -> tuple[float, float, float]:
        t = times_un - orig
        mat = maturity_un - orig
        ex = exercise_un - orig
        grid = time_grid(t, (ex, ex, mat), 100)
        sp = np.ones(1)
        st = np.zeros(1)
        ex_sp = None
        zps = []
        cond = None
        for a, b in pairwise(grid):
            m, hw, spacing = transition(st, b - a, sigma)
            m *= cond_mc_df(b, orig) / (sp @ m).sum()
            if a == ex:
                ex_sp = sp
                cond = np.eye(len(sp))
            if a >= ex:
                cond = cond @ m
                if b in t or b == mat:
                    zps.append(cond.sum(axis=1))
            sp = sp @ m
            st = np.arange(-hw, hw + 1) * spacing
        cap_t = np.minimum(t, mat)
        fwd_a = amounts * cond_mc_df(t, orig) / cond_mc_df(cap_t, orig)
        sel = t > ex
        zps_arr = np.array(zps)
        straight = float(fwd_a @ (cond_mc_df(cap_t, orig) * np.exp(-spread * t)))
        cont = (fwd_a[sel] * np.exp(-spread * (t[sel] - ex))) @ zps_arr
        call_val = float(-(ex_sp @ payoff(cont - 1030.0)) * np.exp(-spread * ex))
        return straight, call_val, straight + call_val

    oas = bisect(lambda s: value_at(0.01, s, orig_t1)[2] - (1000.0 + 167.0 / 360.0 * 60.0), -0.02, 0.05)
    e0 = value_at(1e-8, oas, 0.0)[1]
    e2 = value_at(0.02, oas, 0.0)[1]
    vega = 0.5 * (e2 - e0)
    print(f"T+1 monotone-convex vega [oas (decimal), call_0%, call_2%, vega (USD)]: {oas!r} {e0!r} {e2!r} {vega!r}")


if __name__ == "__main__":
    main()
