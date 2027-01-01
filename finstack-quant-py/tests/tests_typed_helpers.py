"""Shared canonical-example factories for typed-instrument tests.

Each ``build_*`` function constructs the canonical typed instance for one
instrument family, reused by the per-family test modules (Tasks 2-7) and by
the cross-instrument round-trip matrix
(``test_typed_instruments_roundtrip.py``, Task 9) so every instrument's
example is defined exactly once.

Not a pytest module: the filename does not match ``python_files`` in
``pyproject.toml`` (``test_*.py`` / ``*_test.py``), so pytest never collects
it directly; it is only ever imported.
"""

from __future__ import annotations

from collections.abc import Sequence
import datetime
import json
from pathlib import Path
from typing import TYPE_CHECKING, Any

from finstack_quant.core.currency import Currency
from finstack_quant.core.dates import DayCount, Tenor
from finstack_quant.core.market_data import DiscountCurve, ForwardCurve, MarketContext
from finstack_quant.core.money import Money
from finstack_quant.valuations.instruments import (
    AssetPool,
    CapFloor,
    CdsIndex,
    CdsTranche,
    ConvertibleBond,
    CreditDefaultSwap,
    EquityOption,
    FixedLegSpec,
    FloatLegSpec,
    FxForward,
    FxOption,
    InterestRateSwap,
    PremiumLegSpec,
    ProtectionLegSpec,
    RepLine,
    StandardDealParams,
    StructuredCredit,
    Swaption,
    Tranche,
    TrancheStructure,
)

if TYPE_CHECKING:
    from finstack_quant._wire.valuations import TrancheSchedule, TrancheSettlement

TRANCHE_SCHEDULE: TrancheSchedule = {
    "type": "quarterly",
    "first_accrual_day": "2024-06-20",
    "calendar_id": "weekends_only",
}
TRANCHE_SETTLEMENT: TrancheSettlement = {
    "protection": {"type": "civil_day"},
    "include_today": True,
    "quote": {"type": "dirty"},
    "claims": {"type": "scheduled"},
    "limits": {
        "normalized_tolerance": 1e-8,
        "max_depth": 20,
        "max_factor_evaluations": 100_000_000,
        "max_state_visits": 20_000_000_000,
        "grid_step": 0.001,
    },
}

_STRUCTURED_CREDIT_FIXTURE = (
    Path(__file__).resolve().parents[2]
    / "finstack-quant"
    / "valuations"
    / "tests"
    / "instruments"
    / "json_examples"
    / "structured_credit.json"
)


def projection_curve(
    curve_id: str,
    base_date: datetime.date | str,
    zero_rates: Sequence[tuple[float, float]],
    *,
    day_count: str = "act_360",
    index_tenor: str = "3M",
) -> ForwardCurve:
    """Project the exact ACT and index conventions from production zero-rate factors."""
    discount = DiscountCurve.from_zero_rates(
        curve_id, base_date, zero_rates, "continuous", day_count, "log_linear", "extend"
    )
    return ForwardCurve.from_discount_curve(curve_id, discount, index_tenor)


def canonical_structured_credit_json(*, calendar_id: str = "nyse") -> str:
    """Load the registry-generated, priceable structured-credit envelope."""
    envelope = json.loads(_STRUCTURED_CREDIT_FIXTURE.read_text(encoding="utf-8"))
    envelope["instrument"]["spec"]["calendar_id"] = calendar_id
    return json.dumps(envelope)


def irs_legs() -> tuple[FixedLegSpec, FloatLegSpec]:
    start = datetime.date(2024, 1, 15)
    end = datetime.date(2029, 1, 15)
    fixed = FixedLegSpec(
        discount_curve_id="USD-OIS",
        rate="0.04",
        frequency=Tenor.semi_annual(),
        day_count=DayCount.THIRTY_360,
        business_day_convention="modified_following",
        start=start,
        end=end,
    )
    float_leg = FloatLegSpec(
        discount_curve_id="USD-OIS",
        index_id="USD-SOFR-3M",
        forward_curve_id="USD-SOFR-3M",
        spread_bp="0",
        frequency=Tenor.quarterly(),
        day_count=DayCount.ACT_360,
        business_day_convention="modified_following",
        start=start,
        end=end,
    )
    return fixed, float_leg


def build_irs() -> InterestRateSwap:
    fixed, float_leg = irs_legs()
    return (
        InterestRateSwap
        .builder()
        .id("IRS-1")
        .notional(Money(10_000_000.0, Currency("USD")))
        .side("pay")
        .fixed_leg(fixed)
        .float_leg(float_leg)
        .build()
    )


def swaption_legs() -> tuple[FixedLegSpec, FloatLegSpec]:
    start = datetime.date(2025, 1, 15)
    end = datetime.date(2030, 1, 15)
    return (
        FixedLegSpec(
            discount_curve_id="USD-OIS",
            rate="0.04",
            frequency=Tenor.semi_annual(),
            day_count=DayCount.THIRTY_360,
            business_day_convention="modified_following",
            start=start,
            end=end,
        ),
        FloatLegSpec(
            discount_curve_id="USD-OIS",
            index_id="USD-SOFR-3M",
            forward_curve_id="USD-SOFR-3M",
            spread_bp="0",
            frequency=Tenor.quarterly(),
            day_count=DayCount.ACT_360,
            business_day_convention="modified_following",
            start=start,
            end=end,
        ),
    )


