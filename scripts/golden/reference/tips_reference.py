"""Discounted-cashflow worksheet for the TIPS test bond: flat-index, projected-index and indexed-principal cases.

Run from the repository root with
``uv run --no-sync python -m scripts.golden.reference.tips_reference``.
The script reads no file, imports nothing from the engine and writes nothing.
It imports the Hagan-West discount curve from
``scripts.golden.reference.credit_grid_reference``. Monetary values are USD.

Reproduces (paths under finstack-quant/valuations/fixed-income/tests/inflation_linked_bond/, all to 1e-7):

- test_edge_cases.rs:224  ``330_770.831_928_219_36`` = "flat index, ratio 1/3" PV
- test_edge_cases.rs:259  ``9_923_124.957_846_582`` = "flat index, ratio 10" PV
- test_pricing.rs:468  ``1_222_161.608_737_574`` = "projected index" PV on USD 1,000,000
- test_pricing.rs:472  ``2_444_323.217_475_148`` = "projected index" PV on USD 2,000,000
- test_cashflows.rs:184  ``1_014_946.634_154_674`` = "indexed principal" amount

Not pinned by any test found: the "indexed principal with coupon" amount.

Model, as written in this file:

- Valuation date 2025-01-02. Discount curve ``USD-OIS`` of ``common.rs``:
  knots (0, 1), (0.5, 0.99), (1, 0.98), (2, 0.96), (5, 0.90), (10, 0.82) in
  ACT/365 time, monotone-convex (Hagan-West) interpolation as written out in
  ``credit_grid_reference`` (four-point Gauss-Legendre integral of the forward
  adjustment). A cashflow is discounted to its date rolled Following on
  QuantLib ``WeekendsOnly``; its accrual uses the unadjusted dates.
- Bond ``sample_tips`` of ``common.rs``: USD 1,000,000, 1.25% real coupon,
  semiannual, ACT/ACT ISDA (QuantLib ``ActualActual.ISDA``). The coupon before
  indexation is ``12500 * year fraction``.
- Flat-index cases (issue 2025-01-02, maturity 2026-01-02): two coupons and
  par are discounted, then multiplied by the index ratio: divided by 3 (index
  100 over base 300, ``test_extreme_deflation``) and multiplied by 10 (index
  1,000 over base 100, ``test_extreme_inflation``). No deflation floor is
  applied in either case; the first test switches it off, and this script
  has none.
- Projected-index case (the unmodified ``sample_tips``, maturity 2030-01-15):
  eleven coupons on the 15th of January and July from 2025-01-15 and par at
  the last date, each multiplied by the index ratio at its unadjusted date.
  The ratio is ``1.002^u * (1 + 0.002 * (day - 1) / days in month)`` with
  ``u`` the months from January 2020 to the payment month: the 0.2% monthly
  index of ``common.rs`` observed with the three-month lag against the base
  month October 2019, interpolated linearly within the month.
- Indexed principal (base index 300, maturity 2026-01-02, curve
  ``market_context_with_curve``): the index is log-linear in ACT/365 time
  between 303 at 0.5 years and 306 at 1 year from 2025-01-02. The reference
  level for 2026-01-02 is the 1 October and 1 November 2025 levels weighted
  30/31 and 1/31; the principal is USD 1,000,000 times that level over 300.
  "with coupon" multiplies by ``1 + 0.0125 * 184 / 365``.

Hard-coded here, not derived:

- the first projected coupon is computed from 2024-07-15 to 2025-01-15 and
  every listed date is treated as a future payment;
- the projected-index case applies no deflation floor at maturity (the ratio
  is above one);
- the 184 days and the 365 denominator of the "with coupon" line;
- the four-point quadrature order of the discount curve.

Produced with Python 3.14.8, numpy 2.5.1 and QuantLib 1.43 (float64 throughout).
"""

from datetime import date
from itertools import pairwise

import numpy as np
import QuantLib as ql  # type: ignore[import-not-found]  # noqa: N813

from scripts.golden.reference.credit_grid_reference import build_curve, discount

VALUATION_DATE = date(2025, 1, 2)
USD_OIS = build_curve(np.array([0, 0.5, 1, 2, 5, 10]), np.array([1, 0.99, 0.98, 0.96, 0.90, 0.82]))
DAY_COUNT = ql.ActualActual(ql.ActualActual.ISDA)
ANNUAL_COUPON = 12500
NOTIONAL = 1e6
MONTHLY_GROWTH = 1.002
MONTHLY_RATE = 0.002
INDEX_START_YEAR = 2020
PROJECTED_DATES = 12
BASE_INDEX = 300
INDEX_AT_HALF_YEAR = 303
INDEX_AT_ONE_YEAR = 306
OCTOBER = 10
NOVEMBER = 11


def discount_factor(day: ql.Date) -> float:
    """USD-OIS discount factor to ``day`` rolled Following on weekends only, ACT/365 from 2025-01-02."""
    t = (ql.WeekendsOnly().adjust(day, ql.Following).to_date() - VALUATION_DATE).days / 365
    return discount(USD_OIS, t)


def coupon(start: ql.Date, end: ql.Date) -> float:
    """Discounted real coupon in USD for an accrual period, before indexation."""
    return ANNUAL_COUPON * DAY_COUNT.yearFraction(start, end) * discount_factor(end)


def index_ratio(day: ql.Date) -> float:
    """Index ratio at ``day``: 0.2% monthly growth from January 2020, linear within the month."""
    months = (day.year() - INDEX_START_YEAR) * 12 + day.month() - 1
    return MONTHLY_GROWTH**months * (1 + MONTHLY_RATE * (day.dayOfMonth() - 1) / ql.Date.endOfMonth(day).dayOfMonth())


def projected_index(month: int) -> float:
    """Log-linear index level on the first of a 2025 ``month``, between 303 at 0.5 years and 306 at 1 year."""
    return INDEX_AT_HALF_YEAR * (INDEX_AT_ONE_YEAR / INDEX_AT_HALF_YEAR) ** (
        2 * ((date(2025, month, 1) - VALUATION_DATE).days / 365) - 1
    )


def main() -> None:
    """Print the two flat-index PVs, the projected-index PVs and the indexed principal amounts."""
    start = ql.Date(2, 1, 2025)
    mid = ql.Date(2, 7, 2025)
    end = ql.Date(2, 1, 2026)
    cost = coupon(start, mid) + coupon(mid, end) + NOTIONAL * discount_factor(end)
    print(f"flat index, ratio 1/3 (index 100, base 300): PV (USD) = {float(cost / 3)!r}")
    print(f"flat index, ratio 10 (index 1,000, base 100): PV (USD) = {float(cost * 10)!r}")
    dates = [ql.Date(15, 7, 2024) + ql.Period(6 * i, ql.Months) for i in range(PROJECTED_DATES)]
    pv = sum(coupon(a, b) * index_ratio(b) for a, b in pairwise(dates)) + NOTIONAL * discount_factor(
        dates[-1]
    ) * index_ratio(dates[-1])
    print(f"projected index: PV on USD 1,000,000 (USD) = {float(pv)!r}")
    print(f"projected index: PV on USD 2,000,000 (USD) = {float(pv * 2)!r}")
    cash = NOTIONAL * (30 * projected_index(OCTOBER) + projected_index(NOVEMBER)) / 31 / BASE_INDEX
    print(f"indexed principal paid 2026-01-02 (USD) = {cash!r}")
    print(f"indexed principal with coupon (USD) = {cash * (1 + 0.0125 * 184 / 365)!r}")


if __name__ == "__main__":
    main()
