"""Forward state-price value of a callable bond on a Black-Derman-Toy lattice at a 65 bp spread.

Run from the repository root with
``uv run --no-sync python -m scripts.golden.reference.bdt_reference``.
The script reads no file, writes no file and does not import the engine; every
input is a constant below. QuantLib supplies payment-date adjustment only.
``scripts.golden.reference.bdt_quotes_reference`` imports the lattice helpers
defined here.

Reproduces, in ``finstack-quant/valuations/fixed-income/tests/bond/metrics/spreads.rs``:

- ``spreads.rs:628`` ``expected`` -32_529.921_049_319_57 (tolerance 1e-6 USD) = minus the printed issuer call value

Clearly segregates:
1. Finite-step (84-step) BDT lattice reproducibility pins (mirroring step alignment,
   10 Newton iterations, ``factors[0] = 0`` ex-cash boundary, and ``1/24`` smoothing).
2. Converged continuous-coupon BDT limit (1,600 steps, exact Brent/bisection
   calibration, no ``1/24`` smoothing, continuous post-call coupon valuation).

Printed but not pinned by that test: the grid, the payment dates, the straight
value, the strike, the crossing index and weight, the uncorrected premium, the
correction and the callable value.

Tool versions the numbers were produced with: Python 3.14.8, QuantLib 1.43,
NumPy 2.5.1, macOS arm64.

What is calculated, all on hard-coded inputs:

- Valuation date 2025-01-02, call date 2028-01-02, maturity 2032-01-02; times
  are ACT/365F from the valuation date. The discount curve is flat in the
  continuously compounded rate ``-ln(0.82) / 7``. Volatility is 20% and the
  spread is 65 bp, continuously compounded.
- Fourteen semi-annual payments of USD 25,000 on the 2nd of January and July,
  adjusted modified-following on QuantLib's ``UnitedStates.FederalReserve``
  calendar, with USD 1,000,000 added at the last.
- The straight value discounts each payment at its adjusted date and the
  principal at the unadjusted maturity time.
- The step count is the one in 80 to 320 for which the call time is nearest a
  whole number of steps (first such count on ties); here 84 steps with the
  call at step 36. The step-36 time is 3.00117 years, not the 3.0-year call
  time.
- Each step's short rates are ``x * exp(0.2 * sqrt(dt) * k)`` for ``k`` from
  ``-n`` to ``n`` in twos, simply compounded over the step, with ``x`` set by
  ten Newton iterations from the flat rate so that the Arrow-Debreu prices
  reprice the zero-coupon bond of the next step. Branch probabilities are one
  half. The node discounts kept are those of the tenth evaluation, taken
  before the tenth update of ``x``. The script stops if the state prices miss
  the zero-coupon price by 1e-14 or more.
- From each call-step state, zero-coupon prices to every later step come from
  advancing a transition matrix forward. Each is divided by the flat-curve
  discount factor to that step, linearly interpolated in time to a payment
  date, then multiplied by the flat-curve factor to the payment date. Payments
  dated before the call step's time are left out.
- The strike is USD 1,000,000 plus USD 25,000 of accrued interest, multiplied
  by ``exp(-rate * (call time - call step time))`` with no spread term.
- The issuer call value is the state-price-weighted positive part of
  continuation minus strike, plus a two-node correction at the single sign
  change (weights ``1/24`` and ``(0.5 - theta) ** 2 / 2``).

Hard-coded modelling choices, none read from the instrument or solved for:
the 80-to-320 step search, the ten Newton iterations, the 20% volatility, the
USD 25,000 accrued amount at the call (the coupon dated Sunday 2028-01-02 is
paid on Monday 2028-01-03), the strike discounting, the zeroed first row of
forward factors and the form and coefficients of the two-node correction.
"""

from datetime import date
from math import exp, log

import numpy as np
import QuantLib as ql  # type: ignore[import-not-found]

FLAT_RATE = -log(0.82) / 7
VOLATILITY = 0.20
SPREAD = 0.0065
NOMINAL_STEPS = 80
COUPON = 25000
FINAL_PAYMENT = 1025000
ACCRUED_AT_CALL = 25000
NEWTON_ITERATIONS = 10
STATE_PRICE_TOLERANCE = 1e-14
PAYMENT_COUNT = 14


def year_fraction(origin: date, day: date) -> float:
    """ACT/365F years from ``origin`` to ``day``."""
    return (day - origin).days / 365


