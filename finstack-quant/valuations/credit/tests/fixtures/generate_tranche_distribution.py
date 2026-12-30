"""Regenerate ``tranche_distribution.json``, the finite-pool data of the tranche unit tests.

Run from the repository root::

    uv run --no-sync python finstack-quant/valuations/credit/tests/fixtures/generate_tranche_distribution.py

The tests check private calculations, so this is unit-test data and not a golden. The
script uses the standard library only and imports nothing from this repository.
"""

from __future__ import annotations

from collections.abc import Callable
from itertools import combinations, product
import json
import math
from pathlib import Path
from statistics import NormalDist
from typing import Any

OUT = Path(__file__).resolve().parent / "tranche_distribution.json"
NORMAL = NormalDist()
RECOVERY = 0.4
SOURCE = (
    "generate_tranche_distribution.py, CPython binary64 with statistics.NormalDist and math.fsum. Probabilities and "
    "losses are fractions of original pool face, except tail input caps in percentage points."
)
NOTES = {
    "conditional": "Gaussian one-factor conditional default probabilities at the listed nodes after exponential correlation wing smoothing (1%, 99%, width 0.5%). Marginals 0, 1, then 0.01 + 0.4 i/N for i >= 2. Enumerate all subsets by count. Tolerance 1e-12 covers binary64 CDF and summation error.",
    "cohorts": "Convolution of two independent binomial PMFs with 60 names at 3% and 65 names at 72%. Same 1e-12 absolute tolerance.",
    "caps": "Exposure, cap, expected payoff. Exhaust all 1,024 subsets with independent probabilities 0.01 + 0.08 i for i=0..9, contractual weight 0.10000000005. Include both adjacent binary64 values at the third-default kink. Absolute tolerance 1e-13.",
    "tails": "Correlation, cap (%), capped loss, absolute error limit of 1e-5 times cap in fractions. Each of 16 default states is integrated against the normal density on [-10,10] at 512, 1024 and 2048 Simpson intervals. Finest grid shown. All agree within 1e-14.",
    "paired": "Homogeneous binomial loss integrated against the normal density by Simpson's rule on [-10,10], agreeing at 2048 and 4096 intervals within 1e-14. Recovery is scaled in proportion to recovery versus LGD, and uncapped components come from marginal default probabilities. Allow 2e-10 for two quadrature budgets.",
}


def smoothed(rho: float) -> float:
    """Correlation held inside (1%, 99%) by an exponential wing of width 0.5%."""
    low, high, width = 0.01, 0.99, 0.005
    if rho < low + width:
        return low + width * math.exp((rho - low) / width - 1)
    if rho > high - width:
        return high - width * math.exp((high - rho) / width - 1)
    return rho


def conditional_probability(marginal: float, rho: float, z: float) -> float:
    """Gaussian one-factor default probability given the market factor."""
    if marginal in {0.0, 1.0}:
        return marginal
    return NORMAL.cdf((NORMAL.inv_cdf(marginal) - math.sqrt(rho) * z) / math.sqrt(1 - rho))


def subset_pmf(probabilities: list[float]) -> list[float]:
    """Default-count probabilities by enumerating every subset."""
    names = range(len(probabilities))
    return [
        math.fsum(
            math.prod(probabilities[i] if i in chosen else 1 - probabilities[i] for i in names)
            for chosen in map(set, combinations(names, count))
        )
        for count in range(len(probabilities) + 1)
    ]


def conditional() -> list[dict[str, Any]]:
    """Heterogeneous pools at sizes around the engine's transition and in the correlation wings."""
    rows = []
    for n, rho, z in (
        (10, 0.005, -2),
        (10, 0.015, 0),
        (10, 0.985, 1.5),
        (10, 0.995, -1),
        (16, 0.25, -2),
        (17, 0.25, 0),
        (18, 0.25, 1.5),
    ):
        marginals = [0.0, 1.0, *(0.01 + 0.4 * i / n for i in range(2, n))]
        probabilities = [conditional_probability(p, smoothed(rho), z) for p in marginals]
        rows.append({"n": n, "rho": rho, "z": z, "pmf": subset_pmf(probabilities)})
    return rows


def binomial(n: int, p: float, count: int) -> float:
    """Binomial probability mass."""
    return math.comb(n, count) * p**count * (1 - p) ** (n - count)


def cohorts() -> list[float]:
    """Default count of two independent homogeneous cohorts."""
    return [
        math.fsum(
            binomial(60, 0.03, first) * binomial(65, 0.72, total - first)
            for first in range(max(0, total - 65), min(60, total) + 1)
        )
        for total in range(126)
    ]


