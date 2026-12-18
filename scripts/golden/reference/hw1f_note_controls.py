"""Gaussian moment controls for the Hull-White one-factor TARN, snowball and callable range-accrual tests.

Run from the repository root with
``uv run --no-sync python -m scripts.golden.reference.hw1f_note_controls``.
The script reads no file, imports nothing from the engine and writes nothing.
Each line gives a present value in USD, the standard error of the mean over
10,000 independent antithetic estimator pairs, and six of those errors.

Reproduces, in finstack-quant/valuations/exotics/src/exotics/tarn/tests/pricer.rs:

- :141, :230, :316, :607  ``988093.993205214`` (``tarn`` index 0.5, volatility 0.001); the
  comments at :230 and :328 quote its standard error 0.013736
- :695  ``980621.0134476272`` (``tarn`` index 0.25, volatility 0.001), standard error 0.014634
- :260  ``945062.3821483519`` (``principal``), standard error 0.007053 quoted at :259
- :200, :279  ``986346.8122058553`` (``immediate``), standard error 0.0002783 quoted at :285
- :315  ``991481.3100165289`` (``knock``), standard error 0.002222 quoted at :328
- :296  ``0.9863468122058553``, the ``immediate`` value per unit of the USD 1,000,000 notional

in finstack-quant/valuations/exotics/src/exotics/snowball/tests/pricer.rs:

- :301, :366, :443  ``1045820.650350853`` (``snowball``, volatility 0.001), standard error 0.017477
- :341  ``978276.0812451085`` (``inverse`` index 0.5, volatility 0)
- :344  ``978276.0799626445`` (``inverse`` index 0.5, volatility 0.001), standard error 0.016944
- :542  ``983947.8133629858`` (``inverse`` index 0.25, volatility 0.001), standard error 0.018397
- :546  ``983947.5626165032``: this script prints 983947.5626165024 for ``inverse`` index 0.25
  at zero volatility, 8e-10 away; the literal is not reproduced to the last digits
- :552  ``0.9450623821483519``, the ``principal`` value per unit of the USD 1,000,000 notional

and in finstack-quant/valuations/exotics/src/exotics/callable_range_accrual/tests/pricer.rs:

- :325, :345, :405, :652  ``1057633.2688175982`` (``range accrual bullet``); the comment at
  :130 quotes its standard error 0.000000790
- :401  ``1019753.7667364194`` (``range accrual called``)
- :549, :550  ``1977549.733855208`` and ``1997352.3580762546`` (called with a 200% coupon at
  100 and at 102)
- :372  ``1017922.9856673282`` (``lockout`` at volatility 0.001); the comment at :366 quotes
  the standard error 74.2014
- :619  ``1_057_633.268_817_598_5`` (``lockout`` at volatility 0.00001)

Does not reproduce: other literals in those files, for example tarn :202 and
:414-436, snowball :216-223, :314 and :387. They are not printed here.

Model and conventions, all written into this file:

- Hull-White one-factor short rate with mean reversion 0.05 and volatility
  0.001 (or 0 for the deterministic line of each pair). Valuation 2025-01-01;
  cashflow dates are 181, 365 and 546 days later (2025-07-01, 2026-01-01,
  2026-07-01) on ACT/365F.
- Discount curve for the TARN and snowball notes: quarterly knots to four years
  with discount factor ``exp(-T (0.05 - 0.03 exp(-0.6 T)))``, interpolated
  monotone-convex (Hagan-West) on forwards. The interpolation raises
  ``ValueError`` outside the unconstrained branch (the worksheet asserted this).
- Each cashflow is a sum of terms ``c exp(a.Z - |a|^2/2)`` where ``a`` is the
  loading of the term on the Brownian increments, discretized with 12
  Gauss-Legendre nodes per coupon period (36 in all). The present value is the
  sum of the ``c``. The variance of one antithetic pair average is the double
  sum of ``c d (cosh(a.b) - 1)``, coded as ``2 sinh(a.b / 2)^2``.
- Notes are USD 1,000,000. ``tarn`` pays 6% minus the index, ``inverse`` 8%
  minus 1.5 times the index, ``snowball`` the previous coupon plus 5% minus the
  index from a 3% first coupon. The index is the simple rate of tenor 0.5 or
  0.25 years set at the period start. For the 0.5 TARN and the snowball the
  coupon is written against the worksheet's fixed strikes (a 3% continuously
  compounded rate, or 3%), as coded in ``note_terms``. ``principal``,
  ``immediate`` and ``knock`` are the knock-out limits: principal at the last
  date, principal at the first date, and a first coupon plus redemption with
  the 2.5% remaining target at the second date.
- Range-accrual lines: flat 2% continuously compounded curve, volatility
  0.00001, USD 1,000,000 times (price + coupon x 546/365 x accrued share)
  discounted to the last or the first date.
- ``lockout``: the callable range accrual with every coupon locked at the
  boundary, on the flat 2% curve. The probability that each of the three
  six-month rates is inside the range is a Gaussian tail under the payment
  measure; the pair variance needs the bivariate normal probability, computed
  by 48-node Gauss-Legendre integration of the density in the correlation.

Hard-coded numerical choices: the 12- and 48-node quadratures, the 10,000 pair
count (the divisor 100) and the six-standard-error multiple.

Produced with Python 3.14.8 and NumPy 2.5.1.
"""

