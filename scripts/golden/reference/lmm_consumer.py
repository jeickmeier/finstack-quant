"""LMM Bermudan swaption and caplet path worksheet for the frozen rates-layer LMM fixtures.

Run from the repository root with
``uv run --no-sync python -m scripts.golden.reference.lmm_consumer``.
The script imports nothing from the engine and writes nothing. It reads the two
fixtures below only to print the final comparison: per field, the number of
values compared, the largest absolute difference and PASS or FAIL at the
tolerance the consuming test applies. The process exits with status 1 when any
field fails. Monetary values are USD on a notional of USD 1,000,000.

Reproduces (consumer:
``finstack-quant/valuations/rates/tests/performance/lmm_consumer.rs``; fixtures
beside it):

- ``lmm_consumer.json`` (six cases: one or two exercise dates, seeds 7, 42 and
  20261107; read by the ignored test ``ccm_lmm_consumer_panel``). The fixture
  holds only ``seed`` and ``two`` as inputs; the contract, curve and Monte Carlo
  settings are declared in the test's ``fixture`` function and are written out
  as constants below. Expected fields: ``paths`` (4,096 rows of
  ``[exercise step, discounted PV]``; the step is asserted exactly, 0 meaning
  expiry unexercised, and the PV within 1e-6 USD), ``mean`` and ``stderr`` of the
  2,048 antithetic pair averages (1e-6 USD) and ``first_forwards`` (the twenty
  forwards of path 0 at the first exercise date, within
  ``1e-13 * max(abs(expected), 0.01) + 1e-16``).
- ``lmm_caplet_pvs.json`` (four rows of discounted path PVs: seeds 7, 42 and
  20261107 with 2,048 plain streams, then seed 7 with 64 streams and zero
  loadings; read by ``lmm_single_period_caplet``, 1e-6 USD per path). The model
  and settings are declared in that test and written out as constants below.
- the four means and standard errors at ``lmm_consumer.rs:331`` to
  ``lmm_consumer.rs:340`` (1e-6 USD), used only in the final comparison.

Does not reproduce: the QuantLib displaced Black caplet value at
``lmm_consumer.rs:391`` and the structural assertions on captured paths (event
kinds other than the stopping step, frozen forwards, currencies).

Specification. Forward dynamics are the pairwise predictor-corrector step of
``scripts/golden/reference/lmm_paths.py``, itself a port of the test-only Rust
reference ``finstack-quant/models/tests/performance/lmm_reference.rs`` at git
revision ``HEAD``. The exercise rule follows ``policy_values`` of
``lmm_consumer.rs`` at ``HEAD``, with the continuation threshold of the current
kernel noted below.

Hard-coded here to mirror production choices, not derived:

- the tenor model of ``BermudanSwaptionLmmPricer::build_lmm_params``: unadjusted
  semiannual periods from 2026-01-02 to 2036-01-02, ACT/360 accruals, ACT/365F
  model time from 2025-01-02, single-curve simple forwards
  ``(P(start) / P(end) - 1) / accrual``, zero displacement (every forward is
  above 1%), two factors with loadings
  ``0.15 * [1 - 0.4 * i / 20, 0.4 * i / 20]``;
- the discount curve: log-linear in the discount factor between the knots
  declared at ``lmm_consumer.rs:100`` to ``lmm_consumer.rs:106`` (a flat 3%
  continuously compounded curve), evaluated as
  ``exp(ln P0 + (ln P1 - ln P0) * (t - t0) / (t1 - t0))``; production's own
  interpolation arithmetic was not copied, so initial forwards can differ from
  the engine's in the last digits;
- the simulation grid of ``build_exercise_aligned_grid``: every tenor date is a
  node and each interval between nodes is cut into
  ``max(4, ceil(12 * length))`` equal steps (``min_steps_between_events`` 4);
- the random stream and antithetic order described in ``lmm_paths.py``; each
  step consumes two consecutive normals of the path's stream;
- the co-terminal payer swap at an exercise date: bond ratios divided out in
  increasing tenor, annuity summed in increasing tenor, value
  ``(S - 3%) * A * notional`` divided by the pathwise terminal bond;
- the exercise rule: at the last date exercise when the deflated value is
  positive; at an earlier date regress the later deflated cashflow of
  in-the-money paths on ``[1, S, A, S^2, S*A]`` when there are more than 15 such
  paths (the kernel's ``num_basis + 10``), and exercise when the deflated value
  exceeds the fitted continuation. The fit is ``numpy.linalg.lstsq``;
  production uses a Householder QR followed by a singular value decomposition;
- the discounted path PV ``cashflow * P(0, T_N)`` and Welford moments of the
  pair averages, as in ``lmm_paths.py``;
- the caplet model: three annual forwards at 3%, displacement 50 bp, loadings
  ``[0.15, 0.05]``, ``[0.148, 0.05]``, ``[0.146, 0.05]``, exercise at 2.0 on a
  monthly grid, terminal discount factor 0.9151416593531596.

Paths are simulated up to the last exercise date only; later states do not enter
any compared value.

Produced with Python 3.14.8 and numpy 2.5.1 on macOS (float64; the regression
depends on numpy's LAPACK build, so another build may differ in the last digits).
"""

