"""Parameter-driven reference calculations for the ABS and CLO structured-credit regression fixtures.

Run from the repository root with
``uv run --no-sync python -m scripts.golden.reference.regression_structured_credit``
(imports ``regression_ir`` for the swap-curve bootstrap).

The script reads each fixture's market envelope, fixings, pool assets, accounts,
recovery specification, tranche balances/coupons, waterfall schedule terms, and
quoted dirty market price directly from the JSON specification. It checks
expected fields without importing the engine and writes nothing. Exits non-zero
when any field fails its fixture tolerance.

Reproduces (10 fields in 2 fixtures, all under
``finstack-quant/valuations/tests/golden/data/pricing/regression_goldens/``):

- ``structured_credit/abs_credit_card_senior.json``: npv, expected_loss, dv01, z_spread, cs01
- ``structured_credit/clo_mezzanine_base_case.json``: npv, expected_loss, dv01, z_spread, cs01

Conventions:
- Curves: the discount (``USD-SOFR-DISC``) and three-month projection
  (``SOFR-3M``) curves are bootstrapped by ``regression_ir`` from the fixture's
  20 rate quotes; past fixings come from ``FIXING:SOFR-3M``.
- Waterfall: monthly ACT/360 periods anchored to the last contractual schedule
  date on or before ``valuation_date`` through the collateral maturity, paid
  modified following on the specified calendar. Constant monthly mortality
  (MDR) and prepayment (SMM) on performing assets, with recoveries arriving after
  ``recovery_lag`` months. Note interest outranks principal and draws from the
  reserve account on shortfalls; terminal excess spread and lagging recovery
  claims settle per ABS vs CLO deal type.
- Metrics: ``npv`` discounts on the solved discount curve; ``dv01`` shifts both
  discount and projection zero rates together by +/-1 bp (continuous ACT/365F);
  ``z_spread`` solves the continuous ACT/365F zero-rate spread matching the
  fixture's independent quoted dirty price (56-step bisection, residual check);
  ``cs01`` is the 1 bp forward spread difference at ``z_spread``.

Produced with Python 3.14.8, QuantLib 1.43, NumPy 2.5.1 (via ``regression_ir``).
QuantLib supplies calendars and date arithmetic only.
"""

from dataclasses import dataclass
import json
from math import fsum

import QuantLib as ql  # type: ignore[import-not-found]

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

ONE_BASIS_POINT = 0.0001
BISECTION_LOWER = -0.20
BISECTION_UPPER = 0.30
BISECTION_ITERATIONS = 60


@dataclass(frozen=True)
class DealSpec:
    """Structured-credit waterfall and collateral parameters parsed from a golden JSON fixture."""

    deal_type: str
    valuation_date: ql.Date
    first_accrual_start: ql.Date
    prepayment_end: ql.Date
    periods: int
    calendar: ql.Calendar
    reserve: float
    note_balance: float
    pool_balance: float
    historical_recovery_date: ql.Date
    historical_recovery: float
    monthly_default_rate: float
    monthly_prepayment_rate: float
    recovery_rate: float
    recovery_lag_months: int
    past_fixing: float
    collateral_margin: float
    collateral_reset_lag: int
    note_margin: float
    note_reset_lag: int
    first_period_principal: float
    trapped_excess_spread: float
    quoted_dirty_price: float


def parse_ql_date(iso_date: str) -> ql.Date:
    """Parse ``YYYY-MM-DD`` to a QuantLib ``Date``."""
    year, month, day = (int(part) for part in iso_date.split("-"))
    return ql.Date(day, month, year)


def parse_calendar(calendar_id: str) -> ql.Calendar:
    """Map fixture calendar identifier to QuantLib calendar."""
    mapping = {
        "nyse": NYSE,
        "usny": ql.UnitedStates(ql.UnitedStates.FederalReserve),
    }
    if calendar_id.lower() not in mapping:
        raise ValueError(f"Unsupported calendar_id: {calendar_id}")
    return mapping[calendar_id.lower()]


