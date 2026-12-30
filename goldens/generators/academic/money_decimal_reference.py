"""Cited-formula reference for Money and Decimal precision, rounding and conversion.

Run with ``uv run --no-sync python goldens/generators/academic/money_decimal_reference.py``
to print the reference values; add ``--write`` to refresh
``finstack-quant/core/tests/golden/data/money_decimal.json``.

Record CORE-CONVENTIONS-012 fixes the rules. A Decimal is a 96-bit coefficient
``|c| <= 2^96 - 1`` scaled by ``10^-s`` with ``0 <= s <= 28``. Every expected
value here is exact rational arithmetic (``fractions.Fraction``) and
``decimal`` quantization at 80 significant digits, applied to the record's
rules, so it is independent of the ``rust_decimal`` dependency. Rounding to
nearest with ties to even and correctly rounded binary64 conversion follow
IEEE Std 754-2019, *IEEE Standard for Floating-Point Arithmetic* (2019),
sections 4.3 and 5.12; minor units follow ISO 4217:2015, *Codes for the
representation of currencies* (2015):

- Exact admission (#2, #4): a value is admitted only if it equals ``c * 10^-s``
  inside that domain; otherwise it is an error. A binary64 value is admitted by
  its shortest round-trip text (Python ``repr``), the same text Rust prints.
- Model values (#4, owner decision B2b): the shortest text rounded half-even to
  28 places; an out-of-range magnitude is an error.
- Sums and differences (#6, owner decision D7): exact when representable,
  otherwise rounded once, half-even, at the greatest scale at or above the
  currency's minor units whose coefficient fits; an error if none does.
- Decimal scalar products and quotients (#7): exact when representable,
  otherwise rounded once, half-even, at the greatest scale ``<= 28`` whose
  coefficient fits. An exact result beyond ``2^96 - 1`` is an overflow error
  and a nonzero result that rounds to zero is an underflow error.
- Ratios and the ``amount()`` view (#5): the correctly rounded binary64 value
  (``float`` of an exact ``Fraction`` or ``Decimal`` rounds once, ties to even).
  A Money ratio divides the two correctly rounded views, so it is compared with
  the exact ratio within ``1.5 * f64::EPSILON`` relative.
- Financial rounding (#8): ``Decimal.quantize`` with ``ROUND_HALF_EVEN``
  (Bankers), ``ROUND_HALF_UP`` (MidpointAwayFromZero: ties away from zero),
  ``ROUND_DOWN`` (TowardZero), ``ROUND_FLOOR`` and ``ROUND_CEILING``.
- Conversion (#11): the amount times a strictly positive Decimal rate under the
  product rule, with exactly ``1`` required for the same currency.

- Equality (#1): Money compares exact values, so spellings that differ only in
  trailing zeros or the sign of zero are equal and hash alike.

Decimal results are written as normalized fixed-point text and binary64
results as their shortest round-trip text. Error rows name the error kind:
``malformed`` (text outside the grammar) and ``validation`` (``Error::Validation``), ``overflow``
(``InputError::ConversionOverflow``), ``underflow`` (``InputError::DecimalUnderflow``),
``fx_rate`` (``InputError::InvalidFxRate``) and ``currency_mismatch``.
"""

import argparse
from decimal import (
    ROUND_CEILING,
    ROUND_DOWN,
    ROUND_FLOOR,
    ROUND_HALF_EVEN,
    ROUND_HALF_UP,
    Context,
    Decimal,
    InvalidOperation,
)
from fractions import Fraction
import json
from pathlib import Path
import random

ROOT = Path(__file__).resolve().parents[3]
FIXTURE = ROOT / "finstack-quant/core/tests/golden/data/money_decimal.json"

MAX_COEFFICIENT = 2**96 - 1
MAX_SCALE = 28
MAX = Decimal(MAX_COEFFICIENT)
CTX = Context(prec=80)
MODES = {
    "bankers": ROUND_HALF_EVEN,
    "midpoint_away_from_zero": ROUND_HALF_UP,
    "toward_zero": ROUND_DOWN,
    "floor": ROUND_FLOOR,
    "ceil": ROUND_CEILING,
}
MINOR_UNITS = {"USD": 2, "EUR": 2, "JPY": 0, "BHD": 3}


def text(value: Fraction) -> str:
    """Normalized fixed-point text of a value with a terminating decimal expansion."""
    if value == 0:
        return "0"
    scale = 0
    while (value * 10**scale).denominator != 1:
        scale += 1
    coefficient = int(value * 10**scale)
    return format(Decimal(coefficient).scaleb(-scale, CTX).normalize(CTX), "f")


