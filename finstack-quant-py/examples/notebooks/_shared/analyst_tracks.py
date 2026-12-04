"""Independent credit and volatility teaching contracts and markets.

The credit track extends the common book. Volatility lessons extend the base
book so they do not depend on the borrower loan introduced in Part IV; the
volatility capstone explicitly opts into the common book. A CLO BBB holding is
a separate tranche reporting sleeve because a native StructuredCredit
instrument prices the entire deal. Each contract is built here as the lesson
that introduces it builds it in view (2.8, C1 to C5, V1 to V3); a parity cell
in that lesson checks the two against each other. These functions hold inputs only;
pricing, cashflow allocation, simulation and reconciliation belong in visible
lesson cells.

All market observations are deterministic teaching inputs, not market quotes.
Rates and volatilities are decimals; tranche attachment points are percentages.

>>> sorted(credit_extension())
['ANALYST-CONVERT', 'ANALYST-PIK-CALLABLE', 'ANALYST-REVOLVER', 'CDX-PAYER']
"""

from __future__ import annotations

from datetime import date, timedelta
from decimal import Decimal
import math
from typing import Any

from finstack_quant.calibration import calibrate
from finstack_quant.cashflows.builder import (
    AmortizationSpec,
    CouponType,
    DefaultModelSpec,
    FixedCouponSpec,
    FloatingRateSpec,
    PrepaymentModelSpec,
    RecoveryModelSpec,
    ScheduleParams,
    StepUpCouponSpec,
)
from finstack_quant.core.dates import DayCount, Tenor
from finstack_quant.core.market_data import (
    BaseCorrelationCurve,
    CreditIndexData,
    DiscountCurve,
    HazardCurve,
    MarketContext,
    PriceCurve,
    ScalarTimeSeries,
    VolSurface,
)
from finstack_quant.core.money import Money
from finstack_quant.portfolio import Portfolio, Position
from finstack_quant.valuations.instruments import (
    AssetPool,
    Bond,
    BondFuture,
    CdsIndex,
    CdsOption,
    CdsTranche,
    CommodityAsianOption,
    CommodityForward,
    CommodityFuture,
    CommoditySpotOption,
    CommoditySpreadOption,
    CommoditySwap,
    ConversionSpec,
    ConvertibleBond,
    EquityFutureOption,
    FutureOptionTerms,
    ListedFutureTerms,
    PoolAsset,
    PremiumLegSpec,
    ProtectionLegSpec,
    RevolvingCredit,
    StructuredCredit,
    Tranche,
    TrancheStructure,
    VarianceSwap,
    VolatilityIndexFuture,
    VolatilityIndexFutureOption,
)

from . import analyst_book as common

AS_OF = common.AS_OF
TRACKS = ("credit", "vol")
_CORE_STAGES = ("base", "common")


def _resolve_core_stage(stage: str, core_stage: str | None) -> str:
    if stage not in TRACKS:
        raise ValueError(f"stage must be one of {TRACKS}; got {stage!r}")
    resolved = ("common" if stage == "credit" else "base") if core_stage is None else core_stage
    if resolved not in _CORE_STAGES:
        raise ValueError(f"core_stage must be one of {_CORE_STAGES}; got {resolved!r}")
    if stage == "credit" and resolved != "common":
        raise ValueError("credit track requires core_stage='common'")
    return resolved


def _semiannual_30360(rate: str) -> FixedCouponSpec:
    """A cash coupon paid twice a year on 30/360, as a decimal annual rate."""
    return FixedCouponSpec(
        Decimal(rate),
        ScheduleParams(
            frequency=Tenor.parse("6M"),
            day_count=DayCount.THIRTY_360,
            business_day_convention="following",
            calendar_id="weekends_only",
            stub="none",
        ),
    )


def _revolver() -> RevolvingCredit:
    """Lesson C2's five-year USD 10m revolver, 40% drawn, paying 3M SOFR plus 325 bp."""
    rate = {
        "floating": FloatingRateSpec(
            index_id="USD-SOFR-3M",
            forward_curve_id="USD-SOFR-3M",
            spread_bp=Decimal("325"),
            reset_frequency=Tenor.parse("3M"),
            index_floor_bp=Decimal("0"),
        )
    }
    return (
        RevolvingCredit
        .builder()
        .id("ANALYST-REVOLVER")
        .commitment(Money(10_000_000, "USD"))
        .drawn(Money(4_000_000, "USD"))
        .issue_date(AS_OF)
        .maturity(date(2030, 1, 15))
        .rate(rate)
        .day_count("act_360")
        .yield_basis("act_360")
        .frequency(Tenor.parse("3M"))
        .quote_compounding("quarterly")
        .stub("short_front")
        .calendar_id("usny")
        .fees({
            "commitment_fee_tiers": [{"threshold": "0", "bp": "50"}],
            "usage_fee_tiers": [{"threshold": "0", "bp": "0"}, {"threshold": "0.5", "bp": "25"}],
            "facility_fee_bp": 0.0,
        })
        .draw_repay_spec({"deterministic": []})
        .recovery_rate(0.4)
        .discount_curve_id("USD-OIS")
        .attributes({"tags": ["revolving"], "meta": {}})
        .build()
    )


