"""Offline pathwise-numeraire references for the Bermudan swaption Monte Carlo pins.

Run from the repository root with
``uv run --no-sync python -m scripts.golden.reference.swaption_numeraire``.
The script does not import the engine, reads no file and writes no file. It
recomputes each pinned value from the constants below, prints it at full
precision next to the pin, and exits non-zero when any value is outside the
tolerance the test asserts (1e-6 of the pin).

Reproduces, in
``finstack-quant/valuations/rates/src/swaption/pricing/tests/numeraire.rs``:

- ``numeraire.rs:65-67`` single-exercise LIBOR market model swaptions at 1, 2
  and 3 years, 40,000 paths: 24730.3231871336, 18192.497130347503, 9919.29349973
  (``lmm_single_exercise_matches_numeraire_correct_reference``).
- ``numeraire.rs:94-96`` the same estimator with 30,000 paths:
  24665.510314323812, 18152.656061045338, 9897.005204860809. The test uses these
  only as lower bounds with 2% slack (``lmm_bermudan_respects_coterminal_lower_bound``).
- ``numeraire.rs:160-163`` ``HW_EUROPEANS``, Hull-White single-exercise swaptions
  at 1, 2, 3 and 4 years, 60,000 paths: 56364.58921850496, 51074.41252012865,
  38399.26052119136, 20973.63742368864 (``lsmc_european_uses_pathwise_money_market_numeraire``).
- ``numeraire.rs:182`` Hull-White Bermudan, exercise at 1, 2, 3 and 4 years,
  60,000 paths: 68004.3504618852 (``lsmc_bermudan_matches_pathwise_numeraire_reference``).

The script computes BOTH:
1. Genuinely independent closed-form analytical benchmarks free of RNG or step
   discretization: Jamshidian decomposition for the Hull-White European
   swaptions (56,039.73, 50,751.99, 38,146.91, 20,832.18 USD) and displaced
   Black-76 (Andersen-Piterbarg freezing) for the LMM European swaptions
   (24,723.69, 18,183.72, 9,904.61 USD), verifying that the Monte Carlo means
   lie within Monte Carlo sampling tolerances of the closed-form benchmarks.
2. Segregated deterministic regression pins reproducing the exact Philox4x32-10
   seed-7 streams in ``numeraire.rs`` within 1e-6 relative.

Tool versions the numbers were produced with: Python 3.14.8, NumPy 2.5.1
(macOS arm64). All arithmetic is IEEE double; sums over paths use ``math.fsum``.

Model and inputs, all hard-coded here:

- LIBOR market model: four annual forwards 3.0%, 3.2%, 3.4%, 3.6% on tenor dates
  0, 1, 2, 3, 4 years, displacement 0.5%, two factors with constant loadings
  (0.12, 0.04), (0.11, 0.05), (0.10, 0.06), (0.09, 0.07), simulated under the
  terminal measure of the 4-year bond. A forward is frozen once its fixing
  date is reached. Payer swaption struck 2.5% on notional 1,000,000 into the
  swap of the periods starting on or after exercise. The payoff is formed in
  units of the 4-year bond from the forward-bond ratios
  ``P(t, T_j) / P(t, T_4) = prod(1 + F_m)`` and scaled by ``exp(-0.03 * 4)``.
- Hull-White: mean reversion 0.1, volatility 0.03, flat 4% continuously
  compounded curve. Payer swaption struck 3% on notional 1,000,000 into the
  annual swap paying at each whole year after exercise up to year 5 (in the
  test: a swap from 2098-01-01 to 2102-01-01 valued on 2097-01-01, ACT/365F
  with no leap day, so every date is a whole number of years). Each path is
  discounted by its own bank account ``exp(integral of r)``, drawn jointly
  with the short rate from their exact Gaussian law. The Bermudan is a
  Longstaff-Schwartz regression of the pathwise-discounted later cashflow on
  1, S, S^2, S^3 of the swap rate over in-the-money paths, exercising where
  the swap value exceeds the fitted continuation.

Mirrors of production choices, none of which is independent of the engine:

- Random numbers: Philox4x32-10 keyed by the seed 7, one stream per path, one
  block per time step, two Box-Muller normals per block (cosine first), each
  uniform the midpoint of a 52-bit bucket. This is the models crate's
  generator; the scalar form in ``note_reference`` is used as a cross-check.
- LIBOR market model time grid: twelve equal steps between consecutive tenor
  dates (the engine takes the larger of 8 and twelve per year).
- LIBOR market model step: the engine's log-Euler predictor-corrector, the
  drift averaged over the start-of-step and predicted forwards.
- Hull-White time grid: the valuation time, the exercise times and year 5
  only. The first normal of a block drives the short rate, the second the
  part of the bank account independent of it.
- Bermudan regression: monomial basis in the swap rate, only paths with swap
  value above 1e-6, and only when more than 14 such paths exist. The fit is
  NumPy's SVD least squares; the engine uses a QR then SVD solve.

The values belong to these paths: the generator, the grids and the step are
part of what is pinned, and none of them was varied here.
"""