def exact_scale(value: Fraction) -> int | None:
    """Least decimal scale of an exact value, or ``None`` if it does not terminate."""
    for scale in range(MAX_SCALE + 60):
        if (value * 10**scale).denominator == 1:
            return scale
    return None


def representable(value: Fraction) -> bool:
    """Whether ``value`` is a Decimal: a 96-bit coefficient at scale ``0..=28``."""
    scale = exact_scale(value)
    return scale is not None and scale <= MAX_SCALE and abs(value * 10**scale) <= MAX_COEFFICIENT


def round_half_even(value: Fraction, scale: int) -> Fraction:
    """``value`` rounded half-even to ``scale`` decimal places."""
    scaled = value * 10**scale
    floor = scaled.numerator // scaled.denominator
    remainder = scaled - floor
    if remainder > Fraction(1, 2) or (remainder == Fraction(1, 2) and floor % 2 == 1):
        floor += 1
    return Fraction(floor, 10**scale)


def admit(value: Fraction, error: str) -> dict[str, str]:
    """Exact admission: the value, or the named error."""
    return {"expected": text(value)} if representable(value) else {"error": error}


def bounded(value: Fraction, min_scale: int, low: str) -> dict[str, str]:
    """Exact when representable, else rounded half-even at the greatest fitting scale ``>= min_scale``."""
    if representable(value):
        return {"expected": text(value)}
    if abs(value) > MAX_COEFFICIENT:
        return {"error": "overflow"}
    for scale in range(MAX_SCALE, min_scale - 1, -1):
        rounded = round_half_even(value, scale)
        if abs(rounded * 10**scale) <= MAX_COEFFICIENT:
            if rounded == 0 and value != 0:
                return {"error": "underflow"}
            return {"expected": text(rounded)}
    return {"error": low}


PARSE_TEXT = [
    "1.2345e3",
    "2000e-31",
    "100000000000000000000000000000e-1",
    "9007199254740993",
    "0.001",
    "-0",
    "0e999999",
    "  42.50  ",
    "79228162514264337593543950335",
    "-79228162514264337593543950335",
    "0.0000000000000000000000000001",
    "2.5e-28",
    "1e-29",
    "79228162514264337593543950336",
    "1e29",
]
MALFORMED_TEXT = ["1_000", "1 000", "1,000", "NaN", "inf", "0x10", "", "1e", ".", "1e99999999999999999999"]


def parse_cases() -> list[dict[str, str]]:
    """Exact text admission (#2)."""
    cases = [{"input": item} | admit(Fraction(Decimal(item.strip())), "validation") for item in PARSE_TEXT]
    return cases + [{"input": item, "error": "malformed"} for item in MALFORMED_TEXT]


# Binary64 inputs, written as text that Rust parses to the intended double.
FLOAT_INPUTS = [
    "0.1",
    "0.30000000000000004",
    "9007199254740993",
    "1e28",
    "-0.0",
    "1.5e-28",
    "1e-29",
    "1e29",
    "123456789.123456789",
    "5e-324",
]


def shortest(item: str) -> Fraction:
    """The exact value of the double's shortest round-trip text."""
    return Fraction(Decimal(repr(float(item))))


def f64_cases() -> list[dict[str, str]]:
    """Strict binary64 admission (#4) and the model-value adapter."""
    strict = [{"input": item} | admit(shortest(item), "overflow") for item in FLOAT_INPUTS]
    model = []
    for item in FLOAT_INPUTS:
        value = round_half_even(shortest(item), MAX_SCALE)
        model.append(
            {"input": item} | ({"expected": text(value)} if abs(value) <= MAX_COEFFICIENT else {"error": "overflow"})
        )
    return strict, model


AMOUNT_VIEWS = [
    "0.1",
    "0.3",
    "1234.56",
    "0.3333333333333333333333333333",
    "0.0000000000000000000000000001",
    "79228162514264337593543950335",
    "-7922816251426433759354395033.5",
    "9007199254740993",
]


def amount_view_cases() -> list[dict[str, str]]:
    """The correctly rounded ``amount()`` view (#5), on fixed and seeded random Decimals."""
    generator = random.Random(12)
    values = list(AMOUNT_VIEWS)
    for _ in range(400):
        coefficient = generator.randrange(-MAX_COEFFICIENT, MAX_COEFFICIENT + 1)
        values.append(text(Fraction(coefficient, 10 ** generator.randrange(MAX_SCALE + 1))))
    return [{"input": item, "expected": repr(float(Decimal(item)))} for item in values]