from itertools import pairwise
import math
from statistics import NormalDist

import numpy as np

MEAN_REVERSION = 0.05
PAIRS = 10_000
GRID_TIMES = np.arange(17) / 4
GRID_DISCOUNTS = np.exp(-GRID_TIMES * (0.05 - 0.03 * np.exp(-GRID_TIMES * 0.6)))
GRID_SPACING = np.diff(GRID_TIMES)
GRID_FORWARDS = -np.diff(np.log(GRID_DISCOUNTS)) / GRID_SPACING
INTERIOR_NODES = (GRID_SPACING[1:] * GRID_FORWARDS[:-1] + GRID_SPACING[:-1] * GRID_FORWARDS[1:]) / (
    GRID_SPACING[1:] + GRID_SPACING[:-1]
)
FORWARD_NODES = np.r_[
    1.5 * GRID_FORWARDS[0] - 0.5 * INTERIOR_NODES[0],
    INTERIOR_NODES,
    1.5 * GRID_FORWARDS[-1] - 0.5 * INTERIOR_NODES[-1],
]
CASHFLOW_TIMES = np.array([0, 181, 365, 546]) / 365
LEGENDRE_NODES, LEGENDRE_WEIGHTS = np.polynomial.legendre.leggauss(12)
ROOT_WEIGHTS = np.sqrt(
    np.concatenate([LEGENDRE_WEIGHTS * (end - start) / 2 for start, end in pairwise(CASHFLOW_TIMES)])
)
NODE_TIMES = np.concatenate([
    (start + end) / 2 + LEGENDRE_NODES * (end - start) / 2 for start, end in pairwise(CASHFLOW_TIMES)
])
QUARTERLY_INDEX_ENDS = [90, 273, 455]
NORMAL_CDF = NormalDist().cdf
Term = tuple[float, np.ndarray]


def zero(time: float) -> float:
    """Discount factor at ``time`` years on the monotone-convex note curve."""
    interval = np.searchsorted(GRID_TIMES, time, "right") - 1
    fraction = (time - GRID_TIMES[interval]) / GRID_SPACING[interval]
    left = FORWARD_NODES[interval] - GRID_FORWARDS[interval]
    right = FORWARD_NODES[interval + 1] - GRID_FORWARDS[interval]
    if not (left * right < 0 and 0.499999999 <= abs(left / right) <= 2.000000001):
        raise ValueError(f"interval {interval} is outside the unconstrained monotone-convex branch")
    return GRID_DISCOUNTS[interval] * math.exp(
        -GRID_SPACING[interval]
        * (
            GRID_FORWARDS[interval] * fraction
            + left * fraction * (1 - fraction) ** 2
            - right * fraction * fraction * (1 - fraction)
        )
    )


def bond_loading(span: float | np.ndarray) -> float | np.ndarray:
    """Hull-White ``B(s) = (1 - exp(-k s)) / k`` at the mean reversion of this file."""
    return -np.expm1(-MEAN_REVERSION * span) / MEAN_REVERSION


