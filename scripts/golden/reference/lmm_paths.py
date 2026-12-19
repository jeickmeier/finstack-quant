"""Pairwise LIBOR market model worksheet for the frozen model-layer LMM fixtures.

Run from the repository root with
``uv run --no-sync python -m scripts.golden.reference.lmm_paths``.
The script imports nothing from the engine and writes nothing. It reads the five
fixtures below, recomputes every expected field from the declared inputs and
prints, per field, the number of values compared, the largest absolute
difference and PASS or FAIL at the tolerance the consuming test applies. The
process exits with status 1 when any field fails.

Reproduces (consumer: ``finstack-quant/models/tests/performance/lmm.rs``; fixture
directory ``finstack-quant/models/tests/fixtures``):

- ``lmm_cases.json`` field ``frozen`` (15 scenarios). Inputs: ``params`` and
  ``times``. ``frozen[step]`` is the number of forwards whose fixing time is at
  or before ``times[step]``; ``compare_paths`` uses it to assert that those
  forwards do not move. Compared exactly (integers).
- ``lmm_drift.json`` field ``drift`` (129 rows, 487 row-time evaluations).
  Inputs: ``case`` (index into the scenarios), ``times`` and ``state``. Each row
  stores one drift vector that ``scalar_panel`` asserts at every listed time
  within ``1e-18 + 1e-14 * abs(expected)``, and exactly where the stored value
  is zero.
- ``lmm_innovations.json`` (384 rows of 64 normals: seeds 7, 42 and 20261107,
  64 streams each, primary leg then its negation). These are the seeded draws
  that ``compare_paths`` feeds to the production step. The test has no
  tolerance on them, so they are compared for exact equality with the draws
  regenerated here; the path panel below is computed from the regenerated
  draws, never from the stored ones.
- ``lmm_paths.json`` fields ``first_pair``, ``terminal``, ``means`` and
  ``variance`` (27 panels: scenarios 0 to 8, three seeds). Inputs: ``case`` and
  ``seed``. All four are asserted within ``PATH_TOL = 1e-15`` absolute.
- ``lmm_fixings.json`` (6,208 rows ``[F2, numeraire, unit cashflow]``: scenario 2
  for each seed with 2,048 plain streams, then scenario 14 with seed 7 and 64
  streams). ``fixing_panel`` asserts ``F2`` and the unit cashflow within 1e-15
  and the numeraire within 1e-14.

Also printed, against literals written in the same test file and cited beside
each constant below: the four sample means and standard errors of the unit
cashflow (``lmm.rs:341`` to ``lmm.rs:350``, 1e-15), the initial numeraire of
scenario 2 (``lmm.rs:357``, 1e-14) and the absorbed-state step
(``lmm.rs:440``, 1e-15). Those literals are used only in the final comparison.

Does not reproduce: the shifted Black premium at ``lmm.rs:333`` (a QuantLib
value) and the validation assertions of ``validation_panel``, which have no
numerical expectation.

Specification. The arithmetic is a port, in the same operation order, of the
test-only Rust file that the fixtures replaced,
``finstack-quant/models/tests/performance/lmm_reference.rs`` at git revision
``HEAD`` (``git show HEAD:<path>``; its header reads "Frozen pre-CCM-I5 LMM
arithmetic from revision 827ebb75"):

- terminal-measure drift of displaced forward ``i``:
  ``-(F_i + d_i) * sum_{j > i} tau_j * (F_j + d_j) / (1 + tau_j * F_j) *
  (lambda_i . lambda_j)``, summed in increasing ``j``, skipping a term whose
  denominator is below 1e-15 in absolute value;
- one predictor-corrector step in the displaced log coordinate, with the drift
  coefficient averaged between the start state and the predicted state, a
  forward at or below ``-d_i`` left where it is, and forwards whose fixing time
  is at or before the step start frozen;
- piecewise-constant loadings, right-continuous at each ``vol_times`` knot.

The loops run over forwards and factors in the Rust order; numpy only carries
the independent paths side by side, and every exponential is ``math.exp`` on a
single float. Unlike the Rust reference, which returned NaN for a step crossing
a fixing or loading knot, this script raises ``ValueError``.

Hard-coded here to mirror production choices, not derived:

- the random stream: Philox4x32-10 keyed by the seed, counter (block, 0,
  stream, 0), 52-bit midpoint uniforms and the ``log1p`` Box-Muller pair, as
  implemented in ``scripts/golden/reference/note_reference.py``; consecutive
  blocks supply the normals of consecutive steps (``num_factors`` per step, no
  draw discarded), and the antithetic leg negates every normal;
- the path order of an antithetic run: stream ``k`` supplies legs ``2k``
  (primary) and ``2k + 1`` (negated);
- the step size ``times[step + 1] - times[step]``;
- the numeraire ``P(t, T_N)``: one over the product of ``1 + tau_j * F_j`` over
  forwards with fixing time not before ``t``, divided out in increasing ``j``;
- the unit cashflow ``max(F2 - 0.03, 0)`` (a call struck at 3% observed at its
  own fixing);
- sample moments by Welford's recurrence in path order, variance with the
  ``n - 1`` denominator and standard error ``sqrt(variance / n)``. Production
  accumulates the same recurrence on values shifted and scaled by a power of
  two, so the last digits of a moment may differ; the comparison tolerance is
  the test's 1e-15.

Produced with Python 3.14.8 and numpy 2.5.1 on macOS (float64; ``math.exp``,
``math.log1p``, ``math.sin`` and ``math.cos`` are the platform C library's).
"""

