"""Decimal discounted cash flows on a monotone-convex (Hagan-West) curve for the bond P&L attribution pins.

Run from the repository root with
``uv run --no-sync python -m scripts.golden.reference.attribution_reference``.
The script reads no file, writes no file and does not import the engine,
QuantLib or NumPy; every input is a constant below. Arithmetic is 50-digit
``Decimal``; the two per-tenor lists are printed after conversion to binary64.

Reproduces, in ``finstack-quant-py/tests/test_attribution_entry.py``:

- ``test_attribution_entry.py:74`` ``OPENING_PV`` 1020874.7083523158 = opening PV
- ``test_attribution_entry.py:75`` ``ROLLED_PV`` 1020987.1425826078 = rolled PV
- ``test_attribution_entry.py:76`` ``CLOSING_PV`` 1018605.8156054391 = closing PV
- ``test_attribution_entry.py:77`` ``TOTAL_PNL`` -2268.8927468767305 = closing minus opening PV
- ``test_attribution_entry.py:78`` ``CARRY`` 112.43423029198218 = rolled minus opening PV
- ``test_attribution_entry.py:79`` ``WATERFALL_RATES`` -2381.3269771687127 = closing minus rolled PV
- ``test_attribution_entry.py:373`` and ``:409`` ``mark_to_market_pnl`` -999889.8769381096 (tolerance 1e-8) = minus
  the one-day redemption PV, which rounds to binary64 999889.8769381095, 1.2e-10 from the literal
- ``test_attribution_entry.py:374`` and ``:410`` ``total_pnl`` 110.12306189045388 = redemption less its PV
- ``test_attribution_entry.py:634-644`` bucket ``sensitivity`` list = the eleven tenor sensitivities
- ``test_attribution_entry.py:648-658`` bucket ``market_move`` list = the eleven tenor moves
- ``test_attribution_entry.py:664`` factor ``explained_pnl`` -2510.4360366251175 = first-order P&L
- ``test_attribution_entry.py:665`` factor ``gamma_pnl`` 3.092958528836396 = second-order P&L
- ``test_attribution_entry.py:667`` ``rates_curves_pnl`` -2507.343078096281 (tolerance 1e-6) = first plus second
  order, 4.5e-13 from the literal after rounding to binary64

Every other literal listed equals the printed value rounded to binary64.

Tool versions the numbers were produced with: Python 3.14.8 standard library
only (``decimal``, ``datetime``), macOS arm64.

What is calculated, all on hard-coded inputs:

- Two discount curves with knots at 0, 0.5, 1, 2, 3, 5 and 10 years. Opening
  factors 1, 0.98, 0.96, 0.92, 0.88, 0.80, 0.65; closing factors 1, 0.978,
  0.958, 0.918, 0.878, 0.798, 0.648 (``OPENING_KNOTS`` and ``CLOSING_KNOTS``
  of the test). Minus the log of the discount factor is interpolated by the
  Hagan-West monotone-convex scheme: discrete forwards per interval,
  interval-length-weighted node forwards, end nodes ``(3 * g - f) / 2``, and
  one of four forward shapes per interval. Beyond 10 years the last node
  forward is extended flat. No positivity clamp is applied to node forwards.
- In the interval shape where both node deviations have the same sign, the
  piecewise-quadratic forward is integrated by two-point Gauss-Legendre on
  each side of the bend. The other three shapes use closed forms.
- Cash flows: eight semi-annual payments on the 15th of January and July from
  2025-07-15 to 2029-01-15, rolled forward over Saturdays and Sundays only (no
  holiday calendar), USD 25,000 each and USD 1,025,000 at the last. Times are
  ACT/365F from 2025-01-16.
- Opening PV discounts at ``t + 1/365`` on the opening curve (as of
  2025-01-15). Rolled PV divides that by the opening one-day factor. Closing
  PV discounts at ``t`` on the closing curve.
- Tenor moves, in basis points of continuously compounded zero rate, are
  closing minus rolled zero rates at 0.25, 0.5, 1, 2, 3, 5, 7, 10, 15, 20 and
  30 years.
- Tenor sensitivities are central differences of the rolled PV to a 1 bp
  zero-rate shock at one tenor, interpolated linearly between tenors, flat
  before the first tenor. A cash-flow time at or beyond the 30-year tenor is
  not handled; none occurs.
- First-order P&L is the sum of sensitivity times move. Second-order P&L is a
  half the central second difference of the rolled PV along the vector of
  moves, scaled so the largest move is 1 bp, divided by the square of that
  scale.
- The redemption lines discount USD 1,000,000 for one day (1/365) on the
  opening curve.

Hard-coded modelling choices, none read from the test or the instrument: the
payment dates and amounts, the 2025-01-16 time origin, the one-day roll of
1/365, the tenor grid, the 1 bp shock and the ``1 / max(move)`` scale of the
second difference.
"""

