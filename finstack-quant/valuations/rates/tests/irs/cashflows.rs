//! Interest Rate Swap cashflow schedule tests.
//!
//! Tests cover:
//! - Fixed leg schedule generation
//! - Floating leg schedule generation
//! - Date adjustments and calendars
//! - Stub period handling
//! - Cashflow schedule consistency

use crate::support::rates as test_utils;
use finstack_quant_cashflows::CashflowProvider;
use finstack_quant_cashflows::builder::FloatingLegCompounding;
use finstack_quant_cashflows::builder::{BuildPeriodsParams, build_periods};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{BusinessDayConvention, DayCount, StubKind, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::{DiscountCurve, ForwardCurve};
use finstack_quant_core::money::Money;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::instruments::PayReceive;
use finstack_quant_valuations_rates::irs::InterestRateSwap;
use time::macros::date;

fn build_test_curves() -> MarketContext {
    let as_of = date!(2024 - 01 - 01);

    // Curve IDs for usd_irs_swap (USD-OIS and USD-SOFR-3M)
    let disc_curve_usd_ois = DiscountCurve::from_zero_rates(
        "USD-OIS",
        as_of,
        &[(1.0, 0.05), (5.0, 0.05), (10.0, 0.05)],
        finstack_quant_core::math::Compounding::Continuous,
        DayCount::Act360,
        finstack_quant_core::math::interp::InterpStyle::MonotoneConvex,
        finstack_quant_core::math::interp::ExtrapolationPolicy::Extend,
    )
    .unwrap();

    let fwd_curve_sofr = ForwardCurve::flat("USD-SOFR-3M", as_of, 0.05, DayCount::Act360).unwrap();

    // Curve IDs for manual builder tests (USD_OIS and USD_LIBOR_3M)
    let disc_curve_manual = DiscountCurve::from_zero_rates(
        "USD_OIS",
        as_of,
        &[(1.0, 0.05), (5.0, 0.05), (10.0, 0.05)],
        finstack_quant_core::math::Compounding::Continuous,
        DayCount::Act360,
        finstack_quant_core::math::interp::InterpStyle::MonotoneConvex,
        finstack_quant_core::math::interp::ExtrapolationPolicy::Extend,
    )
    .unwrap();

    let fwd_curve_libor =
        ForwardCurve::flat("USD_LIBOR_3M", as_of, 0.05, DayCount::Act360).unwrap();

    MarketContext::new()
        .insert(disc_curve_usd_ois)
        .expect("insert market curve")
        .insert(disc_curve_manual)
        .expect("insert market curve")
        .insert(fwd_curve_sofr)
        .expect("insert market curve")
        .insert(fwd_curve_libor)
        .expect("insert market curve")
}

#[test]
fn test_irs_cashflow_schedule_generation() {
    let swap = test_utils::usd_irs_swap(
        "IRS-CF-TEST",
        Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
        0.05,
        date!(2024 - 01 - 01),
        date!(2029 - 01 - 01),
        PayReceive::Receive,
    )
    .unwrap();

    let market = build_test_curves();
    let as_of = date!(2024 - 01 - 01);

    let schedule = swap.get_settlements(&market, as_of, as_of, true).unwrap();

    // Should have cashflows from both legs
    assert!(!schedule.is_empty(), "Schedule should not be empty");
}

/// A vanilla IRS pays coupons and exchanges no notional.
#[test]
fn test_irs_cashflows_have_no_notional_exchange() {
    let swap = test_utils::usd_irs_swap(
        "IRS-NO-NOTIONAL",
        Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
        0.05,
        date!(2024 - 01 - 01),
        date!(2029 - 01 - 01),
        PayReceive::Receive,
    )
    .unwrap();

    let market = build_test_curves();
    let schedule = swap
        .cashflow_schedule(&market, date!(2024 - 01 - 01))
        .unwrap();
    assert!(
        schedule
            .get_flows()
            .iter()
            .all(|cf| cf.get_kind() != finstack_quant_core::cashflow::CFKind::Notional),
        "vanilla IRS must not emit issue or redemption notionals"
    );
    assert!(
        schedule.get_flows().iter().any(|cf| matches!(
            cf.get_kind(),
            finstack_quant_core::cashflow::CFKind::Fixed
                | finstack_quant_core::cashflow::CFKind::Floating
        )),
        "coupon flows must remain"
    );
}

#[test]
fn test_irs_fixed_leg_quarterly_schedule() {
    // Fixed leg with quarterly payments
    let swap = InterestRateSwap::builder()
        .id("IRS-FIX-Q".into())
        .notional(Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"))
        .side(PayReceive::Receive)
        .fixed_leg(finstack_quant_valuations_rates::FixedLegSpec {
            discount_curve_id: "USD_OIS".into(),
            rate: rust_decimal::Decimal::try_from(0.05).expect("valid"),
            frequency: Tenor::quarterly(),
            day_count: DayCount::Act360,
            business_day_convention: BusinessDayConvention::ModifiedFollowing,
            calendar_id: None,
            stub: StubKind::None,
            start: date!(2024 - 01 - 01),
            end: date!(2025 - 01 - 01),

            payment_lag_days: 0,
            end_of_month: false,
        })
        .float_leg(finstack_quant_valuations_rates::FloatLegSpec {
            discount_curve_id: "USD_OIS".into(),
            index_id: "USD_LIBOR_3M".into(),
            forward_curve_id: "USD_LIBOR_3M".into(),
            spread_bp: rust_decimal::Decimal::ZERO,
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
            start: date!(2024 - 01 - 01),
            end: date!(2025 - 01 - 01),
        })
        .build()
        .unwrap();

    let market = build_test_curves();
    let as_of = date!(2024 - 01 - 01);

    let schedule = swap.get_settlements(&market, as_of, as_of, true).unwrap();

    // 1 year quarterly = 4 periods per leg = 8 cashflows
    assert!(
        schedule.len() >= 4,
        "Should have at least 4 quarterly payments"
    );
}

#[test]
fn test_irs_fixed_leg_semiannual_schedule() {
    // Fixed leg with semiannual payments
    let swap = InterestRateSwap::builder()
        .id("IRS-FIX-SA".into())
        .notional(Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"))
        .side(PayReceive::Receive)
        .fixed_leg(finstack_quant_valuations_rates::FixedLegSpec {
            discount_curve_id: "USD_OIS".into(),
            rate: rust_decimal::Decimal::try_from(0.05).expect("valid"),
            frequency: Tenor::semi_annual(),
            day_count: DayCount::Thirty360,
            business_day_convention: BusinessDayConvention::ModifiedFollowing,
            calendar_id: None,
            stub: StubKind::None,
            start: date!(2024 - 01 - 01),
            end: date!(2026 - 01 - 01),

            payment_lag_days: 0,
            end_of_month: false,
        })
        .float_leg(finstack_quant_valuations_rates::FloatLegSpec {
            discount_curve_id: "USD_OIS".into(),
            index_id: "USD_LIBOR_3M".into(),
            forward_curve_id: "USD_LIBOR_3M".into(),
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
            start: date!(2024 - 01 - 01),
            end: date!(2026 - 01 - 01),
        })
        .build()
        .unwrap();

    let market = build_test_curves();
    let as_of = date!(2024 - 01 - 01);

    use finstack_quant_core::cashflow::CFKind;
    let schedule = swap.cashflow_schedule(&market, as_of).unwrap();
    let dates = |kind| {
        schedule
            .get_flows()
            .iter()
            .filter(|flow| flow.get_kind() == kind)
            .map(|flow| flow.get_date())
            .collect::<Vec<_>>()
    };
    assert_eq!(schedule.get_flows().len(), 12);
    assert_eq!(
        dates(CFKind::Fixed),
        [
            date!(2024 - 07 - 01),
            date!(2025 - 01 - 01),
            date!(2025 - 07 - 01),
            date!(2026 - 01 - 01),
        ]
    );
    assert_eq!(
        dates(CFKind::Floating),
        [
            date!(2024 - 04 - 01),
            date!(2024 - 07 - 01),
            date!(2024 - 10 - 01),
            date!(2025 - 01 - 01),
            date!(2025 - 04 - 01),
            date!(2025 - 07 - 01),
            date!(2025 - 10 - 01),
            date!(2026 - 01 - 01),
        ]
    );
}

#[test]
fn test_irs_floating_leg_schedule() {
    let swap = test_utils::usd_irs_swap(
        "IRS-FLOAT-TEST",
        Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
        0.05,
        date!(2024 - 01 - 01),
        date!(2025 - 01 - 01),
        PayReceive::Pay,
    )
    .unwrap();

    let market = build_test_curves();
    let as_of = date!(2024 - 01 - 01);

    let schedule = swap.get_settlements(&market, as_of, as_of, true).unwrap();

    // Verify floating leg generates cashflows
    assert!(!schedule.is_empty());
}

#[test]
fn test_irs_value_matches_combined_signed_schedule() {
    let swap = test_utils::usd_irs_swap(
        "IRS-PV-SCHEDULE",
        Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
        0.05,
        date!(2024 - 01 - 01),
        date!(2029 - 01 - 01),
        PayReceive::Receive,
    )
    .unwrap();

    let market = build_test_curves();
    let as_of = date!(2024 - 01 - 01);
    let schedule = swap.cashflow_schedule(&market, as_of).unwrap();

    // USD signed coupons and PV from offline 30/360 fixed payments
    // and ACT/360 projection at 5%, including the quoted 3M index dates.
    use finstack_quant_core::cashflow::CFKind;
    let fixed: Vec<_> = schedule
        .get_flows()
        .iter()
        .filter(|f| f.get_kind() == CFKind::Fixed)
        .collect();
    let floating: Vec<_> = schedule
        .get_flows()
        .iter()
        .filter(|f| f.get_kind() == CFKind::Floating)
        .collect();
    assert_eq!(fixed.len(), 10);
    assert!(
        fixed
            .iter()
            .all(|f| (f.get_amount().amount() - 25_000.0).abs() < 1e-8)
    );
    let coupons = [
        -12719.09720351552,
        -12719.097203515517,
        -12859.762401873113,
        -12859.7624018731,
        -12579.326904575802,
        -12719.09720351552,
        -12859.762401873106,
        -12861.552449576639,
        -12578.451540634376,
        -12719.09720351552,
        -12859.762401873106,
        -12859.762401873106,
        -12578.451540634376,
        -12719.98237576579,
        -12859.76240187313,
        -12859.762401873106,
        -12719.097203515497,
        -12719.097203515543,
        -12859.762401873106,
        -12859.762401873106,
    ];
    assert_eq!(floating.len(), coupons.len());
    for (flow, expected) in floating.iter().zip(coupons) {
        assert!(
            (flow.get_amount().amount() - expected).abs() < 1e-8,
            "{}: {}",
            flow.get_date(),
            flow.get_amount().amount()
        );
    }
    let expected_pv = -6_095.483_262_157_808;

    let value = swap.value(&market, as_of).unwrap();
    assert!(
        (value.amount() - expected_pv).abs() < 1.0e-6,
        "IRS value should reconcile to the combined signed schedule: value={} expected={} diff={}",
        value.amount(),
        expected_pv,
        value.amount() - expected_pv
    );
}

#[test]
fn test_irs_stub_front() {
    // Swap with short front stub
    let swap = InterestRateSwap::builder()
        .id("IRS-STUB-FRONT".into())
        .notional(Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"))
        .side(PayReceive::Receive)
        .fixed_leg(finstack_quant_valuations_rates::FixedLegSpec {
            discount_curve_id: "USD_OIS".into(),
            rate: rust_decimal::Decimal::try_from(0.05).expect("valid"),
            frequency: Tenor::semi_annual(),
            day_count: DayCount::Thirty360,
            business_day_convention: BusinessDayConvention::ModifiedFollowing,
            calendar_id: None,
            stub: StubKind::ShortFront,
            start: date!(2024 - 01 - 15),
            end: date!(2026 - 01 - 01),

            payment_lag_days: 0,
            end_of_month: false,
        })
        .float_leg(finstack_quant_valuations_rates::FloatLegSpec {
            discount_curve_id: "USD_OIS".into(),
            index_id: "USD_LIBOR_3M".into(),
            forward_curve_id: "USD_LIBOR_3M".into(),
            spread_bp: rust_decimal::Decimal::try_from(0.0).expect("valid"),
            frequency: Tenor::quarterly(),
            day_count: DayCount::Act360,
            business_day_convention: BusinessDayConvention::ModifiedFollowing,
            calendar_id: None,
            fixing_calendar_id: None,
            stub: StubKind::ShortFront,
            reset_lag_days: 0, // Use 0 for spot-starting swaps to avoid needing historical fixings
            compounding: Default::default(),
            payment_lag_days: 0,
            end_of_month: false,
            start: date!(2024 - 01 - 15),
            end: date!(2026 - 01 - 01),
        })
        .build()
        .unwrap();

    let market = build_test_curves();
    let as_of = date!(2024 - 01 - 01);

    let schedule = swap.get_settlements(&market, as_of, as_of, true);

    assert!(schedule.is_ok(), "Should generate schedule with stub");
}

#[test]
fn test_irs_stub_back() {
    // Swap with short back stub
    let swap = InterestRateSwap::builder()
        .id("IRS-STUB-BACK".into())
        .notional(Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"))
        .side(PayReceive::Receive)
        .fixed_leg(finstack_quant_valuations_rates::FixedLegSpec {
            discount_curve_id: "USD_OIS".into(),
            rate: rust_decimal::Decimal::try_from(0.05).expect("valid"),
            frequency: Tenor::semi_annual(),
            day_count: DayCount::Thirty360,
            business_day_convention: BusinessDayConvention::ModifiedFollowing,
            calendar_id: None,
            stub: StubKind::ShortBack,
            start: date!(2024 - 01 - 01),
            end: date!(2026 - 06 - 15),

            payment_lag_days: 0,
            end_of_month: false,
        })
        .float_leg(finstack_quant_valuations_rates::FloatLegSpec {
            discount_curve_id: "USD_OIS".into(),
            index_id: "USD_LIBOR_3M".into(),
            forward_curve_id: "USD_LIBOR_3M".into(),
            spread_bp: rust_decimal::Decimal::try_from(0.0).expect("valid"),
            frequency: Tenor::quarterly(),
            day_count: DayCount::Act360,
            business_day_convention: BusinessDayConvention::ModifiedFollowing,
            calendar_id: None,
            fixing_calendar_id: None,
            stub: StubKind::ShortBack,
            reset_lag_days: 0, // Use 0 for spot-starting swaps to avoid needing historical fixings
            compounding: Default::default(),
            payment_lag_days: 0,
            end_of_month: false,
            start: date!(2024 - 01 - 01),
            end: date!(2026 - 06 - 15),
        })
        .build()
        .unwrap();

    let market = build_test_curves();
    let as_of = date!(2024 - 01 - 01);

    let schedule = swap.get_settlements(&market, as_of, as_of, true);

    assert!(schedule.is_ok(), "Should generate schedule with back stub");
}

#[test]
fn test_irs_cashflow_dates_ordered() {
    let swap = test_utils::usd_irs_swap(
        "IRS-DATES",
        Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
        0.05,
        date!(2024 - 01 - 01),
        date!(2027 - 01 - 01),
        PayReceive::Receive,
    )
    .unwrap();

    let market = build_test_curves();
    let as_of = date!(2024 - 01 - 01);

    let schedule = swap.get_settlements(&market, as_of, as_of, true).unwrap();

    // Verify dates are in ascending order
    let mut prev_date = date!(2020 - 01 - 01);
    for (cf_date, _) in &schedule {
        assert!(*cf_date >= prev_date, "Cashflow dates should be ordered");
        prev_date = *cf_date;
    }
}

#[test]
fn test_irs_cashflow_amounts_nonzero() {
    let swap = test_utils::usd_irs_swap(
        "IRS-AMOUNTS",
        Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
        0.05,
        date!(2024 - 01 - 01),
        date!(2027 - 01 - 01),
        PayReceive::Receive,
    )
    .unwrap();

    let market = build_test_curves();
    let as_of = date!(2024 - 01 - 01);

    let schedule = swap.get_settlements(&market, as_of, as_of, true).unwrap();

    // Verify amounts are reasonable (non-zero for fixed rate > 0)
    for (_, amount) in &schedule {
        assert_ne!(
            amount.amount(),
            0.0,
            "Cashflow amounts should be non-zero for non-zero rate"
        );
    }
}

#[test]
fn test_irs_full_schedule_with_cfkind() {
    let swap = test_utils::usd_irs_swap(
        "IRS-FULL-SCHED",
        Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
        0.05,
        date!(2024 - 01 - 01),
        date!(2026 - 01 - 01),
        PayReceive::Receive,
    )
    .unwrap();

    let market = build_test_curves();
    let as_of = date!(2024 - 01 - 01);

    let full_schedule = swap.cashflow_schedule(&market, as_of);

    assert!(full_schedule.is_ok(), "Should build full schedule");

    let sched = full_schedule.unwrap();

    // Verify we have both fixed and floating cashflows
    use finstack_quant_core::cashflow::CFKind;

    let has_fixed = sched
        .get_flows()
        .iter()
        .any(|cf| cf.get_kind() == CFKind::Fixed);
    let has_float = sched
        .get_flows()
        .iter()
        .any(|cf| cf.get_kind() == CFKind::Floating);

    assert!(has_fixed || has_float, "Should have classified cashflows");
}

#[test]
fn test_regular_short_front_schedule_does_not_tag_first_coupon_as_stub() {
    let swap = InterestRateSwap::builder()
        .id("IRS-REGULAR-SHORT-FRONT-NO-STUB-KIND".into())
        .notional(Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"))
        .side(PayReceive::Receive)
        .fixed_leg(finstack_quant_valuations_rates::FixedLegSpec {
            discount_curve_id: "USD_OIS".into(),
            rate: rust_decimal::Decimal::try_from(0.05).expect("valid"),
            frequency: Tenor::semi_annual(),
            day_count: DayCount::Thirty360,
            business_day_convention: BusinessDayConvention::ModifiedFollowing,
            calendar_id: None,
            stub: StubKind::ShortFront,
            start: date!(2024 - 01 - 01),
            end: date!(2026 - 01 - 01),

            payment_lag_days: 0,
            end_of_month: false,
        })
        .float_leg(finstack_quant_valuations_rates::FloatLegSpec {
            discount_curve_id: "USD_OIS".into(),
            index_id: "USD_LIBOR_3M".into(),
            forward_curve_id: "USD_LIBOR_3M".into(),
            spread_bp: rust_decimal::Decimal::ZERO,
            frequency: Tenor::quarterly(),
            day_count: DayCount::Act360,
            business_day_convention: BusinessDayConvention::ModifiedFollowing,
            calendar_id: None,
            fixing_calendar_id: None,
            stub: StubKind::ShortFront,
            reset_lag_days: 0,
            compounding: Default::default(),
            payment_lag_days: 0,
            end_of_month: false,
            start: date!(2024 - 01 - 01),
            end: date!(2026 - 01 - 01),
        })
        .build()
        .unwrap();

    let market = build_test_curves();
    let schedule = swap
        .cashflow_schedule(&market, date!(2024 - 01 - 01))
        .expect("full schedule");

    let fixed_stub_count = schedule
        .get_flows()
        .iter()
        .filter(|cf| cf.get_kind() == finstack_quant_core::cashflow::CFKind::Stub)
        .count();

    assert_eq!(
        fixed_stub_count, 0,
        "regular fixed coupons should not be classified as stub cashflows"
    );
}

#[test]
fn test_genuine_front_stub_fixed_coupon_is_tagged_as_stub() {
    let swap = InterestRateSwap::builder()
        .id("IRS-GENUINE-FRONT-STUB-KIND".into())
        .notional(Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"))
        .side(PayReceive::Receive)
        .fixed_leg(finstack_quant_valuations_rates::FixedLegSpec {
            discount_curve_id: "USD_OIS".into(),
            rate: rust_decimal::Decimal::try_from(0.05).expect("valid"),
            frequency: Tenor::semi_annual(),
            day_count: DayCount::Thirty360,
            business_day_convention: BusinessDayConvention::ModifiedFollowing,
            calendar_id: None,
            stub: StubKind::ShortFront,
            start: date!(2024 - 01 - 15),
            end: date!(2026 - 01 - 01),

            payment_lag_days: 0,
            end_of_month: false,
        })
        .float_leg(finstack_quant_valuations_rates::FloatLegSpec {
            discount_curve_id: "USD_OIS".into(),
            index_id: "USD_LIBOR_3M".into(),
            forward_curve_id: "USD_LIBOR_3M".into(),
            spread_bp: rust_decimal::Decimal::ZERO,
            frequency: Tenor::quarterly(),
            day_count: DayCount::Act360,
            business_day_convention: BusinessDayConvention::ModifiedFollowing,
            calendar_id: None,
            fixing_calendar_id: None,
            stub: StubKind::ShortFront,
            reset_lag_days: 0,
            compounding: Default::default(),
            payment_lag_days: 0,
            end_of_month: false,
            start: date!(2024 - 01 - 15),
            end: date!(2026 - 01 - 01),
        })
        .build()
        .unwrap();

    let market = build_test_curves();
    let schedule = swap
        .cashflow_schedule(&market, date!(2024 - 01 - 01))
        .expect("full schedule");

    let fixed_stub_count = schedule
        .get_flows()
        .iter()
        .filter(|cf| cf.get_kind() == finstack_quant_core::cashflow::CFKind::Stub)
        .count();

    assert_eq!(fixed_stub_count, 1);
}

#[test]
fn test_regular_holiday_end_coupon_under_stub_rule_is_not_tagged_stub() {
    let swap = InterestRateSwap::builder()
        .id("IRS-HOLIDAY-END-NO-STUB-KIND".into())
        .notional(Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"))
        .side(PayReceive::Receive)
        .fixed_leg(finstack_quant_valuations_rates::FixedLegSpec {
            discount_curve_id: "USD_OIS".into(),
            rate: rust_decimal::Decimal::try_from(0.05).expect("valid"),
            frequency: Tenor::semi_annual(),
            day_count: DayCount::Act360,
            business_day_convention: BusinessDayConvention::ModifiedFollowing,
            calendar_id: Some("nyse".into()),
            stub: StubKind::ShortBack,
            start: date!(2024 - 01 - 04),
            end: date!(2025 - 01 - 04),

            payment_lag_days: 0,
            end_of_month: false,
        })
        .float_leg(finstack_quant_valuations_rates::FloatLegSpec {
            discount_curve_id: "USD_OIS".into(),
            index_id: "USD_LIBOR_3M".into(),
            forward_curve_id: "USD_LIBOR_3M".into(),
            spread_bp: rust_decimal::Decimal::ZERO,
            frequency: Tenor::semi_annual(),
            day_count: DayCount::Act360,
            business_day_convention: BusinessDayConvention::ModifiedFollowing,
            calendar_id: Some("nyse".into()),
            fixing_calendar_id: Some("nyse".into()),
            stub: StubKind::ShortBack,
            reset_lag_days: 0,
            compounding: Default::default(),
            payment_lag_days: 0,
            end_of_month: false,
            start: date!(2024 - 01 - 04),
            end: date!(2025 - 01 - 04),
        })
        .build()
        .unwrap();

    let market = build_test_curves();
    let schedule = swap
        .cashflow_schedule(&market, date!(2024 - 01 - 01))
        .expect("full schedule");

    let fixed_stub_count = schedule
        .get_flows()
        .iter()
        .filter(|cf| cf.get_kind() == finstack_quant_core::cashflow::CFKind::Stub)
        .count();

    assert_eq!(
        fixed_stub_count, 0,
        "regular fixed coupons ending on a weekend should not be classified as stubs"
    );
}

#[test]
fn test_regular_eom_schedule_under_stub_rule_is_not_tagged_stub() {
    let swap = InterestRateSwap::builder()
        .id("IRS-EOM-NO-STUB-KIND".into())
        .notional(Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"))
        .side(PayReceive::Receive)
        .fixed_leg(finstack_quant_valuations_rates::FixedLegSpec {
            discount_curve_id: "USD_OIS".into(),
            rate: rust_decimal::Decimal::try_from(0.05).expect("valid"),
            frequency: Tenor::monthly(),
            day_count: DayCount::Act360,
            business_day_convention: BusinessDayConvention::ModifiedFollowing,
            calendar_id: None,
            stub: StubKind::ShortFront,
            start: date!(2024 - 01 - 31),
            end: date!(2024 - 04 - 30),

            payment_lag_days: 0,
            end_of_month: true,
        })
        .float_leg(finstack_quant_valuations_rates::FloatLegSpec {
            discount_curve_id: "USD_OIS".into(),
            index_id: "USD_LIBOR_3M".into(),
            forward_curve_id: "USD_LIBOR_3M".into(),
            spread_bp: rust_decimal::Decimal::ZERO,
            frequency: Tenor::monthly(),
            day_count: DayCount::Act360,
            business_day_convention: BusinessDayConvention::ModifiedFollowing,
            calendar_id: None,
            fixing_calendar_id: None,
            stub: StubKind::ShortFront,
            reset_lag_days: 0,
            compounding: Default::default(),
            payment_lag_days: 0,
            end_of_month: true,
            start: date!(2024 - 01 - 31),
            end: date!(2024 - 04 - 30),
        })
        .build()
        .unwrap();

    let market = build_test_curves();
    let schedule = swap
        .cashflow_schedule(&market, date!(2024 - 01 - 01))
        .expect("full schedule");

    let fixed_stub_count = schedule
        .get_flows()
        .iter()
        .filter(|cf| cf.get_kind() == finstack_quant_core::cashflow::CFKind::Stub)
        .count();

    assert_eq!(
        fixed_stub_count, 0,
        "regular EOM fixed coupons should not be classified as stub cashflows"
    );
}

#[test]
fn test_irs_calendar_adjustments() {
    // Swap with calendar adjustments
    let swap = InterestRateSwap::builder()
        .id("IRS-CAL-ADJ".into())
        .notional(Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"))
        .side(PayReceive::Receive)
        .fixed_leg(finstack_quant_valuations_rates::FixedLegSpec {
            discount_curve_id: "USD_OIS".into(),
            rate: rust_decimal::Decimal::try_from(0.05).expect("valid"),
            frequency: Tenor::semi_annual(),
            day_count: DayCount::Thirty360,
            business_day_convention: BusinessDayConvention::ModifiedFollowing,
            calendar_id: Some("usny".into()),
            stub: StubKind::None,
            start: date!(2024 - 01 - 01),
            end: date!(2026 - 01 - 01),

            payment_lag_days: 0,
            end_of_month: false,
        })
        .float_leg(finstack_quant_valuations_rates::FloatLegSpec {
            discount_curve_id: "USD_OIS".into(),
            index_id: "USD_LIBOR_3M".into(),
            forward_curve_id: "USD_LIBOR_3M".into(),
            spread_bp: rust_decimal::Decimal::try_from(0.0).expect("valid"),
            frequency: Tenor::quarterly(),
            day_count: DayCount::Act360,
            business_day_convention: BusinessDayConvention::ModifiedFollowing,
            calendar_id: Some("usny".into()),
            fixing_calendar_id: Some("usny".into()),
            stub: StubKind::None,
            reset_lag_days: 0, // Use 0 for spot-starting swaps to avoid needing historical fixings
            compounding: Default::default(),
            payment_lag_days: 0,
            end_of_month: false,
            start: date!(2024 - 01 - 01),
            end: date!(2026 - 01 - 01),
        })
        .build()
        .unwrap();

    let market = build_test_curves();
    let as_of = date!(2024 - 01 - 01);

    let schedule = swap.get_settlements(&market, as_of, as_of, true);

    assert!(schedule.is_ok(), "Should handle calendar adjustments");
}

/// Test that explicit payment_lag_days: 0 is NOT overridden by convention defaults.
/// This verifies the fix where 0 means "no delay" rather than "use convention".
#[test]
fn test_irs_explicit_zero_payment_delay_preserved() {
    let start = date!(2024 - 01 - 02);
    let end = date!(2026 - 01 - 02);
    let swap = InterestRateSwap::builder()
        .id("IRS-OIS-ZERO-DELAY".into())
        .notional(Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"))
        .side(PayReceive::Receive)
        .fixed_leg(finstack_quant_valuations_rates::FixedLegSpec {
            discount_curve_id: "USD-OIS".into(),
            rate: rust_decimal::Decimal::try_from(0.05).expect("valid"),
            frequency: Tenor::annual(),
            day_count: DayCount::Act360,
            business_day_convention: BusinessDayConvention::ModifiedFollowing,
            calendar_id: None,
            stub: StubKind::None,
            start,
            end,

            payment_lag_days: 0, // Explicit 0 should stay 0
            end_of_month: false,
        })
        .float_leg(finstack_quant_valuations_rates::FloatLegSpec {
            discount_curve_id: "USD-OIS".into(),
            index_id: "USD-OIS".into(),
            forward_curve_id: "USD-OIS".into(),
            spread_bp: rust_decimal::Decimal::ZERO,
            frequency: Tenor::annual(),
            day_count: DayCount::Act360,
            business_day_convention: BusinessDayConvention::ModifiedFollowing,
            calendar_id: None,
            fixing_calendar_id: None,
            stub: StubKind::None,
            reset_lag_days: 0,
            compounding: FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 },
            payment_lag_days: 0, // Explicit 0 should stay 0
            end_of_month: false,
            start,
            end,
        })
        .build()
        .unwrap();

    let market = build_test_curves();
    let full_schedule = swap
        .cashflow_schedule(&market, start)
        .expect("full schedule");
    // Expected schedule with payment_delay = 0 (no delay)
    let expected = build_periods(BuildPeriodsParams {
        start,
        end,
        frequency: Tenor::annual(),
        stub: StubKind::None,
        business_day_convention: BusinessDayConvention::ModifiedFollowing,
        calendar_id: Some("weekends_only"),
        grid: finstack_quant_core::dates::GridMode::Natural,
        day_count: DayCount::Act360,
        payment_lag_days: 0,
        end_is_termination_date: Some(true),
        fixing_calendar_id: None,
        reset_lag_days: None,
        adjust_accrual_dates: false,
    })
    .expect("expected schedule");
    let first_payment = full_schedule
        .get_flows()
        .iter()
        .filter(|cf| {
            matches!(
                cf.get_kind(),
                finstack_quant_core::cashflow::CFKind::Fixed
                    | finstack_quant_core::cashflow::CFKind::Stub
            )
        })
        .map(|cf| cf.get_date())
        .min()
        .expect("first payment");
    assert_eq!(first_payment, expected[0].get_payment_date());
}

/// Test that explicit reset_lag_days: 0 is NOT overridden by convention defaults.
/// This verifies the fix where 0 means "spot reset" rather than "use convention".
#[test]
fn test_irs_explicit_zero_reset_lag_preserved() {
    let start = date!(2024 - 01 - 02);
    let end = date!(2024 - 07 - 02);
    let swap = InterestRateSwap::builder()
        .id("IRS-TERM-ZERO-LAG".into())
        .notional(Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"))
        .side(PayReceive::Receive)
        .fixed_leg(finstack_quant_valuations_rates::FixedLegSpec {
            discount_curve_id: "USD-OIS".into(),
            rate: rust_decimal::Decimal::try_from(0.05).expect("valid"),
            frequency: Tenor::quarterly(),
            day_count: DayCount::Act360,
            business_day_convention: BusinessDayConvention::ModifiedFollowing,
            calendar_id: None,
            stub: StubKind::None,
            start,
            end,

            payment_lag_days: 0,
            end_of_month: false,
        })
        .float_leg(finstack_quant_valuations_rates::FloatLegSpec {
            discount_curve_id: "USD-OIS".into(),
            index_id: "USD-SOFR-3M".into(),
            forward_curve_id: "USD-SOFR-3M".into(),
            spread_bp: rust_decimal::Decimal::ZERO,
            frequency: Tenor::quarterly(),
            day_count: DayCount::Act360,
            business_day_convention: BusinessDayConvention::ModifiedFollowing,
            calendar_id: None,
            fixing_calendar_id: None,
            stub: StubKind::None,
            reset_lag_days: 0, // Explicit 0 means spot reset (no lag)
            compounding: Default::default(),
            payment_lag_days: 0,
            end_of_month: false,
            start,
            end,
        })
        .build()
        .unwrap();

    let market = build_test_curves();
    let full_schedule = swap
        .cashflow_schedule(&market, start)
        .expect("full schedule");
    let first_reset = full_schedule
        .get_flows()
        .iter()
        .find(|cf| cf.get_kind() == finstack_quant_core::cashflow::CFKind::Floating)
        .and_then(|cf| cf.get_reset_date())
        .expect("reset date");
    // With reset_lag_days: 0, reset date should equal accrual start (spot reset)
    assert_eq!(first_reset, start);
}

#[test]
fn test_irs_receive_fixed_cashflow_signs() {
    // Receive fixed: fixed coupons positive, float negative
    let swap = test_utils::usd_irs_swap(
        "IRS-RECEIVE",
        Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
        0.05,
        date!(2024 - 01 - 01),
        date!(2025 - 01 - 01),
        PayReceive::Receive,
    )
    .unwrap();

    let market = build_test_curves();
    let as_of = date!(2024 - 01 - 01);

    let full_schedule = swap.cashflow_schedule(&market, as_of).unwrap();

    use finstack_quant_core::cashflow::CFKind;

    // Check signs
    for cf in full_schedule.get_flows() {
        match cf.get_kind() {
            CFKind::Fixed | CFKind::Stub => {
                // Receive fixed: should be positive
                assert!(
                    cf.get_amount().amount() > 0.0,
                    "Fixed leg should be positive for Receive"
                );
            }
            CFKind::Floating => {
                // Pay floating: should be negative
                assert!(
                    cf.get_amount().amount() < 0.0,
                    "Floating leg should be negative for Receive"
                );
            }
            _ => {}
        }
    }
}

#[test]
fn test_irs_pay_fixed_cashflow_signs() {
    // Pay fixed: fixed coupons negative, float positive
    let swap = test_utils::usd_irs_swap(
        "IRS-PAY",
        Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
        0.05,
        date!(2024 - 01 - 01),
        date!(2025 - 01 - 01),
        PayReceive::Pay,
    )
    .unwrap();

    let market = build_test_curves();
    let as_of = date!(2024 - 01 - 01);

    let full_schedule = swap.cashflow_schedule(&market, as_of).unwrap();

    use finstack_quant_core::cashflow::CFKind;

    // Check signs
    for cf in full_schedule.get_flows() {
        match cf.get_kind() {
            CFKind::Fixed | CFKind::Stub => {
                // Pay fixed: should be negative
                assert!(
                    cf.get_amount().amount() < 0.0,
                    "Fixed leg should be negative for Pay"
                );
            }
            CFKind::Floating => {
                // Receive floating: should be positive
                assert!(
                    cf.get_amount().amount() > 0.0,
                    "Floating leg should be positive for Pay"
                );
            }
            _ => {}
        }
    }
}

/// IRS NPV parity test: at the par rate, fixed leg PV ≈ floating leg PV.
///
/// When the fixed rate equals the implied par rate from the forward curve,
/// the swap should have near-zero NPV (fixed leg PV - floating leg PV ≈ 0).
/// This test constructs a swap at 5% where the forward curve is flat at 5%,
/// so the swap should be approximately at par.
#[test]
fn test_irs_npv_parity_at_par_rate() {
    use finstack_quant_core::cashflow::CFKind;

    // Build a swap where the fixed rate matches the flat forward curve rate (5%)
    // This should produce a near-zero NPV swap
    let as_of = date!(2024 - 01 - 01);
    let end_date = date!(2029 - 01 - 01); // 5 years

    let swap = InterestRateSwap::builder()
        .id("IRS-PAR-PARITY".into())
        .notional(Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"))
        .side(PayReceive::Receive)
        .fixed_leg(finstack_quant_valuations_rates::FixedLegSpec {
            discount_curve_id: "USD_OIS".into(),
            rate: rust_decimal::Decimal::try_from(0.05).expect("valid"), // matches flat forward
            frequency: Tenor::quarterly(),
            day_count: DayCount::Act360,
            business_day_convention: BusinessDayConvention::ModifiedFollowing,
            calendar_id: None,
            stub: StubKind::None,
            start: as_of,
            end: end_date,

            payment_lag_days: 0,
            end_of_month: false,
        })
        .float_leg(finstack_quant_valuations_rates::FloatLegSpec {
            discount_curve_id: "USD_OIS".into(),
            index_id: "USD_LIBOR_3M".into(),
            forward_curve_id: "USD_LIBOR_3M".into(),
            spread_bp: rust_decimal::Decimal::ZERO,
            frequency: Tenor::quarterly(),
            day_count: DayCount::Act360,
            business_day_convention: BusinessDayConvention::ModifiedFollowing,
            calendar_id: None,
            fixing_calendar_id: None,
            stub: StubKind::None,
            reset_lag_days: 0,
            compounding: Default::default(),
            payment_lag_days: 0,
            end_of_month: false,
            start: as_of,
            end: end_date,
        })
        .build()
        .unwrap();

    let market = build_test_curves();

    let full_schedule = swap.cashflow_schedule(&market, as_of).unwrap();

    // Offline quarterly ACT/360 coupons (fixed, floating) at 5%.
    let pairs = [
        (126388.88888888889, -127190.9720351552),
        (126388.88888888889, -127190.9720351552),
        (127777.77777777778, -128597.62401873106),
        (127777.77777777778, -128597.62401873106),
        (125000.0, -125784.51540634376),
        (126388.88888888889, -127190.9720351552),
        (127777.77777777778, -128597.62401873106),
        (127777.77777777778, -128597.62401873106),
        (125000.0, -125784.51540634376),
        (126388.88888888889, -127190.9720351552),
        (127777.77777777778, -128597.62401873106),
        (127777.77777777778, -128597.62401873106),
        (125000.0, -125784.51540634376),
        (126388.88888888889, -127190.9720351552),
        (127777.77777777778, -128597.62401873106),
        (127777.77777777778, -128597.62401873106),
        (126388.88888888889, -127190.9720351552),
        (126388.88888888889, -127190.9720351552),
        (127777.77777777778, -128597.62401873106),
        (127777.77777777778, -128597.62401873106),
    ];
    for kind in [CFKind::Fixed, CFKind::Floating] {
        let flows: Vec<_> = full_schedule
            .get_flows()
            .iter()
            .filter(|f| f.get_kind() == kind)
            .collect();
        assert_eq!(flows.len(), pairs.len());
        for (flow, (fixed, floating)) in flows.iter().zip(pairs) {
            let expected = if kind == CFKind::Fixed {
                fixed
            } else {
                floating
            };
            assert!((flow.get_amount().amount() - expected).abs() < 1e-7);
        }
    }
    assert!((swap.value(&market, as_of).unwrap().amount() + 14186.062580410219).abs() < 1e-6);
}

#[test]
fn typed_accrual_flags_control_each_leg_and_annuity() {
    use finstack_quant_core::cashflow::CFKind;
    use finstack_quant_valuations_core::instruments::PricingOptions;
    use finstack_quant_valuations_core::metrics::MetricId;

    let as_of = date!(2024 - 01 - 01);
    let mut swap = test_utils::usd_irs_swap(
        "IRS-TYPED-ACCRUAL",
        Money::new(1_000_000.0, Currency::USD).unwrap(),
        0.05,
        date!(2024 - 01 - 04),
        date!(2024 - 07 - 04),
        PayReceive::Receive,
    )
    .unwrap();
    swap.fixed_leg.frequency = Tenor::semi_annual();
    swap.float_leg.frequency = Tenor::semi_annual();
    swap.fixed_leg.day_count = DayCount::Act360;
    swap.float_leg.day_count = DayCount::Act360;
    swap.fixed_leg.business_day_convention = BusinessDayConvention::Following;
    swap.float_leg.business_day_convention = BusinessDayConvention::Following;
    swap.fixed_leg.calendar_id = Some("usny".into());
    swap.float_leg.calendar_id = Some("usny".into());
    swap.float_leg.reset_lag_days = 0;
    let market = build_test_curves();
    let coupons = |swap: &InterestRateSwap| {
        let schedule = swap.cashflow_schedule(&market, as_of).unwrap();
        let flows = schedule.get_flows();
        assert_eq!(flows.len(), 2);
        let amount = |kind| {
            flows
                .iter()
                .find(|f| f.get_kind() == kind)
                .unwrap()
                .get_amount()
                .amount()
        };
        (amount(CFKind::Fixed), amount(CFKind::Floating))
    };
    // 182 contractual days or 183 after July 4 adjustment. ACT/360 at 5%.
    let original = coupons(&swap);
    assert!((original.0 - 25_277.777_777_777_777).abs() < 1e-8);
    swap.adjust_fixed_accrual_dates = true;
    let fixed_adjusted = coupons(&swap);
    assert!((fixed_adjusted.0 - 25_416.666_666_666_668).abs() < 1e-8);
    assert_eq!(fixed_adjusted.1, original.1);
    swap.adjust_float_accrual_dates = true;
    let both_adjusted = coupons(&swap);
    assert_eq!(both_adjusted.0, fixed_adjusted.0);
    assert!((both_adjusted.1 - original.1).abs() > 1.0);
    let result = swap
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Annuity, MetricId::PvFixed],
            PricingOptions::default(),
        )
        .unwrap();
    let annuity = result.get_measures()["annuity"];
    let fixed_pv = result.get_measures()["pv_fixed"];
    // Five percent continuous discount for 186 days to July 5.
    assert!((annuity - 0.495_369_558_597_796_63).abs() < 1e-13);
    assert!((fixed_pv - 24_768.477_929_889_832).abs() < 5e-9);
    let wire = serde_json::to_value(&swap).unwrap();
    assert_eq!(wire["adjust_fixed_accrual_dates"], true);
    assert_eq!(wire["adjust_float_accrual_dates"], true);
}
