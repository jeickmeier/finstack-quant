//! Positional coverage tests at the deal level: an OC/IC test on class X sits
//! after X's interest tier and can only trap the coupons ranked below it.
//! The 2026-09-15 audit found a D-only OC test deferring the B and C coupons
//! because every failing test diverted the whole subordinated interest tier.

use finstack_quant_cashflows::builder::RateSpec;
use finstack_quant_cashflows::builder::{DefaultModelSpec, PrepaymentModelSpec, RecoveryModelSpec};
use finstack_quant_core::FxHashMap;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::money::Money;
use finstack_quant_valuations_core::results::structured_credit::TrancheSeniority;
use finstack_quant_valuations_structured_credit::structured_credit::{
    AssetPool, CoverageTestAction, CoverageTestSpec, DealType, PoolAsset, SimulationRun,
    StructuredCredit, Tranche, TrancheCashflows, TrancheStructure,
};
use time::Month;

fn d(y: i32, m: u8, day: u8) -> Date {
    Date::from_calendar_date(y, Month::try_from(m).expect("month"), day).expect("date")
}

fn usd(amount: f64) -> Money {
    Money::new(amount, Currency::USD).expect("money")
}

fn market(as_of: Date) -> MarketContext {
    let curve = DiscountCurve::flat("USD-OIS", as_of, 0.05, DayCount::Act365F).expect("curve");
    MarketContext::new()
        .insert(curve)
        .expect("insert market curve")
}

/// Recoveries arrive 18 months after default, so before this date the only
/// principal a note can receive is a coverage-cure diversion.
fn first_recovery_date() -> Date {
    d(2025, 7, 1)
}

/// Five-class CLO from the audit: ten 10M bullet loans at 8%, A 60 / B 15 /
/// C 10 / D 5 / E 10 (equity), CDR 5%, recovery 40% with an 18-month lag, no
/// prepayments and no reinvestment.
fn clo(tests: Vec<CoverageTestSpec>) -> (StructuredCredit, Date) {
    let close = d(2024, 1, 1);
    let maturity = d(2032, 1, 1);
    let mut pool = AssetPool::new("P", DealType::Clo, Currency::USD);
    for i in 0..10 {
        pool.assets.push(PoolAsset::fixed_rate_bond(
            format!("L{i}"),
            usd(10_000_000.0),
            0.08,
            maturity,
            DayCount::Act360,
        ));
    }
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
        tr("A", 0.0, 60.0, TrancheSeniority::Senior, 60_000_000.0, 0.05),
        tr(
            "B",
            60.0,
            75.0,
            TrancheSeniority::Mezzanine,
            15_000_000.0,
            0.07,
        ),
        tr(
            "C",
            75.0,
            85.0,
            TrancheSeniority::Mezzanine,
            10_000_000.0,
            0.09,
        ),
        tr(
            "D",
            85.0,
            90.0,
            TrancheSeniority::Subordinated,
            5_000_000.0,
            0.12,
        ),
        tr(
            "E",
            90.0,
            100.0,
            TrancheSeniority::Equity,
            10_000_000.0,
            0.0,
        ),
    ])
    .expect("structure");
    let mut deal = StructuredCredit {
        coverage_triggers: tests,
        ..StructuredCredit::new_standard(
            finstack_quant_valuations_structured_credit::structured_credit::DealType::Clo,
            finstack_quant_valuations_structured_credit::structured_credit::StandardDealParams {
                id: "CLO-COVERAGE-POSITION".into(),
                pool,
                tranches,
                closing_date: close,
                maturity,
                discount_curve_id: "USD-OIS".into(),
                calendar_id: None,
            },
        )
        .expect("valid structured-credit dates")
        .with_calendar_id("nyse")
    };
    deal.credit_model.prepayment_spec =
        PrepaymentModelSpec::constant_cpr(0.0).expect("valid model");
    deal.credit_model.default_spec = DefaultModelSpec::constant_cdr(0.05).expect("valid model");
    deal.credit_model.recovery_spec = RecoveryModelSpec::constant(0.4, 18).expect("valid model");
    (deal, close)
}