def print_stats(label: str, terms: list[Term]) -> None:
    """Print the present value of ``terms`` and its standard error over 10,000 antithetic pairs."""
    present_value = sum(coefficient for coefficient, _ in terms)
    deviation = math.sqrt(
        sum(
            coefficient * other * 2 * math.sinh((loading @ other_loading) / 2) ** 2
            for coefficient, loading in terms
            for other, other_loading in terms
        )
    )
    print(
        f"{label}: PV (USD) = {float(present_value)!r}, "
        f"standard error (USD) = {float(deviation / 100)!r}, "
        f"six standard errors (USD) = {float(6 * deviation / 100)!r}"
    )


def note_terms(kind: str, tenor: float, sigma: float) -> list[Term]:
    """Lognormal terms (USD coefficient, Brownian loading) of one note's discounted cashflows.

    Args:
        kind: ``tarn``, ``inverse``, ``snowball``, ``principal``, ``immediate`` or ``knock``.
        tenor: Index tenor in years, 0.5 or 0.25.
        sigma: Hull-White volatility (absolute, per square-root year).

    Returns:
        The terms whose coefficients sum to the present value.
    """
    terms = []
    first = 0.0
    for period, (start, end) in enumerate(pairwise(CASHFLOW_TIMES)):
        amount = 1e6 * zero(end)
        load = -ROOT_WEIGHTS * sigma * bond_loading(np.maximum(end - NODE_TIMES, 0))
        if period == 2:
            terms.append((amount, load))
        if kind == "principal":
            continue
        if kind == "immediate":
            return [(amount, load)]
        if kind == "knock":
            if period == 0:
                first = (end - start) * 0.06 - math.expm1(0.03 * (end - start))
                terms.append((amount * first, load))
            elif period == 1:
                return [*terms, (amount * (1.025 - first), load)]
            continue
        amount *= end - start
        fixed = {"tarn": 0.06, "inverse": 0.08, "snowball": 0.03 + 0.05 * (period + 1)}[kind]
        gear = 1.5 if kind == "inverse" else 1
        terms.append((amount * fixed, load))
        for fixing in range(period + 1) if kind == "snowball" else [period]:
            reset = CASHFLOW_TIMES[fixing]
            index_end = CASHFLOW_TIMES[fixing + 1] if tenor == 0.5 else QUARTERLY_INDEX_ENDS[fixing] / 365
            strike = (zero(reset) / zero(index_end) - 1) / (index_end - reset)
            if tenor == 0.5 and kind == "tarn":
                strike = math.expm1(0.03 * (index_end - reset)) / (index_end - reset)
            if kind == "snowball":
                strike = 0.03
            ratio = zero(reset) / zero(reset + tenor)
            coefficient = amount * gear
            convexity = (
                sigma**2
                * (-math.expm1(-2 * MEAN_REVERSION * reset))
                / (2 * MEAN_REVERSION)
                * bond_loading(tenor)
                * (bond_loading(tenor) - bond_loading(end - reset))
            )
            terms.append((coefficient * (ratio / tenor - strike), load))
            terms.append((
                -coefficient * ratio / tenor * math.exp(convexity),
                load
                + sigma
                * ROOT_WEIGHTS
                * bond_loading(tenor)
                * np.where(reset > NODE_TIMES, np.exp(-MEAN_REVERSION * (reset - NODE_TIMES)), 0),
            ))
    return terms


def joint_probability(first: float, second: float, correlation: float) -> float:
    """Bivariate standard normal probability ``P(X <= first, Y <= second)`` at ``correlation``."""
    if correlation >= 1 - 1e-12:
        return NORMAL_CDF(min(first, second))
    if correlation <= -1 + 1e-12:
        return max(0, NORMAL_CDF(first) + NORMAL_CDF(second) - 1)
    nodes, weights = np.polynomial.legendre.leggauss(48)
    path = (nodes + 1) * correlation / 2
    return NORMAL_CDF(first) * NORMAL_CDF(second) + correlation / (4 * np.pi) * (
        weights
        @ (
            np.exp(-(first * first + second * second - 2 * path * first * second) / (2 - 2 * path * path))
            / np.sqrt(1 - path * path)
        )
    )


