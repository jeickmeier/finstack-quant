//! Pricing grids and default interest.
//!
//! Every loan is USD 10 million on 30/360 with unadjusted quarterly dates, so a
//! quarter of interest at 6% is 150,000 and each 100 bp is 25,000. A quarter's
//! coupon falls due on the first day of the next one, in the next period.

use finstack_quant_cashflows::builder::{AmortizationSpec, RateSpec};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{BusinessDayConvention, Date, DayCount, PeriodId, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;
use finstack_quant_covenants::{
    ConsequenceConflictPolicy, Covenant, CovenantConsequence, CovenantScope, CovenantSpec,
    CovenantType, CovenantValue, MaturityConflictRule, RateConflictRule, SweepConflictRule,
    ThresholdTest,
};
use finstack_quant_statements::Result;
use finstack_quant_statements::builder::ModelBuilder;
use finstack_quant_statements::capital_structure::{
    CapitalStructureCashflows, CapitalStructureCovenantsSpec, CovenantObservationBinding,
    CovenantStatementUnit, DefaultRateSpec, FacilitySelection, LoanPricingSource, MissingMetric,
    PaymentPriority, PricingGridSpec, PricingTier, WaterfallSpec,
};
use finstack_quant_statements::evaluator::{Evaluator, ObservationCutoff};
use finstack_quant_statements::types::{AmountOrScalar, FinancialStatementInstrument};
use finstack_quant_valuations::instruments::fixed_income::revolving_credit::{
    DrawRepaySpec, RevolvingCredit, RevolvingCreditFees,
};
use finstack_quant_valuations::instruments::fixed_income::term_loan::TermLoan;
use rust_decimal::Decimal;
use std::collections::BTreeMap;
use time::macros::date;

const ISSUE: Date = date!(2025 - 01 - 01);
const PERIODS: &str = "2025Q1..2026Q2";

fn usd(amount: i64) -> Money {
    Money::from((amount, Currency::USD))
}

/// Quarter `n` counted from 2025Q1 as 0.
fn quarter(n: usize) -> PeriodId {
    let year = 2025 + i32::try_from(n / 4).expect("year");
    PeriodId::quarter(year, u8::try_from(n % 4 + 1).expect("quarter")).expect("quarter")
}

fn loan() -> FinancialStatementInstrument {
    let mut loan = TermLoan::example().expect("term loan example");
    loan.id = "TL".into();
    loan.notional_limit = usd(10_000_000);
    loan.issue_date = ISSUE;
    loan.maturity = date!(2030 - 01 - 01);
    loan.rate = RateSpec::Fixed {
        rate: rust_decimal::Decimal::new(6, 2),
    };
    loan.frequency = Tenor::quarterly();
    loan.day_count = DayCount::Thirty360;
    loan.business_day_convention = BusinessDayConvention::Unadjusted;
    loan.calendar_id = None;
    loan.amortization = AmortizationSpec::None;
    loan.upfront_fee = None;
    FinancialStatementInstrument::TermLoan(loan)
}

/// 4 of 10 million drawn at 6%, with a 50 bp commitment fee.
fn revolver() -> FinancialStatementInstrument {
    let mut revolver = RevolvingCredit::example().expect("revolver example");
    revolver.id = "RCF".into();
    revolver.commitment = usd(10_000_000);
    revolver.drawn = usd(4_000_000);
    revolver.issue_date = ISSUE;
    revolver.maturity = date!(2030 - 01 - 01);
    revolver.rate = RateSpec::Fixed {
        rate: rust_decimal::Decimal::new(6, 2),
    };
    revolver.frequency = Tenor::quarterly();
    revolver.day_count = DayCount::Thirty360;
    revolver.business_day_convention = BusinessDayConvention::Unadjusted;
    revolver.calendar_id = None;
    revolver.draw_repay_spec = DrawRepaySpec::Deterministic(Vec::new());
    revolver.fees = RevolvingCreditFees::flat(50.0, 0.0, 0.0).expect("commitment fee");
    revolver.lc = None;
    FinancialStatementInstrument::RevolvingCredit(revolver)
}

/// 50 bp less at 3.0x or below, the stated margin up to 4.0x, 50 bp more above.
/// The commitment fee moves by a quarter of that.
fn grid(delivery_days: u32) -> PricingGridSpec {
    let tier = |max_threshold, margin_delta_bp: Decimal| PricingTier {
        max_threshold,
        margin_delta_bp,
        commitment_fee_delta_bp: margin_delta_bp / Decimal::from(4),
    };
    PricingGridSpec {
        facilities: FacilitySelection::AllEligible,
        metric: "leverage".to_string(),
        tiers: vec![
            tier(Some(3.0), Decimal::from(-50)),
            tier(Some(4.0), Decimal::from(0)),
            tier(None, Decimal::from(50)),
        ],
        delivery_days,
        missing_metric: MissingMetric::Error,
    }
}

fn default_rate(on_covenant_default: bool) -> DefaultRateSpec {
    DefaultRateSpec {
        facilities: FacilitySelection::AllEligible,
        margin_step_bp: Decimal::from(200),
        on_covenant_default,
    }
}

/// Coverage of at least 2.0x, with `consequence` from the quarter after a breach.
fn coverage_covenant(consequence: CovenantConsequence) -> CapitalStructureCovenantsSpec {
    CapitalStructureCovenantsSpec {
        specs: vec![CovenantSpec::with_metric(
            Covenant::new(
                CovenantType::Custom {
                    metric: "coverage".to_string(),
                    test: ThresholdTest::Minimum(CovenantValue::Scalar(2.0)),
                },
                "coverage",
                CovenantScope::Maintenance,
                Tenor::quarterly(),
                true,
                None,
            )
            .with_consequence(consequence),
            "coverage",
        )],
        bindings: BTreeMap::from([(
            "coverage".to_string(),
            CovenantObservationBinding {
                node: "coverage".to_string(),
                unit: CovenantStatementUnit::Ratio,
            },
        )]),
        waivers: Vec::new(),
        consequence_targets: FacilitySelection::AllEligible,
        conflict_policy: ConsequenceConflictPolicy {
            rate_increase: RateConflictRule::Cumulative,
            cash_sweep: SweepConflictRule::MaxFraction,
            cash_trap: SweepConflictRule::MaxFraction,
            accelerate_maturity: MaturityConflictRule::EarliestDate,
        },
        enforce_consequences: true,
    }
}

fn series(values: [f64; 6]) -> Vec<(PeriodId, AmountOrScalar)> {
    values
        .into_iter()
        .enumerate()
        .map(|(q, value)| (quarter(q), AmountOrScalar::scalar(value)))
        .collect()
}

/// A model of six quarters with `leverage` and `coverage` as given.
fn model(debts: &[(&str, FinancialStatementInstrument)], leverage: [f64; 6]) -> ModelBuilder {
    model_with_actuals(debts, leverage, None)
}

/// [`model`] with actual periods through `actuals`.
fn model_with_actuals(
    debts: &[(&str, FinancialStatementInstrument)],
    leverage: [f64; 6],
    actuals: Option<&str>,
) -> ModelBuilder {
    let mut builder = ModelBuilder::new("pricing");
    builder.periods(PERIODS, actuals).expect("quarters");
    builder.value("leverage", &series(leverage));
    builder.value("coverage", &series([1.5, 3.0, 3.0, 3.0, 3.0, 3.0]));
    for (id, debt) in debts {
        builder.add_debt(*id, debt.clone());
    }
    builder
}

fn evaluate(builder: ModelBuilder) -> Result<CapitalStructureCashflows> {
    let result = Evaluator::new().evaluate_with_market(
        &builder.build()?,
        &MarketContext::new(),
        ISSUE,
        ObservationCutoff::FullSnapshot,
    )?;
    Ok(result.cs_cashflows.expect("capital cashflows"))
}

fn assert_interest(cs: &CapitalStructureCashflows, id: &str, due: [f64; 6]) {
    for (q, due) in due.into_iter().enumerate() {
        let row = &cs.by_instrument[id][&quarter(q)];
        let actual = row
            .scheduled_cash_interest_due
            .unwrap_or(row.interest_expense_cash);
        assert!(
            (actual.amount() - due).abs() < 0.005,
            "{id} {}: {actual} against {due}",
            quarter(q)
        );
    }
}

/// Leverage of 4.5x, exactly 4.0x, exactly 3.0x and 4.5x again at the four closes
/// of 2025.
const LEVERAGE: [f64; 6] = [4.5, 4.0, 3.0, 4.5, 4.5, 4.5];

#[test]
fn a_grid_moves_the_margin_and_the_commitment_fee_from_the_next_interest_period() {
    let mut builder = model(&[("TL", loan()), ("RCF", revolver())], LEVERAGE);
    builder.pricing_grid(grid(0));
    let cs = evaluate(builder).expect("evaluation");

    // 6.00%, then 6.50%, 6.00%, 5.50%, 6.50%.
    assert_interest(
        &cs,
        "TL",
        [0.0, 150_000.0, 162_500.0, 150_000.0, 137_500.0, 162_500.0],
    );
    assert_interest(
        &cs,
        "RCF",
        [0.0, 60_000.0, 65_000.0, 60_000.0, 55_000.0, 65_000.0],
    );
    // 50 bp on 6 million undrawn is 7,500 a quarter; each 12.5 bp is 1,875.
    for (q, fee) in [(1, 7_500.0), (2, 9_375.0), (3, 7_500.0), (4, 5_625.0)] {
        let actual = cs.by_instrument["RCF"][&quarter(q)].fees.amount();
        assert!((actual - fee).abs() < 0.005, "{q}: {actual} against {fee}");
    }

    let first = &cs.pricing_changes[&quarter(0)];
    assert_eq!(first.len(), 2);
    for change in first {
        assert_eq!(change.source, LoanPricingSource::PricingGrid);
        assert_eq!(change.effective_date, date!(2025 - 04 - 01));
        assert_eq!(change.margin_delta_bp, Decimal::from(50));
    }
    // The last two closes stay in the tier of 2025Q4.
    assert!(!cs.pricing_changes.contains_key(&quarter(4)));
}

/// A certificate due 45 days after the close comes after the next interest period
/// has begun, so each tier starts one quarter later.
#[test]
fn the_delivery_delay_moves_a_new_tier_to_a_later_interest_period() {
    let mut builder = model(&[("TL", loan())], LEVERAGE);
    builder.pricing_grid(grid(45));
    let cs = evaluate(builder).expect("evaluation");
    assert_interest(
        &cs,
        "TL",
        [0.0, 150_000.0, 150_000.0, 162_500.0, 150_000.0, 137_500.0],
    );
}

/// The quarter closes on 31 March and its coupon period starts on 1 April: a
/// certificate due one day after the close is in time, one due two days after is not.
#[test]
fn delivery_days_count_from_the_last_day_of_the_period() {
    for (delivery_days, due) in [
        (
            1,
            [0.0, 150_000.0, 162_500.0, 150_000.0, 137_500.0, 162_500.0],
        ),
        (
            2,
            [0.0, 150_000.0, 150_000.0, 162_500.0, 150_000.0, 137_500.0],
        ),
    ] {
        let mut builder = model(&[("TL", loan())], LEVERAGE);
        builder.pricing_grid(grid(delivery_days));
        assert_interest(&evaluate(builder).expect("evaluation"), "TL", due);
    }
}

/// The first two quarters are actuals. The tier read at their last close prices
/// the first forecast quarter; the one read before it would price an actual one.
#[test]
fn a_grid_leaves_actual_periods_on_the_loans_own_terms() {
    let mut builder = model_with_actuals(&[("TL", loan())], [4.5; 6], Some("2025Q2"));
    builder.pricing_grid(grid(0));
    let cs = evaluate(builder).expect("evaluation");
    assert_interest(
        &cs,
        "TL",
        [0.0, 150_000.0, 150_000.0, 162_500.0, 162_500.0, 162_500.0],
    );
}

/// The metric may read the period's own closing debt: 10 million over 2 million is
/// 5.0x.
#[test]
fn a_grid_can_read_the_periods_own_debt() {
    let mut builder = model(&[("TL", loan())], LEVERAGE);
    let mut debt_grid = grid(0);
    debt_grid.metric = "cs.debt_balance.total / 2000000".to_string();
    builder.pricing_grid(debt_grid);
    let cs = evaluate(builder).expect("evaluation");
    assert_interest(
        &cs,
        "TL",
        [0.0, 150_000.0, 162_500.0, 162_500.0, 162_500.0, 162_500.0],
    );
}

#[test]
fn a_metric_without_a_value_fails_or_charges_the_highest_tier() {
    let build = |missing_metric| {
        let mut builder = model(&[("TL", loan())], LEVERAGE);
        builder.value("ebitda", &series([0.0; 6]));
        let mut unavailable = grid(0);
        unavailable.metric = "ratio(leverage, ebitda)".to_string();
        unavailable.missing_metric = missing_metric;
        builder.pricing_grid(unavailable);
        evaluate(builder)
    };
    let error = build(MissingMetric::Error)
        .expect_err("no value")
        .to_string();
    assert!(error.contains("ratio(leverage, ebitda)"), "{error}");
    assert!(error.contains("2025Q1"), "{error}");

    assert_interest(
        &build(MissingMetric::HighestTier).expect("evaluation"),
        "TL",
        [0.0, 150_000.0, 162_500.0, 162_500.0, 162_500.0, 162_500.0],
    );
}

fn waterfall(builder: &mut ModelBuilder, cash: [f64; 6]) {
    builder.value("cash", &series(cash));
    builder.waterfall(WaterfallSpec {
        available_cash_node: "cash".into(),
        priority_of_payments: vec![
            PaymentPriority::Fees,
            PaymentPriority::Interest,
            PaymentPriority::Amortization,
            PaymentPriority::Equity,
        ],
        ..WaterfallSpec::default()
    });
}

/// 50,000 of the first coupon is unpaid at the close of 2025Q2 and paid a quarter
/// later, so only the third quarter accrues at 8%.
#[test]
fn default_interest_starts_with_arrears_and_ends_when_they_are_paid() {
    let mut builder = model(&[("TL", loan())], LEVERAGE);
    waterfall(
        &mut builder,
        [0.0, 100_000.0, 200_000.0, 200_000.0, 150_000.0, 150_000.0],
    );
    builder.default_rate(default_rate(false));
    let cs = evaluate(builder).expect("evaluation");
    assert_interest(
        &cs,
        "TL",
        [0.0, 150_000.0, 150_000.0, 200_000.0, 150_000.0, 150_000.0],
    );
    let levels: Vec<_> = cs
        .pricing_changes
        .values()
        .flatten()
        .map(|change| (change.source, change.effective_date, change.margin_delta_bp))
        .collect();
    assert_eq!(
        levels,
        [
            (
                LoanPricingSource::DefaultInterest,
                date!(2025 - 07 - 01),
                Decimal::from(200)
            ),
            (
                LoanPricingSource::DefaultInterest,
                date!(2025 - 10 - 01),
                Decimal::from(0)
            ),
        ]
    );
}

/// A covenant adds 100 bp from the second quarter for good, the grid 50 bp for two
/// quarters, and default interest 200 bp while 50,000 is in arrears. The quarters
/// accrue at 6.0%, 7.5%, 9.5%, 9.0% and 7.0%.
#[test]
fn grid_covenant_and_default_steps_add_up_and_end_one_at_a_time() {
    let mut builder = model(&[("TL", loan())], [4.5, 4.5, 3.5, 3.5, 3.5, 3.5]);
    waterfall(
        &mut builder,
        [0.0, 100_000.0, 187_500.0, 287_500.0, 225_000.0, 175_000.0],
    );
    builder.pricing_grid(grid(0));
    builder.default_rate(default_rate(false));
    builder.covenants(coverage_covenant(CovenantConsequence::RateIncrease {
        bp_increase: Decimal::from(100),
    }));
    let cs = evaluate(builder).expect("evaluation");
    assert_interest(
        &cs,
        "TL",
        [0.0, 150_000.0, 187_500.0, 237_500.0, 225_000.0, 175_000.0],
    );
}

/// When the pricing grid steps down (-50 bp) and default interest steps up
/// (+200 bp) on the exact same coupon period start (`2025-07-01`), independent
/// source deltas net cleanly (+150 bp) into one margin step for `TermLoan`.
#[test]
fn same_date_opposite_sign_grid_and_default_steps_net_cleanly() {
    let mut builder = model(&[("TL", loan())], [4.5, 4.0, 4.0, 4.0, 4.0, 4.0]);
    waterfall(
        &mut builder,
        [0.0, 100_000.0, 500_000.0, 500_000.0, 500_000.0, 500_000.0],
    );
    builder.pricing_grid(grid(0));
    builder.default_rate(default_rate(false));
    let cs = evaluate(builder).expect("same-date grid step-down and default step-up must net");
    // 6.0% (Q1 accrual -> Q2 payment 150k), 6.5% (Q2 -> Q3 payment 162.5k),
    // then 8.0% (Q3 -> Q4 payment 200k: -50bp grid + 200bp default = 8.0%),
    // then arrears cleared in Q3 so default lifts in Q4 -> 6.0% (150k).
    assert_interest(
        &cs,
        "TL",
        [0.0, 150_000.0, 162_500.0, 200_000.0, 150_000.0, 150_000.0],
    );
}

/// Without a waterfall there are no arrears; the covenant default of 2025Q1 is
/// what starts default interest, when it is elected.
#[test]
fn a_covenant_default_charges_default_interest_only_when_elected() {
    for (elected, due) in [
        (
            true,
            [0.0, 150_000.0, 200_000.0, 200_000.0, 200_000.0, 200_000.0],
        ),
        (
            false,
            [0.0, 150_000.0, 150_000.0, 150_000.0, 150_000.0, 150_000.0],
        ),
    ] {
        let mut builder = model(&[("TL", loan())], LEVERAGE);
        builder.default_rate(default_rate(elected));
        builder.covenants(coverage_covenant(CovenantConsequence::Default));
        let cs = evaluate(builder).expect("evaluation");
        assert_interest(&cs, "TL", due);
    }
}

#[test]
fn invalid_pricing_terms_name_the_setting_and_the_facility() {
    let failure = |change: &dyn Fn(&mut ModelBuilder)| {
        let mut builder = model(&[("TL", loan())], LEVERAGE);
        change(&mut builder);
        evaluate(builder).expect_err("rejected").to_string()
    };
    let named = |id: &str| FacilitySelection::Named(vec![id.to_string()]);

    let mut unknown = grid(0);
    unknown.facilities = named("TL-B");
    let mut bounded = grid(0);
    bounded.tiers.pop();
    let mut unordered = grid(0);
    unordered.tiers.swap(0, 1);
    let mut unnamed = grid(0);
    unnamed.metric = "10 / ebitda".to_string();
    let mut second = grid(0);
    second.facilities = named("TL");
    for (grids, expected) in [
        (vec![unknown], "'TL-B'"),
        (vec![bounded], "last tier"),
        (vec![unordered], "ascending"),
        (vec![grid(0), second], "'TL'"),
        (vec![unnamed], "'ebitda'"),
    ] {
        let error = failure(&|builder| {
            for grid in &grids {
                builder.pricing_grid(grid.clone());
            }
        });
        assert!(
            error.contains("pricing_grids") || error.contains("PricingGridSpec"),
            "{error}"
        );
        assert!(error.contains(expected), "{expected}: {error}");
    }

    let mut free = default_rate(false);
    free.margin_step_bp = Decimal::ZERO;
    for (spec, expected) in [
        (free, "margin_step_bp"),
        (default_rate(true), "on_covenant_default"),
    ] {
        let error = failure(&|builder| {
            builder.default_rate(spec.clone());
        });
        assert!(error.contains(expected), "{expected}: {error}");
    }
}