def build_swaption(
    *,
    option_type: str = "call",
    settlement: str = "cash",
    cash_settlement_method: str = "collateralized_cash_price",
    vol_model: str = "normal",
) -> Swaption:
    fixed, float_leg = swaption_legs()
    return (
        Swaption
        .builder()
        .id("SWPT-1")
        .option_type(option_type)
        .notional(Money(10_000_000.0, Currency("USD")))
        .expiry(datetime.date(2025, 1, 13))
        .settlement(settlement)
        .cash_settlement_method(cash_settlement_method)
        .vol_model(vol_model)
        .vol_surface_id("USD-SWPT-VOL")
        .underlying_fixed_leg(fixed)
        .underlying_float_leg(float_leg)
        .build()
    )


def build_capfloor(
    *,
    rate_option_type: str = "cap",
    vol_type: str = "normal",
) -> CapFloor:
    return (
        CapFloor
        .builder()
        .id("CAP-1")
        .rate_option_type(rate_option_type)
        .notional(Money(5_000_000.0, Currency("USD")))
        .strike(0.05)
        .start_date(datetime.date(2024, 1, 15))
        .maturity(datetime.date(2027, 1, 15))
        .frequency(Tenor.quarterly())
        .day_count(DayCount.ACT_360)
        .business_day_convention("modified_following")
        .discount_curve_id("USD-OIS")
        .forward_curve_id("USD-SOFR-3M")
        .vol_surface_id("USD-CAP-VOL")
        .vol_type(vol_type)
        .build()
    )


def cds_legs() -> tuple[PremiumLegSpec, ProtectionLegSpec]:
    return (
        PremiumLegSpec(
            start=datetime.date(2024, 3, 20),
            end=datetime.date(2029, 6, 20),
            frequency=Tenor.quarterly(),
            day_count=DayCount.ACT_360,
            business_day_convention="following",
            coupon_bp="100",
            discount_curve_id="USD-OIS",
            calendar_id="usny",
            date_regime="standard",
        ),
        ProtectionLegSpec("ACME-CDS", 0.4, 3),
    )


def build_cds() -> CreditDefaultSwap:
    premium, protection = cds_legs()
    return (
        CreditDefaultSwap
        .builder()
        .include_valuation_date_cashflows(False)
        .id("CDS-1")
        .notional(Money(10_000_000.0, Currency("USD")))
        .side("pay")
        .convention("isda_na")
        .premium_leg(premium)
        .protection_leg(protection)
        .build()
    )


def build_cds_index() -> CdsIndex:
    premium, protection = cds_legs()
    return (
        CdsIndex
        .builder()
        .include_valuation_date_cashflows(False)
        .id("CDX-IG-42")
        .index_name("CDX.NA.IG")
        .series(42)
        .version(1)
        .notional(Money(10_000_000.0, Currency("USD")))
        .index_factor(1.0)
        .side("pay")
        .convention("isda_na")
        .premium_leg(premium)
        .protection_leg(protection)
        .pricing("single_curve")
        .num_constituents(125)
        .settlement({"as_of": "2024-01-01", "events": [], "earned": []})
        .build()
    )


def build_fx_forward() -> FxForward:
    return (
        FxForward
        .builder()
        .spot_basis({"type": "cash"})
        .id("EURUSD-FWD-6M")
        .base_currency(Currency("EUR"))
        .quote_currency(Currency("USD"))
        .maturity(datetime.date(2025, 6, 15))
        .notional(Money(1_000_000.0, Currency("EUR")))
        .contract_rate(1.10)
        .domestic_discount_curve_id("USD-OIS")
        .foreign_discount_curve_id("EUR-OIS")
        .build()
    )


def build_fx_option() -> FxOption:
    return (
        FxOption
        .builder()
        .spot_basis({"type": "cash"})
        .delivery({"type": "cash_at_expiry"})
        .id("EURUSD-CALL-1Y")
        .base_currency(Currency("EUR"))
        .quote_currency(Currency("USD"))
        .strike(1.12)
        .option_type("call")
        .delta_convention({"premium_currency": "USD"})
        .expiry(datetime.date(2025, 12, 15))
        .day_count("act_365f")
        .notional(Money(1_000_000.0, Currency("EUR")))
        .domestic_discount_curve_id("USD-OIS")
        .foreign_discount_curve_id("EUR-OIS")
        .vol_surface_id("EURUSD-VOL")
        .build()
    )


def build_equity_option() -> EquityOption:
    return (
        EquityOption
        .builder()
        .id("AAPL-C-200")
        .underlying_ticker("AAPL")
        .strike(200.0)
        .option_type("call")
        .expiry(datetime.date(2025, 6, 20))
        .quantity(100.0)
        .currency("USD")
        .day_count("act_365f")
        .settlement("cash")
        .discount_curve_id("USD-OIS")
        .spot_id("AAPL")
        .vol_surface_id("AAPL-VOL")
        .build()
    )


