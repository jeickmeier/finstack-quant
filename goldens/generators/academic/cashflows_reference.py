"""Regenerate ``cashflows_independent.json`` from contract terms.

Run from the repository root::

    uv run --no-sync python goldens/generators/academic/cashflows_reference.py

The host tests build the schedules. This script posts the same contracts to a cash
ledger by hand: semiannual 30/360 coupons on USD 1m from 2025-01-15 to 2027-01-15.
The monthly rates follow the published conventions:

- PSA: 0.2% CPR per month of age up to 6% at month 30.
- SDA: 0.02% per month to 0.6% at month 30, flat to month 60, then linear to 0.03% at
  month 120.
- ABS: a share of the original pool each month, ``abs / (1 - abs * (month - 1))``.
- An annual rate ``a`` is ``1 - (1 - a) ** (1/12)`` a month.

References:
- The Bond Market Association (1999), *Standard Formulas for the Analysis of
  Mortgage-Backed Securities*, sections B.2 (CPR and PSA), B.4 (ABS) and C (SDA).
- ISDA (2006), *2006 ISDA Definitions*, section 4.16(f): 30/360.
"""

from __future__ import annotations

from collections.abc import Callable
from decimal import Decimal, getcontext
import json
from pathlib import Path
from typing import Any

OUT = Path(__file__).resolve().parents[2] / "data/cashflows/cashflows_independent.json"

getcontext().prec = 50
D = Decimal
FACE = D(1_000_000)
MONTHS = (1, 12, 31, 90)
SOURCE = {
    "rates": "goldens/generators/academic/cashflows_reference.py. Decimal survival roots at months 1, 12, 31, 90. The 150 SDA curve peaks at 90 bp and declines to 4.5 bp. Timing defaults use beginning-of-month survivors. CPR, PSA, CMBS lockout and 1.5% ABS rows use the contractual ramps and balance limits. Recovery uses 40% flat or 70%, 60%, 55% severity for months 1, 2, 3, 12.",
    "amounts": "USD 1m at 6% on semiannual 30/360 dates. Step coupons use 5%, then 7%. The split program capitalizes 2% twice and pays half of each later 4% coupon in cash. The payment window capitalizes two 3% coupons. Linear amortization targets USD 400k, with USD 100k repaid October 15 and settled October 17. The October event splits the second coupon into quarter-year accruals of USD 12,750 on 850k and USD 11,250 on 750k. CASHFLOWS-005 settles USD 24,000 in one payment.",
    "ladder": "Calendar-year principal and coupon cash of the fixed bond.",
    "prepayments": "Funding is included in the opening notional and carries zero principal delta. The first USD 100k prepayment reduces the USD 250k July installment in forward order. The final explicit prepayment settles the remaining USD 750k. CASHFLOWS-003 rejects the separate oversized USD 900k repayment request.",
    "tolerance": "USD amount strings are exact. Absolute numerical tolerances cover binary64 conversion of decimal rates or projected interest on USD 1m.",
}


def text(amount: Decimal) -> str:
    """Plain decimal string without trailing zeros."""
    return format(amount.normalize(), "f") if amount else "0"


def bullet(coupons: list[tuple[str, str]]) -> list[Decimal]:
    """Cash of a bond that pays ``cash share`` of each half-year coupon and capitalizes the rest.

    A coupon with a capitalized share posts a zero-cash row after its cash row, if any.
    """
    balance, rows = FACE, [-FACE]
    for rate, share in coupons:
        coupon = balance * D(rate) / 2
        cash = coupon * D(share)
        if cash:
            rows.append(cash)
        if cash != coupon:
            rows.append(D(0))
            balance += coupon - cash
    return [*rows, balance]


def amortizing() -> list[Decimal]:
    """Linear amortization to USD 400k with a fee in July and a repayment in October 2025."""
    rate, target, installment = D("0.06"), D(400_000), (FACE - 400_000) / 4
    balance = FACE
    rows = [-FACE, balance * rate / 2, D(2500), installment]
    balance -= installment
    repaid = D(100_000)
    before_repayment = balance * rate / 4
    after_repayment = (balance - repaid) * rate / 4
    rows += [repaid, before_repayment + after_repayment, installment]
    balance -= repaid + installment
    for _ in range(2):
        principal = min(installment, balance - target)
        rows += [balance * rate / 2, principal]
        balance -= principal
    return [*rows, balance]