# (currency, left, right): checked_add and checked_sub.
ADDITIONS = [
    ("USD", "0.1", "0.2"),
    ("USD", "10000000000000000000000000000", "0.01"),
    ("USD", "5000000.0000000000000000000001", "5000000.0000000000000000000002"),
    ("USD", "79228162514264337593543950335", "1"),
    ("USD", "1.005", "-1.005"),
    ("JPY", "10000000000000000000000000000", "0.4"),
    ("JPY", "10000000000000000000000000000", "0.5"),
    ("BHD", "1000000000000000000000000.001", "0.0004"),
]
# (currency, terms): checked_sum over the first term and the rest.
SUMS = [
    ("USD", ["79228162514264337593543950335", "79228162514264337593543950335", "-79228162514264337593543950335"]),
    ("USD", ["0.1", "0.2", "0.3", "-0.6"]),
    ("USD", ["10000000000000000000000000000", "0.01", "-0.01"]),
    ("USD", ["5000000.0000000000000000000001", "5000000.0000000000000000000002", "0.0000000000000000000000000001"]),
    ("EUR", ["79228162514264337593543950335", "1", "1"]),
]


def addition_cases() -> list[dict[str, str]]:
    """Same-currency sums and differences under owner decision D7."""
    cases = []
    for currency, left, right in ADDITIONS:
        minor = MINOR_UNITS[currency]
        total = Fraction(Decimal(left)) + Fraction(Decimal(right))
        difference = Fraction(Decimal(left)) - Fraction(Decimal(right))
        cases.append(
            {"op": "add", "currency": currency, "left": left, "right": right} | bounded(total, minor, "overflow")
        )
        cases.append(
            {"op": "sub", "currency": currency, "left": left, "right": right} | bounded(difference, minor, "overflow")
        )
    for currency, terms in SUMS:
        total = sum((Fraction(Decimal(term)) for term in terms), Fraction(0))
        cases.append(
            {"op": "sum", "currency": currency, "terms": terms} | bounded(total, MINOR_UNITS[currency], "overflow")
        )
    return cases


# (op, amount, scalar): Money times or divided by a Decimal scalar.
SCALARS = [
    ("mul", "1.2345", "0.8"),
    ("mul", "0.0000000000000000000000000001", "0.1"),
    ("mul", "0.0000000000000000000000000003", "0.5"),
    ("mul", "79228162514264337593543950335", "2"),
    ("mul", "79228162514264337593543950335", "1.5"),
    ("mul", "79228162514264337593543950335", "-1"),
    ("mul", "123.45", "0"),
    ("mul", "1.1111111111111111111111111111", "1.1111111111111111111111111111"),
    ("div", "1", "3"),
    ("div", "2", "3"),
    ("div", "-2", "3"),
    ("div", "0.0000000000000000000000000001", "3"),
    ("div", "0.0000000000000000000000000001", "2"),
    ("div", "0.0000000000000000000000000003", "2"),
    ("div", "79228162514264337593543950335", "0.5"),
    ("div", "100", "0.0000000000000000000000000001"),
    ("div", "1", "0"),
]


def scalar_cases() -> list[dict[str, str]]:
    """Bounded Decimal scalar transforms (#7)."""
    cases = []
    for op, amount, scalar in SCALARS:
        left, right = Fraction(Decimal(amount)), Fraction(Decimal(scalar))
        row = {"op": op, "amount": amount, "scalar": scalar}
        if op == "div" and right == 0:
            cases.append(row | {"error": "validation"})
            continue
        exact = left * right if op == "mul" else left / right
        cases.append(row | bounded(exact, 0, "overflow"))
    return cases


RATIOS = [
    ("3", "4"),
    ("1", "3"),
    ("10000000000000000000000000000", "0.0000000000000000000000000001"),
    ("0.0000000000000000000000000001", "79228162514264337593543950335"),
    ("-2.5", "0.1"),
    ("0", "7"),
]


def ratio_cases() -> list[dict[str, str]]:
    """Dimensionless same-currency ratios (#5)."""
    cases = [
        {"left": left, "right": right, "expected": repr(float(Fraction(Decimal(left)) / Fraction(Decimal(right))))}
        for left, right in RATIOS
    ]
    cases.append({"left": "1", "right": "0", "error": "validation"})
    cases.append({"left": "0", "right": "0", "error": "validation"})
    return cases


# (amount, scale) rounded under every mode.
ROUNDINGS = [
    ("2.5", 0),
    ("-2.5", 0),
    ("1.1", 0),
    ("-1.1", 0),
    ("2.345", 2),
    ("-2.345", 2),
    ("2.3450000000000000000000000001", 2),
    ("0.0000000000000000000000000001", 2),
    ("1234.5", 0),
    ("79228162514264337593543950335", 28),
]
# (currency, amount): Money::round to the currency's minor units.
MINOR_ROUNDINGS = [("USD", "2.345"), ("JPY", "1234.5"), ("BHD", "1.2345"), ("BHD", "-1.2355")]


