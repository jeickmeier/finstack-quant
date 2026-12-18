"""Two-factor displaced LIBOR market model Bermudan swaption by antithetic Monte Carlo.

Run from the repository root with
``uv run --no-sync python -m scripts.golden.reference.rates_lmm``.
The script reads no file, imports nothing from the engine and writes nothing.
It prints, for each case, the Monte Carlo mean and standard error in USD, and
for the dated cases the discounted-cashflow value of the underlying swap to the
holder in USD (the immediate exercise value on the two January valuation dates).

Reproduces:

- finstack-quant/valuations/rates/src/swaption/pricing/tests/lmm_bermudan.rs:277-278  mean
  ``13_094.093_557_288_317`` and standard error ``25.752_437_242_585_245`` (first case)
- finstack-quant/valuations/rates/src/swaption/pricing/lmm.rs:404  ``PAYER_USD =
  1_422_972.432_326_79`` and :482 its standard error ``385.211_709_279_271_13`` (payer, 2% strike)
- finstack-quant/valuations/rates/src/swaption/pricing/lmm.rs:486-487  receiver at 8%:
  ``1_117_750.975_026_648`` and ``303.634_919_482_813_6``
- finstack-quant/valuations/rates/src/swaption/pricing/lmm.rs:618  ``1_238_148.611_346_517_2``
  (Monte Carlo mean valued on 2026-07-02)
- finstack-quant/valuations/rates/src/swaption/pricing/lmm.rs:612  ``1_466_903.667_765_560_6``:
  this script prints the exercise value 1466903.6677655627 on 2026-01-02, 2.1e-9 away
- finstack-quant/valuations/rates/src/swaption/pricing/lmm.rs:620  ``1_269_278.256_588_930_5``:
  this script prints the exercise value 1269278.2565889317 on 2027-01-02, 1.2e-9 away

The two exercise-value pins agree to about 2e-9 USD and not to the last digit.
The other printed lines (the swap values beside the single-exercise cases and
on 2026-07-02, and the Monte Carlo means on the two later January dates, where
the tests pin the larger exercise value) are not pinned.

Hard-coded inputs that this script does not derive:

- The five annual ACT/360 simple forwards ``DATED_FORWARDS``. They equal the
  literals asserted at lmm.rs:468-472, which that test describes as coming from
  a discounted-cashflow worksheet on the fixture's monotone-convex curve. This
  script takes them as given; it rebuilds discount factors from them and the
  0.97 one-year factor, so it does not check them against the curve.
- The terminal discount factor ``0.8869204367171575`` of the first case, an
  input of the test at lmm_bermudan.rs:261.
- 25,000 antithetic pairs, the Philox key 42, at least four and otherwise
  twelve predictor-corrector steps per year, and the six regression features.
  The test comments describe 25,000 Philox antithetic pairs with seed 42 and a
  monthly predictor-corrector; the script was not checked against the
  production source. The Monte Carlo values depend on every one of these
  choices and are sample values, not converged limits.

Model and conventions, all written into this file:

- Forward rates are displaced lognormal under the terminal measure with
  two-factor loadings; each step is a log-Euler predictor-corrector on the
  drift. Normal draws come from a Philox 4x32-10 counter generator keyed by
  (42, 0) with counter (step, 0, path, 0), two 52-bit uniforms per path and
  step, and a Box-Muller transform using ``log1p(-u)``. The second half of the
  sample uses the negated draws.
- At each exercise date the payoff in units of the terminal bond is
  ``max(side (S - K), 0) A / P`` times the notional, where ``S`` is the
  co-terminal swap rate and ``A`` the annuity. Continuation is fitted by
  least squares (NumPy ``lstsq``, SVD) on the in-the-money paths against
  1, S, A, S^2, S A and S^3. The estimate averages each antithetic pair and
  scales by the terminal discount factor.
- First case: four annual forwards 3%, 3.2%, 3.4%, 3.6% with unit accruals,
  displacement 0.005, exercise at years 1, 2 and 3, strike 3%, USD 1,000,000.
- Dated cases: valuation 2025-01-02, annual periods from 2026-01-02 to
  2031-01-02 with ACT/360 accruals and ACT/365F model times, base volatility
  20% split between the factors as (1 - 0.08 i, 0.08 i), no displacement,
  USD 10,000,000. Valuation dates 2025-01-02, 2026-01-02, 2026-07-02 and
  2027-01-02; the discount factor to 2026-07-02 is the monotone-convex value
  between the knots 0.97 at one year and 0.88 at three years (with 0.70 at
  seven years) on ACT/365F, written out in closed form.

Produced with Python 3.14.8 and NumPy 2.5.1 on macOS arm64. The Monte Carlo
values depend on NumPy's floating-point kernels and BLAS and were not checked on
another platform.
"""