def _convertible() -> ConvertibleBond:
    """Lesson C5's USD 1m 2% five-year bond, convertible at the holder's choice into 10,000 shares."""
    voluntary = ConversionSpec(
        ratio=10_000.0, policy="voluntary", anti_dilution="none", dividend_adjustment="none"
    )
    return (
        ConvertibleBond
        .builder()
        .id("ANALYST-CONVERT")
        .notional(Money(1_000_000, "USD"))
        .issue_date(AS_OF)
        .maturity(date(2030, 1, 15))
        .cashflow_spec({"fixed": _semiannual_30360("0.02")})
        .conversion(voluntary)
        .spot_id("CONVERT")
        .vol_surface_id("CONVERT-VOL")
        .div_yield_id("CONVERT-DIVYIELD")
        .discount_curve_id("USD-OIS")
        .credit_curve_id("CONVERT-RISKY")
        .recovery_rate(0.0)
        .build()
    )


def credit_extension() -> dict[str, Bond | RevolvingCredit | CdsOption | ConvertibleBond]:
    """Return the typed complex bond, revolver, index option and convertible.

    Returns:
        Four native holdings keyed by instrument id, each sized by contractual
        notional and quantity one. The independently priced CLO BBB sleeve is
        intentionally separate.

    >>> credit_extension()["ANALYST-REVOLVER"].drawn.amount
    4000000.0
    """
    return {
        "ANALYST-PIK-CALLABLE": complex_bond(),
        "ANALYST-REVOLVER": _revolver(),
        "CDX-PAYER": credit_index_inputs()["CDX-PAYER"],
        "ANALYST-CONVERT": _convertible(),
    }


def complex_bond() -> Bond:
    """Return lesson C1's eight-year, non-call-three split-PIK amortizer.

    Returns:
        A USD 1m bond with quarterly 8 percent coupon split 75 percent cash,
        25 percent PIK. Total coupon increases 25 bp after year four, retaining
        that split. Amortization pays 1 percent of original face each quarter
        after year five. Calls start at 103 after year three and decline to par.
        Hull-White mean reversion is 3 percent and short-rate volatility 1
        percent; quoted prices are added explicitly in the yield/OAS exercise,
        so the contract retains a model valuation.

    >>> complex_bond().maturity
    datetime.date(2033, 1, 15)
    """
    step_up = StepUpCouponSpec(
        initial_rate=Decimal("0.08"),
        step_schedule=[(date(2029, 1, 15), Decimal("0.0825"))],
        schedule=ScheduleParams(
            frequency=Tenor.parse("3M"),
            day_count=DayCount.THIRTY_360,
            business_day_convention="following",
            calendar_id="weekends_only",
            stub="none",
        ),
        coupon_type=CouponType.split(Decimal("0.75"), Decimal("0.25")),
    )
    repayment_dates = [
        date(year, month, 15)
        for year in (2030, 2031, 2032)
        for month in (1, 4, 7, 10)
        if (year, month) > (2030, 1)
    ]
    repayments = AmortizationSpec.custom_principal([
        (day, Money(10_000, "USD")) for day in repayment_dates
    ])
    calls = [
        {
            "start": date(year, 1, 15),
            "end": date(year + 1, 1, 14) if year < 2032 else date(2033, 1, 15),
            "price_pct_of_par": price,
        }
        for year, price in (
            (2028, 103.0),
            (2029, 102.0),
            (2030, 101.0),
            (2031, 100.0),
            (2032, 100.0),
        )
    ]
    return (
        Bond
        .builder()
        .id("ANALYST-PIK-CALLABLE")
        .notional(Money(1_000_000, "USD"))
        .issue_date(AS_OF)
        .maturity(date(2033, 1, 15))
        .cashflow_spec({"amortizing": {"base": {"step_up": step_up}, "schedule": repayments}})
        .quote_compounding("semi_annual")
        .settlement_convention({"settlement_days": 1, "ex_coupon_days": 0})
        .discount_curve_id("USD-OIS")
        .attributes({"tags": ["fixed-income"], "meta": {"sector": "IG"}})
        .instrument_pricing_overrides({
            "model_config": {"hw1f_mean_reversion": 0.03, "hw1f_sigma": 0.01}
        })
        .call_put({"calls": calls, "puts": []})
        .build()
    )


