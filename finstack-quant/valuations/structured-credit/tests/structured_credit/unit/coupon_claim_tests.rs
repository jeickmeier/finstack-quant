//! Coupon claims: which coupons the template pays from principal proceeds
//! when interest falls short, and the CLO convention that mezzanine and
//! subordinated notes defer with accretion.

use finstack_quant_cashflows::builder::RateSpec;
use finstack_quant_cashflows::builder::{DefaultModelSpec, PrepaymentModelSpec, RecoveryModelSpec};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::money::Money;
use finstack_quant_valuations_core::results::structured_credit::TrancheSeniority;
use finstack_quant_valuations_structured_credit::structured_credit::{
    AssetPool, DealType, PoolAsset, StructuredCredit, Tranche, TrancheStructure,
};
use time::Month;

fn d(y: i32, m: u8, day: u8) -> Date {
    Date::from_calendar_date(y, Month::try_from(m).expect("month"), day).expect("date")
}

fn usd(amount: f64) -> Money {
    Money::new(amount, Currency::USD).expect("money")
}

fn close() -> Date {
    d(2024, 1, 1)
}

fn maturity() -> Date {
    d(2029, 1, 1)
}

fn market() -> MarketContext {
    MarketContext::new()
        .insert(DiscountCurve::flat("USD-OIS", close(), 0.04, DayCount::Act365F).expect("curve"))
        .expect("insert market curve")
}

fn capital_structure() -> TrancheStructure {
    TrancheStructure::new(vec![
        Tranche::new(
            "A",
            0.0,
            60.0,
            TrancheSeniority::Senior,
            usd(60_000_000.0),
            RateSpec::Fixed {
                rate: rust_decimal::Decimal::new(5, 2),
            },
            maturity(),
        )
        .expect("A"),
        Tranche::new(
            "B",
            60.0,
            80.0,
            TrancheSeniority::Mezzanine,
            usd(20_000_000.0),
            RateSpec::Fixed {
                rate: rust_decimal::Decimal::new(7, 2),
            },
            maturity(),
        )
        .expect("B"),
        Tranche::new(
            "E",
            80.0,
            100.0,
            TrancheSeniority::Equity,
            usd(20_000_000.0),
            RateSpec::Fixed {
                rate: rust_decimal::Decimal::new(0, 1),
            },
            maturity(),
        )
        .expect("E"),
    ])
    .expect("structure")
}

/// Monthly ABS whose 2% collateral coupon cannot cover the 5% senior coupon,
/// let alone Class B's 7%, while 30% CPR supplies ample principal proceeds.
/// Principal covers senior interest.
fn starved_abs(tranches: TrancheStructure) -> StructuredCredit {
    let mut pool = AssetPool::new("P", DealType::Abs, Currency::USD);
    pool.assets.push(PoolAsset::fixed_rate_bond(
        "L",
        usd(100_000_000.0),
        0.02,
        maturity(),
        DayCount::Act360,
    ));
    let mut deal = StructuredCredit::new_standard(
        finstack_quant_valuations_structured_credit::structured_credit::DealType::Abs,
        finstack_quant_valuations_structured_credit::structured_credit::StandardDealParams {
            id: "ABS-CLAIMS".into(),
            pool,
            tranches,
            closing_date: close(),
            maturity: maturity(),
            discount_curve_id: "USD-OIS".into(),
            calendar_id: None,
        },
    )
    .expect("valid structured-credit dates")
    .with_calendar_id("nyse");
    deal.fees = None;
    deal.principal_covers_senior_interest = Some(true);
    deal.credit_model.prepayment_spec =
        PrepaymentModelSpec::constant_cpr(0.30).expect("valid model");
    deal.credit_model.default_spec = DefaultModelSpec::constant_cdr(0.0).expect("valid model");
    deal.credit_model.recovery_spec = RecoveryModelSpec::constant(0.4, 0).expect("valid model");
    deal
}

/// By convention only the senior coupon is covered from principal; Class B
/// marked non-deferrable is covered too, in full, from the same proceeds.
#[test]
fn a_non_deferrable_class_b_coupon_is_covered_from_principal() {
    let deferring = (starved_abs(capital_structure()))
        .run_simulation(&market(), close())
        .map(|run| run.tranches)
        .expect("simulation");
    let mut covered_structure = capital_structure();
    covered_structure.tranches[1].non_deferrable = Some(true);
    let covered = (starved_abs(covered_structure))
        .run_simulation(&market(), close())
        .map(|run| run.tranches)
        .expect("simulation");

    // USD coupons calculated offline at 5% on 60m and 7% on 20m.
    // ACT/360 over the 31-day first accrual, within one cent.
    let first_date = d(2024, 2, 1);
    for flows in [&deferring["A"].interest_flows, &covered["A"].interest_flows] {
        assert_eq!(flows[0].0, first_date);
        assert!((flows[0].1.amount() - 258_333.333_333).abs() < 0.01);
    }
    let deferred = &deferring["B"].deferred_flows[0];
    assert_eq!(deferred.0, first_date);
    assert!((deferred.1.amount() - 120_555.555_556).abs() < 0.01);
    assert!(
        deferring["B"]
            .interest_flows
            .iter()
            .all(|(date, _)| *date > first_date),
        "no Class B coupon cash in the first period"
    );
    let paid = &covered["B"].interest_flows[0];
    assert_eq!(paid.0, first_date);
    assert!((paid.1.amount() - 120_555.555_556).abs() < 0.01);
    // The first 30% CPR payment funds both classes when B cannot defer.
    assert!((covered["A"].principal_flows[0].1.amount() - 2_721_886.371_011).abs() < 0.01);
    assert!((deferring["A"].principal_flows[0].1.amount() - 2_842_441.926_567).abs() < 0.01);
}

/// `new_standard(DealType::Clo, ...)` keeps the seniority claim convention: the senior coupon is
/// non-deferrable, the mezzanine defers as a tracked claim (`pik_enabled`
/// stays off — accreting deferred interest into the balance would report
/// write-downs above the original face).
#[test]
fn new_clo_mezzanine_defers_while_the_senior_claim_is_non_deferrable() {
    let mut pool = AssetPool::new("P", DealType::Clo, Currency::USD);
    pool.assets.push(PoolAsset::fixed_rate_bond(
        "L",
        usd(100_000_000.0),
        0.08,
        maturity(),
        DayCount::Act360,
    ));
    let clo = StructuredCredit::new_standard(
        finstack_quant_valuations_structured_credit::structured_credit::DealType::Clo,
        finstack_quant_valuations_structured_credit::structured_credit::StandardDealParams {
            id: "CLO-CLAIMS".into(),
            pool,
            tranches: capital_structure(),
            closing_date: close(),
            maturity: maturity(),
            discount_curve_id: "USD-OIS".into(),
            calendar_id: None,
        },
    )
    .expect("valid structured-credit dates");
    let pik: Vec<(&str, bool)> = clo
        .tranches
        .tranches
        .iter()
        .map(|t| (t.id.as_str(), t.pik_enabled))
        .collect();
    assert_eq!(pik, vec![("A", false), ("B", false), ("E", false)]);
    assert!(clo.tranches.tranches[0].is_non_deferrable());
    assert!(!clo.tranches.tranches[1].is_non_deferrable());
}
