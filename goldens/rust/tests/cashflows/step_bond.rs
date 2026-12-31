//! A 40-year monthly step-up bond against QuantLib payment dates and ex-coupon accruals.

use finstack_quant_cashflows::accrual::{AccrualIndex, accrued_interest};
use finstack_quant_cashflows::builder::{
    CashFlowSchedule, CouponType, ScheduleParams, StepUpCouponSpec,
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
    accrual_end: Date,
    first_ex_date: Date,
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
        .principal(
            face,
            date!(2025 - 01 - 31),
            date!(2025 - 01 - 31),
            date!(2065 - 01 - 31),
        )
        .expect("valid principal")
        .principal_exchange(finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal)
        .expect("valid principal exchange")
        .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None)
        .expect("valid amortization")
        .step_up_cf(StepUpCouponSpec {
            coupon_type: CouponType::Cash,
            initial_rate: Decimal::new(45, 3),
            step_schedule: vec![
                (date!(2035 - 01 - 31), Decimal::new(50, 3)),
                (date!(2045 - 01 - 31), Decimal::new(55, 3)),
                (date!(2055 - 01 - 31), Decimal::new(60, 3)),
            ],
            schedule: ScheduleParams::new(finstack_quant_cashflows::builder::ScheduleParamsInput {
                frequency: Tenor::monthly(),
                day_count: DayCount::ActActIsma,
                business_day_convention: BusinessDayConvention::ModifiedFollowing,
                calendar_id: Some("usny".into()),
                stub: StubKind::None,
                grid: finstack_quant_core::dates::GridMode::EndOfMonth,
                payment_lag_days: 0,
                adjust_accrual_dates: false,
            })
            .expect("valid schedule conventions"),
        })
        .expect("valid step up cf");
    let bond = builder.build(None, None).expect("step-up bond");
    let coupons: Vec<_> = bond.coupons().collect();
    assert_eq!(coupons.len(), 480);
    assert_eq!(ledger.len(), 480);

    // A modified-following coupon can settle before accrual end. Such
    // coupons remain valid payments but prevent a full-schedule quotation.
    let ex_dates: Vec<_> = ledger.iter().map(|row| Some(row.first_ex_date)).collect();
    assert!(AccrualIndex::build(&bond, Currency::USD, &ex_dates).is_err());
    assert!(accrued_interest(&bond, date!(2025 - 02 - 26), Currency::USD, &ex_dates).is_err());
    let parents = &bond.get_meta().coupon_calculations;
    assert_eq!(parents.len(), 480);
    for ((coupon, parent), row) in coupons.iter().zip(parents).zip(&ledger) {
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
        assert_eq!(parent.accrual.get_end(), row.accrual_end);
        // Each independent coupon is quoted with its actual production parent.
        let mut meta = finstack_quant_cashflows::builder::CashFlowMeta::new(
            finstack_quant_cashflows::builder::CashflowRepresentation::Contractual,
        );
        meta.coupon_calculations.push(parent.clone());
        let original = CashFlowSchedule::from_flows(vec![(*coupon).clone()], None, meta)
            .expect("original coupon");
        let ex = [Some(row.first_ex_date)];
        let direct = accrued_interest(&original, query, Currency::USD, &ex);
        let index = AccrualIndex::build(&original, Currency::USD, &ex);
        if row.payment_date < row.accrual_end {
            let err = index.expect_err("early payment unsupported");
            assert!(err.to_string().contains("ending by payment"));
            assert_eq!(
                direct.expect_err("early payment unsupported").to_string(),
                err.to_string()
            );
            continue;
        }
        let direct = direct.expect("direct");
        let indexed = index
            .expect("eligible coupon")
            .get_accrued(query)
            .expect("indexed");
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