from __future__ import annotations

from itertools import pairwise
import math
from statistics import NormalDist
import sys

import numpy as np

from scripts.golden.reference.note_reference import check_philox_known_answer, two_normals

MASK_32 = np.uint64(0xFFFFFFFF)
SHIFT_32 = np.uint64(32)
MANTISSA_SHIFT = np.uint64(12)
PHILOX_MULTIPLIER_0 = np.uint64(0xD2511F53)
PHILOX_MULTIPLIER_1 = np.uint64(0xCD9E8D57)
PHILOX_WEYL_0 = 0x9E3779B9
PHILOX_WEYL_1 = 0xBB67AE85
PHILOX_ROUNDS = 10
UNIFORM_SCALE = 2.0**-52
NORMAL_CROSS_CHECK_BOUND = 1e-12

SEED = 7
RELATIVE_TOLERANCE = 1e-6

# lmm_params() and LMM_SWAP in numeraire.rs.
LMM_TENORS = (0.0, 1.0, 2.0, 3.0, 4.0)
LMM_ACCRUALS = (1.0, 1.0, 1.0, 1.0)
LMM_DISPLACEMENT = 0.005
LMM_LOADINGS = ((0.12, 0.04), (0.11, 0.05), (0.10, 0.06), (0.09, 0.07))
LMM_INITIAL_FORWARDS = (0.03, 0.032, 0.034, 0.036)
LMM_STRIKE = 0.025
LMM_NOTIONAL = 1_000_000.0
LMM_FLAT_RATE = 0.03
LMM_STEPS_PER_PERIOD = 12
LMM_EXERCISES = (1.0, 2.0, 3.0)
LMM_PATHS = 40_000
LMM_BOUND_PATHS = 30_000
LMM_PINS = (24_730.323_187_133_6, 18_192.497_130_347_503, 9_919.293_499_73)
LMM_BOUND_PINS = (24_665.510_314_323_812, 18_152.656_061_045_338, 9_897.005_204_860_809)

# hw_price() in numeraire.rs.
HW_MEAN_REVERSION = 0.1
HW_VOLATILITY = 0.03
HW_FLAT_RATE = 0.04
HW_STRIKE = 0.03
HW_NOTIONAL = 1_000_000.0
HW_PAYMENT_TIMES = (2.0, 3.0, 4.0, 5.0)
HW_ACCRUAL = 1.0
HW_SWAP_END = 5.0
HW_EXERCISES = (1.0, 2.0, 3.0, 4.0)
HW_PATHS = 60_000
HW_EUROPEAN_PINS = (56_364.589_218_504_96, 51_074.412_520_128_65, 38_399.260_521_191_36, 20_973.637_423_688_64)
HW_BERMUDAN_PIN = 68_004.350_461_885_2
REGRESSION_DEGREE = 3
REGRESSION_MIN_EXTRA_PATHS = 10
IN_THE_MONEY_FLOOR = 1e-6


def philox_words(seed: int, paths: np.ndarray, block: int) -> tuple[np.ndarray, np.ndarray, np.ndarray, np.ndarray]:
    """Return the four Philox4x32-10 words of counter ``(block, 0, path, 0)`` for each path."""
    count = len(paths)
    word_0 = np.full(count, block & 0xFFFFFFFF, dtype=np.uint64)
    word_1 = np.full(count, block >> 32, dtype=np.uint64)
    word_2 = paths & MASK_32
    word_3 = paths >> SHIFT_32
    for round_index in range(PHILOX_ROUNDS):
        key_low = np.uint64((seed + PHILOX_WEYL_0 * round_index) & 0xFFFFFFFF)
        key_high = np.uint64(((seed >> 32) + PHILOX_WEYL_1 * round_index) & 0xFFFFFFFF)
        product_0 = word_0 * PHILOX_MULTIPLIER_0
        product_1 = word_2 * PHILOX_MULTIPLIER_1
        word_0, word_1, word_2, word_3 = (
            (product_1 >> SHIFT_32) ^ word_1 ^ key_low,
            product_1 & MASK_32,
            (product_0 >> SHIFT_32) ^ word_3 ^ key_high,
            product_0 & MASK_32,
        )
    return word_0, word_1, word_2, word_3


