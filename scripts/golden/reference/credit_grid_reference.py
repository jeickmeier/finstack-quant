"""Daily two-factor lattice worksheet for the rates-credit callable bond of the exercise-grid test.

Run from the repository root with
``uv run --no-sync python -m scripts.golden.reference.credit_grid_reference``
(about 10 seconds). The script reads no file, imports nothing from the engine
and writes nothing. It imports the lattice from
``scripts.golden.reference.callable_credit_bond`` and
``scripts.golden.reference.callable_credit_reference``; ``tips_reference``
imports ``build_curve`` and ``discount`` from this module. Values are in USD
per 100 of face.

Reproduces:

- finstack-quant/valuations/fixed-income/tests/bond/exercise_grid.rs:192  ``102.685_938_698_231_8``
  = policy value of the band 8.5 line (RATES-CREDIT-CALL; tolerance 0.084)

Not pinned by any test found: the band 7.0 line, the optimal and straight
values, the standard errors, and every line of the path check.

Model, as written in this file:

- Valuation date 2025-03-17. Discount curve ``USD-OIS`` of ``market()`` in the
  test file: knots (0, 1), (1, 0.98), (2, 0.96), (5, 0.88), (10, 0.70),
  (30, 0.40) from 2025-01-01 in ACT/365 time, monotone-convex (Hagan-West)
  interpolation. The interpolation is written out here: node forwards are the
  linear interpolation of the segment forwards at the knots (extrapolated at
  the two ends, no positivity clamp), the adjustment over a segment follows
  the four Hagan-West shape cases, and its integral is taken by four-point
  Gauss-Legendre on each side of the shape's interior break.
- Flat 2% hazard and 40% continuous recovery (``USD-HAZARD``). Rate volatility
  0.01 with no mean reversion, hazard volatility 0.02, correlation +0.25
  (``rates_credit`` in ``fixtures()``).
- Bond: 5% fixed semiannual 30/360 US from 2025-01-01 to 2030-01-01, Modified
  Following on the QuantLib Federal Reserve calendar, callable at par plus
  accrued from 2027-01-01 to 2029-01-01.
- Lattice, policy fit, moments and standard errors are those of
  ``callable_credit_bond``; the daily forward handed to the lattice is
  ``log(P(t) / P(t + dt)) / dt`` with ``t`` measured from 2025-01-01.
- Path check: 20,000 antithetic pairs are drawn on the same lattice (one
  uniform per day and pair drives both factors; the antithetic twin takes the
  mirrored node). "validation" values the lattice-fitted policy on one sample.
  Each of ten "training" samples walks the lattice from the valuation date
  but accumulates cashflows from the first call date only; it refits the
  quadratic rule by unweighted least squares on realized values, and the
  refitted rule is valued on the validation sample. The printed difference is
  refitted minus lattice-fitted.

Hard-coded here to mirror production choices, not derived: everything listed
in ``callable_credit_bond`` (call-decision dates, regression basis and
``rcond``, the 20,000 divisor, the state band), plus the four-point quadrature
order, the generator seed 4581824, 20,000 pairs and ten training repeats.

The original worksheet also printed the wall-clock seconds of each training
repeat; those are not printed here.

Produced with Python 3.14.8, numpy 2.5.1 and QuantLib 1.43 (float64 throughout;
the least-squares fits go through LAPACK and the path check depends on numpy's
``default_rng`` stream, so another build may differ).
"""

from dataclasses import dataclass
from datetime import date
from itertools import pairwise
import math

import numpy as np
from numpy.polynomial.legendre import leggauss

from scripts.golden.reference.callable_credit_bond import (
    DAY,
    LSTSQ_RCOND,
    WIDE_BAND,
    BondCase,
    BondResult,
    bond_value,
    print_bond,
)
from scripts.golden.reference.callable_credit_reference import RECOVERY, coupon_schedule

CURVE_BASE = date(2025, 1, 1)
VALUATION_DATE = date(2025, 3, 17)
KNOT_TIMES = np.array([0, 1, 2, 5, 10, 30])
KNOT_DISCOUNTS = np.array([1, 0.98, 0.96, 0.88, 0.70, 0.40])
QUADRATURE_NODES = 4
STEEP = 2
RATE_VOL = 0.01
HAZARD_VOL = 0.02
CORRELATION = 0.25
PATH_PAIRS = 20_000
PATH_SEED = 4581824
TRAINING_REPEATS = 10
PERCENT = 100
UP_PROBABILITY = 0.5


@dataclass(frozen=True)
class Curve:
    """Knots of a discount curve with its segment forwards and Hagan-West node forwards."""

    times: np.ndarray
    discounts: np.ndarray
    forwards: np.ndarray
    nodes: np.ndarray


