"""Hand-built reference values for the ABS and CLO structured-credit regression fixtures.

Run from the repository root with
``uv run --no-sync python -m scripts.golden.reference.regression_structured_credit``
(the module imports its sibling ``regression_ir`` for the curve solve).

The script recomputes the stored metrics without the engine and prints one row
per expected field. A fixture's ``expected`` and ``tolerances`` blocks are read
only to print that final comparison; no calculation uses them. Nothing is
written. The script exits non-zero when a field fails.

Reproduces (10 fields in 2 fixtures, all under
``finstack-quant/valuations/tests/golden/data/pricing/regression_goldens/``):

- ``structured_credit/abs_credit_card_senior.json``: npv, expected_loss, dv01, z_spread, cs01
- ``structured_credit/clo_mezzanine_base_case.json``: npv, expected_loss, dv01, z_spread, cs01

Limits of what these rows show

- One hand-built cashflow ledger serves both fixtures. ``npv``, ``dv01``,
  ``z_spread`` and ``cs01`` are the same numbers for the ABS and the CLO; only
  ``expected_loss`` differs between them.
- Most deal terms are hard-coded constants that mirror the fixture spec rather
  than being read from it: balances, the collateral coupon margin, default,
  prepayment and recovery rates, the recovery lag, the reserve, the dates and
  the note margin are the module constants below. From each fixture the script
  reads only the calibration inputs (to check they match the swap fixture's)
  and the quoted dirty price. If a fixture's deal terms change, this script
  will not follow.
- ``z_spread = 0.10`` is circular. The quoted dirty price in each fixture is
  itself this ledger's cashflow PV at a 1,000 bp spread (the script prints the
  two side by side), so solving the spread from that quote returns 1,000 bp by
  construction and confirms the root finder only.
- ``cs01`` is one-sided (value at spread + 1bp less value at spread) while
  ``dv01`` is a central difference.

Method and conventions

- Curves: the discount and three-month projection curves are solved by
  ``regression_ir`` from the swap fixture's 20 quotes. The two fixtures name
  those curves ``USD-SOFR-DISC`` and ``SOFR-3M``; the script relabels those
  identifiers only and checks the valuation date, calibration steps, quote
  sets and rate quotes are otherwise identical.
- Ledger: 45 monthly periods from 2026-04-01, paid modified following on the
  NYSE calendar, interest ACT/360. Collateral pays a three-month forward plus
  a margin; a constant monthly default rate is applied, then prepayment on the
  survivors, with recoveries received after a lag. A note-interest shortfall is
  met from a reserve, and note interest outranks principal.
- ``npv`` discounts the ledger on the solved discount curve. ``dv01`` moves the
  discount and projection zero rates together by +/-1bp (continuous ACT/365).
  The z-spread is a parallel continuous ACT/365 zero-rate spread.

Other hard-coded choices: bisection on [-0.20, 0.30] with 54 halvings for the
z-spread; index fixings before the valuation date are set to 4.05%.

Tool versions the numbers were produced with: Python 3.14.8, QuantLib 1.43,
NumPy 2.5.1 (NumPy is used by ``regression_ir`` only). QuantLib supplies
calendars and date arithmetic only.
"""

import json
from math import fsum

import QuantLib as ql  # type: ignore[import-not-found]  # noqa: N813

from scripts.golden.reference.regression_ir import (
    SwapMarket,
    bootstrap_discount_curve,
    bootstrap_projection_curve,
    compare_fixture,
    curve_discount,
    load_fixture,
    load_swap_market,
    print_comparison,
)

FIXTURE_NAMES = ("abs_credit_card_senior", "clo_mezzanine_base_case")
FIXTURE_FOLDER = "structured_credit/"
EXPECTED_FIELD_COUNT = 10
CURVE_ALIASES = {"USD-SOFR-DISC": "USD-OIS", "SOFR-3M": "USD-SOFR-3M"}

NYSE = ql.UnitedStates(ql.UnitedStates.NYSE)
WEEKENDS_ONLY = ql.WeekendsOnly()
SOFR = ql.UnitedStates(ql.UnitedStates.SOFR)
SOFR_AND_FED = ql.JointCalendar(SOFR, ql.UnitedStates(ql.UnitedStates.FederalReserve))
BASE = ql.Date(30, 4, 2026)
FIRST_ACCRUAL_START = ql.Date(1, 4, 2026)
PREPAYMENT_END = ql.Date(1, 1, 2030)
HISTORICAL_RECOVERY_DATE = ql.Date(1, 1, 2027)

