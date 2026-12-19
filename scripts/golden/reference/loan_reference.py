"""Decimal cashflow worksheet for the term-loan variants and the levered real-estate DCF.

Run from the repository root with
``uv run --no-sync python -m scripts.golden.reference.loan_reference``.
The script reads no file, imports nothing from the engine and writes nothing; it
prints one present value per case in USD at 48 significant Decimal digits.

Reproduces (all checked to 1e-7 USD by ``PvReference::check``):

- finstack-quant/valuations/tests/instruments/loan_facility_wire_keys.rs:64   ``tl_base``         = ``base``
- finstack-quant/valuations/tests/instruments/loan_facility_wire_keys.rs:70   ``tl_fixed_333``    = ``fixed``
- finstack-quant/valuations/tests/instruments/loan_facility_wire_keys.rs:79   ``tl_amort_orig``   = ``orig``
- finstack-quant/valuations/tests/instruments/loan_facility_wire_keys.rs:88   ``tl_amort_linear`` = ``linear``
- finstack-quant/valuations/tests/instruments/loan_facility_wire_keys.rs:97   ``tl_amort_custom`` = ``custom``
- finstack-quant/valuations/tests/instruments/loan_facility_wire_keys.rs:103  ``tl_upfront``      = ``upfront``
- finstack-quant/valuations/tests/instruments/loan_facility_wire_keys.rs:112  ``tl_margin_steps`` = ``step``
- finstack-quant/valuations/tests/instruments/loan_facility_wire_keys.rs:120  ``tl_makewhole``    = ``makewhole`` (tree mode, deterministic make-whole call on 2026-01-01)
- finstack-quant/valuations/tests/instruments/loan_facility_wire_keys.rs:140  ``tl_ddtl``         = ``ddtl``
- finstack-quant/valuations/tests/instruments/loan_facility_wire_keys.rs:159  ``tl_ddtl_sep``     = ``ddtl_sep``
- finstack-quant/valuations/tests/instruments/loan_facility_wire_keys.rs:267  ``lre_base``        = ``lre``

``makewhole`` prices the term-loan make-whole call at 2026-01-01 (PV of remaining
flows at ``USD-OIS + 50 bp``, floored at 101% of outstanding). Under deterministic
discounting (``hw1f_sigma = 0``), exercising at the earliest call date saves 50 bp
of spread over all remaining periods and reduces lender NPV by USD 100,706.51
relative to ``base``.

Audited contractual details preserved from the production pricers (per ADR 0039):

- ``settlement_days = 2`` (``weekends_only``) shifts ``2023-12-28`` to ``2024-01-01``
  (the issue date). On the discounting path, all future flows are after settlement
  and pre-settlement carry cancels identically: ``df(as_of, settle) * df(settle, pay) == df(as_of, pay)``.
- ``withheld_bp`` (``ddtl``) and ``separate_bp`` (``ddtl_sep``) produce identical
  lender NPV for a given bp (``-(1 - bp)`` vs ``-1 + bp`` on the draw date), while
  emitting distinct ``CFKind`` schedules (verified explicitly in
  ``term_loan_ddtl_oid_policies_distinguish_net_draw_from_gross_draw_plus_fee``).

Conventions, all written into this file rather than read from the catalogue:

- Valuation date 2023-12-28. Discount factors follow the ``USD-OIS`` curve of
  ``finstack-quant/valuations/tests/instruments/pricing-market.json``: knots
  (0, 1), (1, 0.97), (40, 0.3), log-linear in the discount factor, ACT/365F
  time, with the last segment extended.
- Term loan (``json_examples/term_loan.json``): USD 10,000,000, 2024-01-01 to
  2029-01-01, twenty quarterly periods on the 1st, ACT/360 accrual on
  unadjusted period dates, payment dates rolled modified-following on a
  weekends-only calendar (QuantLib ``WeekendsOnly``), fixed 6% (3.33% in
  ``fixed``), 2.5% of the remaining balance repaid each period and the balance
  repaid in period 20. The lender pays the funded amount on the draw date, so
  each value is the lender's net present value.
- The per-case terms mirror the patches listed beside each pin and are
  hard-coded here, not parsed: 1% of original per period; linear over the
  sixteen periods from 2025-01-01; custom repayments of USD 1,000,000 and
  USD 2,000,000 on 2025-01-01 and 2026-01-01; a USD 150,000 upfront fee netted
  from the funded amount; +125 bp margin from 2025-06-01.
- Delayed-draw cases: USD 12,000,000 commitment, one USD 2,000,000 draw on
  2024-06-03 with interest from that date, commitment fee over the first four
  periods (availability to 2025-01-01). ``ddtl``: 150 bp OID, 12.5 bp usage
  fee, 37.5 bp commitment fee on commitment less the drawn amount, commitment
  stepped down to USD 11,000,000 on 2024-09-03. ``ddtl_sep``: 200 bp OID,
  25 bp usage fee, 50 bp commitment fee on commitment less the outstanding
  balance, no step. Both OID policies yield the same net draw-date PV
  (``-(1 - oid)`` vs ``-1 + oid``).
- Real estate (``json_examples/levered_real_estate_equity.json``): five annual
  net operating income amounts of USD 100,000 on 1 January 2026 to 2030,
  discounted at 8% annually compounded on ACT/365F time from 2025-01-01, plus
  a terminal value at a 5.5% capitalization rate discounted from the last date.
  The discount origin 2025-01-01 is the ``asOf`` of this case in
  ``finstack-quant/valuations/tests/instruments/pricing-cases.json``.

Arithmetic is ``decimal`` at 48 significant digits. Produced with Python 3.14.8
and QuantLib 1.43 (QuantLib supplies the weekend roll only).
"""

