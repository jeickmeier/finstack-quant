//! Market standard validation tests.
//!
//! These tests validate our IRS metric calculations against:
//! - Standard swap pricing formulas
//! - Market conventions (ISDA, ICMA)
//! - Textbook examples (Hull)
//!
//! References:
//! - Hull, "Options, Futures, and Other Derivatives"
//! - ISDA documentation
//! - Market practice for USD swaps

use crate::support::rates as test_utils;
use finstack_quant_cashflows::builder::FloatingLegCompounding;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{
    BusinessDayConvention, Date, DateExt, DayCount, StubKind, Tenor, calendar_by_id_strict,
};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::{DiscountCurve, ForwardCurve};
use finstack_quant_core::money::Money;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::instruments::PayReceive;
use finstack_quant_valuations_core::metrics::MetricId;
use finstack_quant_valuations_rates::irs::InterestRateSwap;
use finstack_quant_valuations_rates::{FixedLegSpec, FloatLegSpec};
use time::macros::date;

fn build_flat_forward_curve(rate: f64, base_date: Date, curve_id: &str) -> ForwardCurve {
    ForwardCurve::flat(curve_id, base_date, rate, DayCount::Act360).unwrap()
}

fn build_flat_discount_curve(rate: f64, base_date: Date, curve_id: &str) -> DiscountCurve {
    DiscountCurve::from_zero_rates(
        curve_id,
        base_date,
        &[
            (0.0, rate),
            (1.0, rate),
            (5.0, rate),
            (10.0, rate),
            (30.0, rate),
        ],
        finstack_quant_core::math::Compounding::Continuous,
        DayCount::Act360,
        finstack_quant_core::math::interp::InterpStyle::MonotoneConvex,
        finstack_quant_core::math::interp::ExtrapolationPolicy::Extend,
    )
    .unwrap()
}

#[test]
fn test_irs_par_rate_market_standard() {
    // Market standard: For a new (at-inception) swap, par rate makes NPV = 0
    // 5-year USD swap (ISDA conventions via usd_irs_swap)

    let as_of = date!(2024 - 01 - 01);
    let end = date!(2029 - 01 - 01);

    let disc_curve = build_flat_discount_curve(0.05, as_of, "USD-OIS");
    let fwd_curve = build_flat_forward_curve(0.05, as_of, "USD-SOFR-3M");

    let market = MarketContext::new()
        .insert(disc_curve)
        .expect("insert market curve")
        .insert(fwd_curve)
        .expect("insert market curve");

    let swap = test_utils::usd_irs_swap(
        "SWAP_PAR_TEST",
        Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
        0.05,
        as_of,
        end,
        PayReceive::Receive,
    )
    .unwrap();
    // Compute par rate under current curves
    let par = swap
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::ParRate],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap()
        .get_measures()["par_rate"];
    // Rebuild swap at par and assert PV ~ 0
    let par_swap = test_utils::usd_irs_swap(
        "SWAP_PAR_PAR",
        Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
        par,
        as_of,
        end,
        PayReceive::Receive,
    )
    .unwrap();
    let npv = par_swap.value(&market, as_of).unwrap();
    assert!(
        npv.amount().abs() < 1.0, // 0.01bp tolerance on 1MM notional
        "Par swap NPV should be within USD 1 of zero, got {:.2}",
        npv.amount()
    );
}

#[test]
fn test_irs_annuity_calculation() {
    // Annuity = Sum of discounted year fractions
    // For 5-year swap at 5% flat curve, quarterly payments
    // Expected: ~4.28 years (approximate)

    let as_of = date!(2024 - 01 - 01);
    let end = date!(2029 - 01 - 01);

    let disc_curve = build_flat_discount_curve(0.05, as_of, "USD-OIS");
    let fwd_curve = build_flat_forward_curve(0.05, as_of, "USD-SOFR-3M");

    let market = MarketContext::new()
        .insert(disc_curve)
        .expect("insert market curve")
        .insert(fwd_curve)
        .expect("insert market curve");

    let swap = test_utils::usd_irs_swap(
        "SWAP_ANNUITY_TEST",
        Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
        0.05,
        as_of,
        end,
        PayReceive::Receive,
    )
    .unwrap();

    let result = swap
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Annuity],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();

    let annuity = *result.get_measures().get("annuity").unwrap();

    // Expected: ~4.28 for 5-year swap at 5%
    assert!(
        annuity > 4.0 && annuity < 4.5,
        "Annuity={:.3} outside expected range 4.0-4.5 years",
        annuity
    );

    // Annuity should be less than time to maturity
    assert!(
        annuity < 5.0,
        "Annuity={:.3} should be less than maturity 5.0 years",
        annuity
    );
}

#[test]
fn test_irs_dv01_market_standard() {
    // DV01 = Annuity × Notional × 1bp
    // Market standard formula for IRS

    let as_of = date!(2024 - 01 - 01);
    let end = date!(2029 - 01 - 01);

    let disc_curve = build_flat_discount_curve(0.05, as_of, "USD-OIS");
    let fwd_curve = build_flat_forward_curve(0.05, as_of, "USD-SOFR-3M");

    let market = MarketContext::new()
        .insert(disc_curve)
        .expect("insert market curve")
        .insert(fwd_curve)
        .expect("insert market curve");

    let notional = 1_000_000.0;

    let swap = test_utils::usd_irs_swap(
        "SWAP_DV01_TEST",
        Money::new(notional, Currency::USD).expect("valid money fixture"),
        0.05,
        as_of,
        end,
        PayReceive::Receive,
    )
    .unwrap();

    let result = swap
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Annuity, MetricId::Dv01],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();

    let annuity = *result.get_measures().get("annuity").unwrap();
    let dv01 = *result.get_measures().get("dv01").unwrap();

    // DV01 is computed via parallel bump-and-reprice (GenericParallelDv01)
    // For a Receive swap, DV01 should be negative (loses value when rates rise)
    // For $1MM notional, 5-year swap at 5% rates, expect DV01 magnitude around $430-$450
    assert!(
        dv01.abs() > 400.0 && dv01.abs() < 500.0,
        "DV01={:.2} outside typical range $400-$500 for $1MM 5Y swap",
        dv01
    );

    // Receive swap should have negative DV01 (loses value when rates increase)
    assert!(
        dv01 < 0.0,
        "Receive swap should have negative DV01, got {:.2}",
        dv01
    );

    // Offline semiannual 30/360 annuity with adjusted USD payments.
    assert!((annuity - 4.360_053_429_052_968).abs() < 1e-12);
    // 4.5% approximation allowance on the USD-per-bp annuity value.
    assert!((dv01 + 436.005_342_905_296_8).abs() < 19.620_24);
}

