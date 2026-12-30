"""Regenerate ``mortgage_pool.json`` with QuantLib calendars.

Run from the repository root::

    uv run --no-sync python goldens/data/valuations/generate_mortgage_pool.py

A USD 10m pool of 6% 30/360 level-pay loans amortizes over 360 months from
2024-01-01 at 150 PSA and 100 SDA. Each month, in order:

1. Defaults are the SDA rate times the opening balance, and pay half a month's interest.
2. Scheduled principal is that of a par annuity over the remaining months.
3. Prepayments are the PSA rate times what is left.

A default recovers 55%, 50%, 45% and then 40% of par by month of default. The claim
matures 12 calendar months after the default's settlement date and pays on the first
collection date from then on. Claims still open at the last collection settle on
their own dates. Settlement follows the NYSE calendar, modified following.
"""

from __future__ import annotations

from decimal import Decimal, getcontext
import json
from pathlib import Path

import QuantLib as ql  # noqa: N813

OUT = Path(__file__).resolve().parent / "mortgage_pool.json"
MONTHS = 360
SEVERITIES = ("0.45", "0.50", "0.55", "0.60")

getcontext().prec = 58
D = Decimal
RATE = D("0.06") / 12


def monthly(annual: Decimal) -> Decimal:
    """Monthly rate with the same survival over a year."""
    return 1 - (1 - annual) ** (D(1) / 12)


def psa(month: int) -> Decimal:
    """Monthly prepayment at 150 PSA."""
    return monthly(D("1.5") * D("0.002") * min(month, 30))


def sda(month: int) -> Decimal:
    """Monthly default at 100 SDA."""
    decline = D("0.0057") * min(max(month - 60, 0), 60) / 60
    return monthly(D("0.0002") * min(month, 30) - decline)


def main() -> None:
    """Write the fixture."""
    calendar = ql.UnitedStates(ql.UnitedStates.NYSE)
    close = ql.Date(1, 1, 2024)

    def settle(date: ql.Date) -> ql.Date:
        return calendar.adjust(date, ql.ModifiedFollowing)

    balance = D(10_000_000)
    claims: list[tuple[ql.Date, Decimal]] = []
    rows, weighted, repaid = [], D(0), D(0)
    for month in range(1, MONTHS + 1):
        date = settle(close + ql.Period(month, ql.Months))
        defaults = balance * sda(month)
        interest = RATE * (balance - defaults / 2)
        balance -= defaults
        scheduled = balance * RATE / ((1 + RATE) ** (MONTHS - month + 1) - 1)
        principal = scheduled + (balance - scheduled) * psa(month)
        balance -= principal
        recovered = sum((claim for due, claim in claims if due <= date), D(0))
        claims = [(due, claim) for due, claim in claims if due > date]
        severity = D(SEVERITIES[min(month, len(SEVERITIES)) - 1])
        claims.append((date + ql.Period(12, ql.Months), defaults * (1 - severity)))
        weighted += principal * (date - close) / 365
        repaid += principal
        rows.append({
            "payment_date": date.ISO(),
            "interest": float(interest),
            "principal": float(principal),
            "defaults": float(defaults),
            "recoveries": float(recovered),
            "balance": float(max(balance, D(0))),
        })
    fixture = {
        "source": f"58-digit Decimal ledger with QuantLib {ql.__version__} NYSE modified following dates, from goldens/data/valuations/generate_mortgage_pool.py. USD 10m, 6% nominal, 30/360 level pay, 150 PSA, 100 SDA, 12-month recovery lag. Amounts are USD. The principal life uses actual days from 2024-01-01 over 365, weighted by performing principal only.",
        "periods": rows,
        "terminal_recoveries": [{"payment_date": settle(due).ISO(), "amount": float(claim)} for due, claim in claims],
        "principal_life_years": float(weighted / repaid),
    }
    OUT.write_text(json.dumps(fixture, indent=1) + "\n", encoding="utf-8")


if __name__ == "__main__":
    main()
