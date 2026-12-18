"""Recovery sensitivity of a zero-coupon risky bond from a one-year CDS par quote.

Run from the repository root with
``uv run --no-sync python -m scripts.golden.reference.recovery``.
The script reads no file, imports nothing from the engine and writes nothing.

Reproduces (all in finstack-quant/portfolio/tests/portfolio/aggregation_metrics.rs):

- :374  ``bond_value`` at 41% recovery, as rounded to six decimals in the comment
- :375  ``bond_value`` at 39% recovery, as rounded to six decimals in the comment
- :376  ``recovery01 long`` and ``recovery01 short``
- :383  ``recovery01 total`` (the test adds 2.152877163258381 to the total and expects zero)

No pin was found in the portfolio tests or benches for the three hazard rates or for
the bond value at 40% recovery.

Conventions, all written into this file rather than read from the instruments:

- Valuation date 2025-01-02, zero interest rates, a constant hazard rate per day.
- CDS: one-year contract on the CDS2015 schedule with accrual from 2024-12-20 and
  period ends 2025-03-20, 2025-06-20, 2025-09-22 and 2025-12-21 (the last includes the
  extra day), ACT/360. Survival for a period's coupon is taken at the day before its
  end. The premium accrued on default is integrated with 24-point Gauss-Legendre
  quadrature over each period; the integrand's ``+ 1.5`` day offset and the starting
  value ``-14`` (the accrued premium rebated at trade, in days) are the worksheet's.
- The hazard rate solves ``0.025 * annuity = (1 - recovery) * (1 - exp(-352 * hazard))``:
  a hard-coded 250 bp running spread and 352 days of protection. It is the last
  midpoint of 54 bisections on [0, 0.001] per day; the iteration count and bracket are
  hard-coded. The printed hazard rate is the daily rate times 360.
- Bond: USD 1,000,000 paying at 181 days, worth ``recovery + (1 - recovery) * survival``.
  The 181-day horizon and the notional are hard-coded.
- ``recovery01`` is half the difference of the bond values at 41% and 39% recovery,
  so it is per percentage point. The long, short and total rows are that value times
  2, -3 and -1, the position sizes the test builds.

Produced with Python 3.14.8 and NumPy 2.5.1 (NumPy supplies the quadrature nodes only).
"""

from datetime import date, timedelta
from math import exp

from numpy.polynomial.legendre import leggauss

VALUATION_DATE = date(2025, 1, 2)
ONE_DAY = timedelta(days=1)
ACCRUAL_START = date(2024, 12, 20)
PERIOD_ENDS = [date(2025, 3, 20), date(2025, 6, 20), date(2025, 9, 22), date(2025, 12, 21)]
NODES, WEIGHTS = leggauss(24)
BISECTIONS = 54
RECOVERIES = [0.4, 0.41, 0.39]


def annuity(hazard: float) -> float:
    """Risky premium annuity in years (ACT/360) for a daily ``hazard``, with accrual on default."""
    left = VALUATION_DATE
    start = ACCRUAL_START
    total = -14
    for end in PERIOD_ENDS:
        upper = (end - ONE_DAY - VALUATION_DATE).days
        lower = (left - VALUATION_DATE).days
        total += (end - start).days * exp(-hazard * upper)
        for node, weight in zip(NODES, WEIGHTS, strict=True):
            day = (lower + upper + (upper - lower) * node) / 2
            total += (
                weight
                * (upper - lower)
                * 0.5
                * (day + (VALUATION_DATE - start).days + 1.5)
                * hazard
                * exp(-day * hazard)
            )
        start = end
        left = end - ONE_DAY
    return total / 360


def solve(recovery: float) -> tuple[float, float]:
    """Return the bisected daily hazard rate and the USD value of the 181-day bond for ``recovery``."""
    low = 0
    high = 0.001
    hazard = low
    for _ in range(BISECTIONS):
        hazard = (low + high) / 2
        if 0.025 * annuity(hazard) > (1 - recovery) * (1 - exp(-352 * hazard)):
            low = hazard
        else:
            high = hazard
    value = 1e6 * (recovery + (1 - recovery) * exp(-181 * hazard))
    return hazard, value


def main() -> None:
    """Print the hazard rate and bond value at each recovery, then the recovery sensitivities."""
    values = []
    for recovery in RECOVERIES:
        hazard, value = solve(recovery)
        print(f"recovery={recovery} hazard_rate (per year, daily rate times 360) = {hazard * 360!r}")
        print(f"recovery={recovery} bond_value (USD) = {value!r}")
        values.append(value)
    sensitivity = (values[1] - values[2]) / 2
    print(f"recovery01 (USD per percentage point of recovery, one bond) = {sensitivity!r}")
    print(f"recovery01 long (two bonds) = {2 * sensitivity!r}")
    print(f"recovery01 short (minus three bonds) = {-3 * sensitivity!r}")
    print(f"recovery01 total = {-sensitivity!r}")


if __name__ == "__main__":
    main()
