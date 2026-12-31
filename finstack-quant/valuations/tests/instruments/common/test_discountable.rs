//! Tests for the `Discounting` trait and NPV calculations.

use finstack_quant_cashflows::builder::{
    CashFlowSchedule, CouponType, FixedCouponSpec, ScheduleParams,
};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{BusinessDayConvention, Date, DayCount, StubKind, Tenor};
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::money::Money;
use rust_decimal_macros::dec;
use time::Month;

use finstack_quant_valuations_test_support::test_helpers::*;

#[test]
fn test_schedule_discountable_simple() {
    // Arrange
    let curve =
        DiscountCurve::flat("USD-OIS", dates::TODAY, 0.05, DayCount::Act365F).expect("flat curve");

    let issue = dates::TODAY;
    let maturity = Date::from_calendar_date(2025, Month::July, 1).unwrap();
    let params = ScheduleParams::new(finstack_quant_cashflows::builder::ScheduleParamsInput {
        frequency: Tenor::quarterly(),
        day_count: DayCount::Act365F,
        business_day_convention: BusinessDayConvention::Following,
        calendar_id: Some("weekends_only".into()),
        stub: StubKind::None,
        grid: finstack_quant_core::dates::GridMode::Natural,
        payment_lag_days: 0,
        adjust_accrual_dates: false,
    })
    .expect("valid schedule conventions");
    let fixed = FixedCouponSpec {
        coupon_type: CouponType::Cash,
        rate: dec!(0.05),
        schedule: params,
    };

    let schedule = CashFlowSchedule::builder()
        .principal(
            Money::new(1_000.0, Currency::USD).expect("valid money fixture"),
            issue,
            issue,
            maturity,
        )
        .expect("valid principal")
        .principal_exchange(finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal)
        .expect("valid principal exchange")
        .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None)
        .expect("valid amortization")
        .fixed_cf(fixed)
        .expect("valid fixed cf")
        .build(None, None)
        .unwrap();

    // Act - use explicit day count
    let pv = finstack_quant_core::cashflow::npv(
        &curve,
        curve.base_date(),
        &schedule
            .get_settlements(finstack_quant_core::dates::Date::MIN, true)
            .unwrap(),
        false,
    )
    .unwrap();

    // Assert
    assert!(pv.amount().is_finite(), "PV is finite");
    // The issue-date funding exchange is already settled, so schedule NPV is
    // the value of the strictly future coupon and redemption cashflows.
    assert!(
        (pv.amount() - 1_000.0).abs() < 1.0,
        "future cashflows should value near par: got {}",
        pv.amount()
    );
    assert_eq!(pv.currency(), Currency::USD);
}

#[test]
fn test_npv_zero_rate() {
    // Arrange: Zero rate means no discounting
    let curve =
        DiscountCurve::flat("TEST", dates::TODAY, 0.0, DayCount::Act365F).expect("flat curve");

    let issue = dates::TODAY;
    let maturity = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let params = ScheduleParams::new(finstack_quant_cashflows::builder::ScheduleParamsInput {
        frequency: Tenor::annual(),
        day_count: DayCount::Act365F,
        business_day_convention: BusinessDayConvention::Following,
        calendar_id: Some("weekends_only".into()),
        stub: StubKind::None,
        grid: finstack_quant_core::dates::GridMode::Natural,
        payment_lag_days: 0,
        adjust_accrual_dates: false,
    })
    .expect("valid schedule conventions");
    let fixed = FixedCouponSpec {
        coupon_type: CouponType::Cash,
        rate: dec!(0.05),
        schedule: params,
    };

    let schedule = CashFlowSchedule::builder()
        .principal(
            Money::new(1_000.0, Currency::USD).expect("valid money fixture"),
            issue,
            issue,
            maturity,
        )
        .expect("valid principal")
        .principal_exchange(finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal)
        .expect("valid principal exchange")
        .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None)
        .expect("valid amortization")
        .fixed_cf(fixed)
        .expect("valid fixed cf")
        .build(None, None)
        .unwrap();

    // Act - use explicit day count
    let pv = finstack_quant_core::cashflow::npv(
        &curve,
        curve.base_date(),
        &schedule
            .get_settlements(finstack_quant_core::dates::Date::MIN, true)
            .unwrap(),
        false,
    )
    .unwrap();

    // The issue-date funding exchange is excluded; at zero rates the NPV is
    // exactly the sum of strictly future coupon and redemption cashflows.
    // USD 1,000 redemption plus 5% ACT/365F coupon across leap-year 2024.
    let expected = 1_050.136_986_301_37;
    approx_eq(pv.amount(), expected, 1.0, "PV equals cashflow sum at 0%");
}
