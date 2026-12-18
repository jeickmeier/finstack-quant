"""Decimal cashflow worksheet for the pool-backed facility, senior note, revolver and inflation-linked bond.

Run from the repository root with
``uv run --no-sync python -m scripts.golden.reference.facility_reference``.
The script reads no file, imports nothing from the engine and writes nothing; it
prints present values in USD at 48 significant Decimal digits.

Reproduces (all checked to 1e-7 USD by ``PvReference::check``):

- finstack-quant/valuations/tests/instruments/pricing_cases.rs:176  ``SENIOR_NOTE`` = senior note, 6.0% coupon
- finstack-quant/valuations/tests/instruments/pricing_cases.rs:175  ``FACILITY`` = facility, 6.0% coupon
- finstack-quant/valuations/tests/instruments/coupon_strike_inflation_wire_keys.rs:184  floored senior note
  (109_039_473.364_704_4) = senior note, floored pool
- finstack-quant/valuations/tests/instruments/loan_facility_wire_keys.rs:191  ``abf_draws`` = facility with draw
- finstack-quant/valuations/tests/instruments/loan_facility_wire_keys.rs:169  ``rc_base`` = revolver base, ACT/365
- finstack-quant/valuations/tests/instruments/loan_facility_wire_keys.rs:175  ``rc_fixed`` = revolver fixed, ACT/365
- finstack-quant/valuations/tests/instruments/loan_facility_wire_keys.rs:181  ``rc_steps`` = revolver steps, ACT/365
- finstack-quant/valuations/tests/instruments/loan_facility_wire_keys.rs:300  ACT/360 ``rc_base`` = revolver base,
  ACT/360
- finstack-quant/valuations/tests/instruments/loan_facility_wire_keys.rs:302  ACT/360 ``rc_steps`` = revolver steps,
  ACT/360
- finstack-quant/valuations/tests/instruments/loan_facility_wire_keys.rs:363  ``275 bp facility`` = floating
  facility, ACT/365
- finstack-quant/valuations/tests/instruments/coupon_strike_inflation_wire_keys.rs:72  ``inflation_linked_bond``
  (3_359_979.722_766_133) = inflation-linked bond

Printed but not pinned by any of those tests: both 6.5% coupon rows, both
revolver ``edited`` rows (USD 1,000,000 more drawn), the ACT/360 revolver
``fixed`` row (equal to the ACT/365 row, since a fixed coupon projects no index)
and the ACT/360 floating facility.

Conventions, all written into this file rather than read from the catalogue:

- Valuation date 2023-12-28. Discount factors follow the ``USD-OIS`` curve of
  ``finstack-quant/valuations/tests/instruments/pricing-market.json``: knots
  (0, 1), (1, 0.97), (40, 0.3), log-linear in the discount factor, ACT/365F
  time, with the last segment extended.
- Floating coupons project 3-month SOFR from the ``USD-SOFR-3M`` curve of the
  same file, a single log-linear segment from (0, 1) to
  (40.25, 0.20149247013311578); that knot value is copied here as a literal.
  The curve time of an index period is its day count over the ``basis``
  argument: 365 for the catalogue market, 360 for
  ``finstack-quant/valuations/tests/fixtures/revolver_act360.json``. The simple
  rate is quoted ACT/360.
- Pool (``json_examples/asset_backed_facility.json`` and
  ``json_examples/structured_credit.json``): USD 100,000,000 paying 7% ACT/360,
  2% annual default rate and 20% annual prepayment rate applied as quarterly
  survival factors ``0.98 ** 0.25`` and ``0.80 ** 0.25``, 60% recovery paid one
  year after the payment date of the default period. Quarterly periods on the
  closing day of month, payment dates rolled modified-following on the NYSE
  calendar. Pool interest for a period is taken on the average of the opening
  and post-default balances.
- Facility: USD 70,000,000 drawn of USD 80,000,000, 50 bp commitment fee on the
  undrawn amount during the eight revolving quarters, when prepayments and
  recoveries are reinvested in the pool; sixteen quarters in all (revolving end
  2026-01-15 plus the 24-month term-out), and the remaining balance is repaid
  at par in the last. The draw case adds USD 5,000,000 to the balance for the
  whole second period (2024-04-15 to 2024-07-15) and to the pool, with the
  cash paid out on that period's payment date; the test patch dates the draw
  2024-06-15. The floating case pays SOFR + 275 bp with the
  index period built on the QuantLib SOFR calendar: fixing date rolled
  modified-following, spot two business days later, three months to maturity.
- Senior note: one USD 100,000,000 class over forty quarters that takes no
  residual interest and uses principal collections to cover an interest
  shortfall; recoveries still lagged after maturity are discounted on their
  rolled dates. The floored case earns 54.5% on the pool (5000 bp index floor
  plus 450 bp spread), the floor binding in every period.
- Revolver (``json_examples/revolving_credit.json``): commitment USD
  50,000,000, USD 10,000,000 drawn on 2024-01-01, USD 5,000,000 drawn on
  2024-03-01, USD 3,000,000 repaid on 2025-06-01, twelve quarterly ACT/360
  periods on unadjusted dates, SOFR + 250 bp, 25 bp commitment fee, 10 bp
  usage fee, 5 bp facility fee, payment dates rolled modified-following on the
  QuantLib US ``Settlement`` calendar. ``steps`` cuts the commitment to USD
  40,000,000 on 2025-01-01 with a USD 25,000 fee and the margin to 225 bp on
  2025-03-01; ``fixed`` pays 5.75%. The revolver index period is the unadjusted
  accrual period, with no fixing lag.
- Inflation-linked bond (``json_examples/inflation_linked_bond.json``): USD
  1,000,000, 2.5% real coupon paid semiannually on unadjusted 15ths from
  2024-07-15 to 2034-01-15, base index 100, three-month lag with the reference
  index interpolated 14/31 of the way between the two lagged months. The
  ``US-CPI`` curve is linear through (0, 300), (4, 330), (40, 500) on ACT/365F
  time from 2023-10-01. The 14/31 weight is the position of the 15th in
  the coupon months, January and July, both of 31 days. The maturity floor is
  not modelled (the test comment says it is out of the money).

Arithmetic is ``decimal`` at 48 significant digits. Produced with Python 3.14.8
and QuantLib 1.43 (QuantLib supplies calendars and date rolls only).
"""

