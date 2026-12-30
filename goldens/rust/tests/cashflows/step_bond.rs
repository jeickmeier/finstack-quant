//! A 40-year monthly step-up bond against QuantLib payment dates and ex-coupon accruals.

use finstack_quant_cashflows::accrual::{
    AccrualConfig, AccrualIndex, ExCouponRule, accrued_interest_amount,
};
use finstack_quant_cashflows::builder::{
    CashFlowSchedule, CouponType, RollRule, ScheduleParams, StepUpCouponSpec,
};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{BusinessDayConvention, Date, DayCount, StubKind, Tenor};
use finstack_quant_core::money::Money;
use finstack_quant_goldens::data_path;
use rust_decimal::Decimal;
use serde::Deserialize;
use time::macros::date;

#[derive(Deserialize)]
struct Reference {
    coupons: Vec<Row>,
}

#[derive(Deserialize)]
struct Row {
    payment_date: Date,
    rate: f64,
    coupon: f64,
    query_date: Date,
    accrued: f64,
}

#[test]
fn step_up_bond_matches_the_icma_ledger() {
    let json = std::fs::read_to_string(data_path("cashflows/step_bond.json")).expect("fixture");
    let ledger = serde_json::from_str::<Reference>(&json)
        .expect("valid fixture")
        .coupons;
    let face = Money::from((10_000_000_i64, Currency::USD));

    let mut builder = CashFlowSchedule::builder();
    let _ = builder
        .principal(face, date!(2025 - 01 - 31), date!(2065 - 01 - 31))
        .step_up_cf(StepUpCouponSpec {
            coupon_type: CouponType::Cash,
            initial_rate: Decimal::new(45, 3),
            step_schedule: vec![
                (date!(2035 - 01 - 31), Decimal::new(50, 3)),
                (date!(2045 - 01 - 31), Decimal::new(55, 3)),
                (date!(2055 - 01 - 31), Decimal::new(60, 3)),
            ],
            schedule: ScheduleParams {
                frequency: Tenor::monthly(),
                day_count: DayCount::ActActIsma,
                business_day_convention: BusinessDayConvention::ModifiedFollowing,
                calendar_id: "usny".into(),
                stub: StubKind::None,
                end_of_month: true,
                payment_lag_days: 0,
                adjust_accrual_dates: false,
                roll_rule: RollRule::None,
            },
        });
    let bond = builder.build(None, None).expect("step-up bond");
    let coupons: Vec<_> = bond.coupons().collect();
    assert_eq!(coupons.len(), 480);
    assert_eq!(ledger.len(), 480);

    let config = AccrualConfig {
        ex_coupon: Some(ExCouponRule {
            days_before_coupon: 6,
            calendar_id: Some("usny".into()),
        }),
    };
    let index = AccrualIndex::build(&bond, &config).expect("accrual index");
    for (coupon, row) in coupons.iter().zip(&ledger) {
        let (paid, query) = (row.payment_date, row.query_date);
        assert_eq!(coupon.get_date(), paid);
        assert!(
            (coupon.get_rate().expect("rate") - row.rate).abs() < 1e-12,
            "rate at {paid}"
        );
        assert!((coupon.get_accrual_factor() - 0.08333333333333333).abs() < 1e-12);
        assert!(
            (coupon.get_amount().amount() - row.coupon).abs() < 1e-9,
            "coupon at {paid}"
        );
        let direct = accrued_interest_amount(&bond, query, &config).expect("direct accrual");
        let indexed = index.accrued_at(query).expect("indexed accrual");
        assert!(
            (direct.amount() - row.accrued).abs() < 1e-9,
            "accrual at {query}: {direct:?} vs {}",
            row.accrued
        );
        assert_eq!(direct.amount().to_bits(), indexed.amount().to_bits());
    }

    // The bullet has no draw or repayment on any query date.
    let queries: Vec<_> = ledger.iter().map(|row| row.query_date).collect();
    let balances = bond.outstanding_at_dates(&queries).expect("balances");
    assert_eq!(balances.len(), 480);
    for (query, balance) in queries.into_iter().zip(balances) {
        assert_eq!(balance, face, "outstanding at {query}");
    }
}