def parse_deal_spec(fixture: dict) -> DealSpec:
    """Extract all structured-credit deal, collateral, tranche, and market quote inputs from JSON."""
    envelope = fixture["market"]["envelope"]
    val_date = parse_ql_date(fixture["metadata"]["valuation_date"])
    spec = fixture["instrument"]["instrument"]["spec"]
    pool = spec["pool"]

    # Historical fixing on or before valuation_date
    fixing_entries = [
        item for item in envelope["market_data"] if item["kind"] == "fixing_series" and item["id"] == "FIXING:SOFR-3M"
    ]
    if not fixing_entries:
        raise ValueError("Missing FIXING:SOFR-3M fixing_series in market_data")
    observations = [
        (parse_ql_date(d), float(val)) for d, val in fixing_entries[0]["observations"] if parse_ql_date(d) <= val_date
    ]
    observations.sort(key=lambda pair: pair[0])
    past_fixing = observations[-1][1]

    # Separate active performing collateral vs already-defaulted collateral
    active_assets = [a for a in pool["assets"] if not a["defaulted"]]
    defaulted_assets = [a for a in pool["assets"] if a["defaulted"]]
    if len(active_assets) != 1 or len(defaulted_assets) != 1:
        raise ValueError("Expected one active and one defaulted pool asset")
    active = active_assets[0]
    defaulted = defaulted_assets[0]

    recovery_spec = spec["recovery_spec"]
    recovery_lag_months = int(recovery_spec["recovery_lag"])
    recovery_rate = float(recovery_spec["rate"])
    default_date = parse_ql_date(defaulted["default_date"])
    historical_recovery_date = default_date + ql.Period(recovery_lag_months, ql.Months)
    historical_recovery = float(defaulted["recovery_amount"]["amount"])

    # Anchor accrual start at the latest contractual schedule date on or before valuation_date
    deal_freq = spec["frequency"]
    if deal_freq["unit"] != "months":
        raise ValueError(f"Unsupported deal frequency unit: {deal_freq['unit']}")
    step_months = int(deal_freq["count"])
    anchor = parse_ql_date(spec["first_payment_date"])
    while anchor + ql.Period(step_months, ql.Months) <= val_date:
        anchor = anchor + ql.Period(step_months, ql.Months)
    first_accrual_start = anchor
    prepayment_end = parse_ql_date(active["maturity"])

    # Count monthly periods from first_accrual_start to collateral maturity
    periods = 0
    cursor = first_accrual_start
    while cursor < prepayment_end:
        cursor = cursor + ql.Period(step_months, ql.Months)
        periods += 1
    if cursor != prepayment_end:
        raise ValueError(f"Collateral maturity {prepayment_end} is not aligned with {first_accrual_start}")

    # Tranche current balance and senior floating margin
    tranches = spec["tranches"]["tranches"]
    note_balance = fsum(float(t["current_balance"]["amount"]) for t in tranches)
    senior_tranches = [t for t in tranches if t["seniority"] == "senior"]
    if len(senior_tranches) != 1:
        raise ValueError("Expected single senior tranche")
    senior_coupon = senior_tranches[0]["coupon"]["floating"]
    note_margin = float(senior_coupon["spread_bp"]) / 10_000.0
    note_reset_lag = int(senior_coupon["reset_lag_days"])

    quote = float(spec["instrument_pricing_overrides"]["market_quotes"]["quoted_dirty_price_currency"])

    return DealSpec(
        deal_type=spec["deal_type"],
        valuation_date=val_date,
        first_accrual_start=first_accrual_start,
        prepayment_end=prepayment_end,
        periods=periods,
        calendar=parse_calendar(spec["calendar_id"]),
        reserve=float(pool["reserve_account"]["amount"]),
        note_balance=note_balance,
        pool_balance=float(active["balance"]["amount"]),
        historical_recovery_date=historical_recovery_date,
        historical_recovery=historical_recovery,
        monthly_default_rate=float(active["mdr_override"]),
        monthly_prepayment_rate=float(active["smm_override"]),
        recovery_rate=recovery_rate,
        recovery_lag_months=recovery_lag_months,
        past_fixing=past_fixing,
        collateral_margin=float(active["spread_bp"]) / 10_000.0,
        collateral_reset_lag=int(active["reset_lag_days"]),
        note_margin=note_margin,
        note_reset_lag=note_reset_lag,
        first_period_principal=float(pool["collection_account"]["amount"]),
        trapped_excess_spread=float(pool["excess_spread_account"]["amount"]),
        quoted_dirty_price=quote,
    )