from datetime import date
from decimal import Decimal, getcontext
from itertools import pairwise
import math

import QuantLib as ql  # type: ignore[import-not-found]

getcontext().prec = 48

VALUATION_DATE = date(2023, 12, 28)
PROPERTY_VALUATION_DATE = date(2025, 1, 1)
DRAW_DATE_DDTL = date(2024, 6, 3)
COMMITMENT_STEP_DATE_DDTL = date(2024, 9, 3)
MARGIN_STEP_DATE = date(2025, 6, 1)
PERIODS = 20
CASES = ["base", "fixed", "orig", "linear", "custom", "upfront", "step", "makewhole", "ddtl", "ddtl_sep"]


def discount_factor(day: date) -> Decimal:
    """USD-OIS discount factor to ``day``: log-linear through (0, 1), (1, 0.97), (40, 0.3) on ACT/365F time."""
    years = Decimal((day - VALUATION_DATE).days) / 365
    if years <= 1:
        return Decimal("0.97") ** years
    return Decimal("0.97") * (Decimal(".3") / Decimal(".97")) ** ((years - 1) / 39)


def payment_date(period_end: date) -> date:
    """Roll the 1st of the period-end month modified-following over weekends only."""
    rolled = ql.WeekendsOnly().adjust(ql.Date(1, period_end.month, period_end.year), ql.ModifiedFollowing)
    return rolled.to_date()


def real_estate() -> Decimal:
    """Property value in USD: five USD 100,000 flows at 8% plus the 5.5% cap-rate terminal value."""
    periods = [Decimal((date(year, 1, 1) - PROPERTY_VALUATION_DATE).days) / 365 for year in range(2026, 2031)]
    return (
        sum(Decimal("1e5") / Decimal("1.08") ** years for years in periods)
        + Decimal("1e5") / Decimal(".055") / Decimal("1.08") ** periods[-1]
    )


def scheduled_repayment(case: str, period: int, principal: Decimal, balance: Decimal, days: int) -> Decimal | int:
    """Principal repaid in ``period`` (USD) before the final-period sweep, by amortization case."""
    if case == "orig":
        return principal / 100
    if case == "linear":
        return principal / 16 if period > 4 else 0
    if case == "custom":
        return {4: Decimal("1e6"), 8: Decimal("2e6")}.get(period, 0)
    return balance * Decimal(".025") if days > 0 else 0