def structured_index_inputs() -> dict[str, CdsIndex | CdsTranche]:
    """Return the typed index and tranche introduced in lesson 2.8.

    Returns:
        Protection bought on USD 1m of the 125-name index (series 43, 100 bp
        running, five years from 20 December 2024) and on its 0 to 3 percent
        tranche for 500 bp running.

    >>> structured_index_inputs()["CDX-0-3"].detach_pct
    3.0
    """
    premium = PremiumLegSpec(
        start=date(2024, 12, 20),
        end=date(2029, 12, 20),
        frequency=Tenor.quarterly(),
        day_count=DayCount.ACT_360,
        coupon_bp=100.0,
        discount_curve_id="USD-OIS",
        business_day_convention="following",
        date_regime="standard",
    )
    protection = ProtectionLegSpec("CDX-HAZ", recovery_rate=0.4, settlement_delay=3)
    index = (
        CdsIndex
        .builder()
        .id("ANALYST-CDX")
        .index_name("CDX.NA.IG")
        .series(43)
        .version(1)
        .num_constituents(125)
        .notional(Money(1_000_000, "USD"))
        .side("pay")
        .convention("isda_na")
        .premium_leg(premium)
        .protection_leg(protection)
        .pricing("single_curve")
        .index_factor(1.0)
        .include_valuation_date_cashflows(False)
        .attributes({"tags": ["credit-index"], "meta": {}})
        .build()
    )
    tranche = (
        CdsTranche
        .builder()
        .id("CDX-0-3")
        .index_name("CDX.NA.IG")
        .series(43)
        .attach_pct(0.0)
        .detach_pct(3.0)
        .notional(Money(1_000_000, "USD"))
        .start_date(date(2024, 12, 20))
        .maturity(date(2029, 12, 20))
        .coupon_bp(500.0)
        .frequency(Tenor.quarterly())
        .day_count("act_360")
        .business_day_convention("following")
        .calendar_id("nyse")
        .date_regime("standard")
        .discount_curve_id("USD-OIS")
        .credit_index_id("CDX-INDEX-DATA")
        .side("pay")
        .build()
    )
    return {"ANALYST-CDX": index, "CDX-0-3": tranche}


def credit_index_inputs() -> dict[str, CdsIndex | CdsTranche | CdsOption]:
    """Extend the structured index inputs with the credit-track payer option.

    Returns:
        The index and tranche plus lesson C4's non-knockout payer: the right to
        buy five-year index protection at 100 bp on 20 June 2025, settled in
        cash. Option spread strike and coupon are decimal rates.

    >>> credit_index_inputs()["CDX-PAYER"].knockout
    False
    """
    inputs: dict[str, CdsIndex | CdsTranche | CdsOption] = dict(structured_index_inputs())
    inputs["CDX-PAYER"] = (
        CdsOption
        .builder()
        .id("CDX-PAYER")
        .notional(Money(1_000_000, "USD"))
        .option_type("call")
        .strike({"spread": "0.01"})
        .expiry(date(2025, 6, 20))
        .underlying_maturity(date(2029, 12, 20))
        .underlying_is_index(True)
        .underlying_convention("isda_na")
        .coupon_bp("100")
        .index_factor(1.0)
        .knockout(False)
        .protection_start_convention("spot")
        .settlement("cash")
        .recovery_rate(0.4)
        .discount_curve_id("USD-OIS")
        .credit_curve_id("CDX-HAZ")
        .vol_surface_id("CDX-OPTION-VOL")
        .build()
    )
    return inputs


def credit_calibration_envelope(as_of: date = AS_OF) -> dict[str, Any]:
    """Return quote-backed index hazard calibration inputs.

    Args:
        as_of: Curve base date. Tenor quotes retain the same synthetic levels.

    Returns:
        Canonical calibration envelope with 1/3/5/7/10-year CDX par spreads
        of 120 basis points and the common USD discount quotes. The resulting
        hazard curve retains the lossless recipe needed for quote-space CS01.

    Raises:
        OSError: If the common calibration example cannot be read.

    >>> credit_calibration_envelope()["plan"]["steps"][-1]["curve_id"]
    'CDX-HAZ'
    """
    envelope = common.calibration_envelope("base", as_of)
    envelope["plan"]["id"] = "analyst-index-market"
    for step in envelope["plan"]["steps"]:
        if step["kind"] == "hazard":
            step.update({"id": "CDX-HAZ", "curve_id": "CDX-HAZ", "entity": "CDX.NA.IG"})
    for quote in envelope["market_data"]:
        if quote["kind"] == "cds_quote":
            quote.update({"entity": "CDX.NA.IG", "spread_bp": 120.0})
    return envelope