def build_cds_tranche() -> CdsTranche:
    return (
        CdsTranche
        .builder()
        .id("CDX-IG-42-3-7")
        .index_name("CDX.NA.IG")
        .series(42)
        .credit_events([])
        .copula({"type": "explicit", "spec": {"type": "gaussian"}})
        .attach_pct(3.0)
        .detach_pct(7.0)
        .notional(Money(10_000_000.0, Currency("USD")))
        .maturity(datetime.date(2029, 6, 20))
        .coupon_bp(100.0)
        .schedule(TRANCHE_SCHEDULE)
        .first_covered_day(datetime.date(2024, 6, 20))
        .settlement(TRANCHE_SETTLEMENT)
        .discount_curve_id("USD-OIS")
        .credit_index_id("CDX-IG-42-CURVE")
        .side("pay")
        .build()
    )


def build_convertible() -> ConvertibleBond:
    conversion = {
        "ratio": 20.0,
        "price": None,
        "policy": "voluntary",
        "anti_dilution": "full_ratchet",
        "dividend_adjustment": "none",
        "dilution_events": [],
    }
    # A zero-coupon convertible is a fixed cashflow spec with rate "0".
    zero_coupon = ConvertibleBond.example().cashflow_spec
    zero_coupon["fixed"]["rate"] = "0"
    return (
        ConvertibleBond
        .builder()
        .id("CONV-1")
        .notional(Money(1_000.0, Currency("USD")))
        .issue_date(datetime.date(2024, 1, 15))
        .maturity(datetime.date(2029, 1, 15))
        .quote_compounding("semi_annual")
        .discount_curve_id("USD-OIS")
        .conversion(conversion)
        .cashflow_spec(zero_coupon)
        .spot_id("ACME")
        .vol_surface_id("ACME-VOL")
        .build()
    )


def structured_credit_pool() -> AssetPool:
    pool = AssetPool("POOL-1", "abs", Currency("USD"))
    return pool.with_rep_lines([
        RepLine(
            id="LINE-1",
            balance=Money(80_000_000.0, Currency("USD")),
            rate=0.07,
            maturity=datetime.date(2031, 1, 15),
            seasoning_months=12,
            day_count=DayCount.ACT_360,
            asset_type={"type": "first_lien_loan"},
            cpr=0.10,
            cdr=0.02,
            recovery_rate=0.45,
        )
    ])


def structured_credit_tranches() -> TrancheStructure:
    senior = (
        Tranche
        .builder()
        .id("A")
        .attach_pct(10.0)
        .detach_pct(100.0)
        .seniority("senior")
        .balance(Money(72_000_000.0, Currency("USD")))
        .coupon({"fixed": {"rate": "0.05"}})
        .maturity(datetime.date(2031, 1, 15))
        .build()
    )
    equity = (
        Tranche
        .builder()
        .id("E")
        .attach_pct(0.0)
        .detach_pct(10.0)
        .seniority("equity")
        .balance(Money(8_000_000.0, Currency("USD")))
        .coupon({"fixed": {"rate": "0"}})
        .maturity(datetime.date(2031, 1, 15))
        .build()
    )
    return TrancheStructure([senior, equity])


def build_structured_credit() -> StructuredCredit:
    return StructuredCredit.new_standard(
        "abs",
        StandardDealParams(
            id="ABS-1",
            pool=structured_credit_pool(),
            tranches=structured_credit_tranches(),
            closing_date=datetime.date(2024, 1, 15),
            maturity=datetime.date(2031, 1, 15),
            discount_curve_id="USD-SOFR-DISC",
        ),
    )


ROOT = Path(__file__).resolve().parents[2]
INVENTORY = ROOT / "finstack-quant/valuations/tests/instruments/pricing-cases.json"
CASES = {row["type"]: row for row in json.loads(INVENTORY.read_text())["cases"]}


def pricing_source(kind: str, field: str) -> dict:
    """Load the reference pricing input, including its registry patches."""
    case = CASES[kind]
    source = case[field + "Source"]
    value = json.loads((ROOT / source["path"]).read_text())
    for key in source["pointer"]:
        value = value[key]
    for patch in case[field + "Patches"]:
        node = value
        *parents, key = patch["path"]
        for parent in parents:
            node = node[parent]
        node[key] = patch["value"]
    return value


def pricing_inputs(kind: str) -> tuple[dict, MarketContext, str, str]:
    request = CASES[kind]["request"]
    market = MarketContext.from_json(json.dumps(pricing_source(kind, "market")))
    return pricing_source(kind, "instrument"), market, request["asOf"], request["model"]


def typed_pricing_inputs(cls: type) -> tuple[Any, MarketContext, str, str]:
    """Load the catalogue trade and matching request for this public typed class."""
    kind = json.loads(cls.example().to_json())["instrument"]["type"]
    envelope, market, day, model = pricing_inputs(kind)
    return cls.from_json(json.dumps(envelope)), market, day, model