ONE_BASIS_POINT = 0.0001
PERIODS = 45
RESERVE = 100000
NOTE_BALANCE = 43e6
POOL_BALANCE = 12e6
HISTORICAL_RECOVERY = 1e6
MONTHLY_DEFAULT_RATE = 0.0042
MONTHLY_DEFAULT_SURVIVAL = 0.9958
MONTHLY_PREPAYMENT_RATE = 0.0123
MONTHLY_PREPAYMENT_SURVIVAL = 0.9877
RECOVERY_RATE = 0.42
LOSS_SEVERITY = 0.58
RECOVERY_LAG_MONTHS = 9
PAST_FIXING = 0.0405
COLLATERAL_MARGIN = 0.035
NOTE_MARGIN = 0.015
FIRST_PERIOD_PRINCIPAL = 250000
TRAPPED_EXCESS_SPREAD = 75000
QUOTE_SPREAD = 0.10
BISECTION_LOWER = -0.20
BISECTION_UPPER = 0.30
BISECTION_ITERATIONS = 54


def calibration_inputs(fixture: dict) -> tuple:
    """A fixture's valuation date, calibration steps, quote sets and rate quotes.

    USD-OIS and USD-SOFR-3M are named USD-SOFR-DISC and SOFR-3M in the two
    structured-credit envelopes. Only those identifiers are relabelled, so that
    curve roles and links, dates, conventions and the 20 quotes can be compared.

    Raises:
        ValueError: When the plan carries a setting other than ``fx``.
    """
    envelope = fixture["market"]["envelope"]
    steps = json.loads(json.dumps(envelope["plan"]["steps"]))
    for step in steps:
        for key in ("id", "curve_id", "discount_curve_id"):
            if key in step:
                step[key] = CURVE_ALIASES.get(step[key], step[key])
        if "overnight_projection" in step:
            link = step["overnight_projection"]
            label = link["projection_curve_id"]
            link["projection_curve_id"] = CURVE_ALIASES.get(label, label)
    if set(envelope["plan"]["settings"]) - {"fx"}:
        raise ValueError("calibration plan carries settings other than fx")
    return (
        fixture["metadata"]["valuation_date"],
        steps,
        envelope["plan"]["quote_sets"],
        [item for item in envelope["market_data"] if item["kind"] == "rate_quote"],
    )


def solved_curves() -> dict:
    """Solve the shared curves after checking both fixtures carry the swap fixture's calibration inputs.

    Returns:
        The valuation date and the solved discount and projection curves.

    Raises:
        ValueError: When a fixture's calibration inputs differ from the swap fixture's.
    """
    swap_fixture, market = load_swap_market()
    for name in FIXTURE_NAMES:
        if calibration_inputs(load_fixture(FIXTURE_FOLDER + name)) != calibration_inputs(swap_fixture):
            raise ValueError(name)
    discount = bootstrap_discount_curve(market)
    return {"market": market, "discount": discount, "projection": bootstrap_projection_curve(discount, market)}


def forward_rate(curves: dict, start: ql.Date, end: ql.Date, shift: float) -> float:
    """Simple ACT/360 forward between two dates on the projection curve under a zero-rate shift (decimal)."""
    market: SwapMarket = curves["market"]
    return (
        (
            curve_discount(curves["projection"], market.base, start, shift)
            / curve_discount(curves["projection"], market.base, end, shift)
            - 1
        )
        * 360
        / (end - start)
    )