def clo_deal(*, one_period: bool = False, oc_trigger: float | None = None) -> StructuredCredit:
    """Return the cashflow-producing CLO of lesson C3, backed by five positive pool assets.

    Args:
        one_period: If true, all collateral and notes mature on 2025-04-15;
            otherwise they mature on 2030-01-15. Both versions have zero CPR,
            zero CDR and no fees, making the base waterfall transparent.
        oc_trigger: Optional senior coverage ratio, such as 1.30. This is a
            ratio (1.30 means 130 percent), not a percentage-point input.

    Returns:
        Fresh typed deal with 100m assets, 80m AAA, 15m BBB and 5m equity.
        Attachment points are not declared, so they come from the balance
        shares with first loss at zero: equity 0 to 5, BBB 5 to 20 and AAA
        20 to 100 percent.

    Raises:
        ValueError: If native pool, tranche or deal validation fails.

    >>> len(clo_deal().pool.assets)
    5
    """
    maturity = date(2025, 4, 15) if one_period else date(2030, 1, 15)
    loans = [
        PoolAsset(
            id=f"CLO-ASSET-{number}",
            asset_type={"type": "first_lien_loan"},
            balance=Money(20_000_000, "USD"),
            rate=0.08,
            maturity=maturity,
            day_count=DayCount.ACT_360,
            industry=industry,
            obligor_id=f"POOL-OBLIGOR-{number}",
            acquisition_date=AS_OF,
        )
        for number, industry in enumerate(
            ("software", "healthcare", "industrials", "consumer", "services"), start=1
        )
    ]
    notes = [
        Tranche
        .builder()
        .id(iid)
        .seniority(seniority)
        .balance(Money(amount, "USD"))
        .coupon({"fixed": {"rate": coupon}})
        .maturity(maturity)
        .day_count(DayCount.ACT_360)
        .frequency(Tenor.quarterly())
        .build()
        for iid, seniority, amount, coupon in (
            ("AAA", "senior", 80_000_000.0, 0.04),
            ("BBB", "mezzanine", 15_000_000.0, 0.06),
            ("EQUITY", "equity", 5_000_000.0, 0.0),
        )
    ]
    builder = (
        StructuredCredit
        .builder()
        .id("ANALYST-CLO")
        .deal_type("clo")
        .pool(AssetPool("ANALYST-CLO-POOL", "clo", "USD").with_assets(loans))
        .tranches(TrancheStructure(notes))
        .closing_date(AS_OF)
        .first_payment_date(date(2025, 4, 15))
        .maturity(maturity)
        .frequency(Tenor.quarterly())
        .calendar_id("weekends_only")
        .business_day_convention("unadjusted")
        .discount_curve_id("USD-OIS")
        .prepayment_spec(PrepaymentModelSpec.constant_cpr(0.0))
        .default_spec(DefaultModelSpec.constant_cdr(0.0))
        .recovery_spec(RecoveryModelSpec(0.4, 0))
    )
    if oc_trigger is not None:
        builder = builder.coverage_triggers([
            {
                "id": "OC_AAA",
                "tranche_id": "AAA",
                "kind": "oc",
                "trigger_level": oc_trigger,
                "action": "pay_down_senior",
            }
        ])
    return builder.build()


def clo_bbb_holding() -> dict[str, Any]:
    """Return inputs for the independently priced BBB reporting sleeve.

    Returns:
        A plain record containing the typed deal, tranche identifier, quantity
        one and USD currency; it is not a native Portfolio position.

    Raises:
        ValueError: If the supported CLO fixture cannot be built.

    >>> clo_bbb_holding()["tranche_id"]
    'BBB'
    """
    return {
        "holding_id": "CLO-BBB",
        "deal": clo_deal(),
        "tranche_id": "BBB",
        "quantity": 1.0,
        "currency": "USD",
    }


def _deliverable_bond(bond_id: str, coupon: str, maturity: date) -> Bond:
    """Lesson V1's USD 100,000 deliverable: semiannual 30/360 coupons on the Treasury curve."""
    return (
        Bond
        .builder()
        .id(bond_id)
        .notional(Money(100_000, "USD"))
        .issue_date(date(2024, 2, 15))
        .maturity(maturity)
        .cashflow_spec({"fixed": _semiannual_30360(coupon)})
        .quote_compounding("semi_annual")
        .settlement_convention({"settlement_days": 1, "ex_coupon_days": 0})
        .discount_curve_id("USD-TREASURY")
        .attributes({"tags": ["fixed-income"], "meta": {"sector": "IG"}})
        .build()
    )


def _future_call_terms(
    underlying: str, price: float, contracts: float, multiplier: float, expiry: str
) -> FutureOptionTerms:
    """A long European call struck at the futures price, premium paid, cash settled at expiry."""
    return FutureOptionTerms(
        underlying=underlying,
        futures_price=price,
        strike=price,
        contracts=contracts,
        multiplier=multiplier,
        currency="USD",
        option_type="call",
        position="long",
        exercise_style="european",
        expiry=expiry,
        settlement={"type": "cash", "payment_date": expiry},
        model="black76",
        premium_style="premium_paid",
        day_count="act_365f",
        discount_curve_id="USD-OIS",
    )