fn simulate(tests: Vec<CoverageTestSpec>) -> FxHashMap<String, TrancheCashflows> {
    let (deal, as_of) = clo(tests);
    let market = market(as_of);
    deal.run_simulation(&market, as_of)
        .map(|run| run.tranches)
        .expect("simulation")
}

fn first_deferral(results: &FxHashMap<String, TrancheCashflows>, id: &str) -> Option<Date> {
    results[id].deferred_flows.first().map(|(date, _)| *date)
}

fn first_principal(results: &FxHashMap<String, TrancheCashflows>, id: &str) -> Option<Date> {
    results[id]
        .principal_flows
        .iter()
        .find(|(_, amount)| amount.amount() > 0.0)
        .map(|(date, _)| *date)
}

fn cash_on(flows: &[(Date, Money)], date: Date) -> f64 {
    let mut rows = flows.iter().filter(|(when, _)| *when == date);
    let cash = rows
        .next()
        .expect("expected a payment on the contractual date");
    assert!(rows.next().is_none(), "duplicate payment on {date}");
    cash.1.amount()
}

fn simulate_run(tests: Vec<CoverageTestSpec>) -> SimulationRun {
    let (deal, as_of) = clo(tests);
    let market = market(as_of);
    deal.run_simulation(&market, as_of).expect("simulation")
}

// Independently rolled 42-digit Decimal quarter-end balances. Defaults
// arrive uniformly at 5% annual CDR. Include the unsettled 40% recovery
// claims in the OC numerator. Compare the reported ratio before the cure.
fn assert_breach(run: &SimulationRun, id: &str, ratio: f64) {
    let period = &run.diagnostics.periods[1];
    assert_eq!(period.payment_date, d(2024, 7, 1));
    assert!((period.pool_balance.amount() - 97_467_943.448_090).abs() < 0.01);
    let test = period
        .coverage_tests
        .iter()
        .find(|t| t.test_id == id)
        .expect("OC diagnostic");
    assert!(!test.passing);
    assert!((test.ratio.expect("OC ratio") - ratio).abs() < 1e-12);
}

fn first_failure(run: &SimulationRun, test_id: &str) -> Date {
    run.diagnostics
        .periods
        .iter()
        .find(|period| {
            period
                .coverage_tests
                .iter()
                .any(|test| test.test_id == test_id && !test.passing)
        })
        .map(|period| period.payment_date)
        .expect("the test fails at some point")
}

#[test]
fn d_only_oc_test_traps_only_the_cash_below_the_d_coupon() {
    let run = simulate_run(vec![CoverageTestSpec::oc("D", 1.10)]);
    let results = &run.tranches;
    let control = simulate(vec![]);

    // 100M / 90M = 1.11 at close; the 1.10 test fails once defaults erode the
    // collateral. Its position is after D's own coupon, so the cure can only
    // trap the residual, and A receives it as principal long before the first
    // recoveries arrive. Only the cure is diverted; the rest of the residual
    // still reaches equity.
    let breach = first_principal(results, "A").expect("the failing D test pays down A");
    assert_eq!(breach, first_failure(&run, "OC_D"));
    assert!(
        breach < first_recovery_date(),
        "the D test must breach before recoveries start, got {breach}"
    );
    for note in ["A", "B", "C", "D"] {
        assert!(
            results[note].deferred_flows.is_empty(),
            "{note} ranks above the D test and must never be deferred, got {:?}",
            results[note].deferred_flows.first()
        );
    }
    assert_breach(&run, "OC_D", 1.094_230_734_098_375);
    // 1.10 OC on USD 90m outstanding. The 91-day ACT/360 period has
    // USD 580,820.62 available for the cure after coupons. The USD 1
    // tolerance covers allocation rounding over all ten loans.
    assert!((cash_on(&results["A"].principal_flows, breach) - 472_030.846_497).abs() < 1.0);
    assert!((cash_on(&control["E"].interest_flows, breach) - 580_820.623_598).abs() < 1.0);
    assert!((cash_on(&results["E"].interest_flows, breach) - 108_789.777_101).abs() < 1.0);
    for junior in ["B", "C", "D"] {
        assert!(
            results[junior]
                .principal_flows
                .iter()
                .all(|(date, _)| *date > breach)
        );
    }
}

