"""Cited-formula reference for FX quote units, pips and the scalar reciprocal.

Run with ``uv run --no-sync python goldens/generators/academic/fx_quote_units_reference.py``
to print the reference values; add ``--write`` to refresh
``finstack-quant/core/tests/golden/data/fx_quote_units.json``.

Record CORE-CONVENTIONS-011 #1-#4 fixes the formulas, following CME's FX quote
conventions (https://www.cmegroup.com/education/courses/introduction-to-fx/understanding-fx-quote-conventions)
and I. J. Clark, *Foreign Exchange Option Pricing: A Practitioner's Guide*,
Wiley (2011), ch. 1 (quotation conventions and forward points):
an outright rate is quote-currency units per one base unit, forward rate points
are ``pips * pip_size`` in the same quote units, and the inverse quote is
``1 / rate`` base units per quote unit. The values here are exact decimal
arithmetic (``decimal`` at 40 significant digits) on the decimal inputs, not
binary floating point, so they are independent of the production ``f64`` path.
The record's boundary rows supply the cases: EUR/USD ``+50`` pips at ``0.0001``
is ``0.005``, the USD/JPY ``150`` reciprocal is ``1/150``, and zero, negative,
non-finite and same-currency inputs are rejected. Non-finite inputs are written
as the strings ``"nan"``, ``"inf"`` and ``"-inf"``.
"""

import argparse
from decimal import Decimal, getcontext
import json
from pathlib import Path

getcontext().prec = 40

ROOT = Path(__file__).resolve().parents[3]
FIXTURE = ROOT / "finstack-quant/core/tests/golden/data/fx_quote_units.json"

# (base, quote, pip_size, pips) -> pips * pip_size.
RATE_POINTS = [
    ("EUR", "USD", "0.0001", "50"),
    ("EUR", "USD", "0.0001", "-12.25"),
    ("USD", "JPY", "0.01", "-125.5"),
    ("USD", "JPY", "0.01", "0"),
    ("GBP", "USD", "0.0001", "1000000"),
]
# Outright rates -> 1 / rate.
RECIPROCALS = ["150", "1.10", "0.0001", "7.8125", "1e-300"]
# (base, quote, pip_size) the convention constructor rejects, and the reason.
INVALID_CONVENTIONS = [
    ("USD", "USD", "0.0001", "same currency"),
    ("EUR", "USD", "0", "zero pip size"),
    ("EUR", "USD", "-0.0001", "negative pip size"),
    ("EUR", "USD", "nan", "non-finite pip size"),
    ("EUR", "USD", "inf", "non-finite pip size"),
]
# (pip_size, pips) whose rate points are rejected.
INVALID_RATE_POINTS = [
    ("0.0001", "nan", "non-finite pips"),
    ("0.0001", "-inf", "non-finite pips"),
    ("10", "1e308", "rate points overflow"),
]
# Rates the reciprocal rejects, and the error kind.
INVALID_RECIPROCALS = [
    ("0", "validation", "zero rate"),
    ("-1.10", "validation", "negative rate"),
    ("nan", "non_finite", "non-finite rate"),
    ("inf", "non_finite", "non-finite rate"),
    ("5e-324", "validation", "reciprocal overflows to infinity"),
]


def text(value: Decimal) -> str:
    """Normalized decimal text of an exact reference value."""
    if value == 0 or Decimal("1e-6") <= abs(value) < Decimal("1e15"):
        return format(value.normalize(), "f")
    return format(value.normalize(), "e")


def build() -> dict[str, object]:
    """The fixture document."""
    return {
        "source": (
            "Record CORE-CONVENTIONS-011 #1-#4 and CME 'Understanding FX quote conventions': rate points = "
            "pips * pip_size in quote units per base unit; inverse quote = 1 / rate. Exact decimal "
            "arithmetic at 40 significant digits by goldens/generators/academic/fx_quote_units_reference.py."
        ),
        "rate_points": [
            {
                "base": base,
                "quote": quote,
                "pip_size": pip_size,
                "pips": pips,
                "expected": text(Decimal(pips) * Decimal(pip_size)),
            }
            for base, quote, pip_size, pips in RATE_POINTS
        ],
        "reciprocals": [{"rate": rate, "expected": text(1 / Decimal(rate))} for rate in RECIPROCALS],
        "invalid_conventions": [
            {"base": base, "quote": quote, "pip_size": pip_size, "reason": reason}
            for base, quote, pip_size, reason in INVALID_CONVENTIONS
        ],
        "invalid_rate_points": [
            {"pip_size": pip_size, "pips": pips, "reason": reason} for pip_size, pips, reason in INVALID_RATE_POINTS
        ],
        "invalid_reciprocals": [
            {"rate": rate, "error": error, "reason": reason} for rate, error, reason in INVALID_RECIPROCALS
        ],
    }


def main() -> None:
    """Print the reference document, or write it with ``--write``."""
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--write", action="store_true", help="write the fixture")
    args = parser.parse_args()
    document = json.dumps(build(), indent=2) + "\n"
    if args.write:
        FIXTURE.write_text(document, encoding="utf-8")
    else:
        print(document, end="")


if __name__ == "__main__":
    main()