def futures_inputs() -> dict[str, Bond | BondFuture | EquityFutureOption]:
    """Return lesson V1's two-bond delivery basket, its future and one listed option.

    Returns:
        Both deliverable bonds, the future with the first bond selected as
        cheapest to deliver, and a European premium-paid SPX futures call.
        Conversion factors are teaching inputs; futures prices are quoted per
        100 face.

    >>> futures_inputs()["UST-FUTURE"].ctd_bond_id
    'UST-DELIVERABLE-A'
    """
    deliverables = {
        "UST-DELIVERABLE-A": _deliverable_bond("UST-DELIVERABLE-A", "0.025", date(2032, 2, 15)),
        "UST-DELIVERABLE-B": _deliverable_bond("UST-DELIVERABLE-B", "0.045", date(2034, 2, 15)),
    }
    future = (
        BondFuture
        .builder()
        .id("UST-FUTURE")
        .terms(ListedFutureTerms(10, 1000, "USD", 108.0, "2025-09-19", "2025-09-30", "long"))
        .delivery_start("2025-09-22")
        .contract_specs({
            "standard_coupon": 0.06,
            "standard_maturity_years": 10.0,
            "repo_day_count": "act_360",
        })
        .deliverable_basket([
            {"bond_id": "UST-DELIVERABLE-A", "conversion_factor": 0.845},
            {"bond_id": "UST-DELIVERABLE-B", "conversion_factor": 0.95},
        ])
        .ctd_bond_id("UST-DELIVERABLE-A")
        .ctd_bond(deliverables["UST-DELIVERABLE-A"])
        .discount_curve_id("USD-TREASURY")
        .repo_curve_id("USD-REPO")
        .build()
    )
    listed = (
        EquityFutureOption
        .builder()
        .id("SPX-FUTURE-CALL")
        .terms(_future_call_terms("SPX-SEP25", 5300.0, 2.0, 50.0, "2025-09-19"))
        .instrument_pricing_overrides({"market_quotes": {"implied_volatility": 0.20}})
        .build()
    )
    return {**deliverables, "UST-FUTURE": future, "SPX-FUTURE-CALL": listed}


def variance_inputs() -> dict[
    str, VarianceSwap | VolatilityIndexFuture | VolatilityIndexFutureOption
]:
    """Return lesson V2's newly originated variance swap and VIX future and option.

    Returns:
        Typed contracts. Variance strike 0.04 means 20 percent volatility
        squared; VIX future quotes are index points and its multiplier is 1000.

    >>> variance_inputs()["SPX-VARIANCE"].strike_variance
    0.04
    """
    swap = (
        VarianceSwap
        .builder()
        .id("SPX-VARIANCE")
        .underlying_ticker("SPX")
        .notional(Money(1_000_000, "USD"))
        .side("receive")
        .strike_variance(0.04)
        .start_date(AS_OF)
        .maturity(date(2026, 1, 15))
        .observation_frequency("1D")
        .observation_calendar_id("weekends_only")
        .day_count("act_365f")
        .price_series_policy("adjusted")
        .discount_curve_id("USD-OIS")
        .spot_id("SPX")
        .vol_surface_id("SPX_VOL")
        .div_yield_id("SPX-DIVYIELD")
        .open_series_id("SPX-OPEN")
        .high_series_id("SPX-HIGH")
        .low_series_id("SPX-LOW")
        .close_series_id("SPX-CLOSE")
        .build()
    )
    future = (
        VolatilityIndexFuture
        .builder()
        .id("VIX-FUTURE")
        .vol_index_curve_id("VIX")
        .terms(
            ListedFutureTerms(
                100_000 / (1000 * 21.5), 1000, "USD", 21.5, "2025-03-19", "2025-03-19", "long"
            )
        )
        .build()
    )
    option = (
        VolatilityIndexFutureOption
        .builder()
        .id("VIX-CALL")
        .terms(_future_call_terms("VIX-MAR25", 22.0, 10.0, 100.0, "2025-03-19"))
        .instrument_pricing_overrides({"market_quotes": {"implied_volatility": 0.60}})
        .build()
    )
    return {"SPX-VARIANCE": swap, "VIX-FUTURE": future, "VIX-CALL": option}


