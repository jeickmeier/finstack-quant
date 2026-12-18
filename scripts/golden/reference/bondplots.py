"""Flat-curve cashflow worksheet for the example Treasury bond used by the plot tests.

Run from the repository root with
``uv run --no-sync python -m scripts.golden.reference.bondplots``.
The script reads no file, imports nothing from the engine and writes nothing.

Reproduces:

- finstack-quant-wasm/tests/wasm/wasm_scenarios.rs:185  bond PV in USD on 2025-01-15 at 4%
  (``pv_usd`` of the first block)
- finstack-quant-py/tests/test_plots_scenarios.py:179  PV change in USD for +25 bp and -25 bp
  on 2025-01-15 (``pv_change_usd`` of the first block)
- finstack-quant-py/tests/test_plots_scenarios.py:182 and :183  relative PV change for +25 bp
  on 2025-01-15 (``pv_return`` of the first block, first entry)
- finstack-quant-py/tests/test_plots_metrics.py:32  dirty price in percent of face at 4%, as-of
  2025-01-15 and 2025-02-15 (``dirty_price_pct``)
- finstack-quant-py/tests/test_plots_metrics.py:33  street yield at 4%, as-of 2025-01-15 and
  2025-02-15 (``street_yield``)
- finstack-quant-py/tests/test_plots_metrics.py:50  street yield at 4%, as-of 2025-01-15
- finstack-quant-py/tests/test_plots_metrics.py:51  street yield at 3%, as-of 2025-01-15

No pin was found in the plot tests or ``wasm_scenarios.rs`` for any other printed
value.

Conventions, all written into this file rather than read from the instrument:

- Cashflows are hard-coded: seventeen coupons of USD 21,250 and a final USD 1,021,250
  (4.25% semiannual on USD 1,000,000), on the 15th of January and July from July 2025
  to January 2034, each rolled forward to the next business day of QuantLib's
  ``UnitedStates.Settlement`` calendar. The test comments name these as the example
  bond's USNY following dates; this script does not read the bond.
- Present value discounts at a flat continuously compounded rate on ACT/365F from the
  valuation date. Each block is printed for the as-of date and for the settlement date,
  one business day later (T+1).
- The dirty price is the settlement-date PV per USD 10,000 of the hard-coded face. The
  street yield is semiannually compounded on whole periods plus the fraction of the
  current period, (2025-07-15 less settlement) / 181 days; the first coupon date and
  the 181-day period length are hard-coded. The yield is the last midpoint of
  64 bisections on [0, 0.1]; the iteration count and bracket are hard-coded.

Produced with Python 3.14.8 and QuantLib 1.43 (QuantLib supplies the business-day test only).
"""

from datetime import date, timedelta
from math import exp

import QuantLib as ql  # type: ignore[import-not-found]  # noqa: N813

CALENDAR = ql.UnitedStates(ql.UnitedStates.Settlement)
AS_OF_DATES = [date(2025, 1, 15), date(2025, 2, 15)]
MATURITY = date(2034, 1, 15)
FIRST_COUPON = date(2025, 7, 15)
CASHFLOWS = [21250.0] * 17 + [1021250.0]
BASE_RATE = 0.04
SHOCKED_RATES = [0.0425, 0.0375]
YIELD_CASE_RATES = [0.03, 0.04, 0.05]
BISECTIONS = 64


def following(day: date) -> date:
    """Roll ``day`` forward to the next business day of the US settlement calendar."""
    while not CALENDAR.isBusinessDay(ql.Date(day.day, day.month, day.year)):
        day += timedelta(days=1)
    return day


def payment_dates(as_of: date) -> list[date]:
    """Rolled coupon dates strictly after ``as_of`` (compared unadjusted) through maturity."""
    return [
        following(date(year, month, 15))
        for year in range(2025, 2035)
        for month in (1, 7)
        if as_of < date(year, month, 15) <= MATURITY
    ]


def present_value(rate: float, valuation: date, days: list[date]) -> float:
    """PV in USD of the hard-coded cashflows at a flat continuous ``rate``, ACT/365F from ``valuation``."""
    return sum(
        cashflow * exp(-rate * (day - valuation).days / 365) for day, cashflow in zip(days, CASHFLOWS, strict=True)
    )


def street_yield(dirty: float, settle: date) -> float:
    """Semiannual street yield (decimal) matching ``dirty`` USD: last midpoint of 64 bisections on [0, 0.1]."""
    stub = (FIRST_COUPON - settle).days / 181
    low, high = 0.00, 0.1
    middle = low
    for _ in range(BISECTIONS):
        middle = (low + high) / 2
        if sum(cashflow * (1 + middle / 2) ** (-index - stub) for index, cashflow in enumerate(CASHFLOWS)) > dirty:
            low = middle
        else:
            high = middle
    return middle


def main() -> None:
    """Print PV, shocked PV changes, dirty prices and street yields for both as-of dates."""
    for as_of in AS_OF_DATES:
        days = payment_dates(as_of)
        settle = following(as_of + timedelta(days=1))
        for valuation in [as_of, settle]:
            base = present_value(BASE_RATE, valuation, days)
            prefix = f"as_of={as_of} valuation={valuation}"
            print(f"{prefix} pv_usd (flat 4%) = {base!r}")
            changes = [present_value(rate, valuation, days) - base for rate in SHOCKED_RATES]
            returns = [present_value(rate, valuation, days) / base - 1 for rate in SHOCKED_RATES]
            print(f"{prefix} pv_change_usd (rates 4.25%, 3.75% less 4%) = {changes!r}")
            print(f"{prefix} pv_return (decimal; rates 4.25%, 3.75% against 4%) = {returns!r}")
        for rate in YIELD_CASE_RATES:
            dirty = present_value(rate, settle, days)
            prefix = f"as_of={as_of} settle={settle} flat_rate={rate}"
            print(f"{prefix} dirty_price_pct (percent of face) = {dirty / 1e4!r}")
            print(f"{prefix} street_yield (decimal, semiannual) = {street_yield(dirty, settle)!r}")


if __name__ == "__main__":
    main()