from datetime import date, timedelta
from decimal import Decimal, getcontext
from itertools import pairwise
from typing import NamedTuple

getcontext().prec = 50

KNOT_TIMES = ("0", ".5", 1, 2, 3, 5, 10)
OPENING_DISCOUNT_FACTORS = ("1", ".98", ".96", ".92", ".88", ".8", ".65")
CLOSING_DISCOUNT_FACTORS = ("1", ".978", ".958", ".918", ".878", ".798", ".648")
TENOR_YEARS = (".25", ".5", 1, 2, 3, 5, 7, 10, 15, 20, 30)
TIME_ORIGIN = date(2025, 1, 16)
COUPON = 25000
FINAL_PAYMENT = 1025000
PAYMENT_COUNT = 8
SATURDAY = 5


class Curve(NamedTuple):
    """Monotone-convex curve data: knot times, minus log factors, widths, discrete and node forwards."""

    times: list[Decimal]
    minus_log_factors: list[Decimal]
    widths: list[Decimal]
    discrete_forwards: list[Decimal]
    node_forwards: list[Decimal]


def build_curve(discount_factors: tuple[str, ...]) -> Curve:
    """Hagan-West node forwards for ``discount_factors`` at ``KNOT_TIMES``."""
    times = [Decimal(time) for time in KNOT_TIMES]
    minus_log_factors = [-Decimal(factor).ln() for factor in discount_factors]
    widths = [right - left for left, right in pairwise(times)]
    discrete = [
        (right - left) / width for (left, right), width in zip(pairwise(minus_log_factors), widths, strict=True)
    ]
    interior = [
        (left * right_width + right * left_width) / (left_width + right_width)
        for (left, right), (left_width, right_width) in zip(pairwise(discrete), pairwise(widths), strict=True)
    ]
    nodes = [(3 * discrete[0] - interior[0]) / 2, *interior, (3 * discrete[-1] - interior[-1]) / 2]
    return Curve(times, minus_log_factors, widths, discrete, nodes)


def gauss_piece(
    left: Decimal | int, right: Decimal, end_value: Decimal, width: Decimal, bend: Decimal, top: Decimal
) -> Decimal:
    """Two-point Gauss-Legendre integral over [``left``, ``right``] of a quadratic that equals ``top`` at ``bend``."""
    return (
        (right - left)
        / 2
        * sum(
            top
            + (end_value - top)
            * (((left + right) / 2 + sign * (right - left) / (2 * Decimal(3).sqrt()) - bend) / width) ** 2
            for sign in (-1, 1)
        )
    )


def minus_log_discount(curve: Curve, time: Decimal) -> Decimal:
    """Minus the log of the discount factor at ``time`` years."""
    times, levels, widths, discrete, nodes = curve
    if time >= times[-1]:
        return levels[-1] + (time - times[-1]) * nodes[-1]
    index = next(i for i in range(len(widths)) if times[i] <= time < times[i + 1])
    fraction = (time - times[index]) / widths[index]
    start = nodes[index] - discrete[index]
    end = nodes[index + 1] - discrete[index]
    if start * end > 0:
        bend = end / (start + end)
        top = -start * end / (start + end)
        deviation = gauss_piece(0, min(fraction, bend), start, bend, bend, top) + gauss_piece(
            bend, max(bend, fraction), end, 1 - bend, bend, top
        )
    elif abs(end) > 2 * abs(start):
        bend = (end + 2 * start) / (end - start)
        deviation = start * fraction + (end - start) * max(0, fraction - bend) ** 3 / (3 * (1 - bend) ** 2)
    elif abs(start) > 2 * abs(end):
        bend = 3 * end / (end - start)
        deviation = end * fraction + (start - end) * (bend**3 - max(0, bend - fraction) ** 3) / (3 * bend * bend)
    else:
        deviation = fraction * (1 - fraction) * ((1 - fraction) * start - fraction * end)
    return levels[index] + widths[index] * (discrete[index] * fraction + deviation)


