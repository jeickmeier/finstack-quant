//! Collateral index floors: a floating row pays `max(index, floor) + spread`,
//! so a floor above the forward lifts the pool coupon and the tranche OAS.

use finstack_quant_cashflows::builder::RateSpec;
use finstack_quant_cashflows::builder::{DefaultModelSpec, PrepaymentModelSpec, RecoveryModelSpec};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::money::Money;
use finstack_quant_valuations_core::results::structured_credit::TrancheSeniority;
use finstack_quant_valuations_structured_credit::structured_credit::{
    AssetPool, DealType, OasConfig, PoolAsset, StructuredCredit, Tranche, TrancheStructure,
    tranche_oas,
};
use time::Month;

use super::instrument_pool_tests::market_with_curves;

fn d(y: i32, m: u8, day: u8) -> Date {
    Date::from_calendar_date(y, Month::try_from(m).expect("month"), day).expect("date")
}

fn usd(amount: f64) -> Money {
    Money::new(amount, Currency::USD).expect("money")
}

fn close() -> Date {
    d(2024, 1, 15)
}

/// 10M SOFR + 400 loan (SOFR forward flat at 4%), A 9M fixed 5%, E 1M.
fn deal(index_floor_bp: Option<f64>) -> StructuredCredit {
    let maturity = d(2029, 1, 15);
    let mut pool = AssetPool::new("P", DealType::Clo, Currency::USD);
    let mut loan = PoolAsset::floating_rate_loan(
        "L",
        usd(10_000_000.0),
        "USD-SOFR-3M",
        400.0,
        maturity,
        DayCount::Act360,
        2,
    );
    loan.index_floor_bp = index_floor_bp;
    pool.assets.push(loan);
    let tranches = TrancheStructure::new(vec![
        Tranche::new(
            "A",
            0.0,
            90.0,
            TrancheSeniority::Senior,
            usd(9_000_000.0),
            RateSpec::Fixed {
                rate: rust_decimal::Decimal::new(5, 2),
            },
            maturity,
        )
        .expect("A"),
        Tranche::new(
            "E",
            90.0,
            100.0,
            TrancheSeniority::Equity,
            usd(1_000_000.0),
            RateSpec::Fixed {
                rate: rust_decimal::Decimal::new(0, 1),
            },
            maturity,
        )
        .expect("E"),
    ])
    .expect("structure");
    let mut deal = StructuredCredit::new_standard(
        finstack_quant_valuations_structured_credit::structured_credit::DealType::Clo,
        finstack_quant_valuations_structured_credit::structured_credit::StandardDealParams {
            id: "CLO-FLOOR".into(),
            pool,
            tranches,
            closing_date: close(),
            maturity,
            discount_curve_id: "USD-OIS".into(),
            calendar_id: None,
        },
    )
    .expect("valid structured-credit dates")
    .with_calendar_id("nyse");
    deal.credit_model.prepayment_spec =
        PrepaymentModelSpec::constant_cpr(0.0).expect("valid model");
    deal.credit_model.default_spec = DefaultModelSpec::constant_cdr(0.0).expect("valid model");
    deal.credit_model.recovery_spec = RecoveryModelSpec::constant(0.4, 0).expect("valid model");
    deal
}

/// With SOFR at 4% a 6% floor lifts the loan coupon from 8% to 10%: the
/// first period's pool interest rises by 2% × 10M × the accrual, and the
/// equity's residual with it; a 1% floor below the index changes nothing.
#[test]
fn an_index_floor_above_the_forward_lifts_the_pool_coupon() {
    let market = market_with_curves(close());
    let unfloored = (deal(None)).run_simulation(&market, close()).expect("run");
    let floored = (deal(Some(600.0)))
        .run_simulation(&market, close())
        .expect("run");
    let slack = (deal(Some(100.0)))
        .run_simulation(&market, close())
        .expect("run");

    // The January reset uses the supplied 4% fixing. The 91-day
    // ACT/360 coupon funds USD 113,750 of senior interest.
    for (run, income, residual) in [
        (&unfloored, 202_222.222_222_222, 88_472.222_222_222),
        (&slack, 202_222.222_222_222, 88_472.222_222_222),
        (&floored, 252_777.777_777_778, 139_027.777_777_778),
    ] {
        let first = &run.diagnostics.periods[0];
        assert_eq!(first.payment_date, d(2024, 4, 15));
        assert!((first.interest_collections.amount() - income).abs() < 1e-6);
        assert!((run.tranches["E"].interest_flows[0].1.amount() - residual).abs() < 1e-6);
    }
    // All 1,827 accrual days are floored at 6% plus the 400 bp spread.
    assert!((floored.tranches["E"].total_interest.amount() - 2_791_250.0).abs() < 1e-6);
    // The other two schedules use a 4% initial fixing, then three-month
    // forwards from each fixing's spot date, two SOFR days after it.
    for run in [&unfloored, &slack] {
        assert!((run.tranches["E"].total_interest.amount() - 1_776_413.789_948_399).abs() < 1e-6);
    }
}

/// The floor changes the collateral's rate-path dependence, so the OAS at a
/// given price differs from the unfloored pool's.
#[test]
fn oas_differs_between_floored_and_unfloored_pools() {
    let market = market_with_curves(close());
    let unfloored = tranche_oas(
        &deal(None),
        "E",
        &market,
        close(),
        90.0,
        &OasConfig::default(),
    )
    .expect("oas");
    let floored = tranche_oas(
        &deal(Some(600.0)),
        "E",
        &market,
        close(),
        90.0,
        &OasConfig::default(),
    )
    .expect("oas");
    assert!(
        (floored.oas - unfloored.oas).abs() > 1e-4,
        "floored OAS {} vs unfloored {}",
        floored.oas,
        unfloored.oas
    );
}