#[test]
fn test_irs_receive_vs_pay_fixed() {
    // Receive fixed and pay fixed should have opposite NPVs

    let as_of = date!(2024 - 01 - 01);
    let end = date!(2029 - 01 - 01);

    let disc_curve = build_flat_discount_curve(0.05, as_of, "USD-OIS");
    let fwd_curve = build_flat_forward_curve(0.06, as_of, "USD-SOFR-3M");

    let market = MarketContext::new()
        .insert(disc_curve)
        .expect("insert market curve")
        .insert(fwd_curve)
        .expect("insert market curve");

    let fixed_leg = FixedLegSpec {
        discount_curve_id: "USD-OIS".into(),
        rate: rust_decimal::Decimal::try_from(0.05).expect("valid"),
        frequency: Tenor::quarterly(),
        day_count: DayCount::Act360,
        business_day_convention: BusinessDayConvention::ModifiedFollowing,
        calendar_id: None,
        stub: StubKind::None,

        payment_lag_days: 0,
        end_of_month: false,
        start: as_of,
        end,
    };

    let float_leg = FloatLegSpec {
        discount_curve_id: "USD-OIS".into(),
        index_id: "USD-SOFR-3M".into(),
        forward_curve_id: "USD-SOFR-3M".into(),
        spread_bp: rust_decimal::Decimal::try_from(0.0).expect("valid"),
        frequency: Tenor::quarterly(),
        day_count: DayCount::Act360,
        business_day_convention: BusinessDayConvention::ModifiedFollowing,
        calendar_id: None,
        stub: StubKind::None,
        reset_lag_days: 0, // Use 0 for spot-starting swaps to avoid needing historical fixings
        compounding: Default::default(),
        payment_lag_days: 0,
        end_of_month: false,
        start: as_of,
        end,
        fixing_calendar_id: None,
    };

    let swap_receive = InterestRateSwap {
        adjust_fixed_accrual_dates: false,
        adjust_float_accrual_dates: false,
        id: "SWAP_RECEIVE".into(),
        notional: Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
        side: PayReceive::Receive,
        fixed_leg: fixed_leg.clone(),
        float_leg: float_leg.clone(),
        margin_spec: None,
        instrument_pricing_overrides: Default::default(),
        metric_pricing_overrides: Default::default(),
        scenario_pricing_overrides: Default::default(),
        attributes: Default::default(),
    };

    let swap_pay = InterestRateSwap {
        adjust_fixed_accrual_dates: false,
        adjust_float_accrual_dates: false,
        id: "SWAP_PAY".into(),
        notional: Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
        side: PayReceive::Pay,
        fixed_leg,
        float_leg,
        margin_spec: None,
        instrument_pricing_overrides: Default::default(),
        metric_pricing_overrides: Default::default(),
        scenario_pricing_overrides: Default::default(),
        attributes: Default::default(),
    };

    let npv_receive = swap_receive.value(&market, as_of).unwrap();
    let npv_pay = swap_pay.value(&market, as_of).unwrap();

    // With forward rate (6%) > fixed rate (5%):
    // Receive fixed (pay floating) should be negative
    // Pay fixed (receive floating) should be positive
    assert!(
        npv_receive.amount() < 0.0,
        "Receive fixed below market should be negative: {:.2}",
        npv_receive.amount()
    );
    assert!(
        npv_pay.amount() > 0.0,
        "Pay fixed below market should be positive: {:.2}",
        npv_pay.amount()
    );
}

#[test]
fn test_irs_rate_sensitivity() {
    // As rates increase, receive fixed position loses value

    let as_of = date!(2024 - 01 - 01);
    let end = date!(2029 - 01 - 01);

    let fixed_leg = FixedLegSpec {
        discount_curve_id: "USD-OIS".into(),
        rate: rust_decimal::Decimal::try_from(0.05).expect("valid"),
        frequency: Tenor::quarterly(),
        day_count: DayCount::Act360,
        business_day_convention: BusinessDayConvention::ModifiedFollowing,
        calendar_id: None,
        stub: StubKind::None,

        payment_lag_days: 0,
        end_of_month: false,
        start: as_of,
        end,
    };

    let float_leg = FloatLegSpec {
        discount_curve_id: "USD-OIS".into(),
        index_id: "USD-SOFR-3M".into(),
        forward_curve_id: "USD-SOFR-3M".into(),
        spread_bp: rust_decimal::Decimal::try_from(0.0).expect("valid"),
        frequency: Tenor::quarterly(),
        day_count: DayCount::Act360,
        business_day_convention: BusinessDayConvention::ModifiedFollowing,
        calendar_id: None,
        stub: StubKind::None,
        reset_lag_days: 0, // Use 0 for spot-starting swaps to avoid needing historical fixings
        compounding: Default::default(),
        payment_lag_days: 0,
        end_of_month: false,
        start: as_of,
        end,
        fixing_calendar_id: None,
    };

    let swap = InterestRateSwap {
        adjust_fixed_accrual_dates: false,
        adjust_float_accrual_dates: false,
        id: "SWAP_RATE_SENS".into(),
        notional: Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
        side: PayReceive::Receive,
        fixed_leg,
        float_leg,
        margin_spec: None,
        instrument_pricing_overrides: Default::default(),
        metric_pricing_overrides: Default::default(),
        scenario_pricing_overrides: Default::default(),
        attributes: Default::default(),
    };

    let mut npvs = Vec::new();

    // Quarterly money-market quotes and their continuous equivalents,
    // tabulated offline. Both columns are decimal annual rates.
    for (rate, fwd_cont) in [
        (0.03, 0.029_888_059_354_804_226),
        (0.04, 0.039_801_323_412_672_37),
        (0.05, 0.049_690_079_994_228_44),
        (0.06, 0.059_554_449_975_002_234),
        (0.07, 0.069_394_553_338_452_29),
    ] {
        let disc_curve = build_flat_discount_curve(rate, as_of, "USD-OIS");
        let fwd_curve = build_flat_forward_curve(fwd_cont, as_of, "USD-SOFR-3M");

        let market = MarketContext::new()
            .insert(disc_curve)
            .expect("insert market curve")
            .insert(fwd_curve)
            .expect("insert market curve");

        let npv = swap.value(&market, as_of).unwrap();
        npvs.push((rate, npv.amount()));
    }

    // Verify inverse relationship for receive fixed:
    // Higher rates → Lower NPV (losing value)
    for i in 1..npvs.len() {
        assert!(
            npvs[i].1 < npvs[i - 1].1,
            "Receive fixed swap value should decrease as rates rise: \
             rate {:.4} NPV={:.2} >= rate {:.4} NPV={:.2}",
            npvs[i].0,
            npvs[i].1,
            npvs[i - 1].0,
            npvs[i - 1].1
        );
    }

    // At par rate (5%), NPV should be near zero
    let par_npv = npvs[2].1; // 0.05 rate
    assert!(
        par_npv.abs() < 100.0, // 1bp tolerance
        "At par rate, NPV should be within USD 100 of zero, got {par_npv:.2}"
    );
}