import datetime
from functools import cache
from itertools import pairwise
import math

import numpy as np

PAIRS = 25000
PHILOX_ROUNDS = 10
PHILOX_KEY = 42
MASK_32 = 0xFFFFFFFF
VALUATION_DATE = datetime.date(2025, 1, 2)
PERIOD_DATES = [datetime.date(year, 1, 2) for year in range(2026, 2032)]
MID_YEAR_DATE = datetime.date(2026, 7, 2)
FIRST_DISCOUNT_FACTOR = 0.97
# Annual ACT/360 simple forwards asserted at
# finstack-quant/valuations/rates/src/swaption/pricing/lmm.rs:468-472; taken as given.
DATED_FORWARDS = [
    0.04628076355723506,
    0.05214417743332249,
    0.05419391586160598,
    0.057523428156332324,
    0.05974695705695826,
]
BASE_VOLATILITY = 0.20
DATED_NOTIONAL = 1e7
FIRST_CASE_TERMINAL_DISCOUNT = 0.8869204367171575


@cache
def factors(step: int) -> np.ndarray:
    """Two standard normal draws per path for time step ``step`` (Philox 4x32-10, Box-Muller)."""
    mask = np.uint64(MASK_32)
    word_0 = np.full(PAIRS, step, np.uint64)
    word_1 = word_3 = np.zeros(PAIRS, np.uint64)
    word_2 = np.arange(PAIRS, dtype=np.uint64)
    for round_index in range(PHILOX_ROUNDS):
        product_0, product_1 = word_0 * np.uint64(0xD2511F53), word_2 * np.uint64(0xCD9E8D57)
        word_0, word_1, word_2, word_3 = (
            ((product_1 >> 32) ^ word_1 ^ np.uint64((PHILOX_KEY + round_index * 0x9E3779B9) & MASK_32)),
            product_1 & mask,
            ((product_0 >> 32) ^ word_3 ^ np.uint64((round_index * 0xBB67AE85) & MASK_32)),
            product_0 & mask,
        )
    radius_uniform, angle_uniform = [
        ((bits >> 12).astype(float) + 0.5) / (2**52) for bits in [word_0 + (word_1 << 32), word_2 + (word_3 << 32)]
    ]
    draws = np.sqrt(-2 * np.log1p(-radius_uniform)) * np.exp(2j * math.pi * angle_uniform)
    return np.array([draws.real, draws.imag]).T


def simulate(
    tenors: np.ndarray | list[float],
    accruals: np.ndarray,
    forwards: np.ndarray,
    load: np.ndarray,
    shift: float,
    exercises: list[int],
    strike: float,
    notional: float,
    terminal: float,
    side: int = 1,
) -> tuple[float, float]:
    """Monte Carlo mean and standard error (USD) of a co-terminal Bermudan swaption.

    Args:
        tenors: Model time in years of each forward's fixing date.
        accruals: Accrual fraction of each forward period.
        forwards: Initial simple forward rates (decimal).
        load: Factor loadings of each forward's lognormal volatility, one row per forward.
        shift: Displacement added to each forward.
        exercises: Indices into ``tenors`` at which exercise is allowed.
        strike: Fixed rate of the underlying swap (decimal).
        notional: Swap notional in USD.
        terminal: Discount factor to the last payment date.
        side: 1 for a payer swaption, -1 for a receiver.

    Returns:
        ``(mean, standard error)`` over the antithetic pair averages.
    """
    rates = np.broadcast_to(forwards, (PAIRS * 2, len(forwards))).copy()
    covariance = np.triu(load @ load.T, 1).T
    half_variance = (load**2).sum(1) / 2

    def drift(level: np.ndarray) -> np.ndarray:
        """Terminal-measure drift of each forward at the rates ``level``."""
        return (accruals * (level + shift) / (1 + accruals * level)) @ (-covariance)

    step = 0
    exercisable = []
    previous = 0
    for index, tenor in enumerate(tenors):
        if tenor > previous:
            count = max(4, math.ceil(12 * (tenor - previous)))
            width = (tenor - previous) / count
            for _ in range(count):
                draws = factors(step)
                shock = np.concatenate((draws, -draws), axis=0) @ load.T * math.sqrt(width) - width * half_variance
                first = drift(rates)
                forecast = (rates + shift) * np.exp(shock + first * width) - shift
                corrected = (first + drift(forecast)) * 0.5
                rates = (rates + shift) * np.exp(shock + corrected * width) - shift
                step += 1
        previous = tenor
        if index in exercises:
            bonds = np.cumprod(1 / (1 + accruals[index:] * rates[:, index:]), axis=1)
            annuity = bonds @ accruals[index:]
            swap_rate = (1 - bonds[:, -1]) / annuity
            value = np.maximum(side * (swap_rate - strike), 0) * annuity / bonds[:, -1] * notional
            features = np.column_stack([
                np.ones_like(swap_rate),
                swap_rate,
                annuity,
                swap_rate**2,
                swap_rate * annuity,
                swap_rate**3,
            ])
            exercisable.append((value, features))
        if index == max(exercises):
            break
    payout = None
    for intrinsic, basis in reversed(exercisable):
        if payout is None:
            payout = intrinsic
            continue
        in_the_money = intrinsic > 0
        beta = np.linalg.lstsq(basis[in_the_money], payout[in_the_money], rcond=None)[0]
        payout = np.where(in_the_money & (intrinsic > basis @ beta), intrinsic, payout)
    if payout is None:
        raise ValueError("no exercise date was reached")
    pair_values = np.mean(payout.reshape(2, PAIRS), axis=0) * terminal
    return float(pair_values.mean()), float(pair_values.std(ddof=1) / math.sqrt(PAIRS))


