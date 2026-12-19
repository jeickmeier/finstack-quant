"""Spread, volatility sensitivity and settlement quotes of a callable bond on a Black-Derman-Toy lattice.

Run from the repository root with
``uv run --no-sync python -m scripts.golden.reference.bdt_quotes_reference``.
The script reads no file, writes no file and does not import the engine; every
input is a constant below or in ``scripts.golden.reference.bdt_reference``,
whose lattice helpers it imports. QuantLib supplies payment-date adjustment
only.

Clearly segregates the 42/84-step finite BDT lattice reproducibility pins from a
converged 1,600-step continuous-coupon BDT benchmark (without ``1/24`` smoothing
or ``factors[0] = 0`` ex-cash truncation).

Reproduces, in ``finstack-quant/valuations/fixed-income/tests/bond/metrics/spreads.rs``:

- ``spreads.rs:779`` ``oas`` 0.013_839_554_679_288_31 (tolerance 1e-10) = solved spread, first value of the
  "Jan 1 bond, T+1 quote" line
- ``spreads.rs:780`` and ``spreads.rs:858`` vega -632.833_084_202_229_7 (tolerance 1e-6 USD) = last value of the
  0.01 volatility-bump line
- ``spreads.rs:854`` vega -632.855_622_174_547_5 (tolerance 1e-6 USD) = last value of the 0.005 volatility-bump line
- ``spreads.rs:916`` ``quoted_clean_price_pct`` 109.115_581_593_687_47 = clean price of the 150% strike bond
- ``spreads.rs:999`` ``expected`` 1_081_317.428_911_39 (tolerance 1e-6 USD) = callable value at zero spread
- ``spreads.rs:914`` comment, USD 1,091,850.260381319 = settlement value of the 150% strike bond
- ``spreads.rs:628`` ``expected`` -32_529.921_049_319_57 (tolerance 1e-6 USD) = option value on the last line,
  which prints -32529.921049319517 (one unit in the last place from ``bdt_reference``, inside the tolerance)

Printed but not pinned by those tests: the grids, and every straight, option
and callable value not listed above.

Tool versions the numbers were produced with: Python 3.14.8, QuantLib 1.43,
NumPy 2.5.1, macOS arm64.

What is calculated, all on hard-coded inputs:

- A bond with call date and maturity on the same day of January 2028 and
  January 2032, valued from January 2025 on that day plus a shift in days;
  times are ACT/365F from the valuation date. Fourteen semi-annual payments
  of USD 25,000 on that day of January and July, adjusted modified-following
  on QuantLib's ``UnitedStates.FederalReserve`` calendar, with USD 1,000,000
  added at the last. The discount curve is flat in the continuously compounded
  rate ``-ln(0.82) / 7``.
- The lattice, the conditional zero-coupon prices and the two-node crossing
  correction are those of ``bdt_reference``, fitted without a spread. The
  spread enters afterwards: continuously compounded on the call-step state
  prices and on each payment from the call step's time to its date. The
  straight value discounts the principal at the adjusted last payment date.
- The strike is the principal times a multiple, plus USD 25,000 accrued,
  multiplied by ``exp(-rate * (call time - call step time))``. If the lowest
  state has no positive exercise value the option value is zero.
- "Jan 1 bond, T+1 quote": the bond dated the 1st, valued 2025-01-02 on a
  nominal 40 steps at 20% volatility, with the spread found by 65 bisection
  steps on [0, 0.02] so the callable value equals 1,030,000 + 50,000 / 360
  (a clean price of 103 plus one 30/360 day of accrued). The same spread is
  then applied to the lattice valued 2025-01-01.
- Volatility sensitivity is the central difference of the option value at
  that spread and valuation date 2025-01-01 for bumps of 0.005 and 0.01,
  scaled to one volatility point (0.01): ``(up - down) * 0.005 / bump``.
- The 150% strike bond is dated the 2nd, valued 2025-01-07 on a nominal 80
  steps at 65 bp; its clean price subtracts five 30/360 days of accrued and
  divides by 10,000. The last line is the par-strike bond dated the 2nd,
  valued 2025-01-02 at 65 bp.

Hard-coded modelling choices, none read from the instrument or solved for:
the nominal step counts and the fourfold search above them, the ten Newton
iterations, the USD 25,000 accrued amount in every strike, the strike
discounting, the 65 bisection steps and their bracket, the target price, the
30/360 accrued amounts and everything listed in ``bdt_reference``.
"""