def build_curve(times: np.ndarray, discounts: np.ndarray) -> Curve:
    """Segment forwards and node forwards of the knots; end nodes are extrapolated without a clamp."""
    forwards = -np.diff(np.log(discounts)) / np.diff(times)
    nodes = np.interp(times[1:-1], (times[:-1] + times[1:]) / 2, forwards)
    nodes = np.r_[1.5 * forwards[0] - 0.5 * nodes[0], nodes, 1.5 * forwards[-1] - 0.5 * nodes[-1]]
    return Curve(times=times, discounts=discounts, forwards=forwards, nodes=nodes)


def segment_shape(left: float, right: float) -> tuple[str, float]:
    """Hagan-West shape case of a segment and its interior break, from the node excesses over the segment forward."""
    if left * right < 0 and abs(right) > STEEP * abs(left):
        return "flat_then_rise", (right + 2 * left) / (right - left)
    if left * right < 0 and abs(left) > STEEP * abs(right):
        return "fall_then_flat", 3 * right / (right - left)
    if left * right > 0:
        return "two_sided", right / (left + right)
    return "quadratic", 1


def forward_adjustment(y: np.ndarray, left: float, right: float, kind: str, z: float) -> np.ndarray:
    """Instantaneous forward minus the segment forward at fractions ``y`` of the segment."""
    if kind == "flat_then_rise":
        return left + (right - left) * np.maximum(0, (y - z) / (1 - z)) ** 2
    if kind == "fall_then_flat":
        return right + (left - right) * np.maximum(0, (z - y) / z) ** 2
    if kind == "two_sided":
        h = -0.5 * (z * left + (1 - z) * right)
        return h + (left - h) * np.maximum(0, (z - y) / z) ** 2 + (right - h) * np.maximum(0, (y - z) / (1 - z)) ** 2
    return left * (1 - 4 * y + 3 * y**2) + right * (-2 * y + 3 * y**2)


def discount(curve: Curve, t: float) -> float:
    """Discount factor at time ``t`` (years from the curve base, ``t`` above the first knot)."""
    i = np.searchsorted(curve.times, t) - 1
    w = curve.times[i + 1] - curve.times[i]
    x = (t - curve.times[i]) / w
    left, right = curve.nodes[i : i + 2] - curve.forwards[i]
    cuts = [0.0, x]
    kind, z = segment_shape(left, right)
    if 0 < z < x:
        cuts.insert(1, z)
    points, weights = leggauss(QUADRATURE_NODES)
    integral = sum(
        (hi - lo) * 0.5 * weights @ forward_adjustment(lo + (hi - lo) * 0.5 * (1 + points), left, right, kind, z)
        for lo, hi in pairwise(cuts)
    )
    return curve.discounts[i] * math.exp(-w * (curve.forwards[i] * x + integral))


USD_OIS = build_curve(KNOT_TIMES, KNOT_DISCOUNTS)

GRID_BOND = BondCase(
    origin=VALUATION_DATE,
    coupon_rate=0.05,
    call_price=1.0,
    hazard=0.02,
    scale=PERCENT,
    unit="USD per 100 face",
)


def daily_forwards(steps: int, dt: float) -> tuple[float, ...]:
    """Continuously compounded USD-OIS forward over each daily step from the valuation date."""
    forwards = []
    for step in range(steps):
        t = step * dt + (VALUATION_DATE - CURVE_BASE).days * dt
        forwards.append(math.log(discount(USD_OIS, t) / discount(USD_OIS, t + dt)) / dt)
    return tuple(forwards)


def grid_bond_value(
    rate_vol: float = RATE_VOL, hazard_vol: float = HAZARD_VOL, rho: float = CORRELATION, band_width: float = 7.0
) -> BondResult:
    """Value RATES-CREDIT-CALL on the daily lattice with Hagan-West USD-OIS forwards."""
    steps = (max(coupon_schedule(True, GRID_BOND.coupon_rate).cash) - VALUATION_DATE).days
    return bond_value(rate_vol, hazard_vol, rho, band_width, GRID_BOND, daily_forwards(steps, DAY))


