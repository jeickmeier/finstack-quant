//! Stepped terms keep the coupon grid's own roll day.
//!
//! Expected dates are read off a calendar.
use finstack_quant_cashflows::builder::{
    CashFlowSchedule, CouponType, FixedCouponSpec, RollRule, ScheduleParams,
};
use finstack_quant_core::cashflow::CFKind;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{BusinessDayConvention, DayCount, StubKind, Tenor};
use finstack_quant_core::money::Money;
use rust_decimal_macros::dec;
use time::macros::date;

fn quarterly_act360() -> ScheduleParams {
    ScheduleParams {
        frequency: Tenor::quarterly(),
        day_count: DayCount::Act360,
        business_day_convention: BusinessDayConvention::ModifiedFollowing,
        calendar_id: "weekends_only".into(),
        stub: StubKind::ShortFront,
        end_of_month: false,
        payment_lag_days: 0,
        adjust_accrual_dates: false,
        roll_rule: RollRule::None,
    }
}

/// An election dated inside the third quarter starts with the fourth, and every
/// coupon still ends on a month end.
#[test]
fn a_settlement_step_starts_with_the_next_period_and_moves_no_date() {
    let issue = date!(2024 - 12 - 31);
    let maturity = date!(2025 - 12 - 31);
    let schedule = CashFlowSchedule::builder()
        .principal(Money::from((3_600_000_i64, Currency::USD)), issue, maturity)
        .fixed_cf(FixedCouponSpec {
            coupon_type: CouponType::Cash,
            rate: dec!(0.08),
            schedule: quarterly_act360(),
        })
        .coupon_type_steps(vec![
            (date!(2025 - 03 - 31), CouponType::Pik),
            (date!(2025 - 08 - 14), CouponType::Cash),
        ])
        .build(None, None)
        .expect("schedule builds");
    let coupons: Vec<_> = schedule
        .get_flows()
        .iter()
        .filter_map(|flow| {
            let end = flow.get_accrual().as_ref()?.get_end();
            let amount = match flow.get_kind() {
                CFKind::Pik => flow.get_principal_delta()?,
                _ => flow.get_amount(),
            };
            Some((end, flow.get_kind(), amount.amount_decimal()))
        })
        .collect();
    // USD 800 a day. 91 days capitalize 72,800, then 92 days on 3,672,800.
    assert_eq!(coupons.len(), 4, "{coupons:?}");
    let expected = [
        (date!(2025 - 03 - 31), CFKind::Fixed, dec!(72000)),
        (date!(2025 - 06 - 30), CFKind::Pik, dec!(72800)),
        (date!(2025 - 09 - 30), CFKind::Pik, dec!(75088.355555555556)),
        (
            date!(2025 - 12 - 31),
            CFKind::Fixed,
            dec!(76623.495269135802),
        ),
    ];
    for (coupon, wanted) in coupons.iter().zip(expected) {
        assert_eq!((coupon.0, coupon.1), (wanted.0, wanted.1));
        assert!((coupon.2 - wanted.2).abs() < dec!(0.000001), "{coupon:?}");
    }

    let unordered = CashFlowSchedule::builder()
        .principal(Money::from((100_i64, Currency::USD)), issue, maturity)
        .coupon_type_steps(vec![(maturity, CouponType::Pik), (issue, CouponType::Cash)])
        .build(None, None);
    assert!(unordered.is_err());
}
