"""Focused coverage for Phase 5 host-audit fixes and Wave 6–8A Python bindings."""

from __future__ import annotations

import datetime as dt
from decimal import Decimal
import json

import pytest

from finstack_quant.core.currency import Currency
from finstack_quant.core.dates import DayCount
from finstack_quant.core.market_data import DiscountCurve, ForwardCurve, MarketContext
from finstack_quant.core.money import Money
from finstack_quant.margin import ClearingStatus, CsaSpec, NettingSetId, OtcMarginSpec
from finstack_quant.valuations import calculate_simm_with_model
from finstack_quant.valuations.instruments import (
    AgencyMbsPassthrough,
    AgencyTba,
    AsianOption,
    BarrierOption,
    Bond,
    BondFuture,
    CallableRangeAccrual,
    CommodityAsianOption,
    CommoditySpotOption,
    CommoditySpreadOption,
    CommoditySwaption,
    ConvertibleBond,
    DollarRoll,
    Equity,
    FxBarrierOption,
    FxDigitalOption,
    FxTouchOption,
    InflationLinkedBond,
    InterestRateSwap,
    LookbackOption,
    MertonMcCalibrationSpec,
    MetricPricingOverrides,
    PikMode,
    QuantoOption,
    RangeAccrual,
    RealEstateAsset,
    RevolvingCredit,
    StructuredCredit,
    TermLoan,
    TrancheMetrics,
    VolatilityIndexFuture,
    calculate_yield_risk,
    delivery_invoice,
    price_from_asw_par,
    price_instrument,
)
from finstack_quant.valuations.market import ConventionRegistry

AS_OF = dt.date(2025, 1, 15)


def test_phase5_high1_metric_pricing_overrides_and_wave8a_controls() -> None:
    """HIGH #1: carry_funding_amount, iv_controls, use_rate_quote_replay, and tree substeps."""
    iv_controls = {
        "max_vol": 4.0,
        "vol_tol": 1e-10,
        "price_abs_tol": 1e-8,
        "price_rel_tol": 1e-9,
        "max_iterations": 80,
    }
    overrides = MetricPricingOverrides(
        carry_funding_amount=Money(1_000_000.0, "USD"),
        iv_controls=iv_controls,
        bump_config={"use_rate_quote_replay": True},
    )
    assert overrides.carry_funding_amount == Money(1_000_000.0, "USD")
    assert overrides.iv_controls == iv_controls
    assert overrides.bump_config["use_rate_quote_replay"] is True

    restored = MetricPricingOverrides.from_json(overrides.to_json())
    assert restored.carry_funding_amount == Money(1_000_000.0, "USD")
    assert restored.iv_controls == iv_controls
    assert restored.bump_config["use_rate_quote_replay"] is True


def test_phase5_medium1_otc_margin_spec_counterparty_id_and_clearing_partitions() -> None:
    """MEDIUM #1 & #2: OtcMarginSpec.counterparty_id and partitioned clearing/netting sets."""
    csa = CsaSpec.usd_regulatory("USD-OIS")
    bare = OtcMarginSpec.bilateral_simm(csa)
    assert bare.counterparty_id is None
    tagged = bare.with_counterparty_id("DEALER-A")
    assert tagged.counterparty_id == "DEALER-A"
    assert OtcMarginSpec.from_json(tagged.to_json()).counterparty_id == "DEALER-A"

    cleared = ClearingStatus.cleared_partitioned(
        "LCH", clearing_member_id="CM-1", account_id="HOUSE-01", service_id="SwapClear"
    )
    assert cleared.is_cleared
    assert cleared.ccp == "LCH"
    assert ClearingStatus.from_json(cleared.to_json()).ccp == "LCH"

    netting = NettingSetId.cleared_partitioned(
        "LCH", clearing_member_id="CM-1", account_id="HOUSE-01", service_id="SwapClear"
    )
    assert netting.is_cleared
    assert netting.ccp_id == "LCH"
    assert NettingSetId.from_json(netting.to_json()).ccp_id == "LCH"