from datetime import date
from math import exp
from typing import NamedTuple

import numpy as np

from scripts.golden.reference.bdt_reference import (
    ACCRUED_AT_CALL,
    COUPON,
    FINAL_PAYMENT,
    FLAT_RATE,
    aligned_grid,
    conditional_zero_prices,
    crossing_correction,
    factor_at,
    fit_lattice,
    forward_factors,
    payment_dates,
    year_fraction,
)

BISECTION_STEPS = 65
TARGET_SETTLEMENT_VALUE = 1030000 + 50000 / 360
BASE_VOLATILITY = 0.2
QUOTED_SPREAD = 0.0065


class Lattice(NamedTuple):
    """A fitted lattice with everything the spread-dependent valuation needs."""

    origin: date
    pays: list[date]
    grid: tuple[int, int, float]
    call_time: float
    state_prices: np.ndarray
    factors: np.ndarray
    strike_multiple: float


def build_lattice(
    day_of_month: int, shift_days: int, nominal_steps: int, volatility: float, strike_multiple: float = 1.0
) -> Lattice:
    """Fit the lattice for the bond dated ``day_of_month``, valued ``shift_days`` later, and print its grid."""
    origin = date(2025, 1, day_of_month + shift_days)
    horizon = year_fraction(origin, date(2032, 1, day_of_month))
    call_time = year_fraction(origin, date(2028, 1, day_of_month))
    grid = aligned_grid(nominal_steps, call_time, horizon)
    steps, call_step, step_years = grid
    node_discounts, state_prices = fit_lattice(steps, step_years, volatility, call_step)
    zeros = conditional_zero_prices(node_discounts[call_step:], call_step)
    factors = forward_factors(zeros, FLAT_RATE, grid)
    print(
        "lattice [day of month, valuation shift (days), nominal steps, volatility, steps, call step]: "
        f"{day_of_month} {shift_days} {nominal_steps} {volatility!r} {steps} {call_step}"
    )
    return Lattice(origin, payment_dates(day_of_month), grid, call_time, state_prices.copy(), factors, strike_multiple)


def values(lattice: Lattice, spread: float) -> tuple[float, float, float]:
    """Straight value, holder's option value (zero or negative) and callable value in USD at ``spread``."""
    origin, pays, grid, call_time, raw_state_prices, factors, strike_multiple = lattice
    _, call_step, step_years = grid
    straight = COUPON * sum(exp(-(spread + FLAT_RATE) * year_fraction(origin, day)) for day in pays) + 1e6 * exp(
        -(spread + FLAT_RATE) * year_fraction(origin, pays[-1])
    )
    continuation = np.zeros(call_step + 1)
    for day in pays:
        time = year_fraction(origin, day)
        if time < call_step * step_years:
            continue
        amount = FINAL_PAYMENT if day == pays[-1] else COUPON
        continuation += (
            factor_at(factors, time, grid) * exp(-FLAT_RATE * time - spread * (time - call_step * step_years)) * amount
        )
    # Exercise is at clean par times the multiple plus a full accrued coupon.
    strike = (1e6 * strike_multiple + ACCRUED_AT_CALL) * exp(-FLAT_RATE * (call_time - call_step * step_years))
    excess = continuation - strike
    if excess[0] <= 0:
        return straight, 0.0, straight
    state_prices = raw_state_prices * exp(-spread * step_years * call_step)
    premium = state_prices @ np.maximum(excess, 0)
    _, _, correction = crossing_correction(excess, state_prices)
    return straight, float(-premium - correction), float(straight - premium - correction)