def calibration_inputs(fixture: dict) -> tuple:
    """Extract valuation date, calibration steps, quote sets, and rate quotes for curve validation."""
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


def solved_curves(fixtures: dict[str, dict]) -> dict:
    """Solve the shared curves after verifying each fixture matches the swap fixture's rate quotes."""
    swap_fixture, market = load_swap_market()
    for name, fixture in fixtures.items():
        if calibration_inputs(fixture) != calibration_inputs(swap_fixture):
            raise ValueError(f"Calibration inputs mismatch in {name}")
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
    deal: DealSpec,
    curves: dict,
    discount_shift: float = 0.0,
    projection_shift: float = 0.0,
    spread: float = 0.0,
) -> tuple[float, float]:
    """Build the deal's cashflow ledger from ``DealSpec`` and return ``(pv, expected_loss)``."""
    reserve = deal.reserve
    senior = deal.note_balance
    claims = [(deal.historical_recovery_date, deal.historical_recovery)]
    flows = []
    arrears = 0.0
    payment = deal.first_accrual_start
    mdr = deal.monthly_default_rate
    default_survival = 1.0 - mdr
    smm = deal.monthly_prepayment_rate
    prepay_survival = 1.0 - smm
    loss_severity = 1.0 - deal.recovery_rate

    for period in range(deal.periods):
        start = deal.first_accrual_start + ql.Period(period, ql.Months)
        end = deal.first_accrual_start + ql.Period(period + 1, ql.Months)
        payment = deal.calendar.adjust(end, ql.ModifiedFollowing)
        balance = deal.pool_balance * (default_survival * prepay_survival) ** period

        fixing = WEEKENDS_ONLY.advance(start, -deal.collateral_reset_lag, ql.Days)
        index = (
            deal.past_fixing
            if fixing < deal.valuation_date
            else forward_rate(curves, fixing, fixing + ql.Period(3, ql.Months), projection_shift)
        )
        coupon = balance * (1.0 - 0.5 * mdr) * (index + deal.collateral_margin) * (end - start) / 360.0
        principal = balance * default_survival * (smm if end < deal.prepayment_end else 1.0)
        claims.append((
            payment + ql.Period(deal.recovery_lag_months, ql.Months),
            balance * mdr * deal.recovery_rate,
        ))
        principal += fsum(amount for due, amount in claims if due <= payment)
        claims = [(due, amount) for due, amount in claims if due > payment]
        if period == 0:
            principal += deal.first_period_principal

        reset = SOFR_AND_FED.advance(start, -deal.note_reset_lag, ql.Days)
        index_start = SOFR.advance(reset, deal.note_reset_lag, ql.Days)
        index_end = SOFR.advance(index_start, 3, ql.Months, ql.ModifiedFollowing)
        note_index = (
            deal.past_fixing
            if reset < deal.valuation_date
            else forward_rate(curves, index_start, index_end, projection_shift)
        )
        debt = senior * (note_index + deal.note_margin) * (end - start) / 360.0 + arrears
        drawn = min(reserve, max(0.0, debt - coupon))
        reserve -= drawn
        interest = coupon + drawn
        senior -= max(0.0, principal - max(0.0, debt - interest))
        arrears = max(0.0, debt - interest - principal)
        flows.append((payment, principal + interest))

    flows.append((payment, deal.trapped_excess_spread))
    senior -= max(0.0, deal.trapped_excess_spread - arrears)
    for due, amount in claims:
        flows.append((deal.calendar.adjust(due, ql.ModifiedFollowing), amount))
        senior -= amount

    if deal.deal_type == "abs":
        net_loss = (
            deal.pool_balance
            * mdr
            * loss_severity
            * (1.0 - (default_survival * prepay_survival) ** deal.periods)
            / (1.0 - default_survival * prepay_survival)
        )
        expected_loss = (
            deal.note_balance - deal.pool_balance - deal.historical_recovery - deal.first_period_principal + net_loss
        )
    elif deal.deal_type == "clo":
        expected_loss = senior
    else:
        raise ValueError(f"Unsupported deal_type: {deal.deal_type}")

    market: SwapMarket = curves["market"]
    present_value = fsum(
        cash * curve_discount(curves["discount"], market.base, day, discount_shift + spread) for day, cash in flows
    )
    return present_value, expected_loss