from bisect import bisect_left, bisect_right
from dataclasses import dataclass
import json
import math
from pathlib import Path
import sys

import numpy as np
from numpy.typing import ArrayLike

from scripts.golden.reference.note_reference import check_philox_known_answer, two_normals

FIXTURES = Path(__file__).resolve().parents[3] / "finstack-quant" / "models" / "tests" / "fixtures"
SEEDS = (7, 42, 20261107)
PATH_STREAMS = 64
NORMALS_PER_STREAM = 64
PATH_TOLERANCE = 1e-15
NUMERAIRE_TOLERANCE = 1e-14
DRIFT_ABSOLUTE = 1e-18
DRIFT_RELATIVE = 1e-14
DENOMINATOR_FLOOR = 1e-15
FIXING_FORWARD = 2
FIXING_STRIKE = 0.03
# (scenario index, seed, streams, sample mean, standard error): the tuple list at
# finstack-quant/models/tests/performance/lmm.rs:341-350, used for comparison only.
FIXING_RUNS = (
    (2, 7, 2048, 0.0022588112701666246, 9.920413555384265e-5),
    (2, 42, 2048, 0.0021216321656484143, 9.083660707501146e-5),
    (2, 20261107, 2048, 0.002123497200976837, 9.160191312107114e-5),
    (14, 7, 64, 0.0, 0.0),
)
# Initial numeraire of scenario 2, finstack-quant/models/tests/performance/lmm.rs:357.
INITIAL_NUMERAIRE_SCENARIO = 2
INITIAL_NUMERAIRE = 0.3065568407738063
# Absorbed-state step of validation_panel, finstack-quant/models/tests/performance/lmm.rs:431-440:
# scenario 12 parameters, state, normals, step length and the expected state.
ABSORBED_SCENARIO = 12
ABSORBED_STATE = (0.03, 0.03, -0.005, 0.03)
ABSORBED_NORMALS = (0.4, -0.2)
ABSORBED_STEP = 0.25
ABSORBED_EXPECTED = (0.03, 0.030755110624669877, -0.005, 0.030739036882812838)


@dataclass(frozen=True)
class LmmParams:
    """LMM parameters in the field layout of the Rust ``LmmParams`` wire type."""

    num_forwards: int
    num_factors: int
    tenors: list[float]
    accrual_factors: list[float]
    displacements: list[float]
    vol_times: list[float]
    vol_values: list[list[list[float]]]
    initial_forwards: list[float]


@dataclass
class Check:
    """Running comparison of one fixture field against its recomputed values."""

    label: str
    tolerance: float
    count: int = 0
    max_abs: float = 0.0
    failures: int = 0

    def add(self, actual: ArrayLike, expected: ArrayLike, bound: ArrayLike | None = None) -> None:
        """Compare recomputed ``actual`` with stored ``expected`` within ``bound`` (default: the field tolerance)."""
        difference = np.abs(np.asarray(actual, dtype=float) - np.asarray(expected, dtype=float))
        limit = self.tolerance if bound is None else bound
        self.count += difference.size
        largest = float(np.max(np.where(np.isfinite(difference), difference, math.inf), initial=0.0))
        self.max_abs = max(self.max_abs, largest)
        self.failures += int(np.count_nonzero(~(difference <= limit)))

    def report(self) -> bool:
        """Print the summary line of this field and return whether every value was within tolerance."""
        verdict = "PASS" if self.failures == 0 else f"FAIL ({self.failures} outside)"
        print(f"{self.label}: values={self.count} max_abs_diff={self.max_abs!r} tolerance={self.tolerance!r} {verdict}")
        return self.failures == 0


