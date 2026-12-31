"""Regenerate ``step_bond.json`` with QuantLib calendars.

Run from the repository root::

    uv run --no-sync python goldens/data/cashflows/generate_step_bond.py

A USD 10m bond pays monthly from 2025-01-31 to 2065-01-31. Its rate steps from 4.5%
to 5%, 5.5% and 6% every ten years. Periods are unadjusted month ends under ACT/ACT
ICMA, and payments follow the Federal Reserve calendar, modified following. The bond
trades ex-coupon from six business days before a payment. Every fourth query falls on
the 26th to meet the ex-coupon window, and the others fall on the 15th.

Accrued interest is the coupon times the share of the period elapsed, less the whole
coupon once ex-coupon, and zero from the payment on.
"""

from __future__ import annotations

import datetime as dt
from decimal import Decimal, getcontext
import json
from pathlib import Path

import QuantLib as ql  # noqa: N813

OUT = Path(__file__).resolve().parent / "step_bond.json"
FACE = Decimal(10_000_000)
RATES = ("0.045", "0.050", "0.055", "0.060")
EX_DAYS = 6

getcontext().prec = 50


def month_end(index: int) -> dt.date:
    """Last day of the month ``index`` months after January 2025."""
    month = index + 1
    return dt.date(2025 + month // 12, month % 12 + 1, 1) - dt.timedelta(1)


def to_ql(day: dt.date) -> ql.Date:
    """QuantLib date."""
    return ql.Date(day.day, day.month, day.year)


def main() -> None:
    """Write the fixture."""
    calendar = ql.UnitedStates(ql.UnitedStates.FederalReserve)
    rows = []
    for index in range(480):
        start, end = month_end(index), month_end(index + 1)
        payment = calendar.adjust(to_ql(end), ql.ModifiedFollowing)
        ex_date = calendar.advance(payment, -EX_DAYS, ql.Days)
        query = end.replace(day=15 if index % 4 else 26)
        rate = Decimal(RATES[index // 120])
        coupon = FACE * rate / 12
        accrued = coupon * (query - start).days / (end - start).days
        if to_ql(query) >= payment:
            accrued = Decimal(0)
        elif to_ql(query) >= ex_date:
            accrued -= coupon
        rows.append({
            "payment_date": payment.ISO(),
            "accrual_end": end.isoformat(),
            "first_ex_date": ex_date.ISO(),
            "rate": float(rate),
            "coupon": float(coupon),
            "query_date": query.isoformat(),
            "accrued": float(accrued),
        })
    fixture = {
        "source": f"QuantLib {ql.__version__} Federal Reserve calendar and Decimal coupons from goldens/data/cashflows/generate_step_bond.py. USD 10m monthly ACT/ACT ICMA, unadjusted month ends, modified following payments, ex-coupon six business days. Rates are annual decimals, amounts are USD.",
        "tolerance": "USD 1e-9 covers binary64 conversion and proration, and 1e-12 covers a rate.",
        "coupons": rows,
    }
    OUT.write_text(json.dumps(fixture, indent=1) + "\n", encoding="utf-8")


if __name__ == "__main__":
    main()