def solve_spread(deal: DealSpec, curves: dict, quoted: float) -> float:
    """Solve continuous Z-spread (decimal) matching ``quoted`` dirty price, with residual guard."""
    lower, upper = BISECTION_LOWER, BISECTION_UPPER
    pv_lo = deal_value(deal, curves, spread=lower)[0]
    pv_hi = deal_value(deal, curves, spread=upper)[0]
    if not (pv_hi <= quoted <= pv_lo):
        raise AssertionError(f"Quoted price {quoted} outside bracket PV [{pv_hi}, {pv_lo}]")
    for _ in range(BISECTION_ITERATIONS):
        middle = 0.5 * (lower + upper)
        if deal_value(deal, curves, spread=middle)[0] > quoted:
            lower = middle
        else:
            upper = middle
    spread = 0.5 * (lower + upper)
    residual = abs(deal_value(deal, curves, spread=spread)[0] - quoted)
    if residual > 1e-6:
        raise AssertionError(f"Z-spread root residual too large: {residual:.3e}")
    return spread


def central_dv01(deal: DealSpec, curves: dict, discount_shift: float, projection_shift: float) -> float:
    """Central difference PV sensitivity per 1 bp parallel zero-rate shift (USD)."""
    return (
        deal_value(deal, curves, discount_shift, projection_shift)[0]
        - deal_value(deal, curves, -discount_shift, -projection_shift)[0]
    ) / 2.0


def main() -> None:
    """Recompute both fixtures from their deal parameters and print comparison rows."""
    fixtures = {name: load_fixture(FIXTURE_FOLDER + name) for name in FIXTURE_NAMES}
    curves = solved_curves(fixtures)
    print(f"QuantLib version {ql.__version__}")
    rows = []
    for name, fixture in fixtures.items():
        deal = parse_deal_spec(fixture)
        npv, expected_loss = deal_value(deal, curves)
        spread = solve_spread(deal, curves, deal.quoted_dirty_price)
        cs01 = deal_value(deal, curves, spread=spread + ONE_BASIS_POINT)[0] - deal_value(deal, curves, spread=spread)[0]
        dv01 = central_dv01(deal, curves, ONE_BASIS_POINT, ONE_BASIS_POINT)
        print(
            f"{name}: quoted={deal.quoted_dirty_price!r} -> "
            f"npv={npv!r}, expected_loss={expected_loss!r}, dv01={dv01!r}, "
            f"z_spread={spread!r}, cs01={cs01!r}"
        )
        computed = {
            "npv": npv,
            "expected_loss": expected_loss,
            "dv01": dv01,
            "z_spread": spread,
            "cs01": cs01,
        }
        rows.extend(compare_fixture(fixture, computed))
    print_comparison(rows, EXPECTED_FIELD_COUNT)


if __name__ == "__main__":
    main()