def cash_flows() -> list[tuple[Decimal, int]]:
    """Payment times in ACT/365F years from ``TIME_ORIGIN`` and amounts in USD."""
    flows = []
    for number in range(1, PAYMENT_COUNT + 1):
        day = date(2025 + number // 2, 7 if number % 2 else 1, 15)
        while day.weekday() >= SATURDAY:
            day += timedelta(days=1)
        amount = COUPON if number < PAYMENT_COUNT else FINAL_PAYMENT
        flows.append((Decimal((day - TIME_ORIGIN).days) / 365, amount))
    return flows


def rolled_minus_log(opening: Curve, one_day: Decimal, time: Decimal) -> Decimal:
    """Minus log of the opening curve's factor from one day ahead to ``time`` after it."""
    return minus_log_discount(opening, time + one_day) - minus_log_discount(opening, one_day)


def tenor_move(tenors: list[Decimal], moves: list[Decimal], time: Decimal) -> Decimal:
    """Zero-rate move at ``time``: linear between tenors, flat before the first."""
    if time <= tenors[0]:
        return moves[0]
    index = next(i for i in range(len(tenors) - 1) if tenors[i] <= time < tenors[i + 1])
    return (moves[index] * (tenors[index + 1] - time) + moves[index + 1] * (time - tenors[index])) / (
        tenors[index + 1] - tenors[index]
    )


class Book(NamedTuple):
    """The cash flows with the opening curve, roll period and shock tenors."""

    flows: list[tuple[Decimal, int]]
    opening: Curve
    one_day: Decimal
    tenors: list[Decimal]


def opening_value(book: Book) -> Decimal:
    """PV in USD on the opening curve, one day before the time origin."""
    return sum(amount * (-minus_log_discount(book.opening, time + book.one_day)).exp() for time, amount in book.flows)


def rolled_value(book: Book) -> Decimal:
    """PV in USD at the time origin on the rolled opening curve."""
    return sum(amount * (-rolled_minus_log(book.opening, book.one_day, time)).exp() for time, amount in book.flows)


def closing_value(book: Book, closing: Curve) -> Decimal:
    """PV in USD at the time origin on the closing curve."""
    return sum(amount * (-minus_log_discount(closing, time)).exp() for time, amount in book.flows)


def bumped_value(book: Book, moves: list[Decimal], scale: Decimal | int) -> Decimal:
    """Rolled PV in USD after ``scale`` times the per-tenor ``moves`` in basis points of zero rate."""
    return sum(
        amount
        * (
            -(
                rolled_minus_log(book.opening, book.one_day, time)
                + tenor_move(book.tenors, moves, time) * scale * time / 10000
            )
        ).exp()
        for time, amount in book.flows
    )


def main() -> None:
    """Print every reference value, one labelled line each."""
    opening = build_curve(OPENING_DISCOUNT_FACTORS)
    closing = build_curve(CLOSING_DISCOUNT_FACTORS)
    one_day = 1 / Decimal(365)
    tenors = [Decimal(tenor) for tenor in TENOR_YEARS]
    book = Book(cash_flows(), opening, one_day, tenors)

    opening_pv = opening_value(book)
    rolled_pv = rolled_value(book)
    closing_pv = closing_value(book, closing)
    redemption = Decimal(1000000) * (-minus_log_discount(opening, one_day)).exp()
    print(f"one-day redemption PV of USD 1,000,000 (USD): {redemption}")
    print(f"redemption less its one-day PV (USD): {Decimal(1000000) - redemption}")
    print(f"opening PV (USD): {opening_pv}")
    print(f"rolled PV (USD): {rolled_pv}")
    print(f"closing PV (USD): {closing_pv}")
    print(f"carry, rolled minus opening PV (USD): {rolled_pv - opening_pv}")
    print(f"rates P&L, closing minus rolled PV (USD): {closing_pv - rolled_pv}")
    print(f"total P&L, closing minus opening PV (USD): {closing_pv - opening_pv}")

    moves = [
        10000 * (minus_log_discount(closing, tenor) - rolled_minus_log(opening, one_day, tenor)) / tenor
        for tenor in tenors
    ]
    print(f"zero-rate moves by tenor, binary64 (bp): {[float(move) for move in moves]}")

    sensitivities = []
    for index in range(len(tenors)):
        unit = [Decimal(0)] * len(tenors)
        unit[index] = Decimal(1)
        sensitivities.append((bumped_value(book, unit, 1) - bumped_value(book, unit, -1)) / 2)
    print(f"sensitivities by tenor, binary64 (USD per bp): {[float(value) for value in sensitivities]}")

    first_order = sum(sensitivity * move for sensitivity, move in zip(sensitivities, moves, strict=True))
    scale = 1 / max(moves)
    second_order = (
        (bumped_value(book, moves, scale) + bumped_value(book, moves, -scale) - 2 * rolled_pv) / 2 / (scale * scale)
    )
    print(f"first-order rates P&L (USD): {first_order}")
    print(f"second-order rates P&L (USD): {second_order}")
    print(f"first plus second order rates P&L (USD): {first_order + second_order}")


if __name__ == "__main__":
    main()
