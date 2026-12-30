"""Offline 60-digit Decimal references for ``core/tests/golden/data/flat_discount_factor.json``.

Run from the repository root with
``uv run --no-sync python -m goldens.generators.academic.flat_discount_reference``.
The script does not import the engine. Each factor is the continuously
compounded discount factor ``DF = exp(-r * t)`` (Hull, *Options, Futures, and
Other Derivatives*, 10th ed. (2018), section 4.2), evaluated with 60-digit
Python ``decimal.Decimal`` arithmetic at the exact product of the binary64
inputs and rounded once to the nearest IEEE
binary64 value, including subnormal results.

Cases whose exact factor lies outside the binary64 range record the rejection
required by record CORE-CONVENTIONS-016 #8 instead of a value: a factor above
``DBL_MAX`` overflows, and a factor below half the smallest positive subnormal
(``2**-1075``) rounds to zero.

References:
- Hull, J. C. (2018). *Options, Futures, and Other Derivatives* (10th ed.). Pearson.
- IEEE (2019). *IEEE Standard for Floating-Point Arithmetic* (IEEE 754-2019).
"""

from __future__ import annotations

import datetime as dt
from decimal import Decimal, localcontext
import json
from pathlib import Path
import sys

PRECISION = 60
OUT = Path("finstack-quant/core/tests/golden/data/flat_discount_factor.json")
MODULE = "goldens.generators.academic.flat_discount_reference"

# Each case lists id, continuous rate, horizon in years and a description.
CASES = [
    ("one_year_five_percent", "0.05", "1", "Ordinary one-year factor."),
    ("fractional_horizon", "0.035", "7.25", "Non-integer horizon."),
    ("negative_rate_accretes", "-0.01", "10", "Negative rate: factor above 1."),
    ("rate_below_minus_one", "-1.5", "2", "Continuous rate below -1 is admissible."),
    ("long_horizon", "0.0625", "100", "Century horizon."),
    ("tiny_exponent_rounds_to_one", "1e-17", "1", "Nonzero exponent whose factor rounds to 1."),
    ("near_overflow", "-709", "1", "exp(709): finite factor just below DBL_MAX."),
    ("positive_subnormal", "740", "1", "exp(-740): positive subnormal factor kept as is."),
    ("zero_rate_identity", "0", "5", "Zero rate gives exactly 1."),
    ("zero_horizon_identity", "0.05", "0", "Zero horizon gives exactly 1."),
    ("overflow_rejected", "-720", "1", "exp(720) exceeds DBL_MAX."),
    ("underflow_rejected", "800", "1", "exp(-800) rounds to zero."),
]

DBL_MAX = Decimal(sys.float_info.max)
HALF_MIN_SUBNORMAL = Decimal(2) ** -1075


def factor(rate: str, years: str) -> Decimal:
    """Continuously compounded discount factor at 60 digits.

    The exponent uses the exact values of the binary64 inputs. Every case's
    binary64 product ``-r * t`` is exact or has magnitude below 0.3, so the
    engine's one product rounding stays well inside the tolerance.
    """
    with localcontext() as ctx:
        ctx.prec = PRECISION
        return (-Decimal(float(rate)) * Decimal(float(years))).exp()


def case(case_id: str, rate: str, years: str, description: str) -> dict:
    """One fixture case: rounded factor with its tolerance, or the expected rejection."""
    exact = factor(rate, years)
    row: dict = {"id": case_id, "description": description, "rate": float(rate), "years": float(years)}
    if exact > DBL_MAX:
        row["expected_error"] = "overflowed"
        return row
    if exact <= HALF_MIN_SUBNORMAL:
        row["expected_error"] = "underflowed to zero"
        return row
    value = float(exact)
    row["exact_60_digits"] = str(exact)
    if value == 1.0 or rate == "0" or years == "0":
        tolerance = 0.0
    elif value < sys.float_info.min:
        # Subnormal: absolute tolerance of two units in the last place (2 * 2**-1074).
        tolerance = 2.0 * 2.0**-1074
    else:
        tolerance = 4.0 * sys.float_info.epsilon * value
    row["expected"] = {"factor": value, "tolerance": tolerance}
    return row


def main() -> None:
    """Write the reference fixture."""
    suite = {
        "meta": {
            "suite_id": "flat_discount_factor",
            "description": (
                "Continuously compounded flat discount factors exp(-r t) at 60-digit Decimal "
                "precision rounded once to binary64, with overflow/underflow rejections "
                "(record CORE-CONVENTIONS-016 #8). Tolerances are absolute: four binary64 "
                "epsilons relative to the factor for normal values, two subnormal units in "
                "the last place for subnormal values, and zero for exact identities."
            ),
            "reference_source": {
                "name": "Closed form exp(-r t)",
                "vendor": "Hull (2018), section 4.2; IEEE 754-2019 rounding",
            },
            "generated": {
                "at": dt.datetime.now(dt.UTC).replace(microsecond=0).isoformat().replace("+00:00", "Z"),
                "by": MODULE,
                "command": f"uv run --no-sync python -m {MODULE}",
            },
            "status": "certified",
            "schema_version": 1,
        },
        "cases": [case(*row) for row in CASES],
    }
    OUT.write_text(json.dumps(suite, indent=2) + "\n")


if __name__ == "__main__":
    main()