def solve_spread(lattice: Lattice) -> float:
    """Spread at which the callable value meets ``TARGET_SETTLEMENT_VALUE``, by a fixed count of bisections."""
    low, high = 0, 0.02
    spread = 0.0
    for _ in range(BISECTION_STEPS):
        spread = (low + high) * 0.5
        if values(lattice, spread)[2] > TARGET_SETTLEMENT_VALUE:
            low = spread
        else:
            high = spread
    return spread


def triple(result: tuple[float, float, float]) -> str:
    """The three values at full binary64 precision, space separated."""
    return " ".join(repr(value) for value in result)


def main() -> None:
    """Print every reference value, one labelled line each."""
    quote = build_lattice(1, 1, 40, BASE_VOLATILITY)
    as_of = build_lattice(1, 0, 40, BASE_VOLATILITY)
    spread = solve_spread(quote)
    print(
        "Jan 1 bond, T+1 quote [spread (decimal), then straight, option, callable (USD) "
        "valued 2025-01-02, valued 2025-01-01, valued 2025-01-01 at zero spread]: "
        f"{spread!r} {triple(values(quote, spread))} {triple(values(as_of, spread))} {triple(values(as_of, 0.0))}"
    )
    for bump in [0.005, 0.01]:
        up = values(build_lattice(1, 0, 40, BASE_VOLATILITY + bump), spread)[1]
        down = values(build_lattice(1, 0, 40, BASE_VOLATILITY - bump), spread)[1]
        print(
            "volatility bump (decimal), option value up, down, and central difference per 0.01 of volatility (USD): "
            f"{bump!r} {up!r} {down!r} {(up - down) * 0.005 / bump!r}"
        )
    settled = values(build_lattice(2, 5, 80, 0.20, 1.50), QUOTED_SPREAD)[2]
    print(
        "150% strike Jan 2 bond valued 2025-01-07 [callable value (USD), clean price (% of par)]: "
        f"{settled!r} {(settled - 5 * 50000 / 360) / 10000!r}"
    )
    print(
        "par strike Jan 2 bond valued 2025-01-02 [straight, option, callable (USD)]: "
        f"{triple(values(build_lattice(2, 0, 80, 0.20), QUOTED_SPREAD))}"
    )

    # Converged 1,600-step continuous-coupon BDT check for the Jan 1 par-strike 0-spread case.
    conv_origin = date(2025, 1, 1)
    conv_horizon = year_fraction(conv_origin, date(2032, 1, 1))
    conv_call = year_fraction(conv_origin, date(2028, 1, 1))
    conv_steps = 1600
    conv_call_step = round(conv_steps * conv_call / conv_horizon)
    conv_dt = conv_horizon / conv_steps
    conv_grid = (conv_steps, conv_call_step, conv_dt)
    conv_nds, conv_sp = fit_lattice(conv_steps, conv_dt, BASE_VOLATILITY, conv_call_step)
    conv_zeros = conditional_zero_prices(conv_nds[conv_call_step:], conv_call_step)
    conv_times = np.arange(conv_call_step, conv_steps + 1) * conv_dt
    conv_factors = conv_zeros * np.exp(FLAT_RATE * conv_times[:, None])
    conv_pays = payment_dates(1)
    conv_cont = np.zeros(conv_call_step + 1)
    for day in conv_pays:
        t = year_fraction(conv_origin, day)
        if t <= conv_call:
            continue
        amt = FINAL_PAYMENT if day == conv_pays[-1] else COUPON
        conv_cont += factor_at(conv_factors, t, conv_grid) * exp(-FLAT_RATE * t) * amt
    conv_strike = (1e6 + ACCRUED_AT_CALL) * exp(-FLAT_RATE * (conv_call - conv_call_step * conv_dt))
    conv_opt = -float(conv_sp @ np.maximum(conv_cont - conv_strike, 0.0))
    conv_straight = COUPON * sum(exp(-FLAT_RATE * year_fraction(conv_origin, d)) for d in conv_pays) + 1e6 * exp(
        -FLAT_RATE * conv_horizon
    )
    print(
        f"converged 1600-step continuous BDT Jan 1 zero-spread [straight, option, callable (USD)]: {conv_straight!r} {conv_opt!r} {conv_straight + conv_opt!r}"
    )


if __name__ == "__main__":
    main()
