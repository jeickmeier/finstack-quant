//! Smoke tests for the `finstack_quant_cashflows` bridge re-export.

use finstack_quant_cashflows::builder::CashFlowSchedule;
use finstack_quant_cashflows::builder::{CouponType, FixedCouponSpec, ScheduleParams};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{BusinessDayConvention, Date, DayCount, StubKind, Tenor};
use finstack_quant_core::money::Money;
use serde::{Deserialize, Serialize};
use time::Month;

#[derive(Debug, Clone, Serialize, Deserialize)]
struct CashflowEnvelope<T> {
    schema: String,
    #[serde(flatten)]
    payload: T,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct FixedCouponSpecPayload {
    fixed_coupon_spec: FixedCouponSpec,
}

#[test]
fn bridge_builder_schedule_builds() {
    let issue = Date::from_calendar_date(2025, Month::January, 15).expect("valid date");
    let maturity = Date::from_calendar_date(2026, Month::January, 15).expect("valid date");

    let fixed_spec = FixedCouponSpec {
        coupon_type: CouponType::Cash,
        rate: rust_decimal_macros::dec!(0.05),
        schedule: finstack_quant_cashflows::builder::ScheduleParams::new(
            finstack_quant_cashflows::builder::ScheduleParamsInput {
                frequency: Tenor::semi_annual(),

                day_count: DayCount::Act365F,

                business_day_convention: BusinessDayConvention::Following,

                calendar_id: Some("weekends_only".into()),

                stub: StubKind::None,

                grid: finstack_quant_core::dates::GridMode::Natural,

                payment_lag_days: 0,

                adjust_accrual_dates: false,
            },
        )
        .expect("valid schedule conventions"),
    };

    let schedule = CashFlowSchedule::builder()
        .principal(
            Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
            issue,
            issue,
            maturity,
        )
        .expect("valid principal")
        .principal_exchange(finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal)
        .expect("valid principal exchange")
        .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None)
        .expect("valid amortization")
        .fixed_cf(fixed_spec)
        .expect("valid fixed cf")
        .build(None, None)
        .expect("bridge builder should build schedule");

    assert!(
        !schedule.get_flows().is_empty(),
        "expected non-empty schedule"
    );
}

#[test]
fn bridge_period_generation_works() {
    let issue = Date::from_calendar_date(2025, Month::January, 15).expect("valid date");
    let maturity = Date::from_calendar_date(2026, Month::January, 15).expect("valid date");
    let params = ScheduleParams::new(finstack_quant_cashflows::builder::ScheduleParamsInput {
        frequency: Tenor::quarterly(),
        day_count: DayCount::Act360,
        business_day_convention: BusinessDayConvention::ModifiedFollowing,
        calendar_id: Some("usny".into()),
        stub: StubKind::ShortFront,
        grid: finstack_quant_core::dates::GridMode::Natural,
        payment_lag_days: 0,
        adjust_accrual_dates: false,
    })
    .expect("valid schedule conventions");

    let periods = finstack_quant_cashflows::builder::build_periods(
        finstack_quant_cashflows::builder::BuildPeriodsParams::from_schedule(
            &params,
            issue,
            maturity,
            None,
            None,
            Some(true),
        ),
    )
    .expect("bridge date generation should work");

    assert!(periods.len() >= 2, "expected multiple schedule periods");
}

#[test]
fn bridge_schema_serde_smoke() {
    let params = ScheduleParams::new(finstack_quant_cashflows::builder::ScheduleParamsInput {
        frequency: Tenor::annual(),
        day_count: DayCount::Act360,
        business_day_convention: BusinessDayConvention::ModifiedFollowing,
        calendar_id: Some("target2".into()),
        stub: StubKind::ShortFront,
        grid: finstack_quant_core::dates::GridMode::Natural,
        payment_lag_days: 1,
        adjust_accrual_dates: true,
    })
    .expect("valid schedule conventions");
    let json = serde_json::to_string(&params).expect("serialize schedule params");
    let roundtrip: ScheduleParams =
        serde_json::from_str(&json).expect("deserialize schedule params");

    assert_eq!(roundtrip.get_calendar_id(), params.get_calendar_id());
    assert_eq!(roundtrip.get_day_count(), params.get_day_count());
}

#[test]
fn bridge_schema_example_roundtrip_smoke() {
    let json =
        include_str!("../../../cashflows/tests/cashflows/examples/fixed_coupon_spec.example.json");
    let envelope: CashflowEnvelope<FixedCouponSpecPayload> =
        serde_json::from_str(json).expect("deserialize moved cashflow example via bridge types");

    let reserialized =
        serde_json::to_string(&envelope).expect("re-serialize moved cashflow example");
    let original_value: serde_json::Value =
        serde_json::from_str(json).expect("parse original cashflow example JSON");
    let reserialized_value: serde_json::Value =
        serde_json::from_str(&reserialized).expect("parse re-serialized cashflow example JSON");

    assert_eq!(original_value, reserialized_value);
}
