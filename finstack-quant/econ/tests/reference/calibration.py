"""Independent moving-block range test for the three-model example.

Run uv run --no-sync python finstack-quant/econ/tests/reference/calibration.py
"""

from collections.abc import Iterator
from fractions import Fraction
from itertools import combinations
from math import sqrt
from statistics import mean
import sys


def words(seed: int) -> Iterator[int]:
    """PCG XSL RR 128/64, stream zero. Produce the common index stream."""
    state = seed + 1
    for step in range(1 + 199 * 5):
        state = (state * 0x2360ED051FC65DA44385DF649FCCF645 + 1) % (1 << 128)
        high, low = divmod(state, 1 << 64)
        value = high ^ low
        r = high >> 58
        if step:
            yield ((value >> r) | (value << (64 - r))) % (1 << 64)


loss = [
    [0, 2, 1, 0, 1, 1, 2, 1, 1, 0],
    [1, 1, 2, 1, 2, 0, 1, 1, 1, 2],
    [5, 3, 6, 4, 7, 4, 6, 5, 4, 6],
]
rng = words(43)
samples = []
for _ in range(199):
    starts = [next(rng) % 9 for _ in range(5)]
    indices = [i for start in starts for i in (start, start + 1)]
    samples.append([sum(model[i] for i in indices) for model in loss])

for n in [3, 2]:
    tests = []
    for i, j in combinations(range(n), 2):
        delta = sum(loss[i]) - sum(loss[j])
        centered = [s[i] - s[j] - delta for s in samples]
        se = sqrt(mean(t * t for t in centered))
        tests.append([abs(t) / se for t in [delta, *centered]])
    observed, *draws = [max(row) for row in zip(*tests, strict=True)]
    p = (1 + sum(x >= observed for x in draws)) / 200
    sys.stdout.write(f"{observed} {p}\n")

# Use exact rational arithmetic on the source units. The scaled three-model
# fixture and its paired bootstrap share the same five block starts per draw.
for unit in [Fraction(1), Fraction(1, 100), Fraction(1, 10**10), Fraction(10**8)]:
    contrasts = [(46 + i) * unit - (45 + i) * unit for i in range(10)]
    if set(contrasts) != {unit}:
        raise ArithmeticError("Constant price gap failed")
    for power in (1, 2):
        for i in range(10):
            actual = (10 + 3 * i) * unit
            if abs(actual + unit - actual) ** power != abs(actual - unit - actual) ** power:
                raise ArithmeticError("Symmetric losses differ")
            resolved = unit / 10**10
            if abs(actual + unit + resolved - actual) ** power <= abs(actual - unit - actual) ** power:
                raise ArithmeticError("Resolved loss contrast was lost")

for scale in [Fraction(1), Fraction(1, 10**20)]:
    # Ratios of squared statistics permit exact comparison of resampling ties.
    active = [0, 1, 2]
    for worst, expected in [(2, Fraction(1, 200)), (None, Fraction(90, 200))]:
        maxima = [Fraction(0)] * 200
        eliminated = None
        for i, j in combinations(active, 2):
            delta = scale * (sum(loss[i]) - sum(loss[j]))
            errors = [scale * (s[i] - s[j]) - delta for s in samples]
            variance = mean(e * e for e in errors)
            ratios = [v * v / variance for v in [delta, *errors]]
            if ratios[0] > maxima[0]:
                eliminated = i if delta > 0 else j
            maxima = [max(a, b) for a, b in zip(ratios, maxima, strict=True)]
        tail = Fraction(sum(value >= maxima[0] for value in maxima), 200)
        if tail != expected:
            raise ArithmeticError("Studentized tail count differs")
        if tail <= Fraction(1, 20):
            if eliminated != worst:
                raise ArithmeticError("Wrong model eliminated")
            active.remove(eliminated)
        elif worst is not None:
            raise ArithmeticError("Expected rejection")
    if active != [0, 1]:
        raise ArithmeticError("Unexpected confidence set")