from datetime import date
from decimal import Decimal, getcontext
from itertools import pairwise

import QuantLib as ql  # type: ignore[import-not-found]  # noqa: N813

getcontext().prec = 48

VALUATION_DATE = date(2023, 12, 28)
NYSE = ql.UnitedStates(ql.UnitedStates.NYSE)
QUARTERLY_DEFAULT_SURVIVAL = Decimal("0.98") ** Decimal(".25")
QUARTERLY_PREPAYMENT_SURVIVAL = Decimal(".80") ** Decimal(".25")
DEFAULT_COUPON = Decimal(".06")
FACILITY_PERIODS = 16
FACILITY_REVOLVING_PERIODS = 8
NOTE_PERIODS = 40
REVOLVER_PERIODS = 12
BOND_COUPONS = 20
CPI_FIRST_SEGMENT_YEARS = 4


def roll(day: date) -> date:
    """Roll ``day`` modified-following on the NYSE calendar."""
    return NYSE.adjust(ql.Date(day.day, day.month, day.year), ql.ModifiedFollowing).to_date()


def discount_factor(day: date) -> Decimal:
    """USD-OIS discount factor to ``day``: log-linear through (0, 1), (1, 0.97), (40, 0.3) on ACT/365F time."""
    years = Decimal((day - VALUATION_DATE).days) / 365
    if years <= 1:
        return Decimal("0.97") ** years
    return Decimal("0.97") * (Decimal(".3") / Decimal(".97")) ** ((years - 1) / 39)


def sofr_index_rate(days: Decimal, basis: int) -> Decimal:
    """Simple ACT/360 3-month SOFR over ``days`` from the forward curve, whose time is ``days / basis``."""
    growth = Decimal("0.20149247013311578") ** (-days / basis / Decimal("40.25"))
    return (growth - 1) * 360 / days