def generate(
    result: BondResult, rho: float, rng: np.random.Generator, train: bool
) -> tuple[dict[int, tuple[np.ndarray, np.ndarray, np.ndarray, np.ndarray]], np.ndarray]:
    """Draw antithetic lattice paths and record, per call date, the growth, cash and state since the previous one.

    Args:
        result: lattice run supplying node rates, hazards, coupons and call prices.
        rho: correlation of the two binomial factors.
        rng: generator the daily uniforms are drawn from.
        train: accumulate from the first call date only (training) instead of from the valuation date.

    Returns:
        The records keyed by call step, and each path's realized value after the last call date.
    """
    rates, hazards, coupons, calls = result.risk, result.haz, result.coupons, result.calls
    steps = len(rates)
    first = min(calls) if train else 0
    rate_up = np.zeros(PATH_PAIRS, dtype=np.int32)
    hazard_up = rate_up.copy()
    records = {}
    growth = np.ones(2 * PATH_PAIRS)
    cash = np.zeros(2 * PATH_PAIRS)
    for i in range(steps):
        if i >= first:
            rate = rates[i][np.r_[rate_up, i - rate_up]]
            hazard = hazards[i][np.r_[hazard_up, i - hazard_up]]
            if i in calls:
                records[i] = growth, cash, rate, hazard
                growth = np.ones(2 * PATH_PAIRS)
                cash = np.zeros(2 * PATH_PAIRS)
            x = (rate + hazard) / 365
            cash += growth * (coupons[i] - RECOVERY * hazard / 365 * np.expm1(-x) / x)
            growth *= np.exp(-x)
        u = rng.random(PATH_PAIRS)
        rate_up += u < UP_PROBABILITY
        hazard_up += (u < 0.25 * (1 + rho)) | ((u >= UP_PROBABILITY) & (u < UP_PROBABILITY + 0.25 * (1 - rho)))
    return records, growth * (1 + coupons[-1]) + cash


def apply_policy(
    result: BondResult,
    sample: tuple[dict[int, tuple[np.ndarray, np.ndarray, np.ndarray, np.ndarray]], np.ndarray],
    coefficients: dict[int, np.ndarray] | None = None,
) -> tuple[dict[int, np.ndarray], np.ndarray]:
    """Value a quadratic call rule on a sample, fitting it by least squares when none is given.

    Args:
        result: lattice run supplying coupons and call prices.
        sample: records and terminal values from ``generate``.
        coefficients: rule per call step; fitted on this sample, last call date first, if omitted.

    Returns:
        The rule used per call step and the antithetic-pair values in USD per 100 face.
    """
    records, v = sample
    coupons, calls = result.coupons, result.calls
    fit = {}
    for i in reversed(calls):
        growth, cash, rate, hazard = records[i]
        basis = np.array([np.ones_like(rate), rate, rate * rate, hazard, hazard * hazard, rate * hazard]).T
        y = v - coupons[i]
        coefficient = np.linalg.lstsq(basis, y, rcond=LSTSQ_RCOND)[0] if coefficients is None else coefficients[i]
        fit[i] = coefficient
        v = growth * (coupons[i] + np.where(basis @ coefficient > calls[i], calls[i], y)) + cash
    return fit, (v[:PATH_PAIRS] + v[PATH_PAIRS:]) * 0.5 * PERCENT


def path_check(
    rate_vol: float = RATE_VOL, hazard_vol: float = HAZARD_VOL, rho: float = CORRELATION, repeat: int = TRAINING_REPEATS
) -> None:
    """Print the band 7.0 lattice line, its policy on sampled paths, and the effect of refitting on paths."""
    result = grid_bond_value(rate_vol, hazard_vol, rho)
    print_bond(result, GRID_BOND.unit)
    rng = np.random.default_rng(PATH_SEED)
    validation = generate(result, rho, rng, train=False)
    reference = apply_policy(result, validation, result.policy)[1]
    print(
        f"path check, lattice-fitted policy on {PATH_PAIRS} antithetic pairs: "
        f"mean (USD per 100 face) = {float(reference.mean())!r}, "
        f"standard error of that mean (USD per 100 face) = {float(reference.std() / math.sqrt(PATH_PAIRS))!r}",
        flush=True,
    )
    differences = []
    for j in range(repeat):
        fit, _ = apply_policy(result, generate(result, rho, rng, train=True))
        test = apply_policy(result, validation, fit)[1]
        difference = test - reference
        differences.append(difference.mean())
        print(
            f"path check, training sample {j}: refitted minus lattice-fitted policy, "
            f"mean (USD per 100 face) = {float(difference.mean())!r}, "
            f"standard error of that mean (USD per 100 face) = {float(difference.std() / math.sqrt(PATH_PAIRS))!r}",
            flush=True,
        )
    print(
        f"path check, the {repeat} training means: mean (USD per 100 face) = {float(np.mean(differences))!r}, "
        f"population standard deviation (USD per 100 face) = {float(np.std(differences))!r}, "
        f"largest absolute value (USD per 100 face) = {float(np.max(np.abs(differences)))!r}",
        flush=True,
    )


def main() -> None:
    """Print the pinned band 8.5 line, then the band 7.0 line with its path check."""
    print_bond(grid_bond_value(band_width=WIDE_BAND), GRID_BOND.unit)
    path_check()


if __name__ == "__main__":
    main()