def first_alive(params: LmmParams, t: float) -> int:
    """Count the forwards whose fixing time is at or before ``t`` (index of the first evolving forward)."""
    return bisect_right(params.tenors, t, 0, params.num_forwards)


def loadings(params: LmmParams, t: float) -> list[list[float]]:
    """Return the loading rows in force at ``t``; a knot of ``vol_times`` belongs to the later period."""
    return params.vol_values[bisect_right(params.vol_times, t)]


def step_is_aligned(params: LmmParams, t: float, dt: float) -> bool:
    """Tell whether ``[t, t + dt]`` crosses no fixing time and no loading knot, with the Rust rounding allowance."""
    end = t + dt
    tolerance = 32.0 * sys.float_info.epsilon * max(abs(end), abs(t), 1.0)
    for knots in (params.vol_times, params.tenors[: params.num_forwards]):
        index = bisect_right(knots, t)
        if index < len(knots) and knots[index] < end - tolerance:
            return False
    return True


def loading_products(params: LmmParams, rows: list[list[float]]) -> list[list[float]]:
    """Return ``lambda_i . lambda_j`` for every pair of forwards, summed over factors in increasing order."""
    products = []
    for row_i in rows:
        line = []
        for row_j in rows:
            total = 0.0
            for factor in range(params.num_factors):
                total += row_i[factor] * row_j[factor]
            line.append(total)
        products.append(line)
    return products


def drift(params: LmmParams, t: float, state: np.ndarray) -> np.ndarray:
    """Terminal-measure drift of every forward for each path (rows of ``state``), pairwise in increasing ``j``."""
    n = params.num_forwards
    products = loading_products(params, loadings(params, t))
    out = np.zeros_like(state)
    with np.errstate(divide="ignore", invalid="ignore", over="ignore"):
        for i in range(first_alive(params, t), n):
            mu = np.zeros(state.shape[0])
            for j in range(i + 1, n):
                tau = params.accrual_factors[j]
                forward = state[:, j]
                denominator = 1.0 + tau * forward
                term = tau * (forward + params.displacements[j]) / denominator * products[i][j]
                mu = np.where(np.abs(denominator) < DENOMINATOR_FLOOR, mu, mu - term)
            out[:, i] = mu * (state[:, i] + params.displacements[i])
    return out


def exponential(values: np.ndarray, active: np.ndarray) -> np.ndarray:
    """Apply ``math.exp`` to each active entry of ``values``; inactive entries return 1."""
    return np.array([
        math.exp(value) if use else 1.0 for value, use in zip(values.tolist(), active.tolist(), strict=True)
    ])


def step(params: LmmParams, t: float, dt: float, state: np.ndarray, normals: np.ndarray) -> np.ndarray:
    """Advance each path (row of ``state``) by one predictor-corrector step driven by its row of ``normals``."""
    if not step_is_aligned(params, t, dt):
        raise ValueError(f"step from {t} of length {dt} crosses a fixing time or a loading knot")
    n = params.num_forwards
    sqrt_dt = math.sqrt(dt)
    first = first_alive(params, t)
    rows = loadings(params, t)
    drift_current = drift(params, t, state)
    shocks = []
    squares = []
    for i in range(n):
        shock = np.zeros(state.shape[0])
        square = 0.0
        for factor in range(params.num_factors):
            shock = shock + rows[i][factor] * normals[:, factor]
            square += rows[i][factor] * rows[i][factor]
        shocks.append(shock)
        squares.append(square)
    predicted = state.copy()
    with np.errstate(divide="ignore", invalid="ignore", over="ignore"):
        for i in range(first, n):
            displaced = state[:, i] + params.displacements[i]
            active = displaced > 0.0
            rate = drift_current[:, i] / displaced
            growth = exponential((rate - 0.5 * squares[i]) * dt + shocks[i] * sqrt_dt, active)
            predicted[:, i] = np.where(active, displaced * growth - params.displacements[i], state[:, i])
        drift_predicted = drift(params, t, predicted)
        result = state.copy()
        for i in range(first, n):
            displaced = state[:, i] + params.displacements[i]
            active = displaced > 0.0
            rate = drift_current[:, i] / displaced
            predicted_displaced = predicted[:, i] + params.displacements[i]
            predicted_rate = np.where(predicted_displaced > 0.0, drift_predicted[:, i] / predicted_displaced, 0.0)
            average = 0.5 * (rate + predicted_rate)
            growth = exponential((average - 0.5 * squares[i]) * dt + shocks[i] * sqrt_dt, active)
            result[:, i] = np.where(active, displaced * growth - params.displacements[i], state[:, i])
    return result