def prepayments() -> list[list[str]]:
    """Two prepayments around one scheduled installment."""
    first, installment = D(100_000), D(250_000)
    july = installment - first
    last = FACE - first - july
    rows = [["notional", "2025-01-15", "2025-01-15", "0", text(-FACE)]]
    rows += [
        [kind, date, paid, text(-cash), text(cash)]
        for kind, date, paid, cash in (
            ("pre_payment", "2025-04-15", "2025-04-17", first),
            ("amortization", "2025-07-15", "2025-07-15", july),
            ("pre_payment", "2025-10-15", "2025-10-17", last),
        )
    ]
    return rows


def ladder() -> list[dict[str, Any]]:
    """Calendar-year totals of the 6% bullet."""
    coupon = FACE * D("0.06") / 2
    return [
        {
            "year": year,
            "principal_cash": {"amount": text(principal), "currency": "USD"},
            "other_cash": {"amount": text(coupon * count), "currency": "USD"},
        }
        for year, principal, count in ((2025, -FACE, 1), (2026, D(0), 2), (2027, FACE, 1))
    ]


def monthly(annual: Decimal) -> Decimal:
    """Monthly rate with the same survival over a year."""
    return 1 - (1 - annual) ** (D(1) / 12)


def psa(speed: str, month: int) -> Decimal:
    """Monthly prepayment on the PSA ramp."""
    return monthly(D(speed) * D("0.002") * min(month, 30))


def sda(speed: str, month: int) -> Decimal:
    """Monthly default on the SDA curve."""
    peak, floor = D("0.006"), D("0.0003")
    decline = (peak - floor) * min(max(month - 60, 0), 60) / 60
    return monthly(D(speed) * (peak * min(month, 30) / 30 - decline))


def step(rates: tuple[str, ...], month: int) -> Decimal:
    """Annual rate by month, the last one held."""
    return monthly(D(rates[min(month, len(rates)) - 1]))


def cumulative_loss(percent: tuple[str, ...], severity: str, month: int) -> Decimal:
    """Defaults that produce a cumulative loss path, over beginning-of-month survivors."""
    path = [D(0), *(D(loss) / 100 / D(severity) for loss in percent)]
    if month >= len(path):
        return D(0)
    return (path[month] - path[month - 1]) / (1 - path[month - 1])


def timing(total: str, shares: tuple[int, ...], month: int) -> Decimal:
    """Lifetime defaults by year, spread evenly over its months, over survivors."""
    by_month = [D(total) * share / 100 / 12 for share in shares for _ in range(12)]
    if month > len(by_month):
        return D(0)
    return by_month[month - 1] / (1 - sum(by_month[: month - 1]))


def absolute_speed(rate: str, month: int) -> Decimal:
    """Absolute prepayment speed, capped at the whole pool."""
    left = 1 - D(rate) * (month - 1)
    return min(D(rate) / left, D(1)) if left > 0 else D(1)


def table(*rows: Callable[[int], Decimal]) -> list[list[float]]:
    """Evaluate each row at the published months."""
    return [[float(row(month)) for month in MONTHS] for row in rows]


def main() -> None:
    """Write the fixture."""
    fixture = {
        "source": SOURCE,
        "rate_abs_tol": 1e-14,
        "usd_abs_tol": 1e-8,
        "amounts": {
            name: [text(amount) for amount in rows]
            for name, rows in {
                "builder.fixed_bond": bullet([("0.06", "1")] * 4),
                "builder.step_up": bullet([("0.05", "1")] * 2 + [("0.07", "1")] * 2),
                "builder.windows_and_pik_program": bullet([("0.04", "0")] * 2 + [("0.08", "0.5")] * 2),
                "builder.payment_window": bullet([("0.06", "0")] * 2 + [("0.06", "1")] * 2),
                "builder.amortizing_with_fee_and_event": amortizing(),
            }.items()
        },
        "prepayments": prepayments(),
        "ladder": ladder(),
        "mdr": table(
            lambda _: monthly(D("0.03")),
            lambda month: sda("1.5", month),
            lambda _: monthly(D("0.02")),
            lambda month: step(("0.01", "0.02", "0.04"), month),
            lambda month: cumulative_loss(("0.5", "1.5", "2.0"), "0.4", month),
            lambda month: timing("0.1", (15, 30, 30, 15, 10), month),
        ),
        "smm": table(
            lambda _: monthly(D("0.06")),
            lambda month: psa("1.5", month),
            lambda month: psa("1", month),
            lambda month: monthly(D("0.1")) if month > 60 else D(0),
            lambda month: absolute_speed("0.015", month),
            lambda month: step(("0.02", "0.05", "0.08"), month),
        ),
        "recovery_rate": [
            [0.4] * 4,
            [float(1 - D(severity)) for severity in ("0.7", "0.6", "0.55", "0.55")],
        ],
    }
    OUT.write_text(json.dumps(fixture, indent=2) + "\n", encoding="utf-8")


if __name__ == "__main__":
    main()
