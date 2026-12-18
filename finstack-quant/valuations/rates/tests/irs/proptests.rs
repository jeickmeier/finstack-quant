//! Property-based tests for Interest Rate Swap instruments.
//!
//! Uses proptest to verify invariants and edge cases across a wide range
//! of randomly generated inputs. Tests cover numerical stability, monotonicity,
//! and fundamental swap relationships.

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{BusinessDayConvention, Date, DayCount, StubKind, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::{DiscountCurve, ForwardCurve};
use finstack_quant_core::math::interp::InterpStyle;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::{CurveId, InstrumentId};
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::instruments::PayReceive;
use finstack_quant_valuations_rates::irs::InterestRateSwap;
use finstack_quant_valuations_rates::{FixedLegSpec, FloatLegSpec};
use proptest::prelude::*;
use proptest::test_runner::FileFailurePersistence::WithSource;
use time::macros::date;

/// Helper to build a flat discount curve for property tests.
fn build_test_discount_curve(rate: f64, base_date: Date, curve_id: &str) -> DiscountCurve {
    DiscountCurve::from_zero_rates(
        curve_id,
        base_date,
        &[(1.0, rate), (5.0, rate), (10.0, rate), (30.0, rate)],
        finstack_quant_core::math::Compounding::Continuous,
        DayCount::Act360,
        InterpStyle::Linear,
        finstack_quant_core::math::interp::ExtrapolationPolicy::Extend,
    )
    .unwrap()
}

/// Helper to build a flat forward curve for property tests.
fn build_test_forward_curve(rate: f64, base_date: Date, curve_id: &str) -> ForwardCurve {
    ForwardCurve::flat(curve_id, base_date, rate, DayCount::Act360).unwrap()
}

proptest! {
    #![proptest_config(ProptestConfig::with_failure_persistence(
        WithSource("proptest-regressions")
    ))]
    /// Property: Receiver swap NPV should increase as fixed rate increases (holding curves constant).
    ///
    /// For a receiver swap (receive fixed, pay floating), the NPV should be
    /// monotonically increasing in the fixed rate, as higher coupons increase
    /// the present value of the fixed leg received.
    #[test]
    fn receiver_npv_increases_with_fixed_rate(
        rate_low in 0.01f64..0.05,
        rate_high in 0.05f64..0.10,
        notional in 1_000_000.0..100_000_000.0f64,
        tenor_years in 1i32..10,
    ) {
        let base_date = date!(2024-01-01);
        let start = date!(2024-01-01);
        let end = Date::from_ordinal_date(start.year() + tenor_years, 1).unwrap();

        // Build market curves
        let disc = build_test_discount_curve(0.03, base_date, "USD-OIS");
        let fwd = build_test_forward_curve(0.03, base_date, "USD-SOFR-3M");
        let context = MarketContext::new().insert(disc).expect("insert market curve").insert(fwd).expect("insert market curve");

        // Create two receiver swaps with different fixed rates
        let irs_low = InterestRateSwap::builder()
            .id(InstrumentId::new("IRS-LOW"))
            .notional(Money::new(notional, Currency::USD).expect("valid money fixture"))
            .side(PayReceive::Receive)
            .fixed_leg(FixedLegSpec {
                discount_curve_id: CurveId::new("USD-OIS"),
                rate: rust_decimal::Decimal::from_f64_retain(rate_low).expect("finite decimal rate"),
                frequency: Tenor::semi_annual(),
                day_count: DayCount::Thirty360,
                business_day_convention: BusinessDayConvention::ModifiedFollowing,
                calendar_id: None,
                stub: StubKind::None,
                start,
                end,

                payment_lag_days: 0,
                end_of_month: false,            })
            .float_leg(FloatLegSpec {
                discount_curve_id: CurveId::new("USD-OIS"),
                index_id: "USD-SOFR-3M".into(),
                forward_curve_id: CurveId::new("USD-SOFR-3M"),
                spread_bp: rust_decimal::Decimal::try_from(0.0).expect("valid"),
                frequency: Tenor::quarterly(),
                day_count: DayCount::Act360,
                business_day_convention: BusinessDayConvention::ModifiedFollowing,
                calendar_id: None,
                fixing_calendar_id: None,
                stub: StubKind::None,
                reset_lag_days: 0,  // Use 0 for spot-starting swaps to avoid needing historical fixings
                start,
                end,
                compounding: Default::default(),
                payment_lag_days: 0,
                end_of_month: false,            })
            .build()?;

        let irs_high = InterestRateSwap::builder()
            .id(InstrumentId::new("IRS-HIGH"))
            .notional(Money::new(notional, Currency::USD).expect("valid money fixture"))
            .side(PayReceive::Receive)
            .fixed_leg(FixedLegSpec {
                discount_curve_id: CurveId::new("USD-OIS"),
                rate: rust_decimal::Decimal::from_f64_retain(rate_high).expect("finite decimal rate"),
                frequency: Tenor::semi_annual(),
                day_count: DayCount::Thirty360,
                business_day_convention: BusinessDayConvention::ModifiedFollowing,
                calendar_id: None,
                stub: StubKind::None,
                start,
                end,

                payment_lag_days: 0,
                end_of_month: false,            })
            .float_leg(FloatLegSpec {
                discount_curve_id: CurveId::new("USD-OIS"),
                index_id: "USD-SOFR-3M".into(),
                forward_curve_id: CurveId::new("USD-SOFR-3M"),
                spread_bp: rust_decimal::Decimal::try_from(0.0).expect("valid"),
                frequency: Tenor::quarterly(),
                day_count: DayCount::Act360,
                business_day_convention: BusinessDayConvention::ModifiedFollowing,
                calendar_id: None,
                fixing_calendar_id: None,
                stub: StubKind::None,
                reset_lag_days: 0,  // Use 0 for spot-starting swaps to avoid needing historical fixings
                start,
                end,
                compounding: Default::default(),
                payment_lag_days: 0,
                end_of_month: false,            })
            .build()?;

        let npv_low = irs_low.value(&context, base_date)?;
        let npv_high = irs_high.value(&context, base_date)?;

        // Higher fixed rate should yield higher NPV for receiver swap
        prop_assert!(
            npv_high.amount() > npv_low.amount(),
            "Receiver swap NPV should increase with fixed rate: {} (low) vs {} (high) at rates {} vs {}",
            npv_low.amount(), npv_high.amount(), rate_low, rate_high
        );
    }

    /// Property: Payer and receiver swaps at same rate should have opposite NPVs.
    ///
    /// For identical swap terms, a payer swap (pay fixed) should have
    /// NPV = -1 * receiver swap NPV, as they are mirror positions.
    #[test]
    fn payer_receiver_symmetry(
        fixed_rate in 0.01f64..0.10,
        notional in 1_000_000.0..100_000_000.0f64,
        tenor_years in 2i32..10,
    ) {
        let base_date = date!(2024-01-01);
        let start = date!(2024-01-01);
        let end = Date::from_ordinal_date(start.year() + tenor_years, 1).unwrap();

        // Build market curves
        let disc = build_test_discount_curve(0.04, base_date, "USD-OIS");
        let fwd = build_test_forward_curve(0.04, base_date, "USD-SOFR-3M");
        let context = MarketContext::new().insert(disc).expect("insert market curve").insert(fwd).expect("insert market curve");

        let payer = InterestRateSwap::builder()
            .id(InstrumentId::new("IRS-PAYER"))
            .notional(Money::new(notional, Currency::USD).expect("valid money fixture"))
            .side(PayReceive::Pay)
            .fixed_leg(FixedLegSpec {
                discount_curve_id: CurveId::new("USD-OIS"),
                rate: rust_decimal::Decimal::from_f64_retain(fixed_rate).expect("finite decimal rate"),
                frequency: Tenor::semi_annual(),
                day_count: DayCount::Thirty360,
                business_day_convention: BusinessDayConvention::ModifiedFollowing,
                calendar_id: None,
                stub: StubKind::None,
                start,
                end,

                payment_lag_days: 0,
                end_of_month: false,            })
            .float_leg(FloatLegSpec {
                discount_curve_id: CurveId::new("USD-OIS"),
                index_id: "USD-SOFR-3M".into(),
                forward_curve_id: CurveId::new("USD-SOFR-3M"),
                spread_bp: rust_decimal::Decimal::try_from(0.0).expect("valid"),
                frequency: Tenor::quarterly(),
                day_count: DayCount::Act360,
                business_day_convention: BusinessDayConvention::ModifiedFollowing,
                calendar_id: None,
                fixing_calendar_id: None,
                stub: StubKind::None,
                reset_lag_days: 0,  // Use 0 for spot-starting swaps to avoid needing historical fixings
                start,
                end,
                compounding: Default::default(),
                payment_lag_days: 0,
                end_of_month: false,            })
            .build()?;

        let receiver = InterestRateSwap::builder()
            .id(InstrumentId::new("IRS-RECEIVER"))
            .notional(Money::new(notional, Currency::USD).expect("valid money fixture"))
            .side(PayReceive::Receive)
            .fixed_leg(FixedLegSpec {
                discount_curve_id: CurveId::new("USD-OIS"),
                rate: rust_decimal::Decimal::from_f64_retain(fixed_rate).expect("finite decimal rate"),
                frequency: Tenor::semi_annual(),
                day_count: DayCount::Thirty360,
                business_day_convention: BusinessDayConvention::ModifiedFollowing,
                calendar_id: None,
                stub: StubKind::None,
                start,
                end,

                payment_lag_days: 0,
                end_of_month: false,            })
            .float_leg(FloatLegSpec {
                discount_curve_id: CurveId::new("USD-OIS"),
                index_id: "USD-SOFR-3M".into(),
                forward_curve_id: CurveId::new("USD-SOFR-3M"),
                spread_bp: rust_decimal::Decimal::try_from(0.0).expect("valid"),
                frequency: Tenor::quarterly(),
                day_count: DayCount::Act360,
                business_day_convention: BusinessDayConvention::ModifiedFollowing,
                calendar_id: None,
                fixing_calendar_id: None,
                stub: StubKind::None,
                reset_lag_days: 0,  // Use 0 for spot-starting swaps to avoid needing historical fixings
                start,
                end,
                compounding: Default::default(),
                payment_lag_days: 0,
                end_of_month: false,            })
            .build()?;

        let npv_payer = payer.value(&context, base_date)?;
        let npv_receiver = receiver.value(&context, base_date)?;

        prop_assert!((npv_payer.amount().abs() - npv_receiver.amount().abs()).abs() < 1e-6);
        if npv_payer.amount().abs() >= 1e-6 {
            prop_assert_ne!(npv_payer.amount().is_sign_positive(), npv_receiver.amount().is_sign_positive());
        }
    }

    /// Property: NPV should not overflow or underflow for extreme (but valid) rates.
    ///
    /// Tests numerical stability across a wide range of rates, from deeply
    /// negative to very high positive rates. All calculations should complete
    /// without errors and produce finite results.
    #[test]
    fn numerical_stability_extreme_rates(
        fixed_rate in -0.05f64..0.20,
        curve_rate in -0.05f64..0.20,
        // Offline conservative bounds for each notional range, allowing
        // 5.08 years of accrual, a 26% rate gap and discount factors up to 1.30.
        (notional, max_abs_pv_usd) in prop_oneof![
            (1_000_000.0f64..5_000_000.0, Just(8_600_000.0)),
            (5_000_000.0f64..10_000_000.0, Just(17_200_000.0)),
        ],
    ) {
        let base_date = date!(2024-01-01);
        let start = date!(2024-01-01);
        let end = date!(2029-01-01);

        let disc = build_test_discount_curve(curve_rate,base_date,"USD-OIS");
        let fwd = build_test_forward_curve(curve_rate,base_date,"USD-SOFR-3M");
        let context = MarketContext::new().insert(disc).expect("insert market curve").insert(fwd).expect("insert market curve");

        let irs = InterestRateSwap::builder()
            .id(InstrumentId::new("IRS-EXTREME"))
            .notional(Money::new(notional, Currency::USD).expect("valid money fixture"))
            .side(PayReceive::Pay)
            .fixed_leg(FixedLegSpec {
                discount_curve_id: CurveId::new("USD-OIS"),
                rate: rust_decimal::Decimal::from_f64_retain(fixed_rate).expect("finite decimal rate"),
                frequency: Tenor::semi_annual(),
                day_count: DayCount::Thirty360,
                business_day_convention: BusinessDayConvention::ModifiedFollowing,
                calendar_id: None,
                stub: StubKind::None,
                start,
                end,

                payment_lag_days: 0,
                end_of_month: false,            })
            .float_leg(FloatLegSpec {
                discount_curve_id: CurveId::new("USD-OIS"),
                index_id: "USD-SOFR-3M".into(),
                forward_curve_id: CurveId::new("USD-SOFR-3M"),
                spread_bp: rust_decimal::Decimal::try_from(0.0).expect("valid"),
                frequency: Tenor::quarterly(),
                day_count: DayCount::Act360,
                business_day_convention: BusinessDayConvention::ModifiedFollowing,
                calendar_id: None,
                fixing_calendar_id: None,
                stub: StubKind::None,
                reset_lag_days: 0,  // Use 0 for spot-starting swaps to avoid needing historical fixings
                start,
                end,
                compounding: Default::default(),
                payment_lag_days: 0,
                end_of_month: false,            })
            .build()?;

        let npv = irs.value(&context, base_date)?;

        // NPV should be finite (not NaN or infinite)
        prop_assert!(
            npv.amount().is_finite(),
            "NPV should be finite for extreme rates: fixed_rate={}, curve_rate={}, npv={}",
            fixed_rate, curve_rate, npv.amount()
        );

        prop_assert!(npv.amount().abs() < max_abs_pv_usd);
    }
}