def deal_value(
    curves: dict, discount_shift: float = 0, projection_shift: float = 0, spread: float = 0
) -> tuple[float, float, float]:
    """Build the cashflow ledger and value it.

    Args:
        curves: Output of ``solved_curves``.
        discount_shift: Parallel move of the discount zero rate, decimal.
        projection_shift: Parallel move of the projection zero rate, decimal.
        spread: Z-spread added to the discount zero rate, decimal.

    Returns:
        ``(pv, abs_loss, clo_loss)``: the ledger's present value in USD, the ABS
        terminal principal shortfall and the CLO note balance left unpaid.
    """
    reserve = RESERVE
    senior = NOTE_BALANCE
    # The historical default has USD 1m outstanding recovery only.
    claims = [(HISTORICAL_RECOVERY_DATE, HISTORICAL_RECOVERY)]
    flows = []
    arrears = 0
    payment = FIRST_ACCRUAL_START
    for period in range(PERIODS):
        start = FIRST_ACCRUAL_START + ql.Period(period, ql.Months)
        end = FIRST_ACCRUAL_START + ql.Period(period + 1, ql.Months)
        payment = NYSE.adjust(end, ql.ModifiedFollowing)
        # Constant monthly mortality 0.42%, then 1.23% prepayment on survivors.
        balance = POOL_BALANCE * (MONTHLY_DEFAULT_SURVIVAL * MONTHLY_PREPAYMENT_SURVIVAL) ** period
        fixing = WEEKENDS_ONLY.advance(start, -2, ql.Days)
        index = (
            PAST_FIXING
            if fixing < BASE
            else forward_rate(curves, fixing, fixing + ql.Period(3, ql.Months), projection_shift)
        )
        coupon = balance * (1 - MONTHLY_DEFAULT_RATE / 2) * (index + COLLATERAL_MARGIN) * (end - start) / 360
        principal = balance * MONTHLY_DEFAULT_SURVIVAL * (MONTHLY_PREPAYMENT_RATE if end < PREPAYMENT_END else 1)
        claims.append((
            payment + ql.Period(RECOVERY_LAG_MONTHS, ql.Months),
            balance * MONTHLY_DEFAULT_RATE * RECOVERY_RATE,
        ))
        principal += fsum(amount for due, amount in claims if due <= payment)
        claims = [(due, amount) for due, amount in claims if due > payment]
        if period == 0:
            principal += FIRST_PERIOD_PRINCIPAL
        # Quarterly term benchmark, monthly actual/360 payment.
        reset = SOFR_AND_FED.advance(start, -2, ql.Days)
        index_start = SOFR.advance(reset, 2, ql.Days)
        index_end = SOFR.advance(index_start, 3, ql.Months, ql.ModifiedFollowing)
        note_index = PAST_FIXING if reset < BASE else forward_rate(curves, index_start, index_end, projection_shift)
        debt = senior * (note_index + NOTE_MARGIN) * (end - start) / 360 + arrears
        drawn = min(reserve, max(0, debt - coupon))
        reserve -= drawn
        interest = coupon + drawn
        # CLO senior coupons outrank principal. No junior cash claims.
        senior -= max(0, principal - max(0, debt - interest))
        arrears = max(0, debt - interest - principal)
        flows.append((payment, principal + interest))
    # Trapped excess spread remaining at deal end. ABS consumes this in
    # arrears. CLO uses it to pay senior par after servicing any arrears.
    flows.append((payment, TRAPPED_EXCESS_SPREAD))
    senior -= max(0, TRAPPED_EXCESS_SPREAD - arrears)
    for due, amount in claims:
        flows.append((NYSE.adjust(due, ql.ModifiedFollowing), amount))
        senior -= amount
    # ABS principal is restricted. Its terminal shortfall is initial face
    # minus available principal including all claims, net of future losses.
    net_loss = (
        POOL_BALANCE
        * MONTHLY_DEFAULT_RATE
        * LOSS_SEVERITY
        * (1 - (MONTHLY_DEFAULT_SURVIVAL * MONTHLY_PREPAYMENT_SURVIVAL) ** PERIODS)
        / (1 - MONTHLY_DEFAULT_SURVIVAL * MONTHLY_PREPAYMENT_SURVIVAL)
    )
    abs_loss = NOTE_BALANCE - POOL_BALANCE - HISTORICAL_RECOVERY - FIRST_PERIOD_PRINCIPAL + net_loss
    market: SwapMarket = curves["market"]
    present_value = fsum(
        cash * curve_discount(curves["discount"], market.base, day, discount_shift + spread) for day, cash in flows
    )
    return present_value, abs_loss, senior


def solve_spread(curves: dict, quoted: float) -> float:
    """Z-spread (decimal) at which the ledger's PV equals ``quoted``, by 54 halvings of [-0.20, 0.30]."""
    lower, upper = BISECTION_LOWER, BISECTION_UPPER
    for _ in range(BISECTION_ITERATIONS):
        middle = (lower + upper) / 2
        if deal_value(curves, spread=middle)[0] > quoted:
            lower = middle
        else:
            upper = middle
    return (lower + upper) / 2


def central_dv01(curves: dict, discount_shift: float, projection_shift: float) -> float:
    """Half the PV difference between the given zero-rate shifts and their negatives (USD)."""
    return (
        deal_value(curves, discount_shift, projection_shift)[0]
        - deal_value(curves, -discount_shift, -projection_shift)[0]
    ) / 2


def main() -> None:
    """Recompute both fixtures and print the comparison table."""
    curves = solved_curves()
    print(f"QuantLib version {ql.__version__}")
    npv, abs_loss, clo_loss = deal_value(curves)
    print(f"ledger DV01, discount curve only (USD per bp) {central_dv01(curves, ONE_BASIS_POINT, 0)!r}")
    print(f"ledger DV01, projection curve only (USD per bp) {central_dv01(curves, 0, ONE_BASIS_POINT)!r}")
    rows = []
    for name, loss in (("abs_credit_card_senior", abs_loss), ("clo_mezzanine_base_case", clo_loss)):
        fixture = load_fixture(FIXTURE_FOLDER + name)
        quote = fixture["instrument"]["instrument"]["spec"]["instrument_pricing_overrides"]["market_quotes"][
            "quoted_dirty_price_currency"
        ]
        spread = solve_spread(curves, quote)
        print(f"{name}: ledger PV at 1000 bp spread (USD) {deal_value(curves, spread=QUOTE_SPREAD)[0]!r}")
        print(f"{name}: quoted dirty price, fixture input (USD) {quote!r}")
        computed = {
            "npv": npv,
            "expected_loss": loss,
            "dv01": central_dv01(curves, ONE_BASIS_POINT, ONE_BASIS_POINT),
            "z_spread": spread,
            "cs01": deal_value(curves, spread=spread + ONE_BASIS_POINT)[0] - deal_value(curves, spread=spread)[0],
        }
        rows.extend(compare_fixture(fixture, computed))
    print_comparison(rows, EXPECTED_FIELD_COUNT)


if __name__ == "__main__":
    main()