from bisect import bisect_right
from datetime import date
from itertools import pairwise
import json
import math
from pathlib import Path
import sys

import numpy as np

from scripts.golden.reference.lmm_paths import Check, LmmParams, leg_normals, sample_moments, simulate
from scripts.golden.reference.note_reference import check_philox_known_answer

FIXTURES = Path(__file__).resolve().parents[3] / "finstack-quant" / "valuations" / "rates" / "tests" / "performance"
SEEDS = (7, 42, 20261107)
NOTIONAL = 1_000_000.0
STRIKE = 0.03
USD_TOLERANCE = 1e-6
FORWARD_RELATIVE = 1e-13
FORWARD_ABSOLUTE = 1e-16
FORWARD_FLOOR = 0.01
ESTIMATORS = 2048
MIN_STEPS_BETWEEN_EVENTS = 4
MIN_REGRESSION_PATHS = 15
ALIVE_TOLERANCE = 1e-8
ANNUITY_FLOOR = 1e-15
# Contract and market of `fixture`, finstack-quant/valuations/rates/tests/performance/lmm_consumer.rs:60-126.
AS_OF = date(2025, 1, 2)
SWAP_START = date(2026, 1, 2)
SWAP_PERIODS = 20
SECOND_EXERCISE = date(2028, 1, 2)
BASE_VOLATILITY = 0.15
LOADING_DECAY = 0.4
DISPLACEMENT_THRESHOLD = 0.01
CURVE_TIMES = (0.0, 1.0, 3.0, 7.0, 12.0)
CURVE_FACTORS = (1.0, 0.970_445_533_548_508_2, 0.913_931_185_271_228_2, 0.810_584_245_970_187_1, 0.697_676_326_071_031)
# Caplet model of `lmm_single_period_caplet`, lmm_consumer.rs:315-359: (seed, streams, zero loadings,
# mean, standard error); the last two columns are the literals at lmm_consumer.rs:331-340, used for comparison only.
CAPLET_TERMINAL_DISCOUNT = 0.9151416593531596
CAPLET_EXERCISE = 2.0
CAPLET_LOADINGS = ((0.15, 0.05, 0.0), (0.148, 0.05, 0.0), (0.146, 0.05, 0.0))
CAPLET_RUNS = (
    (7, 2048, False, 2713.7870624269226, 104.30129522839793),
    (42, 2048, False, 2692.5310792050177, 99.62596680319324),
    (20261107, 2048, False, 2609.0247139498724, 96.72408964598826),
    (7, 64, True, 0.0, 0.0),
)


def model_time(day: date) -> float:
    """ACT/365F year fraction from the valuation date."""
    return (day - AS_OF).days / 365


def discount_factor(t: float) -> float:
    """Discount factor at model time ``t``, log-linear between the declared curve knots."""
    index = min(max(bisect_right(CURVE_TIMES, t) - 1, 0), len(CURVE_TIMES) - 2)
    left, right = CURVE_TIMES[index], CURVE_TIMES[index + 1]
    log_left, log_right = math.log(CURVE_FACTORS[index]), math.log(CURVE_FACTORS[index + 1])
    return math.exp(log_left + (log_right - log_left) * (t - left) / (right - left))