def facility_index_days(period_start: date) -> Decimal:
    """Days in the SOFR index period fixed at ``period_start``: spot two SOFR business days on, three months long."""
    sofr = ql.UnitedStates(ql.UnitedStates.SOFR)
    fixing = sofr.adjust(ql.Date(period_start.day, period_start.month, period_start.year), ql.ModifiedFollowing)
    spot = sofr.advance(fixing, 2, ql.Days)
    maturity = sofr.advance(spot, 3, ql.Months, ql.ModifiedFollowing)
    return Decimal(maturity - spot)


def project(
    abf: bool,
    draw: bool = False,
    floored: bool = False,
    rate: Decimal = DEFAULT_COUPON,
    projection_basis: int | None = None,
) -> Decimal:
    """Present value in USD of the facility (``abf``) or the senior note over the defaulting, prepaying pool.

    ``draw`` adds the USD 5,000,000 second-period draw, ``floored`` makes the
    pool earn 54.5%, ``rate`` is the fixed coupon as a decimal, and
    ``projection_basis`` (365 or 360), when given, replaces the fixed coupon
    with SOFR + 275 bp projected on that curve day basis.
    """
    pool = Decimal("1e8")
    note = Decimal("7e7") if abf else pool
    lagged = {}
    retained = 0
    duration = FACILITY_PERIODS if abf else NOTE_PERIODS
    pv = Decimal(0)
    prev = date(2024, 1, 15 if abf else 1)
    for period in range(1, duration + 1):
        end = date(2024 + period // 4, 1 + 3 * (period % 4), prev.day)
        accrual = Decimal((end - prev).days) / 360
        pay = roll(end)
        drawn = Decimal("5e6") if draw and period == 2 else 0
        note += drawn
        revolving = abf and period <= FACILITY_REVOLVING_PERIODS
        fee = (Decimal("8e7") - note) * Decimal(".005") * accrual if revolving else 0
        if projection_basis is not None:
            index = sofr_index_rate(facility_index_days(prev), projection_basis)
            coupon = note * (index + Decimal(".0275")) * accrual
        else:
            coupon = note * rate * accrual
        pool_rate = Decimal(".545") if floored else Decimal(".07")
        available = pool * accrual * (1 + QUARTERLY_DEFAULT_SURVIVAL) / 2 * pool_rate
        lagged[pay.replace(year=pay.year + 1)] = pool * (1 - QUARTERLY_DEFAULT_SURVIVAL) * Decimal(".6")
        recoveries = sum(lagged.pop(due) for due in sorted(lagged) if due <= pay)
        surviving = pool * QUARTERLY_DEFAULT_SURVIVAL
        if revolving:
            pool = surviving + drawn + retained
            prepaid = 0
            retained = recoveries
            recoveries = 0
        else:
            pool = surviving * QUARTERLY_PREPAYMENT_SURVIVAL if period < duration else 0
            prepaid = surviving - pool + retained
            retained = 0
        principal = min(note, prepaid + recoveries - max(coupon - available, Decimal(0)))
        if abf and period == duration:
            principal = note
        net = coupon + principal + fee - drawn
        pv += net * discount_factor(pay)
        note -= principal
        prev = end
    if not abf:
        for due, amount in lagged.items():
            pv += amount * discount_factor(roll(due))
            note -= amount
    return pv


def revolver(basis: int, fixed: bool = False, steps: bool = False, additional_drawn: Decimal | int = 0) -> Decimal:
    """Lender's net present value in USD of the revolver, with SOFR projected on the ``basis``-day curve clock.

    ``fixed`` pays 5.75% instead of SOFR + margin, ``steps`` applies the
    commitment and margin steps, and ``additional_drawn`` (USD) is added to the
    drawn balance throughout.
    """
    settlement = ql.UnitedStates(ql.UnitedStates.Settlement)
    first = date(2024, 1, 1)
    draw = date(2024, 3, 1)
    limit = date(2025, 1, 1)
    step = date(2025, 3, 1)
    repay = date(2025, 6, 1)
    pv = (
        -(Decimal("10e6") + additional_drawn) * discount_factor(first)
        - Decimal("5e6") * discount_factor(draw)
        + Decimal("3e6") * discount_factor(repay)
    )
    if steps:
        pv += Decimal("25000") * discount_factor(limit)
    start = first
    for period in range(1, REVOLVER_PERIODS + 1):
        end = date(2024 + period // 4, 1 + 3 * (period % 4), 1)
        pay = settlement.adjust(ql.Date(1, end.month, end.year), ql.ModifiedFollowing).to_date()
        days = Decimal((end - start).days)
        index = sofr_index_rate(days, basis)
        dates = [start] + [event for event in (draw, limit, step, repay) if start < event < end] + [end]
        coupon = Decimal(0)
        for left, right in pairwise(dates):
            outstanding = (
                Decimal("10e6") + additional_drawn
                if left < draw
                else Decimal("15e6") + additional_drawn
                if left < repay
                else Decimal("12e6") + additional_drawn
            )
            commitment = Decimal("40e6") if steps and left >= limit else Decimal("50e6")
            margin = Decimal(".0225") if steps and left >= step else Decimal(".025")
            rate = Decimal(".0575") if fixed else index + margin
            fees = (
                Decimal(".0025") * (commitment - outstanding)
                + Decimal(".001") * outstanding
                + Decimal(".0005") * commitment
            )
            coupon += (fees + rate * outstanding) * (right - left).days / 360
        if period == REVOLVER_PERIODS:
            coupon += Decimal("12e6") + additional_drawn
        pv += coupon * discount_factor(pay)
        start = end
    return pv


def project_cpi(month: date) -> Decimal:
    """US-CPI level for ``month``: linear through (0, 300), (4, 330), (40, 500) on ACT/365F time from 2023-10-01."""
    years = Decimal((month - date(2023, 10, 1)).days) / 365
    if years < CPI_FIRST_SEGMENT_YEARS:
        return 300 + Decimal("7.5") * years
    return 330 + (years - 4) * Decimal(170) / 36


def tips() -> Decimal:
    """Present value in USD of the inflation-linked bond's indexed coupons and indexed redemption."""
    pv = 0
    for index in range(1, BOND_COUPONS + 1):
        coupon = date(2024 + index // 2, 7 if index % 2 else 1, 15)
        lag = date(coupon.year if index % 2 else coupon.year - 1, 4 if index % 2 else 10, 1)
        following = lag.replace(month=lag.month + 1)
        cpi = project_cpi(lag) + (project_cpi(following) - project_cpi(lag)) * 14 / 31
        nominal = Decimal(12500) if index < BOND_COUPONS else Decimal(1012500)
        pv += nominal * cpi / 100 * discount_factor(coupon)
    return pv


def main() -> None:
    """Print every present value, one labelled USD amount per line."""
    for abf in [False, True]:
        name = "facility" if abf else "senior note"
        for rate in (".060", ".065"):
            print(f"{name}, fixed coupon {rate} (PV, USD) = {project(abf, rate=Decimal(rate))}")
        variant = "with second-period draw" if abf else "floored pool"
        print(f"{name}, {variant} (PV, USD) = {project(abf, draw=abf, floored=not abf)}")
    for basis in (365, 360):
        clock = f"ACT/{basis} projection clock"
        print(f"revolver base, {clock} (lender NPV, USD) = {revolver(basis)}")
        print(f"revolver steps, {clock} (lender NPV, USD) = {revolver(basis, steps=True)}")
        print(f"revolver fixed, {clock} (lender NPV, USD) = {revolver(basis, fixed=True)}")
        print(f"revolver edited, {clock} (lender NPV, USD) = {revolver(basis, additional_drawn=Decimal('1e6'))}")
    for basis in (365, 360):
        value = project(True, projection_basis=basis)
        print(f"floating facility, SOFR + 275 bp, ACT/{basis} projection clock (PV, USD) = {value}")
    print(f"inflation-linked bond (PV, USD) = {tips()}")


if __name__ == "__main__":
    main()
