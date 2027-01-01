//! Built BUS/252 coupons against QuantLib business-day counts.

use finstack_quant_cashflows::builder::{
    AmortizationSpec, CashFlowSchedule, CouponType, FixedCouponSpec, PrincipalExchange,
    ScheduleParams, ScheduleParamsInput,
};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{
    BusinessDayConvention, Date, DayCount, GridMode, StubKind, Tenor,
};
use finstack_quant_core::money::Money;
use finstack_quant_goldens::data_path;
use finstack_quant_goldens::suite::{GoldenSuite, load_suite_from_path};
use rust_decimal::Decimal;
use serde::Deserialize;
use time::macros::date;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Case {
    id: String,
    coupons: Vec<Coupon>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Coupon {
    payment_date: Date,
    accrual_factor: f64,
    amount: f64,
}

#[test]
fn thirty_years_of_monthly_business_252_coupons_match_quantlib() {
    let suite: GoldenSuite<Case> =
        load_suite_from_path(data_path("cashflows/business_252.json")).expect("golden suite");
    assert_eq!(suite.cases.len(), 1);
    let bound = |key: &str| {
        suite.meta.extra["tolerance"][key]
            .as_f64()
            .expect("recorded tolerance")
    };
    let case = &suite.cases[0];
    let mut builder = CashFlowSchedule::builder();
    let _ = builder
        .principal(
            Money::from((1_000_000_i64, Currency::USD)),
            date!(2025 - 01 - 15),
            date!(2025 - 01 - 15),
            date!(2055 - 01 - 15),
        )
        .expect("principal")
        .principal_exchange(PrincipalExchange::InitialAndFinal)
        .expect("principal exchange")
        .amortization(AmortizationSpec::None)
        .expect("amortization")
        .fixed_cf(FixedCouponSpec {
            coupon_type: CouponType::Cash,
            rate: Decimal::new(6, 2),
            schedule: ScheduleParams::new(ScheduleParamsInput {
                frequency: Tenor::monthly(),
                day_count: DayCount::Bus252,
                business_day_convention: BusinessDayConvention::ModifiedFollowing,
                calendar_id: Some("usny".into()),
                stub: StubKind::None,
                grid: GridMode::Natural,
                payment_lag_days: 0,
                adjust_accrual_dates: false,
            })
            .expect("schedule terms"),
        })
        .expect("coupon");
    let schedule = builder.build(None, None).expect("schedule");
    let coupons: Vec<_> = schedule.coupons().collect();
    assert_eq!(coupons.len(), case.coupons.len(), "{}", case.id);
    for (actual, expected) in coupons.iter().zip(&case.coupons) {
        let day = expected.payment_date;
        assert_eq!(actual.get_date(), day);
        let (factor, amount) = (actual.get_accrual_factor(), actual.get_amount().amount());
        assert!(
            (factor - expected.accrual_factor).abs() <= bound("accrual_factor"),
            "{day}: {factor}"
        );
        assert!(
            (amount - expected.amount).abs() <= bound("amount"),
            "{day}: {amount}"
        );
    }
}