def stream_normals(seed: int, stream: int, count: int) -> list[float]:
    """First ``count`` standard normals of one Philox substream, two per counter block."""
    values = [value for block in range((count + 1) // 2) for value in two_normals(seed, stream, block)]
    return values[:count]


def leg_normals(seed: int, streams: int, count: int, antithetic: bool) -> np.ndarray:
    """Normals of every simulated leg, one row each: stream order, each primary followed by its negation if asked."""
    rows = []
    for stream in range(streams):
        primary = stream_normals(seed, stream, count)
        rows.append(primary)
        if antithetic:
            rows.append([-value for value in primary])
    return np.array(rows)


def simulate(params: LmmParams, times: list[float], normals: np.ndarray) -> np.ndarray:
    """Simulate every leg on ``times`` and return the states with shape (legs, times, forwards)."""
    state = np.tile(np.array(params.initial_forwards), (normals.shape[0], 1))
    states = [state]
    for index in range(len(times) - 1):
        start = index * params.num_factors
        state = step(
            params, times[index], times[index + 1] - times[index], state, normals[:, start : start + params.num_factors]
        )
        states.append(state)
    return np.stack(states, axis=1)


def sample_moments(values: np.ndarray) -> tuple[np.ndarray, np.ndarray]:
    """Welford mean and centred sum of squares along the first axis, in row order."""
    mean = np.zeros(values.shape[1:])
    squares = np.zeros(values.shape[1:])
    for count, row in enumerate(values, 1):
        delta = row - mean
        mean = mean + delta / count
        squares = squares + delta * (row - mean)
    return mean, squares


def numeraire(params: LmmParams, t: float, state: np.ndarray) -> np.ndarray:
    """Terminal bond ``P(t, T_N)`` per path from the forwards whose fixing time is not before ``t``."""
    value = np.ones(state.shape[0])
    for j in range(bisect_left(params.tenors, t, 0, params.num_forwards), params.num_forwards):
        value = value / (1.0 + params.accrual_factors[j] * state[:, j])
    return value


def load(name: str) -> list:
    """Read one JSON fixture of the model-layer LMM tests."""
    return json.loads((FIXTURES / name).read_text())


def check_frozen(scenarios: list[dict], cases: list[LmmParams]) -> Check:
    """Compare ``lmm_cases.json`` ``frozen`` with the count of fixed forwards at the start of each step."""
    check = Check("lmm_cases.json frozen", 0.0)
    for scenario, params in zip(scenarios, cases, strict=True):
        times = scenario["times"]
        check.add([first_alive(params, t) for t in times[:-1]], scenario["frozen"])
    return check


def check_drift(cases: list[LmmParams]) -> Check:
    """Compare ``lmm_drift.json`` ``drift`` with the pairwise drift at every listed time."""
    check = Check("lmm_drift.json drift (bound 1e-18 + 1e-14*|expected|, exact at zero)", DRIFT_RELATIVE)
    for row in load("lmm_drift.json"):
        expected = np.array(row["drift"])
        bound = np.where(expected == 0.0, 0.0, DRIFT_ABSOLUTE + DRIFT_RELATIVE * np.abs(expected))
        for t in row["times"]:
            check.add(drift(cases[row["case"]], t, np.array([row["state"]]))[0], expected, bound)
    return check


def check_innovations(draws: list[np.ndarray]) -> Check:
    """Compare ``lmm_innovations.json`` with the regenerated seeded normals, exactly."""
    check = Check("lmm_innovations.json (exact equality)", 0.0)
    check.add(np.concatenate(draws), np.array(load("lmm_innovations.json")))
    return check


def check_paths(cases: list[LmmParams], scenarios: list[dict], draws: list[np.ndarray]) -> list[Check]:
    """Compare both path fixture shards with the simulated antithetic legs."""
    first_pair = Check("LMM paths first_pair", PATH_TOLERANCE)
    terminal = Check("LMM paths terminal", PATH_TOLERANCE)
    means = Check("LMM paths means", PATH_TOLERANCE)
    variance = Check("LMM paths variance", PATH_TOLERANCE)
    for panel in load("lmm_paths.json") + load("lmm_paths_remaining.json"):
        params = cases[panel["case"]]
        states = simulate(params, scenarios[panel["case"]]["times"], draws[SEEDS.index(panel["seed"])])
        first_pair.add(states[:2], np.array(panel["first_pair"]))
        terminal.add(states[:, -1, [FIXING_FORWARD, params.num_forwards - 1]], np.array(panel["terminal"]))
        mean, squares = sample_moments(states)
        means.add(mean, np.array(panel["means"]))
        variance.add(squares / (states.shape[0] - 1), np.array(panel["variance"]))
    return [first_pair, terminal, means, variance]


def check_fixings(cases: list[LmmParams], scenarios: list[dict]) -> list[Check]:
    """Compare ``lmm_fixings.json`` and the cited sample moments with the simulated plain streams."""
    forward = Check("lmm_fixings.json F2", PATH_TOLERANCE)
    bond = Check("lmm_fixings.json numeraire", NUMERAIRE_TOLERANCE)
    cash = Check("lmm_fixings.json unit cashflow", PATH_TOLERANCE)
    moments = Check("lmm.rs:341-350 unit cashflow mean and standard error", PATH_TOLERANCE)
    rows = np.array(load("lmm_fixings.json"))
    offset = 0
    for scenario, seed, streams, mean_pin, stderr_pin in FIXING_RUNS:
        params = cases[scenario]
        times = scenarios[scenario]["times"]
        normals = leg_normals(seed, streams, (len(times) - 1) * params.num_factors, antithetic=False)
        final = simulate(params, times, normals)[:, -1, :]
        unit = np.maximum(final[:, FIXING_FORWARD] - FIXING_STRIKE, 0.0)
        expected = rows[offset : offset + streams]
        offset += streams
        forward.add(final[:, FIXING_FORWARD], expected[:, 0])
        bond.add(numeraire(params, times[-1], final), expected[:, 1])
        cash.add(unit, expected[:, 2])
        mean, squares = sample_moments(unit)
        stderr = math.sqrt(float(squares) / (streams - 1) / streams)
        print(f"  scenario {scenario} seed {seed}: unit cashflow mean={float(mean)!r} standard error={stderr!r}")
        moments.add([float(mean), stderr], [mean_pin, stderr_pin])
    if offset != len(rows):
        raise RuntimeError(f"lmm_fixings.json has {len(rows)} rows but the declared runs use {offset}")
    return [forward, bond, cash, moments]


def check_literals(cases: list[LmmParams]) -> list[Check]:
    """Compare the initial numeraire and the absorbed-state step with the literals cited in the constants."""
    params = cases[INITIAL_NUMERAIRE_SCENARIO]
    initial = Check("lmm.rs:357 initial numeraire of scenario 2", NUMERAIRE_TOLERANCE)
    initial.add(numeraire(params, 0.0, np.array([params.initial_forwards]))[0], INITIAL_NUMERAIRE)
    absorbed = Check("lmm.rs:440 absorbed-state step", PATH_TOLERANCE)
    state = step(cases[ABSORBED_SCENARIO], 0.0, ABSORBED_STEP, np.array([ABSORBED_STATE]), np.array([ABSORBED_NORMALS]))
    absorbed.add(state[0], ABSORBED_EXPECTED)
    return [initial, absorbed]


def main() -> None:
    """Recompute every expected field of the five fixtures and print one comparison line per field."""
    check_philox_known_answer()
    scenarios = load("lmm_cases.json")
    cases = [LmmParams(**scenario["params"]) for scenario in scenarios]
    draws = [leg_normals(seed, PATH_STREAMS, NORMALS_PER_STREAM, antithetic=True) for seed in SEEDS]
    checks = [check_frozen(scenarios, cases), check_drift(cases), check_innovations(draws)]
    checks += check_paths(cases, scenarios, draws)
    checks += check_fixings(cases, scenarios)
    checks += check_literals(cases)
    results = [check.report() for check in checks]
    if not all(results):
        sys.exit(1)


if __name__ == "__main__":
    main()