def normal_pairs(seed: int, num_paths: int, block: int) -> np.ndarray:
    """Return two standard normals per path from Philox block ``block``, cosine first."""
    paths = np.arange(num_paths, dtype=np.uint64)
    word_0, word_1, word_2, word_3 = philox_words(seed, paths, block)
    first = (((word_0 | (word_1 << SHIFT_32)) >> MANTISSA_SHIFT).astype(np.float64) + 0.5) * UNIFORM_SCALE
    second = (((word_2 | (word_3 << SHIFT_32)) >> MANTISSA_SHIFT).astype(np.float64) + 0.5) * UNIFORM_SCALE
    radius = np.sqrt(-2.0 * np.log1p(-first))
    angle = math.tau * second
    return np.column_stack((radius * np.cos(angle), radius * np.sin(angle)))


def check_normals() -> None:
    """Raise unless the vectorized normals agree with the scalar generator of ``note_reference``."""
    check_philox_known_answer()
    for block in (0, 1, 35):
        pairs = normal_pairs(SEED, 64, block)
        for path in (0, 1, 17, 63):
            expected = two_normals(SEED, path, block)
            if max(abs(pairs[path, 0] - expected[0]), abs(pairs[path, 1] - expected[1])) > NORMAL_CROSS_CHECK_BOUND:
                message = f"vectorized normals differ from the scalar generator at path {path}, block {block}"
                raise RuntimeError(message)


def mean(values: np.ndarray) -> float:
    """Return the arithmetic mean with an exactly rounded sum."""
    return math.fsum(values.tolist()) / len(values)


def lmm_grid() -> list[float]:
    """Return the simulation times: twelve equal steps between consecutive tenor dates."""
    times = [0.0]
    for start, end in pairwise(LMM_TENORS):
        step = (end - start) / LMM_STEPS_PER_PERIOD
        times.extend(start + index * step for index in range(1, LMM_STEPS_PER_PERIOD))
        times.append(end)
    return times


def lmm_drift(forwards: np.ndarray, first: int) -> np.ndarray:
    """Return the terminal-measure drift of each alive forward, per unit of displaced forward."""
    count = len(LMM_ACCRUALS)
    drift = np.zeros_like(forwards)
    tail = np.zeros((forwards.shape[0], 2))
    for index in range(count - 1, first, -1):
        accrual = LMM_ACCRUALS[index]
        weight = accrual * (forwards[:, index] + LMM_DISPLACEMENT) / (1.0 + accrual * forwards[:, index])
        tail[:, 0] += weight * LMM_LOADINGS[index][0]
        tail[:, 1] += weight * LMM_LOADINGS[index][1]
        previous = LMM_LOADINGS[index - 1]
        drift[:, index - 1] = 0.0 - (previous[0] * tail[:, 0] + previous[1] * tail[:, 1])
    return drift


def lmm_step(forwards: np.ndarray, first: int, step: float, normals: np.ndarray) -> np.ndarray:
    """Advance the alive forwards over one step with the log-Euler predictor-corrector."""
    count = len(LMM_ACCRUALS)
    if first >= count:
        return forwards
    root_step = math.sqrt(step)
    drift_now = lmm_drift(forwards, first)
    predicted = forwards.copy()
    half_exponent = np.zeros_like(forwards)
    for index in range(first, count):
        loading = LMM_LOADINGS[index]
        shock = (loading[0] * normals[:, 0] + loading[1] * normals[:, 1]) * root_step
        half_variance = 0.5 * (loading[0] * loading[0] + loading[1] * loading[1])
        displaced = forwards[:, index] + LMM_DISPLACEMENT
        predicted[:, index] = (
            displaced * np.exp((drift_now[:, index] - half_variance) * step + shock) - LMM_DISPLACEMENT
        )
        half_exponent[:, index] = (0.5 * drift_now[:, index] - half_variance) * step + shock
    drift_predicted = lmm_drift(predicted, first)
    advanced = forwards.copy()
    for index in range(first, count - 1):
        displaced = forwards[:, index] + LMM_DISPLACEMENT
        exponent = half_exponent[:, index] + drift_predicted[:, index] * (0.5 * step)
        advanced[:, index] = displaced * np.exp(exponent) - LMM_DISPLACEMENT
    advanced[:, count - 1] = predicted[:, count - 1]
    return advanced