def mid_year_discount() -> float:
    """Monotone-convex discount factor to 2026-07-02 between the one- and three-year knots."""
    first_forward, second_forward, third_forward = (
        -math.log(0.97),
        math.log(0.97 / 0.88) / 2,
        math.log(0.88 / 0.70) / 4,
    )
    left_offset = (first_forward - second_forward) * 2 / 3
    right_offset = (third_forward - second_forward) / 3
    kink = 3 * right_offset / (right_offset - left_offset)
    fraction = (MID_YEAR_DATE - PERIOD_DATES[0]).days / 730
    integral = right_offset * fraction + (left_offset - right_offset) * kink / 3 * (1 - (1 - fraction / kink) ** 3)
    return 0.97 * math.exp(-2 * (fraction * second_forward + integral))


def main() -> None:
    """Print the first case, the rebuilt discount factors, then every dated case."""
    mean, error = simulate(
        [0, 1, 2, 3],
        np.ones(4),
        np.array([0.03, 0.032, 0.034, 0.036]),
        np.array([[0.12, 0.04], [0.11, 0.05], [0.10, 0.06], [0.09, 0.07]]),
        0.005,
        [1, 2, 3],
        0.03,
        1e6,
        FIRST_CASE_TERMINAL_DISCOUNT,
    )
    print(f"four-forward payer, exercises at years 1-3: MC mean (USD) = {mean!r}, standard error (USD) = {error!r}")

    accruals = np.array([(end - start).days / 360 for start, end in pairwise(PERIOD_DATES)])
    forwards = np.array(DATED_FORWARDS)
    discounts = np.concatenate(([FIRST_DISCOUNT_FACTOR], FIRST_DISCOUNT_FACTOR / np.cumprod(1 + accruals * forwards)))
    mid_year = mid_year_discount()
    print(f"discount factors to each 2 January, 2026 to 2031 = {discounts.tolist()}")
    print(f"discount factor to 2026-07-02 = {mid_year!r}")
    load = BASE_VOLATILITY * np.array([[1 - index * 0.08, index * 0.08] for index in range(5)])
    for base, discount, slots, side, strike in [
        (VALUATION_DATE, 1, [0], 1, 0.02),
        (VALUATION_DATE, 1, [0], -1, 0.08),
        (PERIOD_DATES[0], discounts[0], [1, 2], 1, 0.02),
        (MID_YEAR_DATE, mid_year, [1, 2], 1, 0.02),
        (PERIOD_DATES[1], discounts[1], [2], 1, 0.02),
    ]:
        first_slot = min(slots)
        times = np.array([(day - base).days / 365 for day in PERIOD_DATES[first_slot:-1]])
        swap_start = first_slot if first_slot == 0 or base == MID_YEAR_DATE else first_slot - 1
        exercise_value = (
            side
            * DATED_NOTIONAL
            * (discounts[swap_start] - discounts[-1] - strike * accruals[swap_start:] @ discounts[swap_start + 1 :])
            / discount
        )
        kind = "payer" if side == 1 else "receiver"
        label = f"valuation {base}, {kind}, strike {strike}"
        print(f"{label}: discounted-cashflow swap value to the holder (USD) = {float(exercise_value)!r}")
        mean, error = simulate(
            times,
            accruals[first_slot:],
            forwards[first_slot:],
            load[first_slot:],
            0,
            [slot - first_slot for slot in slots],
            strike,
            DATED_NOTIONAL,
            discounts[-1] / discount,
            side,
        )
        print(f"{label}: MC mean (USD) = {mean!r}, standard error (USD) = {error!r}")


if __name__ == "__main__":
    main()
