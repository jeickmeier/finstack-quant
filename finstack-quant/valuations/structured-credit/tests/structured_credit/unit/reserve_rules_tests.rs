//! Reserve account rules in the template waterfall: per-period target,
//! replenishment from excess interest, release of the excess above the
//! target, and the final-date principal cover. The 2026-09-17 audit found
//! the template had no reserve replenishment, target or release at all.

use finstack_quant_cashflows::builder::RateSpec;
use finstack_quant_cashflows::builder::{DefaultModelSpec, PrepaymentModelSpec, RecoveryModelSpec};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::money::Money;
use finstack_quant_valuations_core::results::structured_credit::TrancheSeniority;
use finstack_quant_valuations_structured_credit::structured_credit::{
    AssetPool, DealType, PoolAsset, ReserveAccountSpec, ReserveTarget, SimulationRun,
    StructuredCredit, Tranche, TrancheStructure, WaterfallRules,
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

/// Monthly ABS: ten 1M five-year 8% bullets (30/360), senior class `senior`
/// at 4%, equity for the rest, no fees, zero recovery paid immediately.
fn abs(
    (senior, equity): (f64, f64),
    cpr: f64,
    cdr: f64,
    initial_reserve: f64,
    spec: ReserveAccountSpec,
) -> StructuredCredit {
    let mut pool = AssetPool::new("P", DealType::Abs, Currency::USD);
    for i in 0..10 {
        pool.assets.push(PoolAsset::fixed_rate_bond(
            format!("L{i}"),
            usd(1_000_000.0),
            0.08,
            maturity(),
            DayCount::Thirty360,
        ));
    }
    pool.reserve_account = usd(initial_reserve);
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
            id: "ABS-RESERVE-RULES".into(),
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
        PrepaymentModelSpec::constant_cpr(cpr).expect("valid model");
    deal.credit_model.default_spec = DefaultModelSpec::constant_cdr(cdr).expect("valid model");
    deal.credit_model.recovery_spec = RecoveryModelSpec::constant(0.0, 0).expect("valid model");
    deal.waterfall_rules = Some(WaterfallRules {
        reserve: Some(spec),
        ..Default::default()
    });
    deal
}

fn simulate(deal: &StructuredCredit) -> SimulationRun {
    deal.run_simulation(&market(), close()).expect("simulation")
}

fn two_pct_of_current_with_one_pct_floor() -> ReserveTarget {
    ReserveTarget::Max(
        Box::new(ReserveTarget::FractionOfCurrent(0.02)),
        Box::new(ReserveTarget::FractionOfOriginal(0.01)),
    )
}

/// Excess interest (8% on 10M less the 4% senior coupon, about 36k a month)
/// replenishes the reserve ahead of the residual until the 2%-of-current
/// target (200k) is met; equity receives nothing until then.
#[test]
fn replenishment_fills_the_reserve_from_excess_interest_to_the_target() {
    let deal = abs(
        (9_000_000.0, 1_000_000.0),
        0.0,
        0.0,
        0.0,
        ReserveAccountSpec::new(two_pct_of_current_with_one_pct_floor()),
    );
    let run = simulate(&deal);
    let periods = &run.diagnostics.periods;
    // January and July each have 31 ACT/360 note accrual days against
    // USD 66,666.666667 of 30/360 collateral interest. The dollar tolerance
    // bounds allocation rounding on the ten loan rows.
    assert!((run.tranches["A"].interest_flows[0].1.amount() - 31_000.0).abs() < 1.0);
    assert!((periods[0].reserve_balance.amount() - 35_666.666_667).abs() < 1.0);
    assert!(
        (periods[5].reserve_balance.amount() - 200_000.0).abs() < 1.0,
        "the target is reached by period 6: {}",
        periods[5].reserve_balance.amount()
    );
    assert!(
        (periods[6].reserve_balance.amount() - 200_000.0).abs() < 1.0,
        "the account stays at the target: {}",
        periods[6].reserve_balance.amount()
    );
    // Equity's flow list starts only when it first receives cash: nothing
    // before the target is met (July), then the whole excess.
    let equity_flows = &run.tranches["E"].interest_flows;
    assert!(
        equity_flows.iter().all(|(date, _)| *date >= d(2024, 7, 1)),
        "equity is behind the replenishment: {equity_flows:?}"
    );
    let august_equity = equity_flows
        .iter()
        .find(|(date, _)| *date == d(2024, 8, 1))
        .map(|(_, amount)| amount.amount())
        .expect("August residual");
    assert!(
        (august_equity - 35_666.666_667).abs() < 1.0,
        "once the target is met the excess reaches equity: {august_equity}"
    );
}

/// A reserve funded above its target releases the excess into interest
/// proceeds (to the residual holder once coupons are covered), and as the
/// pool amortizes the 2%-of-current target falls to the 1%-of-original floor.
#[test]
fn excess_above_the_target_is_released_and_the_target_amortizes_to_its_floor() {
    let releasing = abs(
        (9_000_000.0, 1_000_000.0),
        0.30,
        0.0,
        500_000.0,
        ReserveAccountSpec::new(two_pct_of_current_with_one_pct_floor()),
    );
    let run = simulate(&releasing);
    let periods = &run.diagnostics.periods;
    assert!(
        (periods[0].reserve_balance.amount() - 200_000.0).abs() < 1.0,
        "the 300k above target is released in period 1: {}",
        periods[0].reserve_balance.amount()
    );
    let first_equity = run.tranches["E"].interest_flows[0].1.amount();
    assert!(
        (first_equity - 335_666.666_667).abs() < 1.0,
        "equity receives the release plus the period's excess: {first_equity}"
    );
    // A monthly 30% CPR survival schedule leaves USD 7,883,735.163105
    // after eight months. After 24 months it leaves USD 4,900,000,
    // so the next target uses the fixed USD 100,000 floor.
    assert!((periods[7].pool_balance.amount() - 7_883_735.163_105).abs() < 1.0);
    assert!((periods[8].reserve_balance.amount() - 157_674.703_262).abs() < 1.0);
    assert!((periods[23].pool_balance.amount() - 4_900_000.0).abs() < 1.0);
    assert!((periods[24].reserve_balance.amount() - 100_000.0).abs() < 1.0);

    let mut keeping = ReserveAccountSpec::new(two_pct_of_current_with_one_pct_floor());
    keeping.release_excess = false;
    let kept = simulate(&abs(
        (9_000_000.0, 1_000_000.0),
        0.30,
        0.0,
        500_000.0,
        keeping,
    ));
    assert!(
        (kept.diagnostics.periods[0].reserve_balance.amount() - 500_000.0).abs() < 1.0,
        "without release the balance stays put: {}",
        kept.diagnostics.periods[0].reserve_balance.amount()
    );
}

/// With defaults the pool returns less principal than the 9.8M senior is
/// owed; at legal final the reserve covers the shortfall by default, or goes
/// to the residual holder when the rules say so.
#[test]
fn final_date_principal_shortfall_is_covered_by_the_reserve() {
    let covering = abs(
        (9_800_000.0, 200_000.0),
        0.0,
        0.01,
        0.0,
        ReserveAccountSpec::new(ReserveTarget::Fixed(usd(200_000.0))),
    );
    let covered = simulate(&covering);
    let mut releasing = ReserveAccountSpec::new(ReserveTarget::Fixed(usd(200_000.0)));
    releasing.covers_principal_at_final = false;
    let released = simulate(&abs((9_800_000.0, 200_000.0), 0.0, 0.01, 0.0, releasing));

    // Five years of 1% CDR with zero recovery return USD 9,509,900.499.
    // The fixed reserve is released only on legal final.
    assert!((covered.tranches["A"].total_principal.amount() - 9_709_900.499).abs() < 1.0);
    assert!((released.tranches["A"].total_principal.amount() - 9_509_900.499).abs() < 1.0);
    assert_eq!(covered.tranches["E"].total_principal.amount(), 0.0);
    assert!((released.tranches["E"].total_principal.amount() - 200_000.0).abs() < 1.0);
}

#[test]
// schema-rejection-test
fn retired_reserve_target_pct_keys_are_rejected() {
    for retired in [
        serde_json::json!({"pct_of_current": 0.02}),
        serde_json::json!({"pct_of_original": 0.01}),
    ] {
        serde_json::from_value::<ReserveTarget>(retired.clone())
            .expect_err(&format!("{retired} uses a retired key"));
    }
    let target: ReserveTarget = serde_json::from_value(serde_json::json!({
        "max": [{"fraction_of_current": 0.02}, {"fraction_of_original": 0.01}]
    }))
    .expect("canonical reserve target keys parse");
    assert!(matches!(target, ReserveTarget::Max(..)));
}