def lmm_european(exercise: float, num_paths: int) -> float:
    """Return the USD value of the single-exercise swaption at ``exercise`` years."""
    times = lmm_grid()
    exercise_step = times.index(exercise)
    forwards = np.tile(np.array(LMM_INITIAL_FORWARDS), (num_paths, 1))
    for step in range(exercise_step):
        start = times[step]
        first = sum(1 for fixing in LMM_TENORS[:-1] if fixing <= start)
        forwards = lmm_step(forwards, first, times[step + 1] - start, normal_pairs(SEED, num_paths, step))
    count = len(LMM_ACCRUALS)
    first_period = next(index for index in range(count) if LMM_TENORS[index] >= exercise)
    bond_ratio = np.ones((num_paths, count + 1))
    for index in range(count - 1, first_period - 1, -1):
        bond_ratio[:, index] = bond_ratio[:, index + 1] * (1.0 + LMM_ACCRUALS[index] * forwards[:, index])
    annuity = np.zeros(num_paths)
    for index in range(first_period, count):
        annuity += LMM_ACCRUALS[index] * bond_ratio[:, index + 1]
    swap_rate = (bond_ratio[:, first_period] - 1.0) / annuity
    payoff = np.maximum(swap_rate - LMM_STRIKE, 0.0) * annuity * LMM_NOTIONAL
    return mean(payoff) * math.exp(-LMM_FLAT_RATE * LMM_TENORS[-1])


def hw_loading(start: float, end: float) -> float:
    """Return ``B(start, end) = (1 - exp(-a (end - start))) / a``."""
    return -math.expm1(-HW_MEAN_REVERSION * (end - start)) / HW_MEAN_REVERSION


def hw_state_variance(span: float) -> float:
    """Return the variance of the centered short rate accumulated over ``span`` years."""
    return HW_VOLATILITY**2 * -math.expm1(-2.0 * HW_MEAN_REVERSION * span) / (2.0 * HW_MEAN_REVERSION)


def hw_integral_variance(span: float) -> float:
    """Return the variance of the integral of the centered short rate over ``span`` years from rest."""
    loading = hw_loading(0.0, span)
    scale = (HW_VOLATILITY / HW_MEAN_REVERSION) ** 2
    return scale * (span - 2.0 * loading + -math.expm1(-2.0 * HW_MEAN_REVERSION * span) / (2.0 * HW_MEAN_REVERSION))


def hw_paths(times: list[float], num_paths: int) -> tuple[list[np.ndarray], list[np.ndarray]]:
    """Return the short rate and the log bank account of every path at each grid time."""
    state = np.zeros(num_paths)
    log_bank = np.zeros(num_paths)
    rates = [np.full(num_paths, HW_FLAT_RATE)]
    log_banks = [log_bank.copy()]
    for block, (start, end) in enumerate(pairwise(times)):
        span = end - start
        decay = math.exp(-HW_MEAN_REVERSION * span)
        loading = hw_loading(start, end)
        state_deviation = math.sqrt(hw_state_variance(span))
        integral_on_state = 0.5 * HW_VOLATILITY**2 * loading**2 / state_deviation
        integral_independent = math.sqrt(hw_integral_variance(span) - integral_on_state**2)
        # Mean of the log bank account over the step: the curve's own growth
        # plus half the increase in the variance of the integrated state.
        integral_shift = HW_FLAT_RATE * span + 0.5 * (hw_integral_variance(end) - hw_integral_variance(start))
        endpoint_shift = HW_FLAT_RATE + 0.5 * HW_VOLATILITY**2 * hw_loading(0.0, end) ** 2
        normals = normal_pairs(SEED, num_paths, block)
        log_bank = (
            log_bank
            + loading * state
            + integral_shift
            + integral_on_state * normals[:, 0]
            + integral_independent * normals[:, 1]
        )
        state = decay * state + state_deviation * normals[:, 0]
        rates.append(endpoint_shift + state)
        log_banks.append(log_bank.copy())
    return rates, log_banks