def rounding_cases() -> list[dict[str, str]]:
    """Explicit financial rounding (#8)."""
    cases = []
    for amount, scale in ROUNDINGS:
        if not representable(Fraction(Decimal(amount))):
            continue
        for mode, rounding in MODES.items():
            rounded = Decimal(amount).quantize(Decimal(1).scaleb(-scale), rounding=rounding, context=CTX)
            cases.append({"amount": amount, "scale": scale, "mode": mode, "expected": text(Fraction(rounded))})
    for currency, amount in MINOR_ROUNDINGS:
        quantum = Decimal(1).scaleb(-MINOR_UNITS[currency])
        for mode, rounding in MODES.items():
            rounded = Decimal(amount).quantize(quantum, rounding=rounding, context=CTX)
            cases.append({"currency": currency, "amount": amount, "mode": mode, "expected": text(Fraction(rounded))})
    for scale in (29, 4294967295):
        cases.append({"amount": "2.5", "scale": scale, "mode": "bankers", "error": "validation"})
    return cases


# (source, amount, target, rate) with a Decimal rate.
CONVERSIONS = [
    ("USD", "1.2345", "EUR", "0.8"),
    ("EUR", "100.00", "USD", "1.0825"),
    ("USD", "123.456", "USD", "1"),
    ("USD", "123.456", "USD", "1.00"),
    ("USD", "123.456", "USD", "1.01"),
    ("USD", "0", "USD", "1.01"),
    ("USD", "1", "EUR", "0"),
    ("USD", "0", "EUR", "0"),
    ("USD", "1", "EUR", "-0.8"),
    ("USD", "79228162514264337593543950335", "JPY", "150"),
    ("USD", "0.0000000000000000000000000001", "EUR", "0.1"),
]


def conversion_cases() -> list[dict[str, str]]:
    """Resolved-rate conversion (#11)."""
    cases = []
    for source, amount, target, rate in CONVERSIONS:
        row = {"source": source, "amount": amount, "target": target, "rate": rate}
        value = Fraction(Decimal(rate))
        if value <= 0:
            cases.append(row | {"error": "fx_rate"})
        elif source == target:
            cases.append(
                row | ({"expected": text(Fraction(Decimal(amount)))} if value == 1 else {"error": "validation"})
            )
        else:
            cases.append(row | bounded(Fraction(Decimal(amount)) * value, 0, "overflow"))
    return cases


# (currency, left, right): Money equality compares exact values, not spellings.
EQUALITIES = [
    ("USD", "1.10", "1.1"),
    ("USD", "-0", "0"),
    ("USD", "1", "1.0000000000000000000000000000"),
    ("USD", "0.1", "0.10000000000000001"),
    ("JPY", "100", "100.0000000000000000000000001"),
]


def equality_cases() -> list[dict[str, object]]:
    """Value equality across trailing-zero scales and zero signs."""
    return [
        {
            "currency": currency,
            "left": left,
            "right": right,
            "equal": Fraction(Decimal(left)) == Fraction(Decimal(right)),
        }
        for currency, left, right in EQUALITIES
    ]


def reference() -> dict[str, object]:
    """Every reference section."""
    strict, model = f64_cases()
    return {
        "source": (
            "CORE-CONVENTIONS-012 rules evaluated with Python fractions.Fraction and decimal "
            "(80 digits); goldens/generators/academic/money_decimal_reference.py"
        ),
        "parse_decimal": parse_cases(),
        "f64_to_decimal": strict,
        "f64_to_decimal_model_value": model,
        "amount_view": amount_view_cases(),
        "additions": addition_cases(),
        "scalars": scalar_cases(),
        "ratios": ratio_cases(),
        "rounding": rounding_cases(),
        "conversions": conversion_cases(),
        "equality": equality_cases(),
    }


def main() -> None:
    """Print the reference, or rewrite the fixture with ``--write``."""
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--write", action="store_true", help="rewrite the fixture")
    args = parser.parse_args()
    try:
        payload = json.dumps(reference(), indent=2) + "\n"
    except InvalidOperation as error:  # pragma: no cover - a malformed table entry
        raise SystemExit(f"invalid reference input: {error}") from error
    if args.write:
        FIXTURE.write_text(payload, encoding="utf-8")
    else:
        print(payload, end="")


if __name__ == "__main__":
    main()