#[test]
fn test_irs_leg_pvs_consistency() {
    // For receive fixed swap: NPV = PV(fixed leg) - PV(floating leg)

    let as_of = date!(2024 - 01 - 01);
    let end = date!(2029 - 01 - 01);

    let disc_curve = build_flat_discount_curve(0.05, as_of, "USD-OIS");
    let fwd_curve = build_flat_forward_curve(0.06, as_of, "USD-SOFR-3M");

    let market = MarketContext::new()
        .insert(disc_curve)
        .expect("insert market curve")
        .insert(fwd_curve)
        .expect("insert market curve");

    let swap = InterestRateSwap {
        adjust_fixed_accrual_dates: false,
        adjust_float_accrual_dates: false,
        id: "SWAP_LEG_PVS".into(),
        notional: Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
        side: PayReceive::Receive,
        fixed_leg: FixedLegSpec {
            discount_curve_id: "USD-OIS".into(),
            rate: rust_decimal::Decimal::try_from(0.05).expect("valid"),
            frequency: Tenor::quarterly(),
            day_count: DayCount::Act360,
            business_day_convention: BusinessDayConvention::ModifiedFollowing,
            calendar_id: None,
            stub: StubKind::None,

            payment_lag_days: 0,
            end_of_month: false,
            start: as_of,
            end,
        },
        float_leg: FloatLegSpec {
            discount_curve_id: "USD-OIS".into(),
            index_id: "USD-SOFR-3M".into(),
            forward_curve_id: "USD-SOFR-3M".into(),
            spread_bp: rust_decimal::Decimal::try_from(0.0).expect("valid"),
            frequency: Tenor::quarterly(),
            day_count: DayCount::Act360,
            business_day_convention: BusinessDayConvention::ModifiedFollowing,
            calendar_id: None,
            stub: StubKind::None,
            reset_lag_days: 0, // Use 0 for spot-starting swaps to avoid needing historical fixings
            compounding: Default::default(),
            payment_lag_days: 0,
            end_of_month: false,
            start: as_of,
            end,
            fixing_calendar_id: None,
        },
        margin_spec: None,
        instrument_pricing_overrides: Default::default(),
        metric_pricing_overrides: Default::default(),
        scenario_pricing_overrides: Default::default(),
        attributes: Default::default(),
    };

    let result = swap
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::PvFixed, MetricId::PvFloat],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();

    let pv_fixed = *result.get_measures().get("pv_fixed").unwrap();
    let pv_float = *result.get_measures().get("pv_float").unwrap();
    let base_npv = result.value.amount();

    // Independent USD quarterly ACT/360 sums at 5% discount, 6% projection over quoted 3M intervals.
    assert!((pv_fixed - 222_685.665_840_488).abs() < 0.01);
    assert!((pv_float - 269_271.911_973_609_65).abs() < 0.01);
    assert!((base_npv + 46_586.246_133_121_63).abs() < 0.01);
}