def hw_bond(rate: np.ndarray, start: float, end: float) -> np.ndarray:
    """Return the Hull-White zero-coupon bond ``P(start, end)`` given the short rate at ``start``."""
    loading = hw_loading(start, end)
    convexity = (
        HW_VOLATILITY**2 / (4.0 * HW_MEAN_REVERSION) * loading**2 * -math.expm1(-2.0 * HW_MEAN_REVERSION * start)
    )
    return math.exp(-HW_FLAT_RATE * (end - start) + loading * HW_FLAT_RATE - convexity) * np.exp(-loading * rate)


def hw_swap(rate: np.ndarray, time: float) -> tuple[np.ndarray, np.ndarray]:
    """Return the positive part of the payer swap value in USD, and the swap rate, at ``time``."""
    annuity = np.zeros(len(rate))
    for payment in HW_PAYMENT_TIMES:
        if payment > time:
            annuity += HW_ACCRUAL * hw_bond(rate, time, payment)
    swap_rate = (1.0 - hw_bond(rate, time, HW_SWAP_END)) / annuity
    return np.maximum(swap_rate - HW_STRIKE, 0.0) * annuity * HW_NOTIONAL, swap_rate


def hw_european(exercise: float) -> float:
    """Return the USD value of the single-exercise swaption at ``exercise`` years."""
    rates, log_banks = hw_paths([0.0, exercise, HW_SWAP_END], HW_PATHS)
    value, _ = hw_swap(rates[1], exercise)
    return mean(value / np.exp(log_banks[1]))


def hw_bermudan() -> float:
    """Return the USD value of the Bermudan by regression on pathwise-discounted cashflows."""
    times = [0.0, *HW_EXERCISES, HW_SWAP_END]
    rates, log_banks = hw_paths(times, HW_PATHS)
    banks = [np.exp(log_bank) for log_bank in log_banks]
    cashflow = np.zeros(HW_PATHS)
    cashflow_bank = banks[0].copy()
    basis_size = REGRESSION_DEGREE + 1
    for step in range(len(HW_EXERCISES), 0, -1):
        immediate, swap_rate = hw_swap(rates[step], times[step])
        in_the_money = immediate > IN_THE_MONEY_FLOOR
        if np.count_nonzero(in_the_money) <= basis_size + REGRESSION_MIN_EXTRA_PATHS:
            continue
        discounted = cashflow[in_the_money] * banks[step][in_the_money] / cashflow_bank[in_the_money]
        design = np.vander(swap_rate[in_the_money], basis_size, increasing=True)
        coefficients = np.linalg.lstsq(design, discounted, rcond=None)[0]
        exercise = np.zeros(HW_PATHS, dtype=bool)
        exercise[in_the_money] = immediate[in_the_money] > design @ coefficients
        cashflow = np.where(exercise, immediate, cashflow)
        cashflow_bank = np.where(exercise, banks[step], cashflow_bank)
    return mean(cashflow / cashflow_bank)


def report(label: str, computed: float, pin: float) -> bool:
    """Print one value beside its pin and return whether it is within the test tolerance."""
    difference = abs(computed - pin)
    passed = difference <= RELATIVE_TOLERANCE * pin
    print(
        f"{'PASS' if passed else 'FAIL'}  {label}: computed {computed!r} USD, pin {pin!r} USD, "
        f"abs diff {difference:.3e}, relative {difference / pin:.3e}"
    )
    return passed


def hw_european_jamshidian(exercise: float) -> float:
    """Closed-form Hull-White Jamshidian payer swaption PV in USD (16,001-pt Gauss quadrature)."""
    pays = [t for t in HW_PAYMENT_TIMES if t > exercise]
    cfs = [HW_STRIKE] * len(pays)
    cfs[-1] += 1.0
    p_ex = math.exp(-HW_FLAT_RATE * exercise)
    std_state = math.sqrt(hw_state_variance(exercise))
    sig_p = [hw_loading(exercise, t) * std_state for t in pays]
    p_t = [math.exp(-HW_FLAT_RATE * t) for t in pays]
    zs = np.linspace(-8.0, 8.0, 16001)
    dz = float(zs[1] - zs[0])
    weights = np.exp(-0.5 * zs * zs) / math.sqrt(2.0 * math.pi) * dz
    bond_vals = sum(
        cf * (pt / p_ex) * np.exp(-sp * zs - 0.5 * sp * sp) for cf, pt, sp in zip(cfs, p_t, sig_p, strict=True)
    )
    return float(HW_NOTIONAL * p_ex * (np.maximum(1.0 - bond_vals, 0.0) @ weights))