def print_lockout(sigma: float) -> None:
    """Print the all-locked callable range accrual value and pair standard error at volatility ``sigma``."""
    maturity = CASHFLOW_TIMES[-1]
    discount = math.exp(-0.02 * maturity)
    fixings = CASHFLOW_TIMES[1:]
    load = sigma * ROOT_WEIGHTS * bond_loading(maturity - NODE_TIMES)
    states = (
        sigma
        * ROOT_WEIGHTS
        * np.array([np.exp(-MEAN_REVERSION * (fixing - NODE_TIMES)) * (fixing > NODE_TIMES) for fixing in fixings])
    )
    deviations = np.sqrt(np.diag(states @ states.T))
    correlations = (states @ states.T) / np.outer(deviations, deviations)
    boundary = 0.02 * 0.5
    variances = deviations * deviations
    thresholds = (
        boundary
        - np.log1p(0.02 * 0.5)
        + bond_loading(0.5) * (0.5 * bond_loading(0.5) * variances + 0.5 * sigma * sigma * bond_loading(fixings) ** 2)
    ) / (bond_loading(0.5) * deviations)

    def limits(tilt: int) -> np.ndarray:
        """Standardized range boundaries after ``tilt`` applications of the discount loading."""
        return thresholds - tilt * (states @ load) / deviations

    in_range = sum(NORMAL_CDF(limit) for limit in limits(1))
    cash = 1e6
    coupon = cash * 0.06 * maturity / 3
    mean = discount * (cash + coupon * in_range)

    def joint_cost(tilt: int) -> float:
        """Expected product of the two antithetic discounted payoffs (``tilt`` 0) or the squared payoff (2)."""
        bounds = limits(tilt)
        sign = 1 if tilt == 2 else -1
        joint = sum(
            joint_probability(bounds[row], bounds[column], sign * correlations[row, column])
            for row in range(3)
            for column in range(3)
        )
        return (
            discount
            * discount
            * math.exp(sign * load @ load)
            * (cash**2 + 2 * cash * coupon * sum(NORMAL_CDF(bound) for bound in bounds) + coupon * coupon * joint)
        )

    pair_variance = 0.5 * (joint_cost(0) + joint_cost(2)) - mean**2
    print(
        f"lockout volatility {sigma}: range boundaries (standard deviations) = "
        f"{[float(limit) for limit in limits(1)]}, PV (USD) = {float(mean)!r}, "
        f"standard error (USD) = {math.sqrt(max(0, pair_variance) / PAIRS)!r}"
    )


def main() -> None:
    """Print the note controls, the range-accrual controls and the two lockout controls."""
    for kind in ("tarn", "inverse", "snowball", "principal", "immediate", "knock"):
        for tenor in [0.5, 0.25] if kind in ("tarn", "inverse") else [0.5]:
            print_stats(f"{kind} index {tenor} volatility 0", note_terms(kind, tenor, 0))
            print_stats(f"{kind} index {tenor} volatility 0.001", note_terms(kind, tenor, 0.001))
    for label, payment_time, price, coupon in [
        ("range accrual bullet, 6% coupon", CASHFLOW_TIMES[-1], 1, 0.06),
        ("range accrual called at 100 on the first date, 6% coupon", CASHFLOW_TIMES[1], 1, 0.06),
        ("range accrual called at 100 on the first date, 200% coupon", CASHFLOW_TIMES[1], 1, 2),
        ("range accrual called at 102 on the first date, 200% coupon", CASHFLOW_TIMES[1], 1.02, 2),
    ]:
        amount = (
            1e6
            * (price + coupon * CASHFLOW_TIMES[-1] * (1 if payment_time == CASHFLOW_TIMES[-1] else 1 / 3))
            * math.exp(-0.02 * payment_time)
        )
        print_stats(label, [(amount, -ROOT_WEIGHTS * 0.00001 * bond_loading(np.maximum(payment_time - NODE_TIMES, 0)))])
    print_lockout(0.001)
    print_lockout(0.00001)


if __name__ == "__main__":
    main()