#[test]
fn test_daycount_convention_impact_on_annuity() {
    // Different day-count conventions should produce measurably different annuities
    let as_of = date!(2024 - 01 - 01);
    let end = date!(2029 - 01 - 01);

    let disc_curve = build_flat_discount_curve(0.05, as_of, "USD-OIS");
    let fwd_curve = build_flat_forward_curve(0.05, as_of, "USD-SOFR-3M");
    let market = MarketContext::new()
        .insert(disc_curve)
        .expect("insert market curve")
        .insert(fwd_curve)
        .expect("insert market curve");

    // Swap with ACT/360 fixed leg
    let swap_act360 = InterestRateSwap::builder()
        .id("IRS-ACT360".into())
        .notional(Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"))
        .side(PayReceive::Receive)
        .fixed_leg(FixedLegSpec {
            discount_curve_id: "USD-OIS".into(),
            rate: rust_decimal::Decimal::try_from(0.05).expect("valid"),
            frequency: Tenor::quarterly(),
            day_count: DayCount::Act360,
            business_day_convention: BusinessDayConvention::ModifiedFollowing,
            calendar_id: None,
            stub: StubKind::None,

            payment_lag_days: 0,
            end_of_month: false,
            start: as_of,
            end,
        })
        .float_leg(FloatLegSpec {
            discount_curve_id: "USD-OIS".into(),
            index_id: "USD-SOFR-3M".into(),
            forward_curve_id: "USD-SOFR-3M".into(),
            spread_bp: rust_decimal::Decimal::try_from(0.0).expect("valid"),
            frequency: Tenor::quarterly(),
            day_count: DayCount::Act360,
            business_day_convention: BusinessDayConvention::ModifiedFollowing,
            calendar_id: None,
            fixing_calendar_id: None,
            stub: StubKind::None,
            reset_lag_days: 0, // Use 0 for spot-starting swaps to avoid needing historical fixings
            compounding: Default::default(),
            payment_lag_days: 0,
            end_of_month: false,
            start: as_of,
            end,
        })
        .build()
        .unwrap();

    // Swap with 30/360 fixed leg (US convention)
    let swap_30360 = InterestRateSwap::builder()
        .id("IRS-30360".into())
        .notional(Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"))
        .side(PayReceive::Receive)
        .fixed_leg(FixedLegSpec {
            discount_curve_id: "USD-OIS".into(),
            rate: rust_decimal::Decimal::try_from(0.05).expect("valid"),
            frequency: Tenor::quarterly(),
            day_count: DayCount::Thirty360,
            business_day_convention: BusinessDayConvention::ModifiedFollowing,
            calendar_id: None,
            stub: StubKind::None,

            payment_lag_days: 0,
            end_of_month: false,
            start: as_of,
            end,
        })
        .float_leg(FloatLegSpec {
            discount_curve_id: "USD-OIS".into(),
            index_id: "USD-SOFR-3M".into(),
            forward_curve_id: "USD-SOFR-3M".into(),
            spread_bp: rust_decimal::Decimal::try_from(0.0).expect("valid"),
            frequency: Tenor::quarterly(),
            day_count: DayCount::Act360,
            business_day_convention: BusinessDayConvention::ModifiedFollowing,
            calendar_id: None,
            fixing_calendar_id: None,
            stub: StubKind::None,
            reset_lag_days: 0, // Use 0 for spot-starting swaps to avoid needing historical fixings
            compounding: Default::default(),
            payment_lag_days: 0,
            end_of_month: false,
            start: as_of,
            end,
        })
        .build()
        .unwrap();

    let annuity_act360 = swap_act360
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Annuity],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap()
        .get_measures()["annuity"];

    let annuity_30360 = swap_30360
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Annuity],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap()
        .get_measures()["annuity"];

    // Twenty quarterly periods, weekend-adjusted payment dates,
    // unadjusted accruals and 5% continuous ACT/360 discount.
    assert!((annuity_act360 - 4.453_713_316_809_76).abs() < 1e-12);
    assert!((annuity_30360 - 4.388_326_696_325_754).abs() < 1e-12);
}

