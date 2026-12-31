//! Shifting interest with the prospectus reading of the schedule: each step
//! is the share of the subordinates' pro-rata unscheduled principal that
//! shifts to the senior, and a failing performance trigger reverts to the
//! full lockout. The 2026-09-17 audit found the schedule read as the
//! senior's share outright and no gating at all.

use finstack_quant_cashflows::builder::RateSpec;
use finstack_quant_cashflows::builder::{DefaultModelSpec, PrepaymentModelSpec, RecoveryModelSpec};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::money::Money;
use finstack_quant_valuations_core::results::structured_credit::TrancheSeniority;
use finstack_quant_valuations_structured_credit::structured_credit::{
    AssetPool, DealType, PoolAsset, ShiftMode, ShiftingInterestSpec, ShiftingInterestStep,
    SimulationRun, StepDownTrigger, StructuredCredit, Tranche, TrancheStructure, WaterfallRules,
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

fn market() -> MarketContext {
    let curve = DiscountCurve::flat("USD-OIS", close(), 0.05, DayCount::Act365F).expect("curve");
    MarketContext::new()
        .insert(curve)
        .expect("insert market curve")
}

/// 100M bullet pool at 6%, CPR 20%, no defaults; A 90M / M 10M; full
/// lockout for 36 months then the given step, read per `mode`.
fn rmbs(step: f64, mode: ShiftMode, triggers: Vec<StepDownTrigger>) -> StructuredCredit {
    let maturity = d(2034, 1, 1);
    let mut pool = AssetPool::new("P", DealType::Rmbs, Currency::USD);
    pool.assets.push(PoolAsset::fixed_rate_bond(
        "L",
        usd(100_000_000.0),
        0.06,
        maturity,
        DayCount::Thirty360,
    ));
    let tr = |id: &str, a: f64, b: f64, sen: TrancheSeniority, bal: f64, cpn: f64| {
        Tranche::new(
            id,
            a,
            b,
            sen,
            usd(bal),
            RateSpec::Fixed {
                rate: finstack_quant_core::decimal::f64_to_decimal(cpn)
                    .expect("exact fixture rate"),
            },
            maturity,
        )
        .expect("tranche")
    };
    let tranches = TrancheStructure::new(vec![
        tr("A", 0.0, 90.0, TrancheSeniority::Senior, 90_000_000.0, 0.05),
        tr(
            "M",
            90.0,
            100.0,
            TrancheSeniority::Mezzanine,
            10_000_000.0,
            0.07,
        ),
    ])
    .expect("structure");
    let mut deal = StructuredCredit::new_standard(
        finstack_quant_valuations_structured_credit::structured_credit::DealType::Rmbs,
        finstack_quant_valuations_structured_credit::structured_credit::StandardDealParams {
            id: "RMBS-SHIFT".into(),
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
        PrepaymentModelSpec::constant_cpr(0.20).expect("valid model");
    deal.credit_model.default_spec = DefaultModelSpec::constant_cdr(0.0).expect("valid model");
    deal.credit_model.recovery_spec = RecoveryModelSpec::constant(0.4, 0).expect("valid model");
    deal.waterfall_rules = Some(WaterfallRules {
        shifting_interest: Some(ShiftingInterestSpec {
            mode,
            triggers,
            ..ShiftingInterestSpec::new(
                "A",
                vec![
                    ShiftingInterestStep {
                        months_from_closing: 0,
                        senior_decimal: 1.0,
                    },
                    ShiftingInterestStep {
                        months_from_closing: 36,
                        senior_decimal: step,
                    },
                ],
            )
        }),
        ..Default::default()
    });
    deal
}

fn simulate(deal: &StructuredCredit) -> SimulationRun {
    deal.run_simulation(&market(), close()).expect("simulation")
}

/// Month 37 starts with USD 51.2m outstanding after three years at 20% CPR.
/// The first shift on Jan 4, 2027 leaves M with USD 9,944,729.59 in the
/// subordinate shift case. The February amounts below were calculated
/// offline using monthly survival and the two contractual allocation modes.
/// Each cash comparison allows one dollar for accumulated rounding.
fn month_37(run: &SimulationRun, id: &str) -> f64 {
    let period = &run.diagnostics.periods[36];
    assert_eq!(period.payment_date, d(2027, 2, 1));
    assert!((period.principal_collections.amount() - 943_281.670_464).abs() < 1.0);
    run.tranches[id]
        .principal_flows
        .iter()
        .find(|(date, _)| *date == period.payment_date)
        .expect("month 37 principal")
        .1
        .amount()
}

#[test]
fn shift_of_subordinate_reads_the_step_as_the_shifted_share() {
    let run = simulate(&rmbs(0.70, ShiftMode::ShiftOfSubordinate, Vec::new()));
    // A gets its share and 70% of M's share. M retains the other 30%.
    assert!((month_37(&run, "A") - 888_316.741_912).abs() < 1.0);
    assert!((month_37(&run, "M") - 54_964.928_552).abs() < 1.0);

    let run = simulate(&rmbs(0.70, ShiftMode::SeniorShare, Vec::new()));
    assert!((month_37(&run, "A") - 660_297.169_325).abs() < 1.0);
    assert!((month_37(&run, "M") - 282_984.501_139).abs() < 1.0);
}

/// While a performance trigger fails the shift reverts to the full lockout;
/// a passing trigger leaves the schedule in force.
#[test]
fn a_failing_trigger_reverts_to_the_full_lockout() {
    // Senior credit enhancement is (pool − A) / pool ≈ 20%: a 99% floor fails
    // every period, a 1% floor passes.
    let locked = simulate(&rmbs(
        0.70,
        ShiftMode::ShiftOfSubordinate,
        vec![StepDownTrigger::MinCreditEnhancement(0.99)],
    ));
    assert!((month_37(&locked, "A") - 943_281.670_464).abs() < 1.0);
    assert!(
        locked.tranches["M"]
            .principal_flows
            .iter()
            .all(|(date, _)| *date >= d(2033, 12, 1)),
        "M receives nothing before maturity"
    );

    let passing = simulate(&rmbs(
        0.70,
        ShiftMode::ShiftOfSubordinate,
        vec![StepDownTrigger::MinCreditEnhancement(0.01)],
    ));
    assert!((month_37(&passing, "A") - 888_316.741_912).abs() < 1.0);
    assert!((month_37(&passing, "M") - 54_964.928_552).abs() < 1.0);
}