def commodity_inputs() -> dict[
    str,
    CommoditySpreadOption
    | CommoditySpotOption
    | CommodityAsianOption
    | CommodityForward
    | CommodityFuture
    | CommoditySwap,
]:
    """Return lesson V3's Kirk spread, Asian and vanilla options, forward, future and gas swap.

    Returns:
        Typed contracts sharing WTI inputs; the spread uses Brent as its second
        leg. Prices and strikes are USD per barrel, quantity is barrels, and
        model selection remains explicit at the notebook pricing call.

    >>> commodity_inputs()["WTI-BRENT-SPREAD"].leg2_forward_curve_id
    'BRENT-FORWARD'
    """
    wti = {"commodity_type": "Energy", "underlying_ticker": "CL", "unit": "BBL", "currency": "USD"}
    gas = {
        "commodity_type": "Energy",
        "underlying_ticker": "NG",
        "unit": "MMBTU",
        "currency": "USD",
    }
    september = date(2025, 9, 15)
    spread = (
        CommoditySpreadOption
        .builder()
        .id("WTI-BRENT-SPREAD")
        .option_type("call")
        .strike(-3.0)
        .quantity(10_000)
        .expiry(september)
        .currency("USD")
        .correlation(0.85)
        .day_count("act_365f")
        .leg1_forward_curve_id("WTI-FORWARD")
        .leg1_vol_surface_id("WTI-VOL")
        .leg2_forward_curve_id("BRENT-FORWARD")
        .leg2_vol_surface_id("BRENT-VOL")
        .discount_curve_id("USD-OIS")
        .build()
    )
    vanilla = (
        CommoditySpotOption
        .builder()
        .id("WTI-CALL")
        .underlying(wti)
        .option_type("call")
        .strike(75.0)
        .quantity(1000)
        .multiplier(1.0)
        .expiry(september)
        .settlement("cash")
        .day_count("act_365f")
        .forward_curve_id("WTI-FORWARD")
        .spot_id("WTI-SPOT")
        .vol_surface_id("WTI-VOL")
        .discount_curve_id("USD-OIS")
        .build()
    )
    asian = (
        CommodityAsianOption
        .builder()
        .id("WTI-ASIAN")
        .underlying(wti)
        .option_type("call")
        .strike(75.0)
        .quantity(1000)
        .averaging_method("arithmetic")
        .fixing_dates([
            "2025-01-31",
            "2025-02-28",
            "2025-03-31",
            "2025-04-30",
            "2025-05-30",
            "2025-06-30",
        ])
        .expiry(date(2025, 7, 2))
        .day_count("act_365f")
        .forward_curve_id("WTI-FORWARD")
        .vol_surface_id("WTI-VOL")
        .discount_curve_id("USD-OIS")
        .build()
    )
    forward = (
        CommodityForward
        .builder()
        .id("WTI-FORWARD-CONTRACT")
        .underlying(wti)
        .position("long")
        .quantity(1000)
        .multiplier(1.0)
        .contract_price(75.0)
        .maturity(september)
        .settlement("cash")
        .settlement_calendar_id("usny")
        .forward_curve_id("WTI-FORWARD")
        .discount_curve_id("USD-OIS")
        .build()
    )
    future = (
        CommodityFuture
        .builder()
        .id("WTI-FUTURE")
        .underlying_ticker("CL")
        .terms(ListedFutureTerms(1, 1000, "USD", 75.0, september, september, "long"))
        .fixing({"type": "single", "observation_date": "2025-09-15", "realized_price": None})
        .forward_curve_id("WTI-FORWARD")
        .build()
    )
    gas_swap = (
        CommoditySwap
        .builder()
        .id("NG-SWAP")
        .underlying(gas)
        .side("pay")
        .quantity(10_000)
        .fixed_price(3.2)
        .start_date(AS_OF)
        .maturity(date(2025, 12, 15))
        .frequency("1M")
        .business_day_convention("modified_following")
        .forward_curve_id("NG-FORWARD")
        .discount_curve_id("USD-OIS")
        .build()
    )
    return {
        contract.id: contract for contract in (spread, vanilla, asian, forward, future, gas_swap)
    }


def vol_extension() -> dict[str, BondFuture | VarianceSwap | CommoditySpreadOption]:
    """Return the independent native volatility-track holdings.

    Returns:
        Typed bond future, variance swap and WTI-Brent spread option, with no
        credit-track extension or CLO dependency.

    >>> sorted(vol_extension())
    ['SPX-VARIANCE', 'UST-FUTURE', 'WTI-BRENT-SPREAD']
    """
    return {
        "UST-FUTURE": futures_inputs()["UST-FUTURE"],
        "SPX-VARIANCE": variance_inputs()["SPX-VARIANCE"],
        "WTI-BRENT-SPREAD": commodity_inputs()["WTI-BRENT-SPREAD"],
    }