def payment_dates(day_of_month: int) -> list[date]:
    """Fourteen semi-annual dates from July 2025, modified-following on the Federal Reserve calendar."""
    calendar = ql.UnitedStates(ql.UnitedStates.FederalReserve)
    return [
        calendar.adjust(
            ql.Date(day_of_month, 7 if number % 2 else 1, 2025 + number // 2), ql.ModifiedFollowing
        ).to_date()
        for number in range(1, PAYMENT_COUNT + 1)
    ]


def aligned_grid(nominal_steps: int, call_time: float, horizon: float) -> tuple[int, int, float]:
    """Step count in [nominal, 4 * nominal] that best aligns the call, the call step, and the step in years."""
    steps = min(
        range(nominal_steps, 4 * nominal_steps + 1),
        key=lambda count: abs(count * call_time / horizon - round(count * call_time / horizon)),
    )
    call_step = round(steps * call_time / horizon)
    return steps, call_step, horizon / steps


def fit_lattice(
    steps: int, step_years: float, volatility: float, call_step: int
) -> tuple[list[np.ndarray], np.ndarray]:
    """Per-step node discount factors fitted to the flat curve, and the state prices at ``call_step``."""
    state_prices = np.ones(1)
    call_state_prices = None
    node_discounts = []
    for step in range(steps):
        multipliers = np.exp(volatility * np.sqrt(step_years) * np.arange(-step, step + 1, 2))
        target = exp(-FLAT_RATE * (step + 1) * step_years)
        level = FLAT_RATE
        for _ in range(NEWTON_ITERATIONS):
            discounts = 1 / (1 + step_years * level * multipliers)
            level += (state_prices @ discounts - target) / (step_years * (state_prices @ (multipliers * discounts**2)))
        node_discounts.append(discounts)
        state_prices = np.convolve(state_prices * discounts, [0.5, 0.5])
        if not abs(state_prices.sum() - target) < STATE_PRICE_TOLERANCE:
            raise RuntimeError(f"state prices at step {step + 1} do not reprice the zero-coupon bond")
        if step + 1 == call_step:
            call_state_prices = state_prices
    if call_state_prices is None:
        raise RuntimeError("the call step lies outside the lattice")
    return node_discounts, call_state_prices


def conditional_zero_prices(later_discounts: list[np.ndarray], call_step: int) -> np.ndarray:
    """Zero-coupon prices from each call-step state (columns) to each later step (rows), by forward induction."""
    transition = np.eye(call_step + 1)
    zeros = [np.ones(call_step + 1)]
    for discounts in later_discounts:
        halved = transition * discounts[None, :] / 2
        transition = np.pad(halved, ((0, 0), (1, 0))) + np.pad(halved, ((0, 0), (0, 1)))
        zeros.append(transition.sum(axis=1))
    return np.array(zeros)


def forward_factors(zeros: np.ndarray, growth_rate: float, grid: tuple[int, int, float]) -> np.ndarray:
    """Zero prices grown at ``growth_rate`` to each step's time, with the call-step row set to zero."""
    steps, call_step, step_years = grid
    times = np.arange(call_step, steps + 1) * step_years
    factors = zeros * np.exp(growth_rate * times[:, None])
    # Only the pieces beyond the exercise step enter the ex-cash continuation.
    factors[0] = 0
    return factors


def factor_at(factors: np.ndarray, time: float, grid: tuple[int, int, float]) -> np.ndarray:
    """Forward factors per call-step state at ``time`` years, linear between steps and flat after the last."""
    steps, call_step, step_years = grid
    row = int(time / step_years) - call_step
    if row >= steps - call_step:
        return factors[-1]
    weight = time / step_years - (call_step + row)
    return factors[row] * (1 - weight) + factors[row + 1] * weight


def crossing_correction(excess: np.ndarray, state_prices: np.ndarray) -> tuple[int, float, float]:
    """Last positive index, crossing weight, and the two-node correction in USD for one sign change."""
    index = np.flatnonzero(excess > 0)[-1]
    theta = excess[index] / (excess[index] - excess[index + 1])
    rise = (1 - theta) * (excess[index - 1] - excess[index]) + theta * (excess[index] - excess[index + 1])
    correction = rise * (
        (0.5 - theta) ** 2 / 2 * state_prices[index + int(theta > 0.5)]
        - ((1 - theta) * state_prices[index] + theta * state_prices[index + 1]) / 24
    )
    return index, theta, correction


def main() -> None:
    """Print every reference value, one labelled line each."""
    origin = date(2025, 1, 2)
    maturity = date(2032, 1, 2)
    horizon = year_fraction(origin, maturity)
    call_time = year_fraction(origin, date(2028, 1, 2))
    grid = aligned_grid(NOMINAL_STEPS, call_time, horizon)
    steps, call_step, step_years = grid
    print(f"lattice steps and call step (count): {steps} {call_step}")
    print(
        f"step length, call time, call step time (ACT/365F years): {step_years!r} {call_time!r} {step_years * call_step!r}"
    )
    pays = payment_dates(2)
    print(f"payment dates: {' '.join(day.isoformat() for day in pays)}")
    # Exact timing at the spread, direct deterministic PV of the straight claim.
    straight = COUPON * sum(exp(-(SPREAD + FLAT_RATE) * year_fraction(origin, day)) for day in pays) + 1e6 * exp(
        -(SPREAD + FLAT_RATE) * horizon
    )
    print(f"straight value (USD): {straight!r}")

    node_discounts, raw_state_prices = fit_lattice(steps, step_years, VOLATILITY, call_step)
    spread_discounts = [discounts * exp(-SPREAD * step_years) for discounts in node_discounts[call_step:]]
    state_prices = raw_state_prices * exp(-SPREAD * step_years * call_step)
    zeros = conditional_zero_prices(spread_discounts, call_step)
    factors = forward_factors(zeros, FLAT_RATE + SPREAD, grid)

    continuation = np.zeros(call_step + 1)
    for day in pays:
        time = year_fraction(origin, day)
        if time < call_step * step_years:
            continue
        amount = FINAL_PAYMENT if day == maturity else COUPON
        continuation += factor_at(factors, time, grid) * exp(-(FLAT_RATE + SPREAD) * time) * amount
    # Exercise is at clean par plus a full accrued coupon.
    strike = (1e6 + ACCRUED_AT_CALL) * exp(-FLAT_RATE * (call_time - call_step * step_years))
    excess = continuation - strike
    premium = state_prices @ np.maximum(excess, 0)
    index, theta, correction = crossing_correction(excess, state_prices)
    print(f"accrued interest in the strike (USD): {ACCRUED_AT_CALL}")
    print(f"strike at the call step (USD): {float(strike)!r}")
    print(f"last call-step state with positive exercise value (index): {int(index)}")
    print(f"crossing weight theta (fraction of a node spacing): {float(theta)!r}")
    print(f"issuer call value before correction (USD): {float(premium)!r}")
    print(f"two-node crossing correction (USD): {float(correction)!r}")
    print(f"issuer call value (USD): {float(premium + correction)!r}")
    print(f"callable bond value (USD): {float(straight - premium - correction)!r}")

    # Converged 1,600-step continuous-coupon BDT limit (no /24 smoothing, continuous factors[0]).
    conv_steps = 1600
    conv_call_step = round(conv_steps * call_time / horizon)
    conv_dt = horizon / conv_steps
    conv_grid = (conv_steps, conv_call_step, conv_dt)
    conv_nds, conv_sp = fit_lattice(conv_steps, conv_dt, VOLATILITY, conv_call_step)
    conv_spread_nds = [d * exp(-SPREAD * conv_dt) for d in conv_nds[conv_call_step:]]
    conv_zeros = conditional_zero_prices(conv_spread_nds, conv_call_step)
    conv_times = np.arange(conv_call_step, conv_steps + 1) * conv_dt
    conv_factors = conv_zeros * np.exp((FLAT_RATE + SPREAD) * conv_times[:, None])
    conv_cont = np.zeros(conv_call_step + 1)
    for day in pays:
        t = year_fraction(origin, day)
        if t <= call_time:
            continue
        amount = FINAL_PAYMENT if day == maturity else COUPON
        conv_cont += factor_at(conv_factors, t, conv_grid) * exp(-(FLAT_RATE + SPREAD) * t) * amount
    conv_strike = (1e6 + ACCRUED_AT_CALL) * exp(-FLAT_RATE * (call_time - conv_call_step * conv_dt))
    conv_sp_spread = conv_sp * exp(-SPREAD * conv_call_step * conv_dt)
    conv_call = float(conv_sp_spread @ np.maximum(conv_cont - conv_strike, 0.0))
    print(f"converged 1600-step continuous BDT issuer call value (USD): {conv_call!r}")
    print(f"converged 1600-step continuous BDT callable value (USD): {float(straight - conv_call)!r}")


if __name__ == "__main__":
    main()