def swaption_params() -> LmmParams:
    """Tenor model of the ten-year semiannual swap entered on 2026-01-02, as described in the module docstring."""
    dates = [date(SWAP_START.year + index // 2, 7 if index % 2 else 1, 2) for index in range(SWAP_PERIODS + 1)]
    accruals = [(end - start).days / 360 for start, end in pairwise(dates)]
    factors = [discount_factor(model_time(day)) for day in dates]
    forwards = [(start / end - 1.0) / tau for (start, end), tau in zip(pairwise(factors), accruals, strict=True)]
    if min(forwards) <= DISPLACEMENT_THRESHOLD:
        raise RuntimeError("a forward at or below 1% would need a displacement this worksheet does not model")
    loadings = []
    for index in range(SWAP_PERIODS):
        fraction = index / SWAP_PERIODS
        shape = [1.0 - LOADING_DECAY * fraction, LOADING_DECAY * fraction, 0.0]
        loadings.append([BASE_VOLATILITY * weight for weight in shape])
    return LmmParams(
        num_forwards=SWAP_PERIODS,
        num_factors=2,
        tenors=[model_time(day) for day in dates],
        accrual_factors=accruals,
        displacements=[0.0] * SWAP_PERIODS,
        vol_times=[],
        vol_values=[loadings],
        initial_forwards=forwards,
    )


def caplet_params(zero_loadings: bool) -> LmmParams:
    """Three annual 3% forwards with a 50 bp displacement and the declared (or zero) two-factor loadings."""
    rows = [[0.0, 0.0, 0.0] if zero_loadings else list(row) for row in CAPLET_LOADINGS]
    return LmmParams(
        num_forwards=3,
        num_factors=2,
        tenors=[0.0, 1.0, 2.0, 3.0],
        accrual_factors=[1.0] * 3,
        displacements=[0.005] * 3,
        vol_times=[],
        vol_values=[rows],
        initial_forwards=[0.03] * 3,
    )


def simulation_grid(params: LmmParams) -> list[float]:
    """Grid with every tenor date as a node and at least monthly, at least four, equal steps between nodes."""
    maturity = params.tenors[-1]
    events = [0.0, *sorted({t for t in params.tenors + params.vol_times if 0.0 < t < maturity}), maturity]
    times = [0.0]
    for left, right in pairwise(events):
        count = max(MIN_STEPS_BETWEEN_EVENTS, math.ceil((right - left) * 12.0))
        step = (right - left) / count
        times.extend(left + index * step for index in range(1, count))
        times.append(right)
    return times


def deflated_swap(params: LmmParams, t: float, forwards: np.ndarray) -> tuple[np.ndarray, np.ndarray, np.ndarray]:
    """Swap rate, annuity and payer swap value over the terminal bond for each path at exercise time ``t``."""
    n = params.num_forwards
    first = sum(1 for tenor in params.tenors[:n] if tenor + ALIVE_TOLERANCE < t)
    bond = np.ones(forwards.shape[0])
    annuity = np.zeros(forwards.shape[0])
    for j in range(first, n):
        bond = bond / (1.0 + params.accrual_factors[j] * forwards[:, j])
        annuity = annuity + params.accrual_factors[j] * bond
    rate = np.where(np.abs(annuity) > ANNUITY_FLOOR, (1.0 - bond) / annuity, 0.0)
    intrinsic = (rate - STRIKE) * annuity * NOTIONAL
    numeraire = np.ones(forwards.shape[0])
    for j in range(first, n):
        numeraire = numeraire / (1.0 + params.accrual_factors[j] * forwards[:, j])
    return rate, annuity, np.where(numeraire > 0.0, intrinsic / numeraire, 0.0)


def exercise_policy(
    params: LmmParams, times: list[float], steps: list[int], states: np.ndarray
) -> tuple[np.ndarray, np.ndarray]:
    """Deflated cashflow and stopping step (0 when unexercised) of each path, by backward regression."""
    cashflow = np.zeros(states.shape[0])
    stopping = np.zeros(states.shape[0], dtype=int)
    for position in reversed(range(len(steps))):
        step = steps[position]
        rate, annuity, value = deflated_swap(params, times[step], states[:, step, :])
        positive = value > 0.0
        if position == len(steps) - 1:
            exercise = positive
        elif np.count_nonzero(positive) > MIN_REGRESSION_PATHS:
            design = np.column_stack([np.ones_like(rate), rate, annuity, rate * rate, rate * annuity])
            coefficients = np.linalg.lstsq(design[positive], cashflow[positive], rcond=None)[0]
            exercise = positive & (value > design @ coefficients)
        else:
            exercise = np.zeros_like(positive)
        cashflow = np.where(exercise, value, cashflow)
        stopping = np.where(exercise, step, stopping)
    return cashflow, stopping


def estimate(path_values: np.ndarray, legs: int) -> tuple[float, float]:
    """Mean and standard error of the per-stream averages of ``path_values`` (``legs`` consecutive rows per stream)."""
    averages = path_values.reshape(-1, legs).sum(axis=1) / legs if legs > 1 else path_values
    mean, squares = sample_moments(averages)
    count = len(averages)
    return float(mean), math.sqrt(float(squares) / (count - 1) / count)


def check_swaption() -> list[Check]:
    """Compare every expected field of ``lmm_consumer.json`` with the recomputed Bermudan swaption paths."""
    steps_check = Check("lmm_consumer.json paths[.][0] exercise step (exact)", 0.0)
    pv_check = Check("lmm_consumer.json paths[.][1] discounted PV, USD", USD_TOLERANCE)
    moments = Check("lmm_consumer.json mean and stderr, USD", USD_TOLERANCE)
    forwards = Check("lmm_consumer.json first_forwards (bound 1e-13*max(|expected|, 0.01) + 1e-16)", FORWARD_RELATIVE)
    params = swaption_params()
    grid = simulation_grid(params)
    terminal_discount = discount_factor(params.tenors[-1])
    for case in json.loads((FIXTURES / "lmm_consumer.json").read_text()):
        exercises = [SWAP_START, SECOND_EXERCISE] if case["two"] else [SWAP_START]
        steps = [grid.index(model_time(day)) for day in exercises]
        times = grid[: steps[-1] + 1]
        normals = leg_normals(case["seed"], ESTIMATORS, (len(times) - 1) * params.num_factors, antithetic=True)
        states = simulate(params, times, normals)
        cashflow, stopping = exercise_policy(params, times, steps, states)
        present_values = cashflow * terminal_discount
        expected = np.array(case["paths"])
        steps_check.add(stopping, expected[:, 0])
        pv_check.add(present_values, expected[:, 1])
        mean, stderr = estimate(cashflow, 2)
        mean, stderr = mean * terminal_discount, stderr * terminal_discount
        moments.add([mean, stderr], [case["mean"], case["stderr"]])
        stored = np.array(case["first_forwards"])
        bound = FORWARD_RELATIVE * np.maximum(np.abs(stored), FORWARD_FLOOR) + FORWARD_ABSOLUTE
        forwards.add(states[0, steps[0], :], stored, bound)
        exercised = int(np.count_nonzero(stopping))
        f0 = states[:, steps[0], :]
        ex0_mean = [float(f0[:, j].mean()) for j in (0, 10, 19)]
        ex0_std = [float(f0[:, j].std(ddof=0)) for j in (0, 10, 19)]
        msg = (
            f"  two={case['two']} seed={case['seed']}: mean={mean!r} USD stderr={stderr!r} USD "
            f"exercised={exercised} ex0_mean(0,10,19)={ex0_mean} ex0_std(0,10,19)={ex0_std}"
        )
        if case["two"]:
            surv = stopping != steps[0]
            f1 = states[surv, steps[1], :]
            ex1_mean = [float(f1[:, j].mean()) for j in (4, 10, 19)]
            ex1_std = [float(f1[:, j].std(ddof=0)) for j in (4, 10, 19)]
            msg += f" ex1_surv={int(surv.sum())} ex1_mean(4,10,19)={ex1_mean} ex1_std(4,10,19)={ex1_std}"
        print(msg)
    return [steps_check, pv_check, moments, forwards]


def check_caplet() -> list[Check]:
    """Compare ``lmm_caplet_pvs.json`` and the cited moments with the recomputed single-period payer paths."""
    pv_check = Check("lmm_caplet_pvs.json discounted path PV, USD", USD_TOLERANCE)
    moments = Check("lmm_consumer.rs:331-340 caplet mean and standard error, USD", USD_TOLERANCE)
    rows = json.loads((FIXTURES / "lmm_caplet_pvs.json").read_text())
    for (seed, streams, zero_loadings, mean_pin, stderr_pin), stored in zip(CAPLET_RUNS, rows, strict=True):
        params = caplet_params(zero_loadings)
        grid = simulation_grid(params)
        step = grid.index(CAPLET_EXERCISE)
        times = grid[: step + 1]
        normals = leg_normals(seed, streams, step * params.num_factors, antithetic=False)
        states = simulate(params, times, normals)
        cashflow, _ = exercise_policy(params, times, [step], states)
        present_values = cashflow * CAPLET_TERMINAL_DISCOUNT
        pv_check.add(present_values, np.array(stored))
        mean, stderr = estimate(present_values, 1)
        print(f"  caplet seed={seed} streams={streams}: mean={mean!r} USD stderr={stderr!r} USD")
        moments.add([mean, stderr], [mean_pin, stderr_pin])
    return [pv_check, moments]


def main() -> None:
    """Recompute every expected field of the two fixtures and print one comparison line per field."""
    check_philox_known_answer()
    checks = check_swaption() + check_caplet()
    results = [check.report() for check in checks]
    if not all(results):
        sys.exit(1)


if __name__ == "__main__":
    main()
