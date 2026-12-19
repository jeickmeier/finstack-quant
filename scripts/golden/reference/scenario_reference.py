"""Decimal worksheet for the horizon-return floating-rate note and USD deposit marks, January 2025.

Run from the repository root with
``uv run --no-sync python -m scripts.golden.reference.scenario_reference``.
The script reads no file, imports nothing from the engine and writes nothing.

Reproduces (the pins are binary doubles; this script prints 50-digit decimals
that round to them, the last one or two digits of a pin can differ by rounding):

- finstack-quant/scenarios/tests/integration/horizon.rs:659-662  issue 2025-01-02, projected
  fixing ``0.030114038080667944``, opening ``994014.0807485278``, closing ``994440.0648004062``,
  return ``0.0005546207392852498``
- finstack-quant/scenarios/tests/integration/horizon.rs:667-670  issue 2025-01-03, fixing
  ``0.030112781778135755``, opening ``993888.7813474961``, closing ``994440.0648004061``,
  return ``0.0005546731820059403``
- finstack-quant/scenarios/tests/integration/horizon.rs:676-678  issue 2025-01-02 with the
  published 7.5% fixing, opening ``994138.7466924888``, closing ``994440.0648004061``,
  return ``0.0005545685748107321``
- finstack-quant/scenarios/tests/integration/horizon.rs:684-686 and :691-694  issue
  2025-01-06, opening ``993517.5582920077``, closing ``994068.6358374443``, fixing
  ``0.030112781778135755``, return ``0.0005546731820060824``
- finstack-quant-py/tests/test_scenarios_engine_parity.py:519-540  the same fixings, opening
  and closing values
- finstack-quant-wasm/tests/facade/scenarios.test.mjs:316-336  the same fixings, opening and
  closing values
- finstack-quant-py/tests/test_scenarios_engine_parity.py:329-334 and
  finstack-quant-wasm/tests/facade/scenarios.test.mjs:763-765  deposit initial value
  ``999876.5946955216``, terminal value ``1002266.2667288688``, P&L ``2389.6720333472``,
  total return ``0.0023899669679482228``, annualized return ``0.028505070795274978``,
  carry contribution ``0.0034203488888837974``
- finstack-quant-py/tests/test_scenarios_engine_parity.py:418  deposit initial value,
  +25 bp value ``998637.7897049492``, and return ``-0.0012389578845474428``
- finstack-quant-py/tests/test_scenarios_engine_parity.py:919-923  short three deposits:
  market P&L ``3716.41497171739``, contract P&L ``149795.6684557424``, total
  ``153512.08342745976``

Does not reproduce: the bond values at test_scenarios_engine_parity.py:419.

Conventions, all written into this file:

- Valuation date 2025-01-02. Discount factors are the first two intervals of a
  Hagan-West monotone-convex curve with quadratic instantaneous forwards,
  written out in closed form for two equal intervals, on ACT/365F time. The
  note curve has discount factors 0.95 at one year and 0.90 at two years; the
  deposit curve has 0.98 at half a year and 0.96 at one year.
- Floating-rate note: USD 1,000,000, 150 bp spread, accrual ACT/360 on
  unadjusted dates. Periods run from the issue date (2025-01-02, -03 or -06) to
  2025-04-03 and quarterly to 2026-01-03; an issue on 2025-01-02 has a one-day
  first period ending 2025-01-03. Payment dates are rolled modified-following on
  the QuantLib ``UnitedStates(SOFR)`` calendar. The horizon.rs comment says
  "Following"; this script rolls modified-following, as the worksheet did.
- Each period's rate is the ACT/360 simple forward of 3% continuously
  compounded growth over the index period, which starts two SOFR business days
  after the period start and ends three months later, modified-following. The
  published-fixing case replaces the first period's rate with 7.5%.
- The opening value discounts every cashflow to 2025-01-02. The closing value
  keeps the cashflows paid more than four calendar days after 2025-01-02 and
  divides by the four-day discount factor, i.e. it is the forward value on
  2025-01-06 under an unchanged curve.
- Deposit: USD 1,000,000 at 4% simple ACT/360 for 181 days. The shifted value
  applies +25 bp continuously on ACT/365F over 181 days; the horizon value rolls
  31 days on the curve and applies +25 bp over the remaining 150 days. The
  position lines are three deposits short and a 5% price reduction.

Arithmetic is ``decimal`` at 50 significant digits. Produced with Python 3.14.8
and QuantLib 1.43 (QuantLib supplies the calendar and date arithmetic only).
"""

from decimal import Decimal, getcontext
from itertools import pairwise

import QuantLib as ql  # type: ignore[import-not-found]

getcontext().prec = 50

VALUATION_DATE = ql.Date(2, 1, 2025)
STUB_END = ql.Date(3, 1, 2025)
HORIZON_DAYS = 4
NOTIONAL = 1000000
SPREAD = Decimal(".015")
GROWTH_RATE = Decimal(".03")
PUBLISHED_FIXING = Decimal(".075")
DEPOSIT_RATE = Decimal(".04")
DEPOSIT_DAYS = 181
ROLL_DAYS = 31
REMAINING_DAYS = 150
SHIFT = Decimal(".0025")
PRICE_HAIRCUT_KEEP = Decimal(".95")
PRICE_REDUCTION = Decimal(".05")
SHORT_CONTRACTS = 3
# (issue day of January 2025, whether the first fixing is the published 7.5%)
NOTE_CASES = [(2, False), (2, True), (3, False), (6, False)]