#[test]
fn senior_oc_breach_traps_junior_coupons_only_up_to_the_cure() {
    let run = simulate_run(vec![CoverageTestSpec::oc("A", 1.65)]);
    let results = &run.tranches;
    let control = simulate(vec![]);

    // 100M / 60M = 1.667 at close; the 1.65 test fails within two quarters.
    // The test sits after A's coupon, so everything junior is at risk, but
    // only `min(interest below the test, cure)` is diverted: the residual is
    // trapped first, then the most junior coupons.
    let breach = first_failure(&run, "OC_A");
    assert!(
        breach < first_recovery_date(),
        "the A test must breach before recoveries start, got {breach}"
    );
    assert!(
        results["A"].deferred_flows.is_empty(),
        "A ranks above its own test and is never deferred"
    );
    assert_breach(&run, "OC_A", 1.641_346_101_147_563);
    assert!((cash_on(&results["A"].principal_flows, breach) - 314_687.230_998).abs() < 1.0);
    assert!((cash_on(&results["E"].interest_flows, breach) - 266_133.392_600).abs() < 1.0);
    // As defaults accumulate the cure outgrows the residual and traps the
    // coupons below the test, most junior first.
    let d_first = first_deferral(results, "D").expect("a deeper breach later traps D's coupon");
    assert!(
        first_deferral(results, "C").is_none_or(|c_first| c_first >= d_first),
        "C is trapped no earlier than D"
    );
    assert!(
        first_deferral(results, "B").is_none_or(|b_first| b_first >= d_first),
        "B is trapped no earlier than D"
    );
    // In 2027 Q3 the independent schedule gives USD 925,869.337835
    // in recoveries and USD 387,185.382365 in cure principal. D has
    // insufficient proceeds to collect its full 92-day ACT/360 coupon.
    assert_eq!(d_first, d(2027, 10, 1));
    assert!((cash_on(&results["D"].deferred_flows, d_first) - 12_723.440_199).abs() < 1.0);
    assert!((cash_on(&control["A"].principal_flows, d_first) - 925_869.337_835).abs() < 1.0);
    assert!((cash_on(&results["A"].principal_flows, d_first) - 1_313_054.720_200).abs() < 1.0);
}

#[test]
fn reinvest_action_retains_the_diverted_interest_as_principal_proceeds() {
    let pay_down = simulate(vec![CoverageTestSpec::oc("D", 1.10)]);
    let reinvest = simulate(vec![CoverageTestSpec {
        action: CoverageTestAction::Reinvest,
        ..CoverageTestSpec::oc("D", 1.10)
    }]);

    let breach = first_principal(&pay_down, "A").expect("PayDownSenior redeems A on the breach");
    assert_eq!(breach, d(2024, 7, 1));
    // Record 12 item 4: PayDownSenior cures via x = (L*D - N)/L = 472,030.85
    // (equity residual 108,789.78), whereas Reinvest adds cash to the
    // collateral numerator and requires x = L*D - N = 519,233.93 (equity
    // residual 61,586.69).
    assert!((cash_on(&pay_down["E"].interest_flows, breach) - 108_789.777_101).abs() < 1.0);
    assert!((cash_on(&reinvest["E"].interest_flows, breach) - 61_586.692_451).abs() < 1.0);
    assert!(
        reinvest["A"]
            .principal_flows
            .iter()
            .all(|(date, _)| *date > breach)
    );
    // Outside a reinvestment period the retained cash reaches A through the
    // principal tier on the following payment date.
    let next = first_principal(&reinvest, "A").expect("retained cash is repaid to A");
    assert_eq!(next, d(2024, 10, 1));
    assert!((cash_on(&pay_down["A"].principal_flows, breach) - 472_030.846_497).abs() < 1.0);
    assert!((cash_on(&reinvest["A"].principal_flows, next) - 519_233.931_146).abs() < 1.0);
}
