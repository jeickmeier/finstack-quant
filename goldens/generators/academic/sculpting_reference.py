"""Regenerate ``sculpting_references.json`` from the debt-sizing identity.

Run from the repository root::

    uv run --no-sync python goldens/generators/academic/sculpting_reference.py

A loan is sized so that debt service equals cash available divided by the coverage
target in every period. From a zero closing balance, each opening balance is then
``(closing + debt service) / (1 + (rate + fee) * accrual)``. Interest the debt
service cannot pay is added to principal.

Reference: Yescombe, E. R. (2014), *Principles of Project Finance*, 2nd ed.,
Academic Press, on debt service sculpted to a cover ratio.
"""

from __future__ import annotations

from decimal import Decimal, getcontext
import json
from pathlib import Path
from typing import Any

OUT = Path(__file__).resolve().parents[2] / "data/cashflows/sculpting_references.json"

getcontext().prec = 52
D = Decimal
SOURCE = (
    "Decimal (52 digits) from goldens/generators/academic/sculpting_reference.py, USD. Value contractual debt "
    "service backward from a zero closing balance. Quarterly ACT/360 over 90, 91, 92, 92 days at 6% plus 35 bp or 90 "
    "and 1 day at 6% plus 25 bp. For capitalization use annual 30/360 at 7% with no fees. Apply coverage of 1.25 or "
    "1.30 and capitalize any excess coupon. USD 1e-9 and 1e-12 on the small annual case cover binary64 sizing and "
    "decimal posting."
)


def periods(rate: str, fee: str, coverage: str, rows: list[tuple[str, str, Decimal]]) -> list[dict[str, Any]]:
    """Per-period amounts of ``(end, cash available, accrual fraction)`` rows."""
    closing, result = D(0), []
    for end, cash, accrual in reversed(rows):
        service = D(cash) / D(coverage)
        opening = (closing + service) / (1 + (D(rate) + D(fee)) * accrual)
        fees, interest = opening * D(fee) * accrual, opening * D(rate) * accrual
        principal = service - fees - interest
        result.append({
            "end": end,
            "opening_balance": float(opening),
            "closing_balance": float(closing),
            "fees": float(fees),
            "interest": float(min(interest, service - fees)),
            "scheduled_principal": float(max(principal, D(0))),
            "capitalized_interest": float(max(-principal, D(0))),
        })
        closing = opening
    return result[::-1]


def main() -> None:
    """Write the fixture."""
    fixture = {
        "lagged": periods(
            "0.06",
            "0.0035",
            "1.25",
            [
                ("2025-04-15", "40000", D(90) / 360),
                ("2025-07-15", "40000", D(91) / 360),
                ("2025-10-15", "40000", D(92) / 360),
                ("2026-01-15", "40000", D(92) / 360),
            ],
        ),
        "tied": periods(
            "0.06",
            "0.0025",
            "1.25",
            [("2025-04-04", "80000", D(90) / 360), ("2025-04-05", "20000", D(1) / 360)],
        ),
        "capitalizing": periods(
            "0.07",
            "0",
            "1.3",
            [
                ("2026-01-01", "20", D(1)),
                ("2027-01-01", "200", D(1)),
                ("2028-01-01", "200", D(1)),
                ("2029-01-01", "200", D(1)),
            ],
        ),
        "source": SOURCE,
    }
    OUT.write_text(json.dumps(fixture, indent=2) + "\n", encoding="utf-8")


if __name__ == "__main__":
    main()