def discount_factor(intervals: Decimal, first: Decimal, second: Decimal) -> Decimal:
    """Hagan-West discount factor on the first two equal intervals of a curve.

    Args:
        intervals: Time measured in units of the knot spacing (0 to 2).
        first: Discount factor at the first knot.
        second: Discount factor at the second knot.

    Returns:
        The discount factor implied by quadratic instantaneous forwards.
    """
    average = -first.ln()
    following = first.ln() - second.ln()
    initial_forward = (5 * average - following) / 4
    if intervals <= 1:
        return (-(average * intervals + intervals * (1 - intervals * intervals) * (initial_forward - average))).exp()
    excess = intervals - 1
    return first * (-following * excess + excess * (1 - excess) * (2 - excess) * (following - average) / 4).exp()


def note_discount(days: int) -> Decimal:
    """Note-curve discount factor ``days`` after the valuation date (knots 0.95 at 1y, 0.90 at 2y, ACT/365F)."""
    return discount_factor(Decimal(days) / 365, Decimal(".95"), Decimal(".90"))


def deposit_discount(days: int) -> Decimal:
    """Deposit-curve discount factor ``days`` after the valuation date (knots 0.98 at 6m, 0.96 at 1y, ACT/365F)."""
    return discount_factor(Decimal(days) * 2 / 365, Decimal(".98"), Decimal(".96"))


def note_marks(issue_day: int, published: bool) -> None:
    """Print the first fixing and the opening and closing values (USD) of one floating-rate note case."""
    calendar = ql.UnitedStates(ql.UnitedStates.SOFR)
    first = ql.Date(issue_day, 1, 2025)
    periods = (
        [first]
        + ([STUB_END] if issue_day == 2 else [])
        + [STUB_END + ql.Period(3 * index, ql.Months) for index in range(1, 5)]
    )
    opening = closing = paid = Decimal(0)
    for start, end in pairwise(periods):
        spot = calendar.advance(start, 2, ql.Days)
        index_end = calendar.advance(spot, ql.Period(3, ql.Months), ql.ModifiedFollowing)
        pay = calendar.adjust(end, ql.ModifiedFollowing)
        index_days = index_end - spot
        if published and start == first:
            rate = PUBLISHED_FIXING
        else:
            rate = ((GROWTH_RATE * index_days / 360).exp() - 1) * 360 / index_days
        if start == first:
            print(
                f"FRN issued {first.ISO()}, published fixing {published}: "
                f"first index period {index_days} days, first rate (ACT/360 simple, decimal) = {rate}"
            )
        redemption = 1 if end == periods[-1] else 0
        amount = ((SPREAD + rate) * (end - start) / 360 + redemption) * NOTIONAL
        opening += note_discount(pay - VALUATION_DATE) * amount
        if pay - VALUATION_DATE > HORIZON_DAYS:
            closing += note_discount(pay - VALUATION_DATE) * amount / note_discount(HORIZON_DAYS)
        elif pay - VALUATION_DATE > 0:
            paid += amount
    total_return = (closing + paid - opening) / opening
    print(f"FRN issued {first.ISO()}, published fixing {published}: opening value 2025-01-02 (USD) = {opening}")
    print(f"FRN issued {first.ISO()}, published fixing {published}: closing value 2025-01-06 (USD) = {closing}")
    print(f"FRN issued {first.ISO()}, published fixing {published}: coupon paid in horizon (USD) = {paid}")
    print(f"FRN issued {first.ISO()}, published fixing {published}: total return (decimal) = {total_return}")


def deposit_marks() -> None:
    """Print the deposit's initial, shifted and horizon values and the short-position P&L lines (USD)."""
    redemption = Decimal(NOTIONAL) * (1 + DEPOSIT_RATE * DEPOSIT_DAYS / 360)
    initial = redemption * deposit_discount(DEPOSIT_DAYS)
    shifted = initial * (-SHIFT * DEPOSIT_DAYS / 365).exp()
    terminal = initial / deposit_discount(ROLL_DAYS) * (-SHIFT * REMAINING_DAYS / 365).exp()
    total_return = (terminal - initial) / initial
    annualized_return = (1 + total_return) ** (Decimal(365) / ROLL_DAYS) - 1
    carry_contribution = 1 / deposit_discount(ROLL_DAYS) - 1
    shift_return = (shifted - initial) / initial
    print(f"deposit initial value (USD) = {initial}")
    print(f"deposit value after +25 bp (USD) = {shifted}")
    print(f"deposit +25 bp return (decimal) = {shift_return}")
    print(f"deposit horizon value, 31-day roll and +25 bp (USD) = {terminal}")
    print(f"deposit horizon P&L (USD) = {terminal - initial}")
    print(f"deposit horizon total return (decimal) = {total_return}")
    print(f"deposit horizon annualized return (decimal) = {annualized_return}")
    print(f"deposit horizon carry contribution (decimal) = {carry_contribution}")
    print(f"short three deposits, market P&L of +25 bp (USD) = {SHORT_CONTRACTS * (initial - shifted)}")
    print(
        f"short three deposits, contract P&L of the 5% reduction (USD) = {SHORT_CONTRACTS * shifted * PRICE_REDUCTION}"
    )
    print(f"short three deposits, total P&L (USD) = {SHORT_CONTRACTS * (initial - PRICE_HAIRCUT_KEEP * shifted)}")


def main() -> None:
    """Print every note case, then the deposit lines."""
    for issue_day, published in NOTE_CASES:
        note_marks(issue_day, published)
    deposit_marks()


if __name__ == "__main__":
    main()