def delayed_draw_fees(
    case: str, period: int, principal: Decimal, balance: Decimal, days: int, left: date, right: date
) -> Decimal:
    """Usage fee on the drawn balance plus, in the first four periods, the commitment fee on the undrawn amount (USD).

    ``principal`` is the first draw (USD 2,000,000) and ``days`` the ACT accrual
    day count from the later of that draw and the period start. ``ddtl`` charges 12.5 bp usage and 37.5 bp commitment fee
    on USD 12,000,000 less the first draw, less a further USD 1,000,000 from
    the 2024-09-03 commitment step; ``ddtl_sep`` charges 25 bp and 50 bp on
    USD 12,000,000 less the outstanding balance. Both accrue ACT/360.
    """
    fees = balance * days * (Decimal(".00125") if case == "ddtl" else Decimal(".0025")) / 360
    if period <= 4:
        fee_rate = Decimal(".00375") if case == "ddtl" else Decimal(".005")
        base_days = Decimal("12e6") * (right - left).days - days * (principal if case == "ddtl" else balance)
        if case == "ddtl":
            base_days -= Decimal("1e6") * max((right - max(COMMITMENT_STEP_DATE_DDTL, left)).days, 0)
        fees += base_days * fee_rate / 360
    return fees


def loan(case: str) -> Decimal:
    """Lender's net present value in USD of the term loan under the named case."""
    dates = [date(2024 + index // 4, 1 + 3 * (index % 4), 1) for index in range(PERIODS + 1)]
    principal = Decimal("1e7")
    draw = dates[0]
    oid = Decimal(0)
    if case.startswith("ddtl"):
        draw = DRAW_DATE_DDTL
        principal = Decimal("2e6")
        oid = Decimal(".015") if case == "ddtl" else Decimal(".02")
    pv = -(principal * (1 - oid) - (Decimal("150000") if case == "upfront" else 0)) * discount_factor(draw)
    balance = principal
    flows: list[tuple[date, Decimal]] = []
    balances_after: dict[date, Decimal] = {}
    for period, (left, right) in enumerate(pairwise(dates), 1):
        pay = payment_date(right)
        days = max((right - max(draw, left)).days, 0)
        rate = Decimal(".0333") if case == "fixed" else Decimal(".06")
        interest = balance * rate * days / 360
        if case == "step":
            interest += balance * Decimal(".0125") * (days if left >= MARGIN_STEP_DATE else 0) / 360
        repaid = scheduled_repayment(case, period, principal, balance, days)
        if period == PERIODS:
            repaid = balance
        fees = Decimal(0)
        if case.startswith("ddtl"):
            fees = delayed_draw_fees(case, period, principal, balance, days, left, right)
        flow = fees + interest + repaid
        flows.append((pay, flow))
        balance -= repaid
        balances_after[right] = balance
    if case == "makewhole":
        exercise_date = date(2026, 1, 1)
        out_at_ex = balances_after[exercise_date]
        pv_rem = sum(
            amt
            * (discount_factor(pay) / discount_factor(exercise_date))
            * Decimal(str(math.exp(-0.005 * (pay - exercise_date).days / 365)))
            for pay, amt in flows
            if pay > exercise_date
        )
        redemption = max(out_at_ex * Decimal("1.01"), pv_rem)
        pv += sum(amt * discount_factor(pay) for pay, amt in flows if pay <= exercise_date)
        pv += redemption * discount_factor(exercise_date)
        return pv
    pv += sum(amt * discount_factor(pay) for pay, amt in flows)
    return pv


def main() -> None:
    """Print the real-estate value and every term-loan case, one USD present value per line."""
    print(f"lre (levered real estate DCF value, USD) = {real_estate()}")
    for case in CASES:
        print(f"{case} (term loan lender NPV, USD) = {loan(case)}")


if __name__ == "__main__":
    main()