def test_phase5_medium2_dated_conventions_and_calculate_simm_with_model() -> None:
    """MEDIUM #2: dated ConventionRegistry *_on lookups and model-aware SIMM entry point."""
    registry = ConventionRegistry()
    rate_idx = registry.require_rate_index_on("USD-SOFR", AS_OF)
    assert rate_idx["record"]["currency"] == "USD"
    cds = registry.resolve_cds_on("USD", "cr14", AS_OF)
    assert cds["record"]["frequency"] == {"count": 3, "unit": "months"}
    assert registry.require_swaption_on("USD", AS_OF)["record"]
    assert registry.require_inflation_swap_on("USD-CPI", AS_OF)["record"]
    assert registry.require_ir_future_on("CME:SR3", AS_OF)["record"]
    assert registry.require_xccy_on("EUR/USD-XCCY", AS_OF)["record"]

    date = "2023-12-20"
    market = (
        MarketContext()
        .insert(DiscountCurve.flat("USD-OIS", date, 0.04, "act_365f"))
        .insert(ForwardCurve.flat("USD-SOFR-3M", date, 0.045, "act_360"))
    )
    simm = calculate_simm_with_model(
        [InterestRateSwap.example()],
        market,
        date,
        version="v2_6",
        mpor_days=10,
        currency="USD",
        model="discounting",
    )
    assert simm.amount.amount >= 0.0


def test_wave6_valuation_result_conventions_pik_and_merton_spec() -> None:
    """Wave 6B/6C: metric_conventions on ValuationResult, Decimal PikMode.split, explicit MertonMcCalibrationSpec."""
    bond = Bond.example()
    market = MarketContext().insert(DiscountCurve.flat(bond.discount_curve_id, AS_OF, 0.04, "act_365f"))
    result = price_instrument(bond, market, AS_OF, metrics=["dv01"])
    assert isinstance(result.metric_conventions, dict)

    split = PikMode.split(Decimal("0.6"))
    assert json.loads(split.to_json()) == {"split": {"cash_fraction": "0.6"}}

    with pytest.raises(TypeError):
        MertonMcCalibrationSpec({"z_spread": 0.03}, "asset_vol")  # type: ignore[call-arg]
    spec = MertonMcCalibrationSpec({"z_spread": 0.03}, "asset_vol", 500, 40, 1e-4)
    assert (spec.low_paths, spec.max_iterations, spec.tolerance_pv) == (500, 40, 1e-4)


def test_wave7b_bond_retirements_and_asw_par() -> None:
    """Wave 7B: retired Bond legacy constructors and new price_from_asw_par."""
    for retired in ("fixed", "floating", "with_convention", "from_cashflows", "with_custom_cashflows"):
        assert not hasattr(Bond, retired), f"Bond.{retired} should be retired"
    assert callable(Bond.builder)
    assert callable(Bond.floating_with_convention)
    assert callable(Bond.zero_coupon)

    bond = (
        Bond
        .example()
        .to_builder()
        .instrument_pricing_overrides({
            "model_config": {
                "asw_forward_curve_id": "USD-SOFR-3M",
                "asw_index_id": "USD-SOFR-3M",
            }
        })
        .build()
    )
    market = (
        MarketContext()
        .insert(DiscountCurve.flat(bond.discount_curve_id, AS_OF, 0.04, "act_365f"))
        .insert(ForwardCurve.flat("USD-SOFR-3M", AS_OF, 0.04, "act_365f"))
    )
    dirty = price_from_asw_par(bond, market, AS_OF, 0.01)
    assert dirty > 0.0


