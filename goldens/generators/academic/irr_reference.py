"""Offline 60-digit Decimal references for ``core/tests/golden/data/irr_reference.json``.

Run from the repository root with
``uv run --no-sync python -m goldens.generators.academic.irr_reference``.
The script does not import the engine.

The internal rate of return ``r > -1`` solves ``sum_i C_i (1 + r)^(-t_i) = 0``
(Brealey, Myers and Allen (2020), chapter 5). Periodic IRR places cash
``C_i`` at integer period ``t_i = i``. XIRR places the net cash of each date at
``t_i = (d_i - d_0) / 365`` with ``d_0`` the first date whose net cash is
nonzero, the actual-day / 365 exponent of Microsoft's XIRR definition
(Microsoft (2024)) that record CORE-CONVENTIONS-017 fixes as its only clock.
Same-date cash is netted exactly in Decimal before the time origin is chosen.
Every amount enters as the exact value of its binary64 input.

Roots are found in the log-growth coordinate ``u = ln(1 + r)``: the net present
value ``f(u) = sum_i C_i exp(-t_i u)`` is evaluated with 60-digit Decimal
arithmetic on a uniform grid over each case's declared search interval, and
every sign-changing cell is bisected to ``1e-45``. When several roots exist,
the root closest to a zero rate (smallest ``|r|``, the negative one on a tie)
is selected, the owner convention of 2026-12-20 in record 017. Cases without a
root, or outside the eligibility rules of record 017, record the rejection
message instead of a value.

Tolerances. The engine's Brent solver stops at an absolute log-growth tolerance
of ``1e-12``; the fixture allows ten times that, ``1e-11 * (1 + r)`` in the
rate, plus four binary64 units in the last place of ``r``.

References:
- Brealey, R. A., Myers, S. C. and Allen, F. (2020). *Principles of Corporate Finance* (13th ed.). McGraw-Hill.
- Microsoft (2024). XIRR function, Microsoft Support (formula only, no worked values used).
"""

from __future__ import annotations

import datetime as dt
from decimal import Decimal, localcontext
import json
from pathlib import Path
import sys

PRECISION = 60
OUT = Path("finstack-quant/core/tests/golden/data/irr_reference.json")
MODULE = "goldens.generators.academic.irr_reference"
GRID_STEPS = 4000
BISECT_TOLERANCE = Decimal("1e-45")
LOG_TOLERANCE = 1e-11
EPS = sys.float_info.epsilon

# Each periodic case lists id, cash amounts, log-growth search interval and a description.
PERIODIC = [
    ("investment_one_period", ["-100", "110"], (-2, 2), "Ordinary investment: 10% per period."),
    ("borrowing_one_period", ["100", "-110"], (-2, 2), "Borrowing direction returns the same 10%."),
    ("zero_keeps_its_period", ["-100", "0", "121"], (-2, 2), "A zero amount keeps elapsed time: 10%."),
    ("leading_zero_shifts_origin", ["0", "-100", "110"], (-2, 2), "A leading zero shifts the origin only: 10%."),
    ("annuity_two_periods", ["-100", "60", "60"], (-2, 2), "Two-period annuity (Excel-style IRR input)."),
    ("two_roots_takes_closest", ["-100", "230", "-132"], (-2, 2), "Roots 10% and 20%: 10% is closest to zero."),
    ("alternating_unit_root_zero", ["-1", "1", "-1", "1"], (-2, 2), "Sole admissible root 0."),
    (
        "five_roots_smallest_absolute",
        ["-1", "9.41", "-27.7915", "34.629291", "-18.42559164", "3.46517136"],
        (-2, 2),
        "Roots -52%, -43%, 48%, 63%, 425%: -43% has the smallest |r|.",
    ),
    ("complex_pair_single_real_root", ["-1", "1.08", "-1", "1.08"], (-2, 2), "-(g - 1.08)(g^2 + 1): 8% only."),
    (
        "near_double_root",
        ["-1", "2.2", "-1.2099"],
        (-1, 1),
        "Poorly conditioned pair of roots 9% and 11%: 9% is closest to zero.",
    ),
    ("tiny_rate_cancellation", ["-1000000", "1000001"], (-1, 1), "Large offsetting flows: rate 1e-6."),
    ("long_horizon_thirty_periods", ["-1000"] + ["0"] * 29 + ["5000"], (-1, 1), "Thirty-period growth to 5x."),
    ("distressed_growth_1e_minus_7", ["-100", "1e-5"], (-30, 1), "Growth factor 1e-7: rate -0.9999999."),
    (
        "near_total_loss_unrepresentable",
        ["-100", "1e-10"],
        None,
        "Growth factor 1e-12: binary64 spacing near -1 leaves a 1e-4 relative growth error, above the 1e-8 gate.",
    ),
    ("huge_return", ["-1", "1e300"], (1, 700), "Growth factor 1e300."),
    ("total_wipeout", ["-100", "0"], None, "One nonzero amount: rejected, not -100%."),
    ("no_sign_change_root", ["-100", "100", "-100"], None, "NPV never changes sign: no root."),
    ("all_one_sign", ["-100", "-50"], None, "All payments: rejected."),
]