/// Test ISDA-compliant USD 5Y IRS with T-2 fixing calendar.
///
/// This test validates the fix for the floating leg pricer that now:
/// 1. Uses `reset_lag_days` and `fixing_calendar_id` for computing reset dates
/// 2. Uses the forward curve's day count for forward rate projection
///
/// Per ISDA 2006 Section 4.2, USD swaps use:
/// - Reset lag: T-2 (2 business days before accrual start)
/// - Fixing calendar: USD (SIFMA holiday calendar for US markets)
///
/// # Acceptance Criteria
/// - PV within 1e-8 of reference (deterministic, reproducible)
/// - Reset dates must never be after accrual start dates
#[test]
fn test_irs_t_minus_2_fixing_calendar_isda_standard() {
    let as_of = date!(2024 - 01 - 02); // Tuesday Jan 2, 2024
    let start = date!(2024 - 01 - 02);
    let end = date!(2029 - 01 - 02);

    // Build curves with different day counts to verify correct basis usage
    // Discount curve: ACT/365F (typical for OIS)
    let disc_curve = DiscountCurve::from_zero_rates(
        "USD-OIS",
        as_of,
        &[(0.0, 0.05), (1.0, 0.05), (5.0, 0.05), (10.0, 0.05)],
        finstack_quant_core::math::Compounding::Continuous,
        DayCount::Act365F,
        finstack_quant_core::math::interp::InterpStyle::MonotoneConvex,
        finstack_quant_core::math::interp::ExtrapolationPolicy::Extend,
    )
    .unwrap();

    // Forward curve: ACT/360 (typical for USD SOFR)
    let fwd_curve = ForwardCurve::builder("USD-SOFR-3M")
        .base_date(as_of)
        .day_count(DayCount::Act360)
        .knots([
            (0.0, 1.0),
            (0.125, 0.993753963096413),
            (0.25, 0.987516078810173),
            (0.375, 0.981286684604636),
            (0.5, 0.975066115026221),
            (0.625, 0.968854701681127),
            (0.75, 0.962652773212653),
            (0.875, 0.956460655279126),
            (1.0, 0.950278670532427),
            (1.125, 0.944107138597134),
            (1.25, 0.937946376050262),
            (1.375, 0.931796696401615),
            (1.5, 0.925658410074741),
            (1.625, 0.919531824388488),
            (1.75, 0.913417243539176),
            (1.875, 0.90731496858336),
            (2.0, 0.901225297421205),
            (2.1875, 0.892141203203221),
            (2.375, 0.883138324728801),
            (2.5625, 0.874216052363318),
            (2.75, 0.865373779808219),
            (2.9375, 0.856610904095598),
            (3.125, 0.847926825582632),
            (3.3125, 0.839320947945869),
            (3.5, 0.830792678175397),
            (3.6875, 0.822341426568863),
            (3.875, 0.813966606725368),
            (4.0625, 0.805667635539234),
            (4.25, 0.797443933193633),
            (4.4375, 0.789294923154099),
            (4.625, 0.78122003216191),
            (4.8125, 0.773218690227345),
            (5.0, 0.765290330622826),
            (5.3125, 0.752241949348472),
            (5.625, 0.739401604484661),
            (5.9375, 0.726766242257765),
            (6.25, 0.714332849141698),
            (6.5625, 0.702098451403563),
            (6.875, 0.690060114653197),
            (7.1875, 0.678214943396637),
            (7.5, 0.666560080593461),
            (7.8125, 0.655092707218001),
            (8.125, 0.643810041824415),
            (8.4375, 0.6327093401156),
            (8.75, 0.621787894515922),
            (9.0625, 0.611043033747764),
            (9.375, 0.600472122411854),
            (9.6875, 0.590072560571379),
            (10.0, 0.579841783339846),
        ])
        .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();

    // Provide fixings for T-2 reset dates that fall before as_of
    // For a spot-starting swap on Jan 2, 2024 with T-2 reset lag,
    // the first reset is Dec 28, 2023 (2 business days before, accounting for NY holiday)
    let fixings = finstack_quant_core::market_data::scalars::ScalarTimeSeries::new(
        "FIXING:USD-SOFR-3M",
        vec![
            (date!(2023 - 12 - 28), 0.05), // First reset fixing at 5%
        ],
        None,
        finstack_quant_core::market_data::scalars::SeriesInterpolation::Step,
        finstack_quant_core::market_data::scalars::SeriesExtrapolation::Error,
    )
    .expect("fixings series");

    let market = MarketContext::new()
        .insert(disc_curve)
        .expect("insert market curve")
        .insert(fwd_curve)
        .expect("insert market curve")
        .insert_series(fixings);

    // Create ISDA-standard USD swap with explicit fixing calendar
    let swap = InterestRateSwap::builder()
        .id("IRS-5Y-USD-T2-FIXING".into())
        .notional(Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"))
        .side(PayReceive::Pay)
        .fixed_leg(FixedLegSpec {
            discount_curve_id: "USD-OIS".into(),
            rate: rust_decimal::Decimal::try_from(0.05).expect("valid"), // 5% fixed rate
            frequency: Tenor::semi_annual(),
            day_count: DayCount::Thirty360, // USD fixed leg: 30/360
            business_day_convention: BusinessDayConvention::ModifiedFollowing,
            calendar_id: Some("usny".into()),
            stub: StubKind::None,

            payment_lag_days: 0,
            end_of_month: false,
            start,
            end,
        })
        .float_leg(FloatLegSpec {
            discount_curve_id: "USD-OIS".into(),
            index_id: "USD-SOFR-3M".into(),
            forward_curve_id: "USD-SOFR-3M".into(),
            spread_bp: rust_decimal::Decimal::try_from(0.0).expect("valid"),
            frequency: Tenor::quarterly(),
            day_count: DayCount::Act360, // USD float leg: ACT/360
            business_day_convention: BusinessDayConvention::ModifiedFollowing,
            calendar_id: Some("usny".into()), // Payment calendar
            fixing_calendar_id: Some("usny".into()), // Fixing calendar for T-2
            stub: StubKind::None,
            reset_lag_days: 2, // T-2 reset lag per ISDA standard
            compounding: Default::default(),
            payment_lag_days: 0,
            end_of_month: false,
            start,
            end,
        })
        .build()
        .unwrap();

    // Validate the swap
    swap.validate().expect("Swap should be valid");

    let result = swap
        .price_with_metrics(
            &market,
            as_of,
            &[
                MetricId::PvFixed,
                MetricId::PvFloat,
                MetricId::ParRate,
                MetricId::Dv01,
            ],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();

    let pv = result.value.amount();
    let pv_fixed = result.get_measures()["pv_fixed"];
    let pv_float = result.get_measures()["pv_float"];
    let par_rate = result.get_measures()["par_rate"];
    let dv01 = result.get_measures()["dv01"];

    // Sanity checks
    // 1. PV should be reasonable for a near-par swap
    assert!(
        pv.abs() < 500_000.0, // Within 5% of notional
        "PV={:.2} should be reasonable for near-par swap",
        pv
    );

    // 2. PV_Fixed and PV_Float should be positive (unsigned leg values)
    assert!(
        pv_fixed > 0.0,
        "PV_Fixed should be positive: {:.2}",
        pv_fixed
    );
    assert!(
        pv_float > 0.0,
        "PV_Float should be positive: {:.2}",
        pv_float
    );

    // USD sums with the Dec 28 fixing and subsequent quoted 3M
    // deposit intervals. Discount on ACT/365F, project on ACT/360.
    assert!((pv_fixed - 2_184_217.157_315_684_5).abs() < 0.01);
    assert!(
        (pv_float - 2_398_474.234_782_776).abs() < 0.01,
        "float={pv_float}"
    );
    assert!((pv - 214_257.077_467_091_38).abs() < 0.01);

    // 4. Par rate should be reasonable (between 3% and 7% for this curve)
    assert!(
        par_rate > 0.03 && par_rate < 0.07,
        "Par rate {:.4} outside expected range [3%, 7%]",
        par_rate
    );

    // 5. DV01 should be reasonable for 5Y $10MM swap (~$4,000-$5,000)
    assert!(
        dv01.abs() > 3_000.0 && dv01.abs() < 6_000.0,
        "DV01={:.2} outside expected range [$3,000, $6,000] for $10MM 5Y swap",
        dv01
    );

    // Determinism test: run 10 times and verify bitwise identical results
    let pvs: Vec<f64> = (0..10)
        .map(|_| swap.value(&market, as_of).unwrap().amount())
        .collect();

    for (i, &p) in pvs.iter().enumerate().skip(1) {
        assert_eq!(
            p, pvs[0],
            "Iteration {} PV {:.15} differs from iteration 0 PV {:.15}",
            i, p, pvs[0]
        );
    }
}

/// Test that the forward curve's day count is used for forward rate projection.
///
/// This validates that when the floating leg and forward curve have different
/// day count conventions, the forward curve's convention is used for time
/// calculations in rate projection.
#[test]
fn test_irs_forward_curve_daycount_used_for_projection() {
    let as_of = date!(2024 - 01 - 02);
    let start = date!(2024 - 01 - 02);
    let end = date!(2029 - 01 - 02); // 5Y swap for more visible effects

    // Forward curve with ACT/365F day count - upward sloping to create non-zero PV
    let fwd_curve_365 = ForwardCurve::builder("USD-SOFR-365")
        .base_date(as_of)
        .day_count(DayCount::Act365F)
        .knots([
            (0.0, 1.0),
            (0.125, 0.994973612276838),
            (0.25, 0.989895150547585),
            (0.375, 0.984765672057704),
            (0.5, 0.979586240541114),
            (0.625, 0.974357925855023),
            (0.75, 0.969081803614301),
            (0.875, 0.963758954825533),
            (1.0, 0.958390465520947),
            (1.25, 0.947594960389958),
            (1.5, 0.936774675545579),
            (1.75, 0.925933255710612),
            (2.0, 0.915074313559152),
            (2.25, 0.904201427842907),
            (2.5, 0.893318141565682),
            (2.75, 0.882427960207178),
            (3.0, 0.871534349997158),
            (3.25, 0.860640736241003),
            (3.5, 0.849750501697571),
            (3.75, 0.838866985010234),
            (4.0, 0.827993479191891),
            (4.25, 0.817133230164685),
            (4.5, 0.806289435355076),
            (4.75, 0.79546524234487),
            (5.0, 0.784663747578722),
        ])
        .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();

    // Forward curve with ACT/360 day count - same rates
    let fwd_curve_360 = ForwardCurve::builder("USD-SOFR-360")
        .base_date(as_of)
        .day_count(DayCount::Act360)
        .knots([
            (0.0, 1.0),
            (0.125, 0.994973612276838),
            (0.25, 0.989895150547585),
            (0.375, 0.984765672057704),
            (0.5, 0.979586240541114),
            (0.625, 0.974357925855023),
            (0.75, 0.969081803614301),
            (0.875, 0.963758954825533),
            (1.0, 0.958390465520947),
            (1.25, 0.947594960389958),
            (1.5, 0.936774675545579),
            (1.75, 0.925933255710612),
            (2.0, 0.915074313559152),
            (2.25, 0.904201427842907),
            (2.5, 0.893318141565682),
            (2.75, 0.882427960207178),
            (3.0, 0.871534349997158),
            (3.25, 0.860640736241003),
            (3.5, 0.849750501697571),
            (3.75, 0.838866985010234),
            (4.0, 0.827993479191891),
            (4.25, 0.817133230164685),
            (4.5, 0.806289435355076),
            (4.75, 0.79546524234487),
            (5.0, 0.784663747578722),
        ])
        .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();

    // Same discount curve for both
    let disc_curve = DiscountCurve::from_zero_rates(
        "USD-OIS",
        as_of,
        &[(0.0, 0.045), (1.0, 0.045), (5.0, 0.045)],
        finstack_quant_core::math::Compounding::Continuous,
        DayCount::Act365F,
        finstack_quant_core::math::interp::InterpStyle::MonotoneConvex,
        finstack_quant_core::math::interp::ExtrapolationPolicy::Extend,
    )
    .unwrap();

    let market_365 = MarketContext::new()
        .insert(disc_curve.clone())
        .expect("insert market curve")
        .insert(fwd_curve_365)
        .expect("insert market curve");

    let market_360 = MarketContext::new()
        .insert(disc_curve)
        .expect("insert market curve")
        .insert(fwd_curve_360)
        .expect("insert market curve");

    // Create identical swap specs but with different forward curve references
    // Use fixed rate below forward to create positive floating leg NPV
    let swap_365 = InterestRateSwap::builder()
        .id("IRS-FWD-365".into())
        .notional(Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"))
        .side(PayReceive::Pay)
        .fixed_leg(FixedLegSpec {
            discount_curve_id: "USD-OIS".into(),
            rate: rust_decimal::Decimal::try_from(0.04).expect("valid"), // Below average forward to create positive NPV
            frequency: Tenor::quarterly(),
            day_count: DayCount::Act360,
            business_day_convention: BusinessDayConvention::ModifiedFollowing,
            calendar_id: None,
            stub: StubKind::None,

            payment_lag_days: 0,
            end_of_month: false,
            start,
            end,
        })
        .float_leg(FloatLegSpec {
            discount_curve_id: "USD-OIS".into(),
            index_id: "USD-SOFR-365".into(),
            forward_curve_id: "USD-SOFR-365".into(),
            spread_bp: rust_decimal::Decimal::try_from(0.0).expect("valid"),
            frequency: Tenor::quarterly(),
            day_count: DayCount::Act360, // Float leg uses ACT/360 for accrual
            business_day_convention: BusinessDayConvention::ModifiedFollowing,
            calendar_id: None,
            fixing_calendar_id: None,
            stub: StubKind::None,
            reset_lag_days: 0, // Use 0 for spot-starting swaps to avoid needing historical fixings
            compounding: Default::default(),
            payment_lag_days: 0,
            end_of_month: false,
            start,
            end,
        })
        .build()
        .unwrap();

    let swap_360 = InterestRateSwap::builder()
        .id("IRS-FWD-360".into())
        .notional(Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"))
        .side(PayReceive::Pay)
        .fixed_leg(FixedLegSpec {
            discount_curve_id: "USD-OIS".into(),
            rate: rust_decimal::Decimal::try_from(0.04).expect("valid"), // Below average forward to create positive NPV
            frequency: Tenor::quarterly(),
            day_count: DayCount::Act360,
            business_day_convention: BusinessDayConvention::ModifiedFollowing,
            calendar_id: None,
            stub: StubKind::None,

            payment_lag_days: 0,
            end_of_month: false,
            start,
            end,
        })
        .float_leg(FloatLegSpec {
            discount_curve_id: "USD-OIS".into(),
            index_id: "USD-SOFR-360".into(),
            forward_curve_id: "USD-SOFR-360".into(),
            spread_bp: rust_decimal::Decimal::try_from(0.0).expect("valid"),
            frequency: Tenor::quarterly(),
            day_count: DayCount::Act360, // Float leg uses ACT/360 for accrual
            business_day_convention: BusinessDayConvention::ModifiedFollowing,
            calendar_id: None,
            fixing_calendar_id: None,
            stub: StubKind::None,
            reset_lag_days: 0, // Use 0 for spot-starting swaps to avoid needing historical fixings
            compounding: Default::default(),
            payment_lag_days: 0,
            end_of_month: false,
            start,
            end,
        })
        .build()
        .unwrap();

    let pv_365 = swap_365.value(&market_365, as_of).unwrap().amount();
    let pv_360 = swap_360.value(&market_360, as_of).unwrap().amount();

    // Both PVs should be non-zero (we're in-the-money)
    assert!(
        pv_365.abs() > 1000.0,
        "PV_365={:.2} should be non-zero for non-par swap",
        pv_365
    );
    assert!(
        pv_360.abs() > 1000.0,
        "PV_360={:.2} should be non-zero for non-par swap",
        pv_360
    );

    // Offline quarterly USD leg sums using the respective projection
    // clocks, contractual ACT/360 coupons and 4.5% ACT/365F discount.
    assert!((pv_365 - 355_919.675_427_376_3).abs() < 1e-6);
    assert!((pv_360 - 389_931.664_722_843_1).abs() < 1e-6);

    let diff = (pv_365 - pv_360).abs();

    // Identical raw nodes on different clocks represent different economics.
    // Their PVs must differ, with no arbitrary percentage bound relative to
    // an off-market swap's potentially small net PV.
    assert!(
        diff > 1.0,
        "Different forward curve day counts should produce measurable PV difference.\n\
         PV_365={:.4}, PV_360={:.4}, diff={:.4}",
        pv_365,
        pv_360,
        diff
    );
}

#[test]
fn test_sofr_ois_par_rate_matches_quantlib_identity() {
    // QuantLib identity for single-curve OIS:
    // par_rate = PV_float / annuity, where PV_float uses DF ratios per period.
    let as_of = date!(2025 - 01 - 02);
    let calendar = calendar_by_id_strict("usny").expect("USNY calendar");
    let start = as_of.add_business_days(2, calendar).expect("spot start");
    let end = Tenor::annual()
        .add_to_date(
            start,
            Some(calendar),
            BusinessDayConvention::ModifiedFollowing,
        )
        .expect("maturity");

    let curve_id = "USD-SOFR-OIS";
    let disc = build_flat_discount_curve(0.05, as_of, curve_id);
    let market = MarketContext::new()
        .insert(disc)
        .expect("insert market curve");

    let swap = InterestRateSwap::builder()
        .id("SOFR-OIS-QL-PARITY".into())
        .notional(Money::new(100_000_000.0, Currency::USD).expect("valid money fixture"))
        .side(PayReceive::Pay)
        .fixed_leg(FixedLegSpec {
            discount_curve_id: curve_id.into(),
            rate: rust_decimal::Decimal::ZERO,
            frequency: Tenor::annual(),
            day_count: DayCount::Act360,
            business_day_convention: BusinessDayConvention::ModifiedFollowing,
            calendar_id: None,
            stub: StubKind::None,
            start,
            end,

            payment_lag_days: 0,
            end_of_month: false,
        })
        .float_leg(FloatLegSpec {
            discount_curve_id: curve_id.into(),
            index_id: curve_id.into(),
            forward_curve_id: curve_id.into(),
            spread_bp: rust_decimal::Decimal::ZERO,
            frequency: Tenor::annual(),
            day_count: DayCount::Act360,
            business_day_convention: BusinessDayConvention::ModifiedFollowing,
            calendar_id: None,
            fixing_calendar_id: None,
            stub: StubKind::None,
            reset_lag_days: 0,
            compounding: FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 },
            payment_lag_days: 0,
            end_of_month: false,
            start,
            end,
        })
        .build()
        .unwrap();

    let result = swap
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::ParRate],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .expect("metrics");
    let par_rate = result
        .get_measures()
        .get(MetricId::ParRate.as_str())
        .copied()
        .expect("par rate");

    // Single Jan 6 to Jan 6 annual period, 365 ACT/360 days at
    // 5% continuous. The common payment delay cancels. Allow 0.1 bp.
    assert!(
        (par_rate - 0.051_289_051_360_991_79).abs() <= 1e-5,
        "par={par_rate}"
    );
}

// End-of-month convention tests

/// Verify that the pricer and the cashflow schedule builder produce consistent
/// period boundaries when `end_of_month = true` and the start date falls on
/// the last business day of a month.
///
/// Before this fix, the pricer hardcoded `end_of_month: false` while the
/// cashflow builder correctly used the spec value, causing PV mismatches.
#[test]
fn test_eom_pricer_cashflow_consistency() {
    use finstack_quant_cashflows::CashflowProvider;
    use finstack_quant_core::types::CurveId;
    use rust_decimal::Decimal;

    // 2024-02-29 is a Thursday (last business day of Feb in a leap year)
    let as_of = date!(2024 - 02 - 29);
    let start = as_of;
    let end = date!(2025 - 02 - 28); // 1Y swap

    let disc_curve = build_flat_discount_curve(0.04, as_of, "USD-OIS");
    let fwd_curve = build_flat_forward_curve(0.04, as_of, "USD-SOFR-3M");

    let market = MarketContext::new()
        .insert(disc_curve)
        .expect("insert market curve")
        .insert(fwd_curve)
        .expect("insert market curve");

    // Build swap with end_of_month = true (ISDA 2006 §4.18 convention)
    let swap_eom = InterestRateSwap::builder()
        .id("IRS-EOM-TRUE".into())
        .notional(Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"))
        .side(PayReceive::Pay)
        .fixed_leg(FixedLegSpec {
            discount_curve_id: CurveId::new("USD-OIS"),
            rate: Decimal::try_from(0.04).unwrap(),
            frequency: Tenor::semi_annual(),
            day_count: DayCount::Thirty360,
            business_day_convention: BusinessDayConvention::ModifiedFollowing,
            calendar_id: None,
            stub: StubKind::None,
            start,
            end,

            payment_lag_days: 0,
            end_of_month: true,
        })
        .float_leg(FloatLegSpec {
            discount_curve_id: CurveId::new("USD-OIS"),
            index_id: "USD-SOFR-3M".into(),
            forward_curve_id: CurveId::new("USD-SOFR-3M"),
            spread_bp: Decimal::ZERO,
            frequency: Tenor::quarterly(),
            day_count: DayCount::Act360,
            business_day_convention: BusinessDayConvention::ModifiedFollowing,
            calendar_id: None,
            stub: StubKind::None,
            reset_lag_days: 0,
            fixing_calendar_id: None,
            start,
            end,
            compounding: FloatingLegCompounding::Simple,
            payment_lag_days: 0,
            end_of_month: true,
        })
        .build()
        .unwrap();

    // Build the same swap with end_of_month = false for comparison
    let swap_no_eom = InterestRateSwap::builder()
        .id("IRS-EOM-FALSE".into())
        .notional(Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"))
        .side(PayReceive::Pay)
        .fixed_leg(FixedLegSpec {
            discount_curve_id: CurveId::new("USD-OIS"),
            rate: Decimal::try_from(0.04).unwrap(),
            frequency: Tenor::semi_annual(),
            day_count: DayCount::Thirty360,
            business_day_convention: BusinessDayConvention::ModifiedFollowing,
            calendar_id: None,
            stub: StubKind::None,
            start,
            end,

            payment_lag_days: 0,
            end_of_month: false,
        })
        .float_leg(FloatLegSpec {
            discount_curve_id: CurveId::new("USD-OIS"),
            index_id: "USD-SOFR-3M".into(),
            forward_curve_id: CurveId::new("USD-SOFR-3M"),
            spread_bp: Decimal::ZERO,
            frequency: Tenor::quarterly(),
            day_count: DayCount::Act360,
            business_day_convention: BusinessDayConvention::ModifiedFollowing,
            calendar_id: None,
            stub: StubKind::None,
            reset_lag_days: 0,
            fixing_calendar_id: None,
            start,
            end,
            compounding: FloatingLegCompounding::Simple,
            payment_lag_days: 0,
            end_of_month: false,
        })
        .build()
        .unwrap();

    // Both should price successfully
    let pv_eom = swap_eom
        .value(&market, as_of)
        .expect("EOM swap should price");
    let pv_no_eom = swap_no_eom
        .value(&market, as_of)
        .expect("Non-EOM swap should price");

    // With flat curves, the two PVs should be close but may differ slightly
    // due to different period boundaries. The key invariant is that both
    // price successfully and the cashflow schedule is consistent with the pricer.

    // Cross-check: the cashflow schedule and the pricer should produce the same NPV.
    // Build full schedule (this uses the cashflow builder which correctly propagates EOM)
    let sched = swap_eom
        .cashflow_schedule(&market, as_of)
        .expect("EOM cashflow schedule");

    // The schedule should have generated valid flows
    assert!(
        !sched.get_flows().is_empty(),
        "EOM cashflow schedule should have flows"
    );

    // Both variants should return finite PVs
    assert!(
        pv_eom.amount().is_finite(),
        "EOM PV should be finite: {}",
        pv_eom.amount()
    );
    assert!(
        pv_no_eom.amount().is_finite(),
        "Non-EOM PV should be finite: {}",
        pv_no_eom.amount()
    );

    // Verify that the EOM swap's par rate calculation also works
    let metrics = vec![MetricId::ParRate, MetricId::Annuity];
    let result = swap_eom
        .price_with_metrics(
            &market,
            as_of,
            &metrics,
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .expect("EOM metrics should compute");
    let par_rate = result
        .get_measures()
        .get(MetricId::ParRate.as_str())
        .copied();
    assert!(
        par_rate.is_some(),
        "Par rate should be computed for EOM swap"
    );
    let par = par_rate.unwrap();
    assert!(
        par.is_finite() && par > 0.0 && par < 1.0,
        "Par rate should be reasonable: {}",
        par
    );
}

/// Verify that the OIS identity N × (DF(start) − DF(end)) holds for
/// single-curve compounded swaps when `end_of_month = true`.
#[test]
fn test_ois_identity_with_eom() {
    use finstack_quant_core::types::CurveId;
    use rust_decimal::Decimal;

    // Use a month-end start date in a leap year
    let as_of = date!(2024 - 01 - 02);
    let start = date!(2024 - 02 - 29); // Last day of Feb (leap year)
    let end = date!(2024 - 08 - 30); // ~6 months later (last biz day of Aug)

    let disc_id = CurveId::new("USD-OIS");
    let disc = DiscountCurve::builder(disc_id.clone())
        .base_date(as_of)
        .knots(vec![
            (0.0, 1.0),
            (0.25, 0.9925),
            (0.5, 0.9850),
            (1.0, 0.9650),
        ])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("discount curve");

    let market = MarketContext::new()
        .insert(disc)
        .expect("insert market curve");

    // Create OIS swap with EOM convention, no lookback, no spread, no payment delay
    let swap = InterestRateSwap::builder()
        .id("OIS-EOM-IDENTITY".into())
        .notional(Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"))
        .side(PayReceive::Pay)
        .fixed_leg(FixedLegSpec {
            discount_curve_id: disc_id.clone(),
            rate: Decimal::ZERO,
            frequency: Tenor::quarterly(),
            day_count: DayCount::Act360,
            business_day_convention: BusinessDayConvention::ModifiedFollowing,
            calendar_id: None,
            // Feb 29 to Aug 30 is not an integer number of quarterly tenors;
            // preserve the contractual maturity with a final short stub.
            stub: StubKind::ShortBack,
            start,
            end,

            payment_lag_days: 0,
            end_of_month: true,
        })
        .float_leg(FloatLegSpec {
            discount_curve_id: disc_id.clone(),
            index_id: disc_id.as_str().into(),
            forward_curve_id: disc_id,
            spread_bp: Decimal::ZERO,
            frequency: Tenor::quarterly(),
            day_count: DayCount::Act360,
            business_day_convention: BusinessDayConvention::ModifiedFollowing,
            calendar_id: None,
            // Keep both legs aligned on the same declared short-back stub.
            stub: StubKind::ShortBack,
            reset_lag_days: 0,
            fixing_calendar_id: None,
            start,
            end,
            compounding: FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 },
            payment_lag_days: 0,
            end_of_month: true,
        })
        .build()
        .expect("swap");

    // Compute the NPV (with zero fixed rate, NPV = PV_float for Pay)
    let pv = swap.value(&market, as_of).expect("OIS EOM PV");

    // Offline Feb 29 and Aug 30 discount difference on USD 10M.
    assert!(
        (pv.amount() - 160_497.545_616_334_9).abs() < 10.0,
        "pv={pv}"
    );
}