def test_wave7c_other_fixed_income_surface() -> None:
    """Wave 7C: delivery_invoice, calculate_yield_risk, ILB builder fields, and method exposures."""
    fut = BondFuture.example()
    mkt = MarketContext().insert(DiscountCurve.flat(fut.discount_curve_id, AS_OF, 0.04, "act_365f"))
    bond_id = fut.deliverable_basket[0]["bond"].id
    inv = delivery_invoice(fut, bond_id, 110.0, 100_000.0, fut.delivery_start, mkt, AS_OF)
    assert inv["total_invoice"] > 0.0
    assert inv["bond_id"] == bond_id

    risk = calculate_yield_risk(
        [(dt.date(2027, 1, 15), Money(105.0, Currency("USD")))],
        dt.date(2026, 1, 15),
        0.05,
        2,
        DayCount.ACT_365F,
    )
    assert risk["modified_duration"] > 0.0

    ilb = (
        InflationLinkedBond
        .example()
        .to_builder()
        .nominal_benchmark_bond(Bond.example())
        .index_ratio_reference_date(AS_OF)
        .build()
    )
    assert ilb.nominal_benchmark_bond is not None
    assert ilb.index_ratio_reference_date == AS_OF

    # Verify key Wave 7C method bindings are present on their classes.
    for cls, method in (
        (ConvertibleBond, "parity_as_of"),
        (ConvertibleBond, "conversion_premium_as_of"),
        (ConvertibleBond, "crr_domain_lower_bound"),
        (ConvertibleBond, "implied_vol_with_controls"),
        (ConvertibleBond, "implied_hazard_spread"),
        (InflationLinkedBond, "real_yield_with_convention"),
        (InflationLinkedBond, "real_duration_with_convention"),
        (InflationLinkedBond, "breakeven_inflation_vs_bond"),
        (TermLoan, "evaluate_ytw"),
        (RevolvingCredit, "weighted_average_cost_over_horizon"),
        (RevolvingCredit, "facility_fee_bp_at"),
        (RevolvingCredit, "lc_fee_bp_at"),
        (RevolvingCredit, "lc_outstanding_at"),
        (AgencyMbsPassthrough, "frozen_strip_z_spread"),
        (AgencyTba, "physical_exchange"),
        (DollarRoll, "physical_exchange"),
    ):
        assert hasattr(cls, method), f"{cls.__name__}.{method} missing"


def test_wave7d_equity_and_market_context_stochastic_vol() -> None:
    """Wave 7D: RealEstateAsset retirement, VIX future curve id, Equity.forward_price_per_share, stochastic vol."""
    assert not hasattr(RealEstateAsset, "terminal_growth_rate")
    assert VolatilityIndexFuture.example().discount_curve_id != ""

    eq = Equity.example()
    mkt = (
        MarketContext()
        .insert(DiscountCurve.flat(eq.discount_curve_id, AS_OF, 0.04, "act_365f"))
        .insert_price(eq.spot_id or eq.ticker, 100.0, "USD")
        .insert_price(eq.div_yield_id or "AAPL-DIV", 0.01)
    )
    fwd = eq.forward_price_per_share(mkt, AS_OF, dt.date(2026, 1, 15))
    assert fwd.amount > 100.0

    sv_model = {
        "underlying": "SPX",
        "base_date": AS_OF.isoformat(),
        "day_count": "act_365f",
        "parameters": {"type": "heston", "v0": 0.04, "kappa": 2.0, "theta": 0.04, "vol_of_vol": 0.3, "rho": -0.7},
    }
    mkt.insert_stochastic_vol_model(sv_model)
    loaded = mkt.get_stochastic_vol_model("heston", "SPX")
    assert loaded["underlying"] == "SPX"
    assert loaded["parameters"]["type"] == "heston"


def test_wave7e_and_7f_builder_and_result_fields() -> None:
    """Wave 7E/7F: position/spot_basis/payment_date on options & exotics; StructuredCredit fields; retired credit_duration."""
    assert not hasattr(TrancheMetrics, "credit_duration")

    for cls in (
        CommoditySpotOption,
        CommodityAsianOption,
        CommoditySpreadOption,
        CommoditySwaption,
        AsianOption,
        BarrierOption,
        CallableRangeAccrual,
        LookbackOption,
        FxBarrierOption,
        FxDigitalOption,
        FxTouchOption,
        QuantoOption,
        RangeAccrual,
    ):
        ex = cls.example()
        assert ex.position in ("long", "short"), cls.__name__
        flipped = ex.to_builder().position("short" if ex.position == "long" else "long").build()
        assert flipped.position != ex.position, cls.__name__

    for cls in (FxBarrierOption, FxDigitalOption, FxTouchOption, QuantoOption):
        ex = cls.example()
        assert ex.spot_basis is not None
        assert isinstance(ex.payment_date, dt.date)
    assert isinstance(FxDigitalOption.example().benchmark_value_date, dt.date)

    sc = StructuredCredit.example().to_builder().zero_z_spread_cs01(True).include_same_day_cashflows(False).build()
    assert sc.zero_z_spread_cs01 is True
    assert sc.include_same_day_cashflows is False
    assert hasattr(sc, "starter_profile")
    assert hasattr(sc, "factor_mean_reversion")
    assert hasattr(sc, "stochastic_seed")
    assert hasattr(sc, "compute_draw_spread_attribution")
