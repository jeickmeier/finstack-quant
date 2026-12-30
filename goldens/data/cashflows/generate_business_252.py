"""Regenerate ``business_252.json`` with QuantLib.

Run from the repository root::

    uv run --no-sync python goldens/data/cashflows/generate_business_252.py

A USD 1m loan pays 6% monthly from 2025-01-15 to 2055-01-15. Each accrual period runs from
one 15th to the next, unadjusted. Its length is ``Business252`` on the Federal Reserve
calendar: the business days from the start to the day before the end, over 252. Payments
follow the same calendar, modified following. The coupon is the face times 6% times the
length, in Python ``fractions``.
"""

from __future__ import annotations

import datetime as dt
from fractions import Fraction
import itertools
import json
from pathlib import Path
import platform

import QuantLib as ql  # noqa: N813

OUT = Path(__file__).resolve().parent / "business_252.json"
FACE, RATE = 1_000_000, Fraction(6, 100)
PERIODS = 360


def main() -> None:
    """Write the fixture."""
    calendar = ql.UnitedStates(ql.UnitedStates.FederalReserve)
    days = [ql.Date(15, index % 12 + 1, 2025 + index // 12) for index in range(PERIODS + 1)]
    coupons = []
    for start, end in itertools.pairwise(days):
        business_days = calendar.businessDaysBetween(start, end, True, False)
        length = Fraction(business_days, 252)
        coupons.append({
            "payment_date": calendar.adjust(end, ql.ModifiedFollowing).ISO(),
            "accrual_factor": float(length),
            "amount": float(FACE * RATE * length),
        })
    suite = {
        "meta": {
            "suite_id": "business_252",
            "description": "Accrual and coupons of a 30-year monthly loan under BUS/252 on the Federal Reserve calendar",
            "reference_source": {
                "name": "QuantLib business-day counts and Python fractions",
                "version": f"QuantLib {ql.__version__}, Python {platform.python_version()}",
            },
            "generated": {
                "at": dt.datetime.now(dt.UTC).replace(microsecond=0).isoformat().replace("+00:00", "Z"),
                "by": "goldens/data/cashflows/generate_business_252.py",
                "command": "uv run --no-sync python goldens/data/cashflows/generate_business_252.py",
            },
            "status": "certified",
            "schema_version": 1,
            "extra": {"tolerance": {"accrual_factor": 1e-12, "amount": 1e-7}},
        },
        "cases": [{"id": "monthly_30y", "coupons": coupons}],
    }
    OUT.write_text(json.dumps(suite, indent=1) + "\n", encoding="utf-8")


if __name__ == "__main__":
    main()