def build_book(stage: str, *, core_stage: str | None = None) -> Portfolio:
    """Build a fresh native credit or volatility portfolio.

    Args:
        stage: Exactly ``credit`` or ``vol``.
        core_stage: Underlying stage from :mod:`analyst_book`. Credit always
            uses ``common``. Volatility defaults to ``base``; pass ``common``
            explicitly for the capstone.

    Returns:
        Native Portfolio; credit has a separately reported BBB sleeve.

    Raises:
        ValueError: If the stage or canonical instrument inputs are invalid.

    >>> len(build_book("credit").position_ids)
    12
    """
    resolved_core_stage = _resolve_core_stage(stage, core_stage)
    extension = credit_extension() if stage == "credit" else vol_extension()
    builder = (
        Portfolio
        .builder(f"ANALYST-{stage.upper()}", "USD", AS_OF)
        .entity("FUND")
        .tag("stage", stage)
    )
    for instruments in (common.instruments(resolved_core_stage), extension):
        for iid, instrument in instruments.items():
            builder.position(Position(iid, instrument, 1.0, entity_id="FUND"))
    return builder.build()


def ohlc_observations() -> dict[str, list[tuple[date, float]]]:
    """Return aligned, positive synthetic weekday OHLC observations.

    Returns:
        Four series IDs mapped to dated prices from December 2024 through
        AS_OF, with high >= max(open, close) and low <= min(open, close).

    >>> sorted(ohlc_observations())
    ['SPX-CLOSE', 'SPX-HIGH', 'SPX-LOW', 'SPX-OPEN']
    """
    rows: dict[str, list[tuple[date, float]]] = {
        key: [] for key in ("SPX-OPEN", "SPX-HIGH", "SPX-LOW", "SPX-CLOSE")
    }
    day, last, i = date(2024, 12, 2), 5100.0, 0
    while day <= AS_OF:
        if day.weekday() < 5:
            opened = last * math.exp(0.001 * math.sin(i))
            closed = opened * math.exp(0.008 * math.cos(i * 0.7))
            for key, value in (
                ("SPX-OPEN", opened),
                ("SPX-HIGH", max(opened, closed) * 1.004),
                ("SPX-LOW", min(opened, closed) * 0.996),
                ("SPX-CLOSE", closed),
            ):
                rows[key].append((day, value))
            last, i = closed, i + 1
        day += timedelta(days=1)
    return rows


def build_structured_market(as_of: date = AS_OF, *, core_stage: str = "base") -> MarketContext:
    """Build the structured-products market introduced in lesson 2.8.

    Args:
        as_of: Discount and hazard curve base date.
        core_stage: Underlying stage from :mod:`analyst_book`; use ``base`` in
            lesson 2.8 and ``common`` only after the term loan is introduced.

    Returns:
        Fresh base or common market with calibrated index hazard, base
        correlation and index state.

    Raises:
        ValueError: If ``core_stage`` is not ``base`` or ``common``.
        RuntimeError: If the shared market calibration fails.
        OSError: If the shared calibration fixture cannot be read.

    >>> build_structured_market().get_credit_index("CDX-INDEX-DATA").num_constituents
    125
    """
    if core_stage not in _CORE_STAGES:
        raise ValueError(f"core_stage must be one of {_CORE_STAGES}; got {core_stage!r}")
    market = common.build_market(core_stage, as_of)
    hazard = calibrate(credit_calibration_envelope(as_of)).market.get_hazard("CDX-HAZ")
    market.insert(hazard)
    correlation = BaseCorrelationCurve(
        "CDX-BASE-CORR",
        [(3.0, 0.25), (7.0, 0.25), (15.0, 0.25), (100.0, 0.25)],
    )
    market.insert(correlation)
    market.insert_credit_index("CDX-INDEX-DATA", CreditIndexData(125, 0.4, hazard, correlation))
    return market


