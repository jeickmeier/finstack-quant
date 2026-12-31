//! Targeted-overcollateralization amortization: the notes are paid down to
//! the amount that holds the pool's OC at the target, from interest first,
//! and the collections above the requirement are released to equity.

use finstack_quant_cashflows::builder::RateSpec;
use finstack_quant_cashflows::builder::{DefaultModelSpec, PrepaymentModelSpec, RecoveryModelSpec};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::money::Money;
use finstack_quant_valuations_core::results::structured_credit::TrancheSeniority;
use finstack_quant_valuations_structured_credit::structured_credit::{
    AssetPool, AssetType, DealType, PoolAsset, SimulationRun, StructuredCredit, TargetOcSpec,
    Tranche, TrancheStructure, WaterfallRules,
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
    let curve = DiscountCurve::flat("USD-OIS", close(), 0.05, DayCount::Act365F).expect("curve");
    MarketContext::new()
        .insert(curve)
        .expect("insert market curve")
}

/// Monthly auto ABS: ten 1M five-year level-pay 8% auto loans, class A of
/// `senior` at 4%, equity for the rest, no fees, no prepayments or defaults,
/// target OC 12% of current with a 1.5%-of-original floor.
fn auto_abs(senior: f64, equity: f64) -> StructuredCredit {
    let mut pool = AssetPool::new("P", DealType::Abs, Currency::USD);
    for i in 0..10 {
        let mut loan = PoolAsset::fixed_rate_bond(
            format!("L{i}"),
            usd(1_000_000.0),
            0.08,
            maturity(),
            DayCount::Thirty360,
        );
        loan.asset_type = AssetType::NewAutoLoan { ltv: None };
        pool.assets.push(loan);
    }
    let tranches = TrancheStructure::from_balances(vec![
        Tranche::from_balance(
            "A",
            TrancheSeniority::Senior,
            usd(senior),
            RateSpec::Fixed {
                rate: rust_decimal::Decimal::new(4, 2),
            },
            maturity(),
        )
        .expect("A"),
        Tranche::from_balance(
            "E",
            TrancheSeniority::Equity,
            usd(equity),
            RateSpec::Fixed {
                rate: rust_decimal::Decimal::new(0, 1),
            },
            maturity(),
        )
        .expect("E"),
    ])
    .expect("structure");
    let mut deal = StructuredCredit::new_standard(
        finstack_quant_valuations_structured_credit::structured_credit::DealType::Abs,
        finstack_quant_valuations_structured_credit::structured_credit::StandardDealParams {
            id: "ABS-TARGET-OC".into(),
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
    deal.credit_model.prepayment_spec =
        PrepaymentModelSpec::constant_cpr(0.0).expect("valid model");
    deal.credit_model.default_spec = DefaultModelSpec::constant_cdr(0.0).expect("valid model");
    deal.credit_model.recovery_spec = RecoveryModelSpec::constant(0.0, 0).expect("valid model");
    deal.waterfall_rules = Some(WaterfallRules {
        target_oc: Some(TargetOcSpec {
            fraction_of_current: 0.12,
            floor_fraction_of_original: 0.015,
        }),
        ..Default::default()
    });
    deal
}

fn simulate(deal: &StructuredCredit) -> SimulationRun {
    deal.run_simulation(&market(), close()).expect("simulation")
}

// Independently amortized in 42-digit Decimal. Ten USD 1m, 8% loans
// with 60 level monthly payments under 30/360 collect USD 202,763.942884.
// Note interest accrues ACT/360 for 31 days. Retain the USD 1 bound on
// allocations to cover component-level rounding.
fn assert_first_collections(run: &SimulationRun) {
    let first = &run.diagnostics.periods[0];
    assert_eq!(first.payment_date, d(2024, 2, 1));
    assert!((first.pool_balance.amount() - 9_863_902.723_783).abs() < 1.0);
    assert!((first.principal_collections.amount() - 136_097.276_217).abs() < 1.0);
    assert!((first.interest_collections.amount() - 66_666.666_667).abs() < 1.0);
}

/// At 12% opening enhancement, 88% of scheduled principal is needed to
/// preserve the target. Interest funds the requirement ahead of collections.
#[test]
fn notes_receive_the_regular_principal_distribution_amount_and_equity_the_release() {
    let run = simulate(&auto_abs(8_800_000.0, 1_200_000.0));
    assert_first_collections(&run);
    let a = &run.tranches["A"];
    let e = &run.tranches["E"];
    let first = d(2024, 2, 1);
    assert_eq!(a.interest_flows[0].0, first);
    assert_eq!(a.principal_flows[0].0, first);
    assert_eq!(e.interest_flows[0].0, first);
    assert!((a.interest_flows[0].1.amount() - 30_311.111_111).abs() < 1.0);
    assert!((a.principal_flows[0].1.amount() - 119_765.603_071).abs() < 1.0);
    assert!((e.interest_flows[0].1.amount() - 52_687.228_702).abs() < 1.0);
    assert!(e.principal_flows.iter().all(|(date, _)| *date > first));
}

/// At 10% opening enhancement all excess interest also pays down class A.
/// The monthly schedule restores the 12% target in the fourth period.
#[test]
fn a_requirement_above_the_collections_turbos_from_excess_interest() {
    let run = simulate(&auto_abs(9_000_000.0, 1_000_000.0));
    assert_first_collections(&run);
    let a = &run.tranches["A"];
    let e = &run.tranches["E"];
    let first = d(2024, 2, 1);
    assert_eq!(a.interest_flows[0].0, first);
    assert_eq!(a.principal_flows[0].0, first);
    assert!((a.interest_flows[0].1.amount() - 31_000.0).abs() < 1.0);
    assert!((a.principal_flows[0].1.amount() - 171_763.942_884).abs() < 1.0);
    assert!(e.principal_flows.iter().all(|(date, _)| *date > first));
    assert_eq!(e.interest_flows[0].0, d(2024, 5, 1));
    assert!((e.interest_flows[0].1.amount() - 9_657.052_041).abs() < 1.0);
    assert_eq!(e.interest_flows[9].0, d(2025, 2, 3));
    assert!((e.interest_flows[9].1.amount() - 47_882.660474).abs() < 1.0);
}