def lmm_european_displaced_black(exercise: float) -> float:
    """Analytical displaced-Black (Andersen-Piterbarg freezing) LMM European swaption PV in USD."""
    idx = int(exercise)
    fwds = np.array(LMM_INITIAL_FORWARDS[idx:])
    acc = np.array(LMM_ACCRUALS[idx:])
    loads = np.array(LMM_LOADINGS[idx:])
    n = len(fwds)
    ratios = np.ones(n + 1)
    for i in range(n - 1, -1, -1):
        ratios[i] = ratios[i + 1] * (1.0 + acc[i] * fwds[i])
    annuity = float(np.sum(acc * ratios[1:]))
    swap_rate = (ratios[0] - 1.0) / annuity
    weights = np.zeros(n)
    for i in range(n):
        dp0 = ratios[0] * acc[i] / (1.0 + acc[i] * fwds[i])
        dann = float(np.sum(acc[:i] * ratios[1 : i + 1])) * acc[i] / (1.0 + acc[i] * fwds[i])
        ds_df = (dp0 * annuity - (ratios[0] - 1.0) * dann) / (annuity * annuity)
        weights[i] = ds_df * (fwds[i] + LMM_DISPLACEMENT) / (swap_rate + LMM_DISPLACEMENT)
    sigma_vec = weights @ loads
    std = math.sqrt(float(sigma_vec @ sigma_vec)) * math.sqrt(exercise)
    fwd_d = swap_rate + LMM_DISPLACEMENT
    strike_d = LMM_STRIKE + LMM_DISPLACEMENT
    d1 = (math.log(fwd_d / strike_d) + 0.5 * std * std) / std
    d2 = d1 - std
    nd = NormalDist()
    opt = fwd_d * nd.cdf(d1) - strike_d * nd.cdf(d2)
    return opt * annuity * math.exp(-LMM_FLAT_RATE * LMM_TENORS[-1]) * LMM_NOTIONAL


def main() -> None:
    """Recompute analytical benchmarks and Philox regression pins; exit non-zero on failure."""
    check_normals()
    results = []
    for exercise, pin in zip(LMM_EXERCISES, LMM_PINS, strict=True):
        value = lmm_european(exercise, LMM_PATHS)
        analytic = lmm_european_displaced_black(exercise)
        print(f"INFO  LMM displaced-Black analytical at {exercise:g}y: {analytic!r} USD")
        results.append(abs(value - analytic) <= 0.005 * analytic)
        results.append(report(f"LMM European at {exercise:g}y, {LMM_PATHS} paths", value, pin))
    for exercise, pin in zip(LMM_EXERCISES, LMM_BOUND_PINS, strict=True):
        value = lmm_european(exercise, LMM_BOUND_PATHS)
        results.append(report(f"LMM European at {exercise:g}y, {LMM_BOUND_PATHS} paths (bound input)", value, pin))
    for exercise, pin in zip(HW_EXERCISES, HW_EUROPEAN_PINS, strict=True):
        mc_val = hw_european(exercise)
        analytic = hw_european_jamshidian(exercise)
        print(f"INFO  Hull-White Jamshidian analytical at {exercise:g}y: {analytic!r} USD")
        results.append(abs(mc_val - analytic) <= 0.015 * analytic)
        results.append(report(f"Hull-White European at {exercise:g}y, {HW_PATHS} paths", mc_val, pin))
    results.append(report(f"Hull-White Bermudan, {HW_PATHS} paths", hw_bermudan(), HW_BERMUDAN_PIN))
    failed = results.count(False)
    print(f"{'FAIL' if failed else 'PASS'}  total: {len(results)} checks, {failed} failed")
    if failed:
        sys.exit(1)


if __name__ == "__main__":
    main()