# Each dated case lists id, (date, amount) rows, log-growth search interval and a description.
DATED = [
    ("one_year_ten_percent", [("2025-01-01", "-100"), ("2026-01-01", "110")], (-2, 2), "365 days: exactly 10%."),
    (
        "leap_year_actual_days",
        [("2024-01-01", "-100"), ("2025-01-01", "110")],
        (-2, 2),
        "366 days on ACT/365F: (1.1)^(365/366) - 1, not 10%.",
    ),
    (
        "leap_day_four_years",
        [("2020-02-29", "-100"), ("2024-02-29", "150")],
        (-2, 2),
        "Four years spanning two leap days (1461 days).",
    ),
    (
        "unsorted_with_same_date_rows",
        [("2025-07-01", "50"), ("2025-01-01", "-100"), ("2025-07-01", "10"), ("2026-01-01", "50")],
        (-2, 2),
        "Unsorted input; the two 1 July rows net to 60 before solving.",
    ),
    (
        "cancelled_first_date_moves_origin",
        [("2024-01-01", "-50"), ("2024-01-01", "50"), ("2025-01-01", "-100"), ("2026-01-01", "110")],
        (-2, 2),
        "The fully cancelled 2024 date is removed before the origin is chosen: 10%.",
    ),
    (
        "borrowing_direction",
        [("2025-01-01", "100"), ("2025-10-01", "-105")],
        (-2, 2),
        "Receipt first, payment later: borrowing cost.",
    ),
    (
        "private_equity_several_sign_changes",
        [
            ("2020-03-15", "-1000"),
            ("2020-11-30", "250"),
            ("2021-06-30", "400"),
            ("2022-02-28", "-300"),
            ("2023-09-15", "1100"),
        ],
        (-2, 2),
        "Capital call between distributions (-, +, +, -, +).",
    ),
    (
        "irregular_five_flows",
        [
            ("2008-01-01", "-10000"),
            ("2008-03-01", "2750"),
            ("2008-10-30", "4250"),
            ("2009-02-15", "3250"),
            ("2009-04-01", "2750"),
        ],
        (-2, 2),
        "Irregular dated receipts after one investment.",
    ),
    (
        "same_date_extreme_components",
        [("2025-01-01", "-1e308"), ("2025-01-01", "1e308"), ("2025-01-01", "1e308"), ("2026-01-01", "-1.1e308")],
        (-2, 2),
        "Same-date components near DBL_MAX net to 1e308: borrowing at 10%.",
    ),
    ("same_date_net_zero_only", [("2025-01-01", "-100"), ("2025-01-01", "100")], None, "Nothing survives netting."),
    (
        "one_surviving_date",
        [("2025-01-01", "-100"), ("2026-01-01", "50"), ("2026-01-01", "-50"), ("2027-01-01", "0")],
        None,
        "Only one nonzero net date survives.",
    ),
]

ERRORS = {
    "near_total_loss_unrepresentable": "IRR root is not representable as a sufficiently accurate finite rate",
    "total_wipeout": "At least two data points are required",
    "no_sign_change_root": "IRR has no root",
    "all_one_sign": "all have one sign",
    "same_date_net_zero_only": "At least two data points are required",
    "one_surviving_date": "At least two data points are required",
}


def npv(terms: list[tuple[Decimal, Decimal]], u: Decimal) -> Decimal:
    """Net present value ``sum C exp(-t u)`` at log growth ``u``."""
    return sum((c * (-t * u).exp() for t, c in terms), Decimal(0))


