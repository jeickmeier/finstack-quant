"""Decimal normal-tail worksheet for the two-position risk-budget fixture.

Run from the repository root with
``uv run --no-sync python -m scripts.golden.reference.xref``.
The script reads no file, imports nothing from the engine and writes nothing. It
computes from the constants declared below only; it does not read the fixture.

Reproduces the ``reference`` block of
finstack-quant-py/tests/fixtures/risk_budget_from_decomposition.json:

- :4   the quantile quoted in ``assumptions`` (``normal_quantile`` to 19 digits)
- :7   ``portfolio_var`` (``value_at_risk scaled``, first entry)
- :8   ``portfolio_es`` (``expected_shortfall scaled``, first entry)
- :12  position A ``actual_component_var`` (second entry of ``value_at_risk scaled``)
- :20  position B ``actual_component_var`` (third entry)
- :13 and :21  ``target_component_var`` (sixth entry)
- :15, :23 and :27  ``excess`` of A, its negative for B, and ``total_overbudget`` (seventh entry)

No pin was found in that block for the fourth and fifth entries of ``value_at_risk
scaled`` (marginal VaR per unit weight) or for any entry of ``expected_shortfall scaled``
after the first. The fixture's ``decomposition`` and ``result`` blocks are recorded
engine output; several of their values differ from this script's in the last digit
and none is claimed here.

Conventions, all written into this file:

- Arithmetic is ``decimal`` at 60 significant digits; pi is a 65-digit literal.
- The normal CDF is ``0.5 + series / sqrt(2 * pi)`` with the Taylor series of the
  integrated density summed to 64 terms; the term count is hard-coded.
- The 95% quantile is the last midpoint of 180 bisections on [1, 2]; the iteration
  count and bracket are hard-coded.
- Portfolio: zero mean and variance 0.016, which is weights (0.6, 0.4) on a diagonal
  covariance (0.04, 0.01) worked out by hand. Value at risk is ``-quantile * sqrt(0.016)``
  and expected shortfall is ``-density(quantile) * sqrt(0.016) / 0.05``, both signed
  as losses in decimal return units.
- The scale factors 1, 0.9, 0.1, 1.5, 0.25, -0.5 and -0.4 are hard-coded: the total,
  the two Euler shares, the two shares per unit weight, minus the 50% target and
  minus the 40% excess of position A. They are not derived here from the weights.

Produced with Python 3.14.8 (standard library only).
"""

from decimal import Decimal, getcontext

getcontext().prec = 60

ROOT_TWO_PI = (2 * Decimal("3.1415926535897932384626433832795028841971693993751058209749445923")).sqrt()
SERIES_TERMS = 64
BISECTIONS = 180
SCALES = ["1", ".9", ".1", "1.5", ".25", "-.5", "-.4"]


def normal_cdf(z: Decimal) -> Decimal:
    """Standard normal CDF at ``z`` from the Taylor series of the integrated density."""
    term = z
    area = z
    for k in range(1, SERIES_TERMS):
        term *= -z * z / (2 * k)
        area += term / (2 * k + 1)
    return Decimal(".5") + area / ROOT_TWO_PI


def quantile_95() -> Decimal:
    """Last midpoint of 180 bisections of the normal CDF against 0.95 on [1, 2]."""
    low, high = Decimal(1), Decimal(2)
    middle = low
    for _ in range(BISECTIONS):
        middle = (low + high) / 2
        if normal_cdf(middle) < Decimal(".95"):
            low = middle
        else:
            high = middle
    return middle


def main() -> None:
    """Print the quantile, the portfolio VaR and ES, and each scaled by the allocation factors."""
    quantile = quantile_95()
    volatility = Decimal(".016").sqrt()
    value_at_risk = -quantile * volatility
    expected_shortfall = -(-quantile * quantile / 2).exp() * volatility / ROOT_TWO_PI / Decimal(".05")
    print(f"normal_quantile (95%, 60 digits) = {quantile}")
    print(f"value_at_risk (decimal return, 60 digits) = {value_at_risk}")
    print(f"expected_shortfall (decimal return, 60 digits) = {expected_shortfall}")
    for name, measure in [("value_at_risk", value_at_risk), ("expected_shortfall", expected_shortfall)]:
        scaled = [float(measure * scale) for scale in map(Decimal, SCALES)]
        print(f"{name} scaled (binary64; factors 1, 0.9, 0.1, 1.5, 0.25, -0.5, -0.4) = {scaled!r}")


if __name__ == "__main__":
    main()