def caps() -> list[list[float]]:
    """Expected capped payoff at zero, at the third-default kink and its neighbors, and uncapped."""
    probabilities = [0.01 + 0.08 * i for i in range(10)]
    weight = 0.10000000005
    pmf = subset_pmf(probabilities)
    rows = [[0.0, 0.0, 0.0], [0.0, 2.0, 0.0]]
    for exposure, kink in ((0.4, 0.12000000006000003), (0.6, 0.18000000009000003), (1.0, 0.30000000015000006)):
        rows.extend(
            [exposure, cap, math.fsum(p * min(count * weight * exposure, cap) for count, p in enumerate(pmf))]
            for cap in (0.0, kink, math.nextafter(kink, 0), math.nextafter(kink, 1), 2.0)
        )
    return rows


def simpson(values: list[float], width: float) -> float:
    """Composite Simpson's rule."""
    last = len(values) - 1
    return math.fsum(value * (1 if i in {0, last} else 4 if i % 2 else 2) for i, value in enumerate(values)) * width / 3


def agreed(function: Callable[[float], float], grids: tuple[int, ...]) -> float:
    """Normal expectation of ``function`` on the finest grid, checked against the coarser ones."""
    results = []
    for intervals in grids:
        width = 20 / intervals
        nodes = [-10 + width * i for i in range(intervals + 1)]
        results.append(simpson([NORMAL.pdf(z) * function(z) for z in nodes], width))
    if max(results) - min(results) > 1e-14:
        raise ValueError(f"grids disagree: {results}")
    return results[-1]


def tails() -> list[list[float]]:
    """Capped loss of a four-name pool with unequal weights and recoveries."""
    marginals = [1 - survival for survival in (0.99, 0.96, 0.88, 0.75)]
    losses = [w * (1 - r) for w, r in zip((0.1, 0.2, 0.3, 0.4), (0.39863, 0.59731, 0.19619, 0.49579), strict=True)]
    states = list(product((0, 1), repeat=4))
    rows = []
    for rho in (0.05, 0.3, 0.8):
        for cap in (0.03, 0.080538, 0.15, 0.35, 0.58):

            def capped(z: float, rho: float = rho, cap: float = cap) -> float:
                p = [conditional_probability(marginal, rho, z) for marginal in marginals]
                return math.fsum(
                    math.prod(q if hit else 1 - q for q, hit in zip(p, state, strict=True))
                    * min(math.fsum(loss for loss, hit in zip(losses, state, strict=True) if hit), cap)
                    for state in states
                )

            rows.append([rho, cap * 100, agreed(capped, (512, 1024, 2048)), 1e-5 * cap])
    return rows


def paired() -> list[dict[str, Any]]:
    """Capped loss and recovery of a homogeneous pool."""
    rows = []
    ratio = RECOVERY / (1 - RECOVERY)
    for n, pd, rho, cap in (
        (125, 0.01, 0.3, 0.03),
        (125, 0.05, 0.7, 0.03),
        (125, 0.1, 0.95, 0.07),
        (125, 0.001, 0.3, 0.1),
        (10, 0.05, 0.3, 0.03),
        (125, 0.08, 0.95, 0.15),
        (125, 0.08, 0.95, 0.3),
    ):

        def capped(z: float, n: int = n, pd: float = pd, rho: float = rho, cap: float = cap) -> float:
            p = conditional_probability(pd, rho, z)
            unit = (1 - RECOVERY) / n
            return math.fsum(binomial(n, p, k) * min(unit * k, cap) for k in range(1, n + 1))

        loss = agreed(capped, (2048, 4096))
        rows.append({
            "n": n,
            "pd": pd,
            "correlation": rho,
            "recovery": RECOVERY,
            "lower_caps": [cap, 1 - cap],
            "upper_caps": [1 - cap * ratio, cap * ratio],
            "lower": [loss, RECOVERY * pd],
            "upper": [(1 - RECOVERY) * pd, loss * ratio],
        })
    return rows


def main() -> None:
    """Write the fixture."""
    fixture = {
        "source": SOURCE,
        "notes": NOTES,
        "conditional": conditional(),
        "cohorts": cohorts(),
        "caps": caps(),
        "tails": tails(),
        "paired": paired(),
    }
    OUT.write_text(json.dumps(fixture, indent=1) + "\n", encoding="utf-8")


if __name__ == "__main__":
    main()
