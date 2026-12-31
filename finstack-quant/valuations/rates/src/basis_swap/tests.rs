use super::types::*;
use crate::FloatLegSpec;
use finstack_quant_cashflows::CashflowProvider;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{BusinessDayConvention, Date, DayCount, StubKind, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::{DiscountCurve, ForwardCurve};
use finstack_quant_core::money::Money;
use finstack_quant_core::types::{CurveId, InstrumentId};
use finstack_quant_valuations_core::instruments::Instrument;
use rust_decimal::Decimal;
use time::Month;

// Helper function for tests
fn date(year: i32, month: u8, day: u8) -> Date {
    Date::from_calendar_date(year, Month::try_from(month).expect("valid date"), day)
        .expect("should succeed")
}

#[test]
fn good_friday_term_basis_swap_prices_the_published_coupon() {
    use finstack_quant_core::market_data::scalars::{
        ScalarTimeSeries, SeriesExtrapolation, SeriesInterpolation,
    };
    let mut swap = BasisSwap::example().expect("basis swap");
    let leg = &mut swap.primary_leg;
    leg.start = date(2024, 3, 29);
    leg.end = date(2024, 6, 29);
    leg.calendar_id = Some("usny".into());
    leg.business_day_convention = BusinessDayConvention::Following;
    leg.spread_bp = Decimal::ZERO;
    let fixing_date = date(2024, 4, 1);
    let as_of = date(2024, 4, 2);
    let fixings = ScalarTimeSeries::new(
        "FIXING:USD-SOFR-3M",
        vec![(date(2024, 3, 29), 0.90), (fixing_date, 0.06)],
        Some(Currency::USD),
        SeriesInterpolation::Step,
        SeriesExtrapolation::Error,
    )
    .expect("fixings");
    let market = MarketContext::new()
        .insert(DiscountCurve::flat("USD-OIS", as_of, 0.0, DayCount::Act365F).expect("discount"))
        .expect("insert discount")
        .insert(ForwardCurve::flat("USD-SOFR-3M", as_of, 0.02, DayCount::Act360).expect("forward"))
        .expect("insert forward")
        .insert_series(fixings);
    let pv = swap
        .pv_float_leg(&swap.primary_leg, &market, as_of)
        .expect("term PV");
    let schedule = swap
        .floating_leg_schedule(&swap.primary_leg, &market, as_of)
        .expect("cashflows");
    let coupon = schedule.get_flows().first().expect("coupon");
    assert_eq!(coupon.get_reset_date(), Some(fixing_date));
    assert_eq!(coupon.get_rate(), Some(0.06));
    assert!((pv.amount() - coupon.get_amount().amount()).abs() < 1e-8);
}

#[test]
fn test_basis_swap_pricing() {
    let base_date = date(2024, 1, 1);
    let start_date = date(2024, 1, 3);
    let maturity = date(2025, 1, 3);

    // Create test curves with flat rates
    let discount_curve = DiscountCurve::builder("OIS")
        .base_date(base_date)
        .knots(vec![(0.0, 1.0), (1.0, 0.98), (2.0, 0.96)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("should succeed");

    let forward_3m = ForwardCurve::flat(
        "3M-SOFR",
        base_date,
        0.03,
        finstack_quant_core::dates::DayCount::Act360,
    )
    .expect("should succeed");

    let forward_6m = ForwardCurve::flat(
        "6M-SOFR",
        base_date,
        0.0305,
        finstack_quant_core::dates::DayCount::Act360,
    )
    .expect("should succeed");

    // Create context
    let context = MarketContext::new()
        .insert(discount_curve)
        .expect("insert market curve")
        .insert(forward_3m)
        .expect("insert market curve")
        .insert(forward_6m)
        .expect("insert market curve");

    // Create basis swap: 3M receives 6M + 5bp
    let primary_leg = FloatLegSpec {
        end_of_month: false,
        fixing_calendar_id: None,
        index_id: "3M-SOFR".into(),
        forward_curve_id: CurveId::new("3M-SOFR"),
        discount_curve_id: CurveId::new("OIS"),
        start: start_date,
        end: maturity,
        frequency: Tenor::quarterly(),
        day_count: DayCount::Act360,
        business_day_convention: BusinessDayConvention::ModifiedFollowing,
        calendar_id: Some("usny".into()),
        stub: StubKind::ShortFront,
        spread_bp: Decimal::from(5), // 5bp
        payment_lag_days: 0,
        reset_lag_days: 0,
        compounding: Default::default(),
    };

    let reference_leg = FloatLegSpec {
        end_of_month: false,
        fixing_calendar_id: None,
        index_id: "6M-SOFR".into(),
        forward_curve_id: CurveId::new("6M-SOFR"),
        discount_curve_id: CurveId::new("OIS"),
        start: start_date,
        end: maturity,
        frequency: Tenor::semi_annual(),
        day_count: DayCount::Act360,
        business_day_convention: BusinessDayConvention::ModifiedFollowing,
        calendar_id: Some("usny".into()),
        stub: StubKind::ShortFront,
        spread_bp: Decimal::ZERO,
        payment_lag_days: 0,
        reset_lag_days: 0,
        compounding: Default::default(),
    };

    let swap = BasisSwap::new(
        "TEST_BASIS",
        Money::from((1_000_000_i64, Currency::USD)),
        primary_leg,
        reference_leg,
    )
    .expect("should succeed");

    // Price the swap
    let pv = swap.value(&context, base_date).expect("should succeed");

    // The 3M leg has rate 3.00% while 6M leg has rate 3.05%.
    // With a 5bp (0.0005) spread on the primary (3M) leg, the PV reflects the basis.
    // Expected PV ≈ (primary_rate + spread - reference_rate) × notional × annuity
    // ≈ (0.03 + 0.0005 - 0.0305) × 1_000_000 × ~1 ≈ -450 to -500
    // Use 600 tolerance to account for day count and discounting effects.
    assert!(
        pv.amount().abs() < 600.0,
        "PV should be small for near-par swap: {}",
        pv.amount()
    );
}

#[test]
fn test_basis_swap_requires_calendar_by_default() {
    let base_date = date(2024, 1, 1);
    let maturity = date(2025, 1, 3);

    let discount_curve = DiscountCurve::builder("OIS")
        .base_date(base_date)
        .knots(vec![(0.0, 1.0), (1.0, 0.99)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("should succeed");
    let forward_3m = ForwardCurve::flat(
        "3M-SOFR",
        base_date,
        0.03,
        finstack_quant_core::dates::DayCount::Act360,
    )
    .expect("should succeed");
    let forward_6m = ForwardCurve::flat(
        "6M-SOFR",
        base_date,
        0.03,
        finstack_quant_core::dates::DayCount::Act360,
    )
    .expect("should succeed");

    let context = MarketContext::new()
        .insert(discount_curve)
        .expect("insert market curve")
        .insert(forward_3m)
        .expect("insert market curve")
        .insert(forward_6m)
        .expect("insert market curve");

    let mut primary_leg = FloatLegSpec {
        index_id: "3M-SOFR".into(),
        forward_curve_id: CurveId::new("3M-SOFR"),
        discount_curve_id: CurveId::new("OIS"),
        start: base_date,
        end: maturity,
        frequency: Tenor::quarterly(),
        day_count: DayCount::Act360,
        business_day_convention: BusinessDayConvention::ModifiedFollowing,
        calendar_id: None,
        fixing_calendar_id: None,
        end_of_month: false,
        stub: StubKind::ShortFront,
        spread_bp: Decimal::from(5),
        payment_lag_days: 0,
        reset_lag_days: 0,
        compounding: Default::default(),
    };
    let mut reference_leg = FloatLegSpec {
        index_id: "6M-SOFR".into(),
        forward_curve_id: CurveId::new("6M-SOFR"),
        discount_curve_id: CurveId::new("OIS"),
        start: base_date,
        end: maturity,
        frequency: Tenor::semi_annual(),
        day_count: DayCount::Act360,
        business_day_convention: BusinessDayConvention::ModifiedFollowing,
        calendar_id: None,
        fixing_calendar_id: None,
        end_of_month: false,
        stub: StubKind::ShortFront,
        spread_bp: Decimal::ZERO,
        payment_lag_days: 0,
        reset_lag_days: 0,
        compounding: Default::default(),
    };
    let err = BasisSwap::builder()
        .id("TEST_BASIS_NO_CAL".into())
        .notional(Money::from((1_000_000_i64, Currency::USD)))
        .primary_leg(primary_leg.clone())
        .reference_leg(reference_leg.clone())
        .attributes(Default::default())
        .build()
        .expect_err("missing calendar_id must be rejected without fallback");
    assert!(err.to_string().contains("calendar_id"), "{err}");

    primary_leg.calendar_id = Some("weekends_only".into());
    reference_leg.calendar_id = Some("weekends_only".into());
    let swap = BasisSwap::builder()
        .id("TEST_BASIS_NO_CAL".into())
        .notional(Money::from((1_000_000_i64, Currency::USD)))
        .primary_leg(primary_leg)
        .reference_leg(reference_leg)
        .attributes(Default::default())
        .build()
        .expect("explicit weekends_only should succeed");

    let pv = swap.value(&context, base_date).expect("should succeed");
    assert!(
        pv.amount().is_finite(),
        "Expected finite PV when defaulting to weekends_only"
    );
}

#[test]
fn test_basis_swap_payment_lag_affects_pv() {
    let base_date = date(2024, 1, 1);
    let start_date = date(2024, 1, 3);
    let maturity = date(2025, 1, 3);

    // Use a steep-ish discount curve so payment timing matters.
    let discount_curve = DiscountCurve::builder("OIS")
        .base_date(base_date)
        .knots(vec![(0.0, 1.0), (1.0, 0.90), (2.0, 0.82)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("should succeed");

    let forward_3m = ForwardCurve::flat(
        "3M-SOFR",
        base_date,
        0.03,
        finstack_quant_core::dates::DayCount::Act365F,
    )
    .expect("should succeed");
    let forward_6m = ForwardCurve::flat(
        "6M-SOFR",
        base_date,
        0.03,
        finstack_quant_core::dates::DayCount::Act365F,
    )
    .expect("should succeed");

    let context = MarketContext::new()
        .insert(discount_curve)
        .expect("insert market curve")
        .insert(forward_3m)
        .expect("insert market curve")
        .insert(forward_6m)
        .expect("insert market curve");

    let primary_leg_no_lag = FloatLegSpec {
        end_of_month: false,
        fixing_calendar_id: None,
        index_id: "3M-SOFR".into(),
        forward_curve_id: CurveId::new("3M-SOFR"),
        discount_curve_id: CurveId::new("OIS"),
        start: start_date,
        end: maturity,
        frequency: Tenor::quarterly(),
        day_count: DayCount::Act360,
        business_day_convention: BusinessDayConvention::ModifiedFollowing,
        calendar_id: Some("usny".into()),
        stub: StubKind::ShortFront,
        spread_bp: Decimal::from(10),
        payment_lag_days: 0,
        reset_lag_days: 0,
        compounding: Default::default(),
    };
    let primary_leg_with_lag = FloatLegSpec {
        payment_lag_days: 10,
        ..primary_leg_no_lag.clone()
    };

    let reference_leg = FloatLegSpec {
        end_of_month: false,
        fixing_calendar_id: None,
        index_id: "6M-SOFR".into(),
        forward_curve_id: CurveId::new("6M-SOFR"),
        discount_curve_id: CurveId::new("OIS"),
        start: start_date,
        end: maturity,
        frequency: Tenor::semi_annual(),
        day_count: DayCount::Act360,
        business_day_convention: BusinessDayConvention::ModifiedFollowing,
        calendar_id: Some("usny".into()),
        stub: StubKind::ShortFront,
        spread_bp: Decimal::ZERO,
        payment_lag_days: 0,
        reset_lag_days: 0,
        compounding: Default::default(),
    };

    let swap_no_lag = BasisSwap::new(
        "TEST_BASIS_NO_LAG",
        Money::from((10_000_000_i64, Currency::USD)),
        primary_leg_no_lag,
        reference_leg.clone(),
    )
    .expect("should succeed");

    let swap_with_lag = BasisSwap::new(
        "TEST_BASIS_WITH_LAG",
        Money::from((10_000_000_i64, Currency::USD)),
        primary_leg_with_lag,
        reference_leg,
    )
    .expect("should succeed");

    let pv_no_lag = swap_no_lag
        .value(&context, base_date)
        .expect("should succeed");
    let pv_with_lag = swap_with_lag
        .value(&context, base_date)
        .expect("should succeed");

    assert!(
        (pv_no_lag.amount() - pv_with_lag.amount()).abs() > 1e-6,
        "Expected payment lag to change PV: no_lag={}, with_lag={}",
        pv_no_lag.amount(),
        pv_with_lag.amount()
    );
}

#[test]
fn test_basis_swap_rejects_invalid_dates() {
    let base_leg = FloatLegSpec {
        end_of_month: false,
        fixing_calendar_id: None,
        index_id: "3M-SOFR".into(),
        forward_curve_id: CurveId::new("3M-SOFR"),
        discount_curve_id: CurveId::new("OIS"),
        start: date(2024, 1, 3),
        end: date(2025, 1, 3),
        frequency: Tenor::quarterly(),
        day_count: DayCount::Act360,
        business_day_convention: BusinessDayConvention::ModifiedFollowing,
        calendar_id: None,
        stub: StubKind::ShortFront,
        spread_bp: Decimal::ZERO,
        payment_lag_days: 0,
        reset_lag_days: 0,
        compounding: Default::default(),
    };

    // Test start == end (equal dates)
    let primary_eq = FloatLegSpec {
        start: date(2024, 1, 3),
        end: date(2024, 1, 3),
        ..base_leg.clone()
    };
    let reference_eq = FloatLegSpec {
        index_id: "6M-SOFR".into(),
        forward_curve_id: CurveId::new("6M-SOFR"),
        ..primary_eq.clone()
    };
    let err = BasisSwap::new(
        "INVALID_DATES",
        Money::from((1_000_000_i64, Currency::USD)),
        primary_eq,
        reference_eq,
    )
    .expect_err("should fail for equal dates");
    assert!(
        format!("{err}").contains("start") && format!("{err}").contains("positive tenor"),
        "Expected date validation error, got: {err}"
    );

    // Test start > end (inverted dates)
    let primary_inv = FloatLegSpec {
        start: date(2025, 1, 3),
        end: date(2024, 1, 3),
        ..base_leg
    };
    let reference_inv = FloatLegSpec {
        index_id: "6M-SOFR".into(),
        forward_curve_id: CurveId::new("6M-SOFR"),
        ..primary_inv.clone()
    };
    let err = BasisSwap::new(
        "INVERTED_DATES",
        Money::from((1_000_000_i64, Currency::USD)),
        primary_inv,
        reference_inv,
    )
    .expect_err("should fail for inverted dates");
    assert!(
        format!("{err}").contains("positive tenor"),
        "Expected positive tenor error, got: {err}"
    );
}

#[test]
fn test_basis_swap_rejects_same_curve_by_default() {
    let leg = FloatLegSpec {
        end_of_month: false,
        fixing_calendar_id: None,
        index_id: "USD-SOFR-3M".into(),
        forward_curve_id: CurveId::new("USD-SOFR-3M"),
        discount_curve_id: CurveId::new("OIS"),
        start: date(2024, 1, 3),
        end: date(2025, 1, 3),
        frequency: Tenor::quarterly(),
        day_count: DayCount::Act360,
        business_day_convention: BusinessDayConvention::ModifiedFollowing,
        calendar_id: None,
        stub: StubKind::ShortFront,
        spread_bp: Decimal::from(5),
        payment_lag_days: 0,
        reset_lag_days: 0,
        compounding: Default::default(),
    };

    let err = BasisSwap::new(
        "SAME_CURVE",
        Money::from((1_000_000_i64, Currency::USD)),
        leg.clone(),
        FloatLegSpec {
            spread_bp: Decimal::ZERO,
            ..leg
        },
    )
    .expect_err("should fail for same forward curve");

    assert!(
        format!("{err}").contains("identical forward curves"),
        "Expected same-curve error, got: {err}"
    );
}

#[test]
fn test_basis_swap_allows_same_curve_when_explicit() {
    let base_date = date(2024, 1, 1);

    let discount_curve = DiscountCurve::builder("OIS")
        .base_date(base_date)
        .knots(vec![(0.0, 1.0), (1.0, 0.98)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("should succeed");
    let forward = ForwardCurve::flat(
        "USD-SOFR-3M",
        base_date,
        0.03,
        finstack_quant_core::dates::DayCount::Act360,
    )
    .expect("should succeed");

    let context = MarketContext::new()
        .insert(discount_curve)
        .expect("insert market curve")
        .insert(forward)
        .expect("insert market curve");

    let leg = FloatLegSpec {
        end_of_month: false,
        fixing_calendar_id: None,
        index_id: "USD-SOFR-3M".into(),
        forward_curve_id: CurveId::new("USD-SOFR-3M"),
        discount_curve_id: CurveId::new("OIS"),
        start: date(2024, 1, 3),
        end: date(2025, 1, 3),
        frequency: Tenor::quarterly(),
        day_count: DayCount::Act360,
        business_day_convention: BusinessDayConvention::ModifiedFollowing,
        calendar_id: Some("usny".into()),
        stub: StubKind::ShortFront,
        spread_bp: Decimal::from(10), // 10bp spread
        payment_lag_days: 0,
        reset_lag_days: 0,
        compounding: Default::default(),
    };

    // Same-curve trades opt in through the builder's `allow_same_curve` flag.
    let swap = BasisSwap::builder()
        .id(InstrumentId::new("SAME_CURVE_OK"))
        .notional(Money::from((1_000_000_i64, Currency::USD)))
        .primary_leg(leg.clone())
        .reference_leg(FloatLegSpec {
            spread_bp: Decimal::ZERO,
            ..leg
        })
        .allow_same_curve(true)
        .attributes(Default::default())
        .build()
        .expect("should succeed with explicit allow");

    // Should price successfully
    let pv = swap.value(&context, base_date).expect("should succeed");

    // For same-curve swap, PV = spread × notional × annuity
    // With 10bp spread on $1M notional for ~1Y, expect PV ≈ 1000 × 0.0010 × ~0.98 ≈ ~980
    assert!(
        (pv.amount() - 980.0).abs() < 100.0,
        "Same-curve swap PV should be spread × annuity: {}",
        pv.amount()
    );
}

#[test]
fn test_par_spread_zeroes_npv() {
    use finstack_quant_valuations_core::instruments::Instrument;
    use finstack_quant_valuations_core::metrics::MetricId;

    let base_date = date(2024, 1, 1);
    let start_date = date(2024, 1, 3);
    let maturity = date(2026, 1, 3); // 2Y swap for more interesting basis

    // Create curves with a basis between 3M and 6M
    let discount_curve = DiscountCurve::builder("OIS")
        .base_date(base_date)
        .knots(vec![(0.0, 1.0), (1.0, 0.97), (2.0, 0.94), (3.0, 0.91)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("should succeed");

    let forward_3m = ForwardCurve::from_zero_rates(
        "3M-SOFR",
        base_date,
        &[(0.0, 0.030), (1.0, 0.032), (2.0, 0.034)],
        finstack_quant_core::math::Compounding::Continuous,
        finstack_quant_core::dates::DayCount::Act360,
        finstack_quant_core::math::interp::InterpStyle::LogLinear,
        finstack_quant_core::math::interp::ExtrapolationPolicy::Extend,
    )
    .expect("should succeed");

    let forward_6m = ForwardCurve::from_zero_rates(
        "6M-SOFR",
        base_date,
        &[(0.0, 0.031), (1.0, 0.033), (2.0, 0.035)],
        finstack_quant_core::math::Compounding::Continuous,
        finstack_quant_core::dates::DayCount::Act360,
        finstack_quant_core::math::interp::InterpStyle::LogLinear,
        finstack_quant_core::math::interp::ExtrapolationPolicy::Extend,
    )
    .expect("should succeed");

    let context = MarketContext::new()
        .insert(discount_curve)
        .expect("insert market curve")
        .insert(forward_3m)
        .expect("insert market curve")
        .insert(forward_6m)
        .expect("insert market curve");

    // Create swap with zero spread initially
    let primary_leg = FloatLegSpec {
        end_of_month: false,
        fixing_calendar_id: None,
        index_id: "3M-SOFR".into(),
        forward_curve_id: CurveId::new("3M-SOFR"),
        discount_curve_id: CurveId::new("OIS"),
        start: start_date,
        end: maturity,
        frequency: Tenor::quarterly(),
        day_count: DayCount::Act360,
        business_day_convention: BusinessDayConvention::ModifiedFollowing,
        calendar_id: Some("usny".into()),
        stub: StubKind::ShortFront,
        spread_bp: Decimal::ZERO, // Start at zero spread
        payment_lag_days: 0,
        reset_lag_days: 0,
        compounding: Default::default(),
    };

    let reference_leg = FloatLegSpec {
        end_of_month: false,
        fixing_calendar_id: None,
        index_id: "6M-SOFR".into(),
        forward_curve_id: CurveId::new("6M-SOFR"),
        discount_curve_id: CurveId::new("OIS"),
        start: start_date,
        end: maturity,
        frequency: Tenor::semi_annual(),
        day_count: DayCount::Act360,
        business_day_convention: BusinessDayConvention::ModifiedFollowing,
        calendar_id: Some("usny".into()),
        stub: StubKind::ShortFront,
        spread_bp: Decimal::ZERO,
        payment_lag_days: 0,
        reset_lag_days: 0,
        compounding: Default::default(),
    };

    let swap = BasisSwap::new(
        "PAR_SPREAD_TEST",
        Money::from((10_000_000_i64, Currency::USD)),
        primary_leg.clone(),
        reference_leg.clone(),
    )
    .expect("should succeed");

    // Get the par spread using metrics
    let result = swap
        .price_with_metrics(
            &context,
            base_date,
            &[MetricId::BasisParSpread, MetricId::AnnuityPrimary],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .expect("should succeed");

    let par_spread_bp = *result
        .get_measures()
        .get(MetricId::BasisParSpread.as_str())
        .expect("should have par spread");

    // Create a new swap with the par spread applied
    let primary_leg_at_par = FloatLegSpec {
        spread_bp: Decimal::try_from(par_spread_bp).expect("metric result is finite"),
        ..primary_leg
    };

    let swap_at_par = BasisSwap::new(
        "PAR_SPREAD_VERIFY",
        Money::from((10_000_000_i64, Currency::USD)),
        primary_leg_at_par,
        reference_leg,
    )
    .expect("should succeed");

    // Verify NPV is now zero
    let pv_at_par = swap_at_par
        .value(&context, base_date)
        .expect("should succeed");

    // NPV should be very close to zero (within rounding tolerance)
    assert!(
        pv_at_par.amount().abs() < 1.0, // Less than $1 on a $10M notional
        "Swap at par spread should have ~zero NPV: got {} (par spread was {:.2}bp)",
        pv_at_par.amount(),
        par_spread_bp
    );
}

#[test]
fn test_basis_swap_rejects_negative_lags() {
    let valid_leg = FloatLegSpec {
        end_of_month: false,
        fixing_calendar_id: None,
        index_id: "3M-SOFR".into(),
        forward_curve_id: CurveId::new("3M-SOFR"),
        discount_curve_id: CurveId::new("OIS"),
        start: date(2024, 1, 3),
        end: date(2025, 1, 3),
        frequency: Tenor::quarterly(),
        day_count: DayCount::Act360,
        business_day_convention: BusinessDayConvention::ModifiedFollowing,
        calendar_id: None,
        stub: StubKind::ShortFront,
        spread_bp: Decimal::ZERO,
        payment_lag_days: 0,
        reset_lag_days: 0,
        compounding: Default::default(),
    };
    let reference_leg = FloatLegSpec {
        index_id: "6M-SOFR".into(),
        forward_curve_id: CurveId::new("6M-SOFR"),
        ..valid_leg.clone()
    };

    // Test negative payment_lag_days on primary leg
    let primary_neg_payment = FloatLegSpec {
        payment_lag_days: -1,
        ..valid_leg.clone()
    };
    let err = BasisSwap::new(
        "NEG_PAY_PRIMARY",
        Money::from((1_000_000_i64, Currency::USD)),
        primary_neg_payment,
        reference_leg.clone(),
    )
    .expect_err("should fail for negative payment lag");
    assert!(
        format!("{err}").contains("payment_lag_days") && format!("{err}").contains("non-negative"),
        "Expected negative payment lag error, got: {err}"
    );

    // Test negative reset_lag_days on primary leg
    let primary_neg_reset = FloatLegSpec {
        reset_lag_days: -1,
        ..valid_leg.clone()
    };
    let err = BasisSwap::new(
        "NEG_RESET_PRIMARY",
        Money::from((1_000_000_i64, Currency::USD)),
        primary_neg_reset,
        reference_leg.clone(),
    )
    .expect_err("should fail for negative reset lag");
    assert!(
        format!("{err}").contains("reset_lag_days") && format!("{err}").contains("non-negative"),
        "Expected negative reset lag error, got: {err}"
    );

    // Test negative payment_lag_days on reference leg
    let ref_neg_payment = FloatLegSpec {
        payment_lag_days: -2,
        ..reference_leg.clone()
    };
    let err = BasisSwap::new(
        "NEG_PAY_REF",
        Money::from((1_000_000_i64, Currency::USD)),
        valid_leg.clone(),
        ref_neg_payment,
    )
    .expect_err("should fail for negative reference leg payment lag");
    assert!(
        format!("{err}").contains("payment_lag_days") && format!("{err}").contains("reference leg"),
        "Expected negative reference leg payment lag error, got: {err}"
    );

    // Test negative reset_lag_days on reference leg
    let ref_neg_reset = FloatLegSpec {
        reset_lag_days: -3,
        ..reference_leg
    };
    let err = BasisSwap::new(
        "NEG_RESET_REF",
        Money::from((1_000_000_i64, Currency::USD)),
        valid_leg,
        ref_neg_reset,
    )
    .expect_err("should fail for negative reference leg reset lag");
    assert!(
        format!("{err}").contains("reset_lag_days") && format!("{err}").contains("reference leg"),
        "Expected negative reference leg reset lag error, got: {err}"
    );
}

#[test]
fn test_basis_swap_cashflow_provider_emits_signed_leg_flows() {
    let base_date = date(2024, 1, 1);
    let start_date = date(2024, 1, 3);
    let maturity = date(2025, 1, 3);
    let discount_curve = DiscountCurve::builder("OIS")
        .base_date(base_date)
        .knots(vec![(0.0, 1.0), (1.0, 0.98), (2.0, 0.96)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("should succeed");
    let forward_3m = ForwardCurve::flat(
        "3M-SOFR",
        base_date,
        0.03,
        finstack_quant_core::dates::DayCount::Act365F,
    )
    .expect("should succeed");
    let forward_6m = ForwardCurve::flat(
        "6M-SOFR",
        base_date,
        0.031,
        finstack_quant_core::dates::DayCount::Act365F,
    )
    .expect("should succeed");
    let context = MarketContext::new()
        .insert(discount_curve)
        .expect("insert market curve")
        .insert(forward_3m)
        .expect("insert market curve")
        .insert(forward_6m)
        .expect("insert market curve");

    let primary_leg = FloatLegSpec {
        end_of_month: false,
        fixing_calendar_id: None,
        index_id: "3M-SOFR".into(),
        forward_curve_id: CurveId::new("3M-SOFR"),
        discount_curve_id: CurveId::new("OIS"),
        start: start_date,
        end: maturity,
        frequency: Tenor::quarterly(),
        day_count: DayCount::Act360,
        business_day_convention: BusinessDayConvention::ModifiedFollowing,
        calendar_id: None,
        stub: StubKind::ShortFront,
        spread_bp: Decimal::ZERO,
        payment_lag_days: 0,
        reset_lag_days: 0,
        compounding: Default::default(),
    };
    let mut primary_leg = primary_leg;
    primary_leg.calendar_id = Some("weekends_only".into());
    let reference_leg = FloatLegSpec {
        index_id: "6M-SOFR".into(),
        forward_curve_id: CurveId::new("6M-SOFR"),
        frequency: Tenor::semi_annual(),
        ..primary_leg.clone()
    };
    let swap = BasisSwap::builder()
        .id("BASIS-CF".into())
        .notional(Money::from((1_000_000_i64, Currency::USD)))
        .primary_leg(primary_leg)
        .reference_leg(reference_leg)
        .attributes(Default::default())
        .build()
        .expect("should succeed");

    let flows = swap
        .get_settlements(&context, base_date, base_date, true)
        .expect("basis swap contractual schedule should build");

    assert!(!flows.is_empty(), "basis swap should emit coupon cashflows");
    assert!(flows.iter().any(|(_, money)| money.amount() > 0.0));
    assert!(flows.iter().any(|(_, money)| money.amount() < 0.0));
}

#[test]
fn overnight_rfr_leg_matches_quarterly_coupon() {
    use finstack_quant_cashflows::builder::FloatingLegCompounding;

    let start = date(2025, 1, 2);
    let end = date(2026, 1, 2);
    let disc = DiscountCurve::builder("USD-OIS")
        .base_date(start)
        .knots(vec![(0.0, 1.0), (1.0, 0.96)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("discount");
    let ois = ForwardCurve::flat(
        "USD-SOFR-OIS",
        start,
        0.04,
        finstack_quant_core::dates::DayCount::Act360,
    )
    .expect("ois forward");
    let term = ForwardCurve::flat(
        "USD-SOFR-3M",
        start,
        0.041,
        finstack_quant_core::dates::DayCount::Act360,
    )
    .expect("term forward");
    let market = MarketContext::new()
        .insert(disc)
        .expect("insert market curve")
        .insert(ois)
        .expect("insert market curve")
        .insert(term)
        .expect("insert market curve");

    let primary = FloatLegSpec {
        end_of_month: false,
        fixing_calendar_id: None,
        index_id: "USD-SOFR-OIS".into(),
        forward_curve_id: CurveId::new("USD-SOFR-OIS"),
        discount_curve_id: CurveId::new("USD-OIS"),
        start,
        end,
        frequency: Tenor::quarterly(),
        day_count: DayCount::Act360,
        business_day_convention: BusinessDayConvention::ModifiedFollowing,
        calendar_id: Some("usny".into()),
        stub: StubKind::ShortFront,
        spread_bp: Decimal::ZERO,
        payment_lag_days: 0,
        reset_lag_days: 0,
        compounding: FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 },
    };
    let reference = FloatLegSpec {
        index_id: "USD-SOFR-3M".into(),
        forward_curve_id: CurveId::new("USD-SOFR-3M"),
        compounding: FloatingLegCompounding::Simple,
        ..primary.clone()
    };
    let swap = BasisSwap::new(
        "SOFR-OIS-3M",
        Money::from((10_000_000_i64, Currency::USD)),
        primary,
        reference,
    )
    .expect("overnight vs term basis");

    let schedule = swap
        .floating_leg_schedule(&swap.primary_leg, &market, start)
        .expect("overnight schedule");
    let first = schedule
        .get_flows()
        .iter()
        .find(|cf| cf.get_kind() == finstack_quant_core::cashflow::CFKind::Floating)
        .expect("overnight coupon");
    // USD on 10 million for the 90 days Jan 2 to Apr 2 under a
    // continuously compounded 4% ACT/360 zero rate.
    let expected_amount = 100501.67084168058;
    assert!(
        (first.get_amount().amount() - expected_amount).abs() < 1e-6,
        "basis overnight coupon {} != {expected_amount}",
        first.get_amount().amount()
    );
}

#[test]
fn overnight_rfr_honors_distinct_fixing_calendar() {
    use finstack_quant_cashflows::builder::FloatingLegCompounding;

    // MLK Day is a fixing day on weekends_only and a holiday on USNY.
    let start = date(2025, 1, 20);
    let end = date(2026, 1, 20);
    let disc = DiscountCurve::builder("USD-OIS")
        .base_date(start)
        .knots(vec![(0.0, 1.0), (1.0, 0.96)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("discount");
    let ois = ForwardCurve::from_zero_rates(
        "USD-SOFR-OIS",
        start,
        &[(0.0, 0.04), (1.0, 0.08)],
        finstack_quant_core::math::Compounding::Continuous,
        finstack_quant_core::dates::DayCount::Act360,
        finstack_quant_core::math::interp::InterpStyle::LogLinear,
        finstack_quant_core::math::interp::ExtrapolationPolicy::Extend,
    )
    .expect("ois forward");
    let term = ForwardCurve::flat(
        "USD-SOFR-3M",
        start,
        0.041,
        finstack_quant_core::dates::DayCount::Act360,
    )
    .expect("term forward");
    let market = MarketContext::new()
        .insert(disc)
        .expect("insert market curve")
        .insert(ois)
        .expect("insert market curve")
        .insert(term)
        .expect("insert market curve");

    let primary = FloatLegSpec {
        end_of_month: false,
        fixing_calendar_id: Some("weekends_only".into()),
        index_id: "USD-SOFR-OIS".into(),
        forward_curve_id: CurveId::new("USD-SOFR-OIS"),
        discount_curve_id: CurveId::new("USD-OIS"),
        start,
        end,
        frequency: Tenor::quarterly(),
        day_count: DayCount::Act360,
        business_day_convention: BusinessDayConvention::ModifiedFollowing,
        calendar_id: Some("usny".into()),
        stub: StubKind::ShortFront,
        spread_bp: Decimal::ZERO,
        payment_lag_days: 0,
        reset_lag_days: 0,
        compounding: FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 },
    };
    let reference = FloatLegSpec {
        index_id: "USD-SOFR-3M".into(),
        forward_curve_id: CurveId::new("USD-SOFR-3M"),
        compounding: FloatingLegCompounding::Simple,
        ..primary.clone()
    };
    let swap = BasisSwap::new(
        "SOFR-OIS-3M",
        Money::from((10_000_000_i64, Currency::USD)),
        primary,
        reference,
    )
    .expect("overnight vs term basis");

    let schedule = swap
        .floating_leg_schedule(&swap.primary_leg, &market, start)
        .expect("overnight schedule");
    let first = schedule
        .get_flows()
        .iter()
        .find(|cf| cf.get_kind() == finstack_quant_core::cashflow::CFKind::Floating)
        .expect("overnight coupon");
    // The coupon dates come from USNY: Jan 21 to Apr 21 is 90 days. Log-linear
    // interpolation from unit DF to the 8% continuous one-year zero
    // gives the following independently calculated ACT/360 coupon in USD.
    let expected_amount = 202013.4002675581;
    assert!(
        (first.get_amount().amount() - expected_amount).abs() < 1e-6,
        "basis overnight coupon {} != {expected_amount}",
        first.get_amount().amount()
    );
    // The fixings come from weekends_only, which is open on Presidents' Day.
    assert!(
        schedule
            .get_meta()
            .projected_fixings
            .iter()
            .any(|fixing| fixing.date() == date(2025, 2, 17)),
        "the fixing calendar must supply the observation dates"
    );
}

#[test]
fn overnight_annuity_uses_projector_year_fraction() {
    use finstack_quant_cashflows::builder::FloatingLegCompounding;

    let start = date(2025, 7, 4);
    let end = date(2025, 10, 6);
    let disc = DiscountCurve::builder("USD-OIS")
        .base_date(start)
        .knots(vec![(0.0, 1.0), (1.0, 0.96)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("discount");
    let ois = ForwardCurve::flat(
        "USD-SOFR-OIS",
        start,
        0.04,
        finstack_quant_core::dates::DayCount::Act360,
    )
    .expect("ois forward");
    let term = ForwardCurve::flat(
        "USD-SOFR-3M",
        start,
        0.041,
        finstack_quant_core::dates::DayCount::Act360,
    )
    .expect("term forward");
    let market = MarketContext::new()
        .insert(disc)
        .expect("insert market curve")
        .insert(ois)
        .expect("insert market curve")
        .insert(term)
        .expect("insert market curve");
    let primary = FloatLegSpec {
        end_of_month: false,
        fixing_calendar_id: None,
        index_id: "USD-SOFR-OIS".into(),
        forward_curve_id: CurveId::new("USD-SOFR-OIS"),
        discount_curve_id: CurveId::new("USD-OIS"),
        start,
        end,
        frequency: Tenor::annual(),
        day_count: DayCount::Act360,
        business_day_convention: BusinessDayConvention::ModifiedFollowing,
        calendar_id: Some("usny".into()),
        stub: StubKind::ShortFront,
        spread_bp: Decimal::ZERO,
        payment_lag_days: 0,
        reset_lag_days: 0,
        compounding: FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 },
    };
    let reference = FloatLegSpec {
        index_id: "USD-SOFR-3M".into(),
        forward_curve_id: CurveId::new("USD-SOFR-3M"),
        compounding: FloatingLegCompounding::Simple,
        ..primary.clone()
    };
    let swap = BasisSwap::new(
        "SOFR-OIS-ANN",
        Money::from((10_000_000_i64, Currency::USD)),
        primary,
        reference,
    )
    .expect("overnight vs term basis");
    let annuity = swap
        .annuity_for_leg(&swap.primary_leg, &market, start)
        .expect("overnight annuity");
    // ACT/360 accruals for Jul 7 to Oct 6 (91 days) versus unadjusted
    // Jul 4 to Oct 6 (94 days), both discounted offline on the 4% DF drop
    // over one ACT/365F year.
    let expected = 0.2501342296683413;
    let schedule_yf = 0.25838041306400095;
    assert!(
        (annuity - expected).abs() < 1e-12,
        "overnight annuity {annuity} != projector yf annuity {expected}"
    );
    assert!(
        (annuity - schedule_yf).abs() > 1e-8,
        "holiday-adjusted overnight annuity must differ from raw schedule yf"
    );
}

#[test]
fn validate_rejects_simple_compounding_on_overnight_index() {
    let start = date(2025, 1, 2);
    let end = date(2026, 1, 2);
    let overnight = FloatLegSpec {
        end_of_month: false,
        fixing_calendar_id: None,
        index_id: "USD-SOFR-OIS".into(),
        forward_curve_id: CurveId::new("USD-SOFR-OIS"),
        discount_curve_id: CurveId::new("USD-OIS"),
        start,
        end,
        frequency: Tenor::quarterly(),
        day_count: DayCount::Act360,
        business_day_convention: BusinessDayConvention::ModifiedFollowing,
        calendar_id: Some("usny".into()),
        stub: StubKind::ShortFront,
        spread_bp: Decimal::ZERO,
        payment_lag_days: 0,
        reset_lag_days: 0,
        compounding: finstack_quant_cashflows::builder::FloatingLegCompounding::Simple,
    };
    let term = FloatLegSpec {
        index_id: "USD-SOFR-3M".into(),
        forward_curve_id: CurveId::new("USD-SOFR-3M"),
        ..overnight.clone()
    };
    let err = BasisSwap::new(
        "OIS-SIMPLE",
        Money::from((1_000_000_i64, Currency::USD)),
        overnight,
        term,
    )
    .expect_err("Simple on USD-SOFR-OIS must fail at construction");
    assert!(
        format!("{err}").contains("Overnight RFR"),
        "expected overnight/Simple rejection, got {err}"
    );
}

#[test]
fn basis_swap_single_curve_ois_discount_projection_works() {
    use finstack_quant_cashflows::builder::FloatingLegCompounding;
    use finstack_quant_core::market_data::term_structures::DiscountCurve;

    let start = date(2025, 1, 2);
    let end = date(2026, 1, 2);
    let ois_disc = DiscountCurve::builder("USD-OIS")
        .base_date(start)
        .knots([(0.0, 1.0), (2.0, 0.9231163463866358)])
        .day_count(DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("disc");
    let fwd_3m = finstack_quant_core::market_data::term_structures::ForwardCurve::flat(
        "USD-SOFR-3M",
        start,
        0.042,
        DayCount::Act360,
    )
    .expect("fwd");
    let market = MarketContext::new()
        .insert(ois_disc)
        .expect("insert")
        .insert(fwd_3m)
        .expect("insert");
    let primary = FloatLegSpec {
        index_id: "USD-SOFR-OIS".into(),
        forward_curve_id: CurveId::new("USD-OIS"),
        discount_curve_id: CurveId::new("USD-OIS"),
        start,
        end,
        frequency: Tenor::quarterly(),
        day_count: DayCount::Act360,
        business_day_convention: BusinessDayConvention::ModifiedFollowing,
        calendar_id: Some("usny".into()),
        stub: StubKind::ShortFront,
        spread_bp: Decimal::from(5),
        payment_lag_days: 0,
        reset_lag_days: 0,
        fixing_calendar_id: None,
        end_of_month: false,
        compounding: FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 },
    };
    let reference = FloatLegSpec {
        index_id: "USD-SOFR-3M".into(),
        forward_curve_id: CurveId::new("USD-SOFR-3M"),
        spread_bp: Decimal::ZERO,
        compounding: FloatingLegCompounding::Simple,
        ..primary.clone()
    };
    let swap = BasisSwap::new(
        "OIS-VS-3M",
        Money::from((1_000_000_i64, Currency::USD)),
        primary,
        reference,
    )
    .expect("swap");
    let pv = swap
        .value(&market, start)
        .expect("single-curve OIS basis swap PV");
    assert!(pv.amount().is_finite());
}

/// A SOFR leg and a fed funds leg ending on Good Friday 2026 accrue over the same 31
/// New York days, although SOFR has no fixing that day and fed funds has one.
#[test]
fn overnight_basis_legs_accrue_over_the_same_days_on_a_sofr_holiday() {
    use finstack_quant_cashflows::builder::FloatingLegCompounding;

    let as_of = date(2026, 3, 2);
    let leg = |index: &str, fixing_calendar: &str| FloatLegSpec {
        discount_curve_id: CurveId::new("USD-OIS"),
        index_id: index.into(),
        forward_curve_id: CurveId::new(index),
        spread_bp: Decimal::ZERO,
        frequency: Tenor::monthly(),
        day_count: DayCount::Act360,
        business_day_convention: BusinessDayConvention::ModifiedFollowing,
        calendar_id: Some("usny".into()),
        stub: StubKind::ShortFront,
        reset_lag_days: 0,
        fixing_calendar_id: Some(fixing_calendar.into()),
        start: date(2026, 3, 3),
        end: date(2026, 4, 3),
        compounding: FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 },
        payment_lag_days: 2,
        end_of_month: false,
    };
    let swap = BasisSwap::new(
        "SOFR-FF",
        Money::from((10_000_000_i64, Currency::USD)),
        leg("USD-SOFR-OIS", "sofr"),
        leg("USD-FEDFUNDS", "usny"),
    )
    .expect("basis swap");
    let mut market = MarketContext::new()
        .insert(DiscountCurve::flat("USD-OIS", as_of, 0.0, DayCount::Act365F).expect("discount"))
        .expect("insert discount");
    for index in ["USD-SOFR-OIS", "USD-FEDFUNDS"] {
        market = market
            .insert(ForwardCurve::flat(index, as_of, 0.04, DayCount::Act360).expect("forward"))
            .expect("insert forward");
    }
    for leg in [&swap.primary_leg, &swap.reference_leg] {
        let schedule = swap
            .floating_leg_schedule(leg, &market, as_of)
            .expect("cashflows");
        let coupon = schedule.get_flows().first().expect("coupon");
        assert_eq!(coupon.get_date(), date(2026, 4, 7));
        assert!((coupon.get_accrual_factor() * 360.0 - 31.0).abs() < 1e-9);
        // Undiscounted, the annuity is the coupon's own accrual fraction.
        let annuity = swap.annuity_for_leg(leg, &market, as_of).expect("annuity");
        assert!((annuity * 360.0 - 31.0).abs() < 1e-9);
    }
}