def roots(terms: list[tuple[Decimal, Decimal]], lo: int, hi: int) -> list[Decimal]:
    """Every sign-changing root of the NPV in ``[lo, hi]``, bisected in log growth."""
    found: list[Decimal] = []
    step = (Decimal(hi) - Decimal(lo)) / GRID_STEPS
    a = Decimal(lo)
    fa = npv(terms, a)
    for k in range(1, GRID_STEPS + 1):
        b = Decimal(lo) + step * k
        fb = npv(terms, b)
        if fb == 0:
            found.append(b)
        elif fa != 0 and (fa > 0) != (fb > 0):
            x, y, fx = a, b, fa
            while y - x > BISECT_TOLERANCE:
                m = (x + y) / 2
                fm = npv(terms, m)
                if fm == 0:
                    x = y = m
                    break
                if (fm > 0) == (fx > 0):
                    x, fx = m, fm
                else:
                    y = m
            found.append((x + y) / 2)
        a, fa = b, fb
    return found


def solve(terms: list[tuple[Decimal, Decimal]], interval: tuple[int, int]) -> Decimal:
    """Root closest to a zero rate, as a 60-digit rate."""
    candidates = [u.exp() - 1 for u in roots(terms, *interval)]
    if not candidates:
        msg = "reference found no root in the declared interval"
        raise ValueError(msg)
    return min(candidates, key=lambda r: (abs(r), r))


def expected(case_id: str, terms: list[tuple[Decimal, Decimal]], interval: tuple[int, int] | None) -> dict:
    """The fixture expectation: a rate with its tolerance, or a rejection message."""
    if interval is None:
        return {"expected_error": ERRORS[case_id]}
    rate = solve(terms, interval)
    value = float(rate)
    tolerance = LOG_TOLERANCE * float(1 + rate) + 4.0 * EPS * abs(value)
    return {"exact_60_digits": str(rate), "expected": {"rate": value, "tolerance": tolerance}}


def periodic_case(case_id: str, amounts: list[str], interval: tuple[int, int] | None, description: str) -> dict:
    """One periodic IRR case; times are integer offsets from the first nonzero amount."""
    exact = [Decimal(float(a)) for a in amounts]
    first = next((i for i, a in enumerate(exact) if a != 0), 0)
    terms = [(Decimal(i - first), a) for i, a in enumerate(exact) if a != 0]
    row = {"id": case_id, "description": description, "cashflows": [float(a) for a in amounts]}
    row.update(expected(case_id, terms, interval))
    return row


def dated_case(case_id: str, flows: list[tuple[str, str]], interval: tuple[int, int] | None, description: str) -> dict:
    """One XIRR case; same-date cash is netted exactly and zero nets are dropped."""
    net: dict[dt.date, Decimal] = {}
    for date, amount in flows:
        day = dt.date.fromisoformat(date)
        net[day] = net.get(day, Decimal(0)) + Decimal(float(amount))
    surviving = sorted((d, c) for d, c in net.items() if c != 0)
    origin = surviving[0][0] if surviving else None
    terms = [(Decimal((d - origin).days) / 365, c) for d, c in surviving]
    row = {
        "id": case_id,
        "description": description,
        "flows": [{"date": date, "amount": float(amount)} for date, amount in flows],
    }
    row.update(expected(case_id, terms, interval))
    return row


def main() -> None:
    """Write the reference fixture."""
    with localcontext() as ctx:
        ctx.prec = PRECISION
        ctx.Emax = 999_999
        ctx.Emin = -999_999
        periodic = [periodic_case(*row) for row in PERIODIC]
        dated = [dated_case(*row) for row in DATED]
    suite = {
        "meta": {
            "suite_id": "irr_reference",
            "description": (
                "Periodic IRR and ACT/365F XIRR roots at 60-digit Decimal precision, the root "
                "closest to a zero rate when several exist, and the rejections of record "
                "CORE-CONVENTIONS-017. Rate tolerances are 1e-11 * (1 + r) plus four binary64 "
                "units in the last place."
            ),
            "reference_source": {
                "name": "NPV root of sum C_i (1 + r)^(-t_i)",
                "vendor": "Brealey, Myers and Allen (2020); Microsoft (2024) XIRR formula",
            },
            "generated": {
                "at": dt.datetime.now(dt.UTC).replace(microsecond=0).isoformat().replace("+00:00", "Z"),
                "by": MODULE,
                "command": f"uv run --no-sync python -m {MODULE}",
            },
            "status": "certified",
            "schema_version": 1,
        },
        "periodic": periodic,
        "dated": dated,
    }
    OUT.write_text(json.dumps(suite, indent=2) + "\n")


if __name__ == "__main__":
    main()
