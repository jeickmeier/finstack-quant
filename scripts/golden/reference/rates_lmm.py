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
- finstack-quant/valuations/rates/src/swaption/pricing/lmm.rs:612  ``1_466_903.667_765_560_6``
  (exact monotone-convex DCF exercise value on 2026-01-02)
- finstack-quant/valuations/rates/src/swaption/pricing/lmm.rs:620  ``1_269_278.256_588_930_3``
  (exact monotone-convex DCF exercise value on 2027-01-02; ``lmm.rs`` pins ``...930_5`` within 0.01 USD)

Independent analytical benchmarks (displaced Black-76 / Andersen-Piterbarg
freezing, free of Monte Carlo RNG coupling):

- Dated 1y payer 2% swaption: Black-76 analytical 1,422,896.5578536864 USD
  (25k-pair MC mean 1,422,972.43 is 0.20 standard errors away).
- Dated 1y receiver 8% swaption: Black-76 analytical 1,117,749.6112353974 USD
  (25k-pair MC mean 1,117,750.98 is 0.0045 standard errors away).

Curve and schedule derivation:

- All dated discount factors and the five annual ACT/360 simple forwards are
  computed directly from the monotone-convex spline through knots
  ``(0, 1), (1, 0.97), (3, 0.88), (7, 0.70)`` (ACT/365F).
- The terminal discount factor ``0.8869204367171575`` of the first case equals
  ``exp(-0.03 * 4)``.
- Segregated deterministic regression pins use 25,000 antithetic pairs with
  Philox key 42, monthly predictor-corrector steps (min 4 per gap), and the
  six-term LSMC regression basis.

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
from statistics import NormalDist

import numpy as np

PAIRS = 25000
PHILOX_ROUNDS = 10
PHILOX_KEY = 42
MASK_32 = 0xFFFFFFFF
VALUATION_DATE = datetime.date(2025, 1, 2)
PERIOD_DATES = [datetime.date(year, 1, 2) for year in range(2026, 2032)]
MID_YEAR_DATE = datetime.date(2026, 7, 2)
CURVE_KNOT_TIMES = (0.0, 1.0, 3.0, 7.0)
CURVE_KNOT_DISCOUNTS = (1.0, 0.97, 0.88, 0.70)
BASE_VOLATILITY = 0.20
DATED_NOTIONAL = 1e7
FIRST_CASE_TERMINAL_DISCOUNT = math.exp(-0.03 * 4.0)


def _integrated_adjustment(x: float, left: float, right: float) -> float:
    """Integral from 0 to ``x`` of the Hagan-West forward adjustment over a unit segment."""
    if left * right < 0.0 and 0.5 <= abs(left / right) <= 2.0:
        return left * x * (1.0 - x) ** 2 - right * x * x * (1.0 - x)
    if left * right < 0.0:
        if abs(left) > abs(right):
            return -_integrated_adjustment(1.0 - x, right, left)
        u = 1.0 + 3.0 * left / (right - left)
        return left * x + max(0.0, x - u) ** 3 * (right - left) / (3.0 * (1.0 - u) ** 2)
    if left == 0.0 or right == 0.0:
        return 0.0
    u = right / (left + right)
    if x > u:
        return -_integrated_adjustment(1.0 - x, right, left)
    a = -left * u
    return a * x + (left - a) * u * (1.0 - (1.0 - x / u) ** 3) / 3.0


def monotone_convex_discount(time: float) -> float:
    """Discount factor at ``time`` years under Hagan-West monotone-convex interpolation."""
    if time <= 0.0:
        return 1.0
    intervals = [t1 - t0 for t0, t1 in pairwise(CURVE_KNOT_TIMES)]
    seg_forwards = [-math.log(d1 / d0) / dt for (d0, d1), dt in zip(pairwise(CURVE_KNOT_DISCOUNTS), intervals)]
    f1 = (intervals[1] * seg_forwards[0] + intervals[0] * seg_forwards[1]) / (intervals[0] + intervals[1])
    f2 = (intervals[2] * seg_forwards[1] + intervals[1] * seg_forwards[2]) / (intervals[1] + intervals[2])
    node_forwards = [
        1.5 * seg_forwards[0] - 0.5 * f1,
        f1,
        f2,
        1.5 * seg_forwards[2] - 0.5 * f2,
    ]
    segment = min(len(intervals) - 1, sum(1 for knot in CURVE_KNOT_TIMES[1:-1] if time > knot))
    t0 = CURVE_KNOT_TIMES[segment]
    dt = intervals[segment]
    x = (time - t0) / dt
    left = node_forwards[segment] - seg_forwards[segment]
    right = node_forwards[segment + 1] - seg_forwards[segment]
    return CURVE_KNOT_DISCOUNTS[segment] * math.exp(
        -dt * (seg_forwards[segment] * x + _integrated_adjustment(x, left, right))
    )


def displaced_black_european(
    exercise: float,
    forwards: np.ndarray,
    accruals: np.ndarray,
    load: np.ndarray,
    shift: float,
    strike: float,
    notional: float,
    terminal_discount: float,
    side: int = 1,
) -> float:
    """Analytical displaced-Black (Andersen-Piterbarg freezing) European swaption PV in USD."""
    count = len(forwards)
    ratios = np.ones(count + 1)
    for index in range(count - 1, -1, -1):
        ratios[index] = ratios[index + 1] * (1.0 + accruals[index] * forwards[index])
    annuity = float(np.sum(accruals * ratios[1:]))
    swap_rate = (ratios[0] - 1.0) / annuity
    weights = np.zeros(count)
    for index in range(count):
        dp0 = ratios[0] * accruals[index] / (1.0 + accruals[index] * forwards[index])
        dann = (
            float(np.sum(accruals[:index] * ratios[1 : index + 1]))
            * accruals[index]
            / (1.0 + accruals[index] * forwards[index])
        )
        ds_df = (dp0 * annuity - (ratios[0] - 1.0) * dann) / (annuity * annuity)
        weights[index] = ds_df * (forwards[index] + shift) / (swap_rate + shift)
    sigma_vec = weights @ load
    std = math.sqrt(float(sigma_vec @ sigma_vec)) * math.sqrt(exercise)
    fwd_d = swap_rate + shift
    strike_d = strike + shift
    d1 = (math.log(fwd_d / strike_d) + 0.5 * std * std) / std
    d2 = d1 - std
    nd = NormalDist()
    opt = fwd_d * nd.cdf(d1) - strike_d * nd.cdf(d2) if side == 1 else strike_d * nd.cdf(-d2) - fwd_d * nd.cdf(-d1)
    return opt * annuity * terminal_discount * notional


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


def main() -> None:
    """Print the first case, the curve-derived forwards/discounts, analytical benchmarks, and dated cases."""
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
    discounts = np.array([monotone_convex_discount((day - VALUATION_DATE).days / 365.0) for day in PERIOD_DATES])
    forwards = np.array([(discounts[i] / discounts[i + 1] - 1.0) / accruals[i] for i in range(len(accruals))])
    mid_year = monotone_convex_discount((MID_YEAR_DATE - VALUATION_DATE).days / 365.0)
    print(f"monotone-convex ACT/360 annual forwards = {forwards.tolist()}")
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
        if len(slots) == 1 and times[0] > 0.0:
            analytic = displaced_black_european(
                float(times[0]),
                forwards[first_slot:],
                accruals[first_slot:],
                load[first_slot:],
                0.0,
                strike,
                DATED_NOTIONAL,
                float(discounts[-1] / discount),
                side,
            )
            print(f"{label}: analytical Black-76 freezing PV (USD) = {analytic!r}")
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