def build_market(
    stage: str, as_of: date = AS_OF, *, core_stage: str | None = None
) -> MarketContext:
    """Build a fresh market sufficient for a track and its proof exercises.

    Args:
        stage: Exactly ``credit`` or ``vol``.
        as_of: Discount, forward and hazard curve base date. Historical OHLC
            observations remain the explicitly dated teaching dataset.
        core_stage: Underlying stage from :mod:`analyst_book`. Credit always
            uses ``common``. Volatility defaults to ``base``; pass ``common``
            explicitly for the capstone.

    Returns:
        Native MarketContext with track-specific identifiers. No track market
        depends on the other track's extension.

    Raises:
        ValueError: If the stage or native market input is invalid.
        RuntimeError: If common market calibration fails.
        OSError: If the common calibration fixture cannot be read.

    >>> build_market("vol").get_price_curve("WTI-FORWARD").id
    'WTI-FORWARD'
    """
    resolved_core_stage = _resolve_core_stage(stage, core_stage)
    if stage == "credit":
        market = build_structured_market(as_of, core_stage=resolved_core_stage)
        market.insert(
            VolSurface(
                "CDX-OPTION-VOL",
                [0.25, 0.5, 1.0, 2.0],
                [0.0025, 0.01, 0.03],
                [[0.40] * 3] * 4,
                secondary_axis="strike",
                quote_type="black_lognormal",
                interpolation_mode="vol",
            )
        )
        # Issuer hazard curve for the analyst convertible: flat 2.5% intensity,
        # zero recovery (the zero-recovery risky discount factor is DF_OIS x S),
        # calibrated from a single 5Y zero-recovery CDS quote so quote-space CS01
        # replays cleanly while preserving the exact 2.5% flat hazard rate.
        convert_env = common.calibration_envelope("base", as_of)
        convert_env["plan"]["id"] = "analyst-convert-market"
        convert_env["plan"]["quote_sets"]["issuer_a_cds_quotes"] = ["ISSUER-A-CDS-5Y"]
        for step in convert_env["plan"]["steps"]:
            if step["kind"] == "hazard":
                step.update({
                    "id": "CONVERT-RISKY",
                    "curve_id": "CONVERT-RISKY",
                    "entity": "CONVERT-ISSUER",
                    "recovery_rate": 0.0,
                })
        convert_env["market_data"] = [
            quote
            for quote in convert_env["market_data"]
            if quote["kind"] != "cds_quote" or quote["id"] == "ISSUER-A-CDS-5Y"
        ]
        for quote in convert_env["market_data"]:
            if quote["kind"] == "cds_quote":
                quote.update({
                    "entity": "CONVERT-ISSUER",
                    "spread_bp": 251.34108361292067,
                    "recovery_rate": 0.0,
                })
        market.insert(calibrate(convert_env).market.get_hazard("CONVERT-RISKY"))
        market.insert(
            DiscountCurve(
                "CONVERT-LIMIT-DF",
                as_of,
                [(t, math.exp(-0.04 * t)) for t in (0.0, 1.0, 5.0, 10.0)],
                day_count="act_365f",
                interp="monotone_convex",
                extrapolation="extend",
            )
        )
        for underlying in ("CONVERT", "CONVERT-LIMIT"):
            market.insert_price(underlying, 100.0, "USD")
            market.insert_price(f"{underlying}-VOL", 0.25)
            market.insert_price(f"{underlying}-DIVYIELD", 0.0)
    else:
        market = common.build_market(resolved_core_stage, as_of)
        for iid, rate in (("USD-TREASURY", 0.04), ("USD-REPO", 0.042)):
            market.insert(
                DiscountCurve(
                    iid,
                    as_of,
                    [(t, math.exp(-rate * t)) for t in (0.0, 1.0, 5.0, 10.0, 20.0)],
                    day_count="act_365f",
                    interp="monotone_convex",
                    extrapolation="extend",
                )
            )
        market.insert(
            PriceCurve(
                id="VIX",
                base_date=as_of,
                knots=[(0.0, 20.0), (0.25, 22.0), (0.5, 23.0), (1.0, 24.0)],
                kind="vol_index",
                day_count="act_365f",
                interp="linear",
                extrapolation="flat",
            )
        )
        for ticker, prices, sigma in (
            ("WTI", (75.0, 74.0, 72.0, 70.0), 0.30),
            ("BRENT", (78.0, 77.0, 75.0, 73.0), 0.28),
            ("NG", (3.0, 3.3, 3.1, 3.5), 0.45),
        ):
            market.insert(
                PriceCurve(
                    id=f"{ticker}-FORWARD",
                    base_date=as_of,
                    knots=list(zip((0.0, 0.5, 1.0, 2.0), prices, strict=True)),
                    kind="price",
                    day_count="act_365f",
                    interp="linear",
                    extrapolation="flat",
                )
            )
            strikes = [1.0, 3.0, 6.0] if ticker == "NG" else [20.0, 75.0, 150.0]
            market.insert(
                VolSurface(
                    f"{ticker}-VOL",
                    [0.25, 0.5, 1.0, 2.0],
                    strikes,
                    [[sigma] * 3] * 4,
                    secondary_axis="strike",
                    quote_type="black_lognormal",
                    interpolation_mode="vol",
                )
            )
        # Explicit synthetic observed spot for spot-option simulation.
        market.insert_price("WTI-SPOT", 75.0, "USD")
        market.insert_price("SPX", 5200.0, "USD")
        market.insert_price("SPX-DIVYIELD", 0.015)
        strikes = [5200.0 * math.exp(-3.0 + i * 0.05) for i in range(121)]
        market.insert(
            VolSurface(
                "SPX_VOL",
                [0.25, 0.5, 1.0, 2.0],
                strikes,
                [[0.20] * len(strikes)] * 4,
                secondary_axis="strike",
                quote_type="black_lognormal",
                interpolation_mode="vol",
            )
        )
        for iid, observations in ohlc_observations().items():
            market.insert_series(ScalarTimeSeries(iid, observations, "step", "error"))
    return market
