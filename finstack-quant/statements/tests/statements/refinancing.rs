//! Refinancing: new debt issued to retire old debt.
//!
//! The old debt is USD 9.8 million at 6% on 30/360, so a quarter of interest is
//! 147,000. The new loan pays a 2% upfront fee, so it raises 98 cents per dollar
//! and an issue of 10 million nets exactly 9.8 million.

use finstack_quant_cashflows::builder::{AmortizationSpec, RateSpec};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{
    BusinessDayConvention, Date, DayCount, PeriodId, StubKind, Tenor,
};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::{CurveId, Rate};
use finstack_quant_statements::Result;
use finstack_quant_statements::builder::ModelBuilder;
use finstack_quant_statements::capital_structure::{
    CapitalStructureCashflows, FacilitySelection, MissingMetric, PaymentPriority, PricingGridSpec,
    PricingTier, RefinancingGate, RefinancingLimit, RefinancingOutcome, RefinancingSpec,
    RefinancingStatus, WaterfallSpec,
};
use finstack_quant_statements::evaluator::{Evaluator, MonteCarloConfig, ObservationCutoff};
use finstack_quant_statements::types::{
    AmountOrScalar, FinancialStatementInstrument, ForecastSpec,
};
use finstack_quant_valuations::instruments::fixed_income::bond::{Bond, CallPut, CallPutSchedule};
use finstack_quant_valuations::instruments::fixed_income::loan_terms::{DrawEvent, UpfrontFee};
use finstack_quant_valuations::instruments::fixed_income::term_loan::{
    CommitmentFeeBase, DdtlSpec, LoanCall, LoanCallSchedule, LoanCallType, OidPolicy, TermLoan,
};
use finstack_quant_valuations::metrics::returns::YieldBasis;
use time::macros::date;

const ISSUE: Date = date!(2025 - 01 - 01);
/// Maturity of the old loan, on the first day of the fifth quarter.
const MATURITY: Date = date!(2026 - 01 - 01);
const PERIODS: &str = "2025Q1..2026Q3";
const QUARTERS: usize = 7;

fn usd(amount: i64) -> Money {
    Money::from((amount, Currency::USD))
}

/// Quarter `n` counted from 2025Q1 as 0.
fn quarter(n: usize) -> PeriodId {
    let year = 2025 + i32::try_from(n / 4).expect("year");
    PeriodId::quarter(year, u8::try_from(n % 4 + 1).expect("quarter")).expect("quarter")
}

fn term_loan(id: &str, amount: i64, rate: f64, issue: Date, maturity: Date) -> TermLoan {
    let mut loan = TermLoan::example().expect("term loan example");
    loan.id = id.into();
    loan.notional_limit = usd(amount);
    loan.issue_date = issue;
    loan.maturity = maturity;
    loan.rate = RateSpec::Fixed {
        rate: finstack_quant_core::decimal::f64_to_decimal(rate).expect("exact fixture rate"),
    };
    loan.frequency = Tenor::quarterly();
    loan.day_count = DayCount::Thirty360;
    loan.business_day_convention = BusinessDayConvention::Unadjusted;
    loan.calendar_id = None;
    loan.stub = StubKind::ShortBack;
    loan.amortization = AmortizationSpec::None;
    loan.upfront_fee = None;
    loan
}

fn old_loan() -> TermLoan {
    term_loan("OLD", 9_800_000, 0.06, ISSUE, MATURITY)
}

fn callable(price_pct_of_par: f64, call_type: LoanCallType) -> TermLoan {
    let mut loan = old_loan();
    loan.call_schedule = Some(LoanCallSchedule {
        calls: vec![LoanCall {
            date: date!(2025 - 07 - 01),
            price_pct_of_par,
            call_type,
        }],
    });
    loan
}

/// 8% loan with a 2% fee, of at most `maximum`.
fn new_loan(maximum: i64, issue: Date) -> TermLoan {
    let mut loan = term_loan("NEW", maximum, 0.08, issue, date!(2030 - 01 - 01));
    loan.upfront_fee = Some(UpfrontFee::FractionOfCommitment(0.02));
    loan
}

fn rule() -> RefinancingSpec {
    RefinancingSpec {
        retires: "OLD".to_string(),
        replacement: "NEW".to_string(),
        gate: None,
        new_money: None,
    }
}

fn gated(limit: RefinancingLimit) -> RefinancingSpec {
    RefinancingSpec {
        gate: Some(RefinancingGate {
            metric: "leverage".to_string(),
            limit,
        }),
        ..rule()
    }
}

/// Seven quarters with 1 million of cash each and leverage of 4.5x.
fn model(debts: Vec<FinancialStatementInstrument>) -> ModelBuilder {
    let mut builder = ModelBuilder::new("refinancing");
    builder.periods(PERIODS, None).expect("quarters");
    let series = |value: f64| -> Vec<(PeriodId, AmountOrScalar)> {
        (0..QUARTERS)
            .map(|q| (quarter(q), AmountOrScalar::scalar(value)))
            .collect()
    };
    builder.value("leverage", &series(4.5));
    builder.value("cash", &series(1_000_000.0));
    for debt in debts {
        let id = match &debt {
            FinancialStatementInstrument::TermLoan(loan) => loan.id.to_string(),
            FinancialStatementInstrument::Bond(bond) => bond.id.to_string(),
            _ => panic!("loans and bonds only"),
        };
        builder.add_debt(id, debt);
    }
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
    builder
}

fn loans(old: TermLoan, new: TermLoan) -> ModelBuilder {
    model(vec![
        FinancialStatementInstrument::TermLoan(old),
        FinancialStatementInstrument::TermLoan(new),
    ])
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

fn only_outcome(cs: &CapitalStructureCashflows, q: usize) -> &RefinancingOutcome {
    assert_eq!(cs.refinancings.len(), 1, "{:?}", cs.refinancings);
    let outcomes = &cs.refinancings[&quarter(q)];
    assert_eq!(outcomes.len(), 1);
    &outcomes[0]
}

fn close(actual: Money, expected: f64, what: &str) {
    assert!(
        (actual.amount() - expected).abs() < 0.005,
        "{what}: {actual} against {expected}"
    );
}

fn balance(cs: &CapitalStructureCashflows, id: &str, q: usize) -> Money {
    cs.by_instrument[id][&quarter(q)].debt_balance
}

/// Principal due and unpaid. The balance itself ends at the contractual maturity.
fn arrears(cs: &CapitalStructureCashflows, id: &str, q: usize) -> Money {
    cs.by_instrument[id][&quarter(q)]
        .principal_arrears
        .expect("arrears")
}

/// Debt that is never issued shows no balance, interest, fee or principal.
fn assert_never_issued(cs: &CapitalStructureCashflows, id: &str) {
    for (period, row) in &cs.by_instrument[id] {
        for amount in [
            row.debt_balance,
            row.interest_expense_cash,
            row.fees,
            row.principal_payment,
            row.accrued_interest,
        ] {
            assert_eq!(amount, usd(0), "{id} {period}");
        }
    }
}

#[test]
fn new_debt_pays_a_maturity_and_is_sized_for_its_own_fee() {
    let mut builder = loans(old_loan(), new_loan(12_000_000, MATURITY));
    builder.refinancing(gated(RefinancingLimit::AtMost(4.5)));
    let cs = evaluate(builder).expect("evaluation");

    let outcome = only_outcome(&cs, 4);
    assert_eq!(outcome.status, RefinancingStatus::Issued);
    assert_eq!(outcome.date, MATURITY);
    assert_eq!(outcome.gate_value, Some(4.5));
    close(outcome.issued, 10_000_000.0, "issued");
    close(outcome.proceeds, 10_000_000.0, "proceeds");
    close(outcome.fees, 200_000.0, "fees");
    close(outcome.principal_repaid, 9_800_000.0, "repaid");
    for zero in [outcome.premium, outcome.uncovered, outcome.new_money] {
        close(zero, 0.0, "nothing else");
    }

    close(balance(&cs, "OLD", 3), 9_800_000.0, "old before");
    close(balance(&cs, "NEW", 3), 0.0, "new before");
    close(balance(&cs, "OLD", 4), 0.0, "old after");
    close(balance(&cs, "NEW", 4), 10_000_000.0, "new after");

    // The company pays only the last coupon of the old loan from its 1 million.
    let old = &cs.by_instrument["OLD"][&quarter(4)];
    close(old.principal_payment, 9_800_000.0, "old principal");
    close(old.interest_expense_cash, 147_000.0, "old interest");
    close(
        cs.by_instrument["NEW"][&quarter(4)].fees,
        200_000.0,
        "new fee",
    );
    close(cs.available_cash[&quarter(4)], 11_000_000.0, "sources");
    close(cs.equity_distribution[&quarter(4)], 853_000.0, "equity");

    // 8% on 10 million is 200,000 a quarter.
    close(
        cs.by_instrument["NEW"][&quarter(5)].interest_expense_cash,
        200_000.0,
        "new interest",
    );
}

/// The gate reads leverage at the close before the refinancing. Without new debt
/// the old principal is due in full and falls into arrears.
#[test]
fn a_failed_gate_leaves_the_maturity_to_the_companys_own_cash() {
    let mut builder = loans(old_loan(), new_loan(12_000_000, MATURITY));
    builder.refinancing(gated(RefinancingLimit::AtMost(4.4)));
    let cs = evaluate(builder).expect("evaluation");
    let outcome = only_outcome(&cs, 4);
    assert_eq!(outcome.status, RefinancingStatus::GateFailed);
    assert_eq!(outcome.gate_value, Some(4.5));
    assert_eq!(outcome.issued, usd(0));
    assert_never_issued(&cs, "NEW");
    // 1 million less 147,000 of interest goes to principal.
    close(arrears(&cs, "OLD", 4), 8_947_000.0, "arrears");
}

#[test]
fn a_gate_without_a_value_does_not_refinance() {
    let mut builder = loans(old_loan(), new_loan(12_000_000, MATURITY));
    let mut unavailable = gated(RefinancingLimit::AtLeast(1.0));
    unavailable.gate.as_mut().expect("gate").metric = "ratio(leverage, leverage - 4.5)".to_string();
    builder.refinancing(unavailable);
    let cs = evaluate(builder).expect("evaluation");
    let outcome = only_outcome(&cs, 4);
    assert_eq!(outcome.status, RefinancingStatus::GateUnavailable);
    assert_eq!(outcome.gate_value, None);
    assert_never_issued(&cs, "NEW");
}

/// An instalment of 2 million is due a quarter before the refinancing. After 147,000
/// of interest the company pays 853,000 of it, so 1,147,000 is in arrears. The new
/// loan repays that at par on top of the 7.8 million left, which alone carries the
/// 2% premium when it is called. 98% of the issue must cover 9,103,000 when called
/// and 8,947,000 at maturity, so each issue is that need over 98%, up to the cent.
#[test]
fn new_debt_also_pays_the_principal_in_arrears() {
    for (due, on, q, premium, issued) in [
        (
            date!(2025 - 04 - 01),
            date!(2025 - 07 - 01),
            2,
            156_000.0,
            9_288_775.52,
        ),
        (date!(2025 - 10 - 01), MATURITY, 4, 0.0, 9_129_591.84),
    ] {
        let mut old = callable(102.0, LoanCallType::Hard);
        old.amortization = AmortizationSpec::CustomPrincipal {
            items: vec![(due, usd(2_000_000))],
        };
        let mut builder = loans(old, new_loan(12_000_000, on));
        builder.refinancing(rule());
        let cs = evaluate(builder).expect("evaluation");
        close(arrears(&cs, "OLD", q - 1), 1_147_000.0, "arrears before");
        let outcome = only_outcome(&cs, q);
        assert_eq!(outcome.status, RefinancingStatus::Issued);
        close(outcome.issued, issued, "issued");
        close(outcome.principal_repaid, 8_947_000.0, "repaid");
        close(outcome.premium, premium, "premium");
        close(outcome.uncovered, 0.0, "uncovered");
        close(arrears(&cs, "OLD", q), 0.0, "arrears after");
        close(balance(&cs, "OLD", q), 0.0, "old balance");
    }
}

/// 5 million raises 4.9 million, half of the maturity. The company owes the rest.
#[test]
fn a_maximum_too_small_for_the_maturity_is_issued_in_full() {
    let mut builder = loans(old_loan(), new_loan(5_000_000, MATURITY));
    builder.refinancing(rule());
    let cs = evaluate(builder).expect("evaluation");
    let outcome = only_outcome(&cs, 4);
    assert_eq!(outcome.status, RefinancingStatus::Issued);
    close(outcome.issued, 5_000_000.0, "issued");
    close(outcome.principal_repaid, 4_900_000.0, "repaid");
    close(outcome.uncovered, 4_900_000.0, "uncovered");
    // 853,000 of its own cash after interest reduces the rest to 4,047,000.
    close(arrears(&cs, "OLD", 4), 4_047_000.0, "arrears");
    close(
        cs.by_instrument["OLD"][&quarter(4)].principal_payment,
        5_753_000.0,
        "old principal",
    );
    close(cs.available_cash[&quarter(4)], 6_000_000.0, "sources");
}

/// At 102 the need on 1 July 2025 is 9,996,000, which is 98% of 10.2 million.
#[test]
fn an_early_refinancing_also_raises_the_call_premium() {
    let on = date!(2025 - 07 - 01);
    let mut builder = loans(
        callable(102.0, LoanCallType::Hard),
        new_loan(12_000_000, on),
    );
    builder.refinancing(rule());
    let cs = evaluate(builder).expect("evaluation");
    let outcome = only_outcome(&cs, 2);
    assert_eq!(outcome.status, RefinancingStatus::Issued);
    close(outcome.issued, 10_200_000.0, "issued");
    close(outcome.premium, 196_000.0, "premium");
    close(outcome.fees, 204_000.0, "fees");
    let old = &cs.by_instrument["OLD"][&quarter(2)];
    close(old.principal_payment, 9_800_000.0, "old principal");
    close(old.interest_expense_cash, 147_000.0, "old interest");
    close(
        old.prepayment_premium.expect("premium"),
        196_000.0,
        "reported premium",
    );
    close(balance(&cs, "OLD", 2), 0.0, "old balance");
    close(cs.equity_distribution[&quarter(2)], 853_000.0, "equity");
    // Nothing is left of the old loan.
    for q in 3..QUARTERS {
        close(
            cs.by_instrument["OLD"][&quarter(q)].interest_expense_cash,
            0.0,
            "old interest after",
        );
    }
}

/// The loan repays 4.9 million at par on the day it is called at 102. Only the
/// other 4.9 million owes the premium, so the need is 9,898,000: 98% of 10.1 million.
#[test]
fn an_instalment_due_on_the_call_date_owes_no_premium() {
    let on = date!(2025 - 07 - 01);
    let mut old = callable(102.0, LoanCallType::Hard);
    old.amortization = AmortizationSpec::StepRemaining {
        schedule: vec![(on, usd(4_900_000)), (MATURITY, usd(0))],
    };
    let mut builder = loans(old, new_loan(12_000_000, on));
    builder.refinancing(rule());
    let cs = evaluate(builder).expect("evaluation");
    let outcome = only_outcome(&cs, 2);
    assert_eq!(outcome.status, RefinancingStatus::Issued);
    close(outcome.principal_repaid, 9_800_000.0, "repaid");
    close(outcome.premium, 98_000.0, "premium");
    close(outcome.issued, 10_100_000.0, "issued");
}

/// The loan was issued a year before the model starts with a fee of 196,000, of
/// which 101,301.19 is left on 1 January 2025: effective-interest amortization on
/// act/365, solved outside the engine. Repaying the loan in the first quarter
/// charges all of it.
#[test]
fn a_refinancing_in_the_first_period_writes_off_the_fee_left() {
    let mut old = term_loan("OLD", 9_800_000, 0.06, date!(2024 - 01 - 01), MATURITY);
    old.upfront_fee = Some(UpfrontFee::FractionOfCommitment(0.02));
    old.oid_eir = Some(
        finstack_quant_valuations::instruments::fixed_income::loan_terms::OidEirSpec::upfront_only(
        ),
    );
    old.yield_basis = YieldBasis::Act365F;
    let mut builder = loans(old, new_loan(12_000_000, date!(2025 - 03 - 01)));
    builder.refinancing(rule());
    let cs = evaluate(builder).expect("evaluation");
    assert_eq!(only_outcome(&cs, 0).status, RefinancingStatus::Issued);
    let row = &cs.by_instrument["OLD"][&quarter(0)];
    let amortized = row.oid_amortization.expect("amortization");
    let written_off = row.oid_write_off.expect("write-off");
    close(amortized, 15_946.14, "amortization");
    close(written_off, 85_355.06, "write-off");
    close(row.unamortized_oid.expect("balance"), 0.0, "balance left");
}

/// A soft call charges its premium when the loan is refinanced.
#[test]
fn a_soft_call_premium_is_owed_on_a_refinancing() {
    let mut builder = loans(
        callable(101.0, LoanCallType::Soft),
        new_loan(12_000_000, date!(2025 - 07 - 01)),
    );
    builder.refinancing(rule());
    let cs = evaluate(builder).expect("evaluation");
    close(only_outcome(&cs, 2).premium, 98_000.0, "premium");
}

/// From 1 July to 15 August is 44 days on 30/360: 71,866.67 on top of the coupon
/// of 1 July.
#[test]
fn an_early_refinancing_inside_an_interest_period_pays_the_interest_earned() {
    let mut builder = loans(old_loan(), new_loan(12_000_000, date!(2025 - 08 - 15)));
    builder.refinancing(rule());
    let cs = evaluate(builder).expect("evaluation");
    let old = &cs.by_instrument["OLD"][&quarter(2)];
    close(old.interest_expense_cash, 218_866.67, "old interest");
    close(old.debt_balance, 0.0, "old balance");
}

#[test]
fn an_early_refinancing_that_cannot_happen_changes_nothing() {
    let on = date!(2025 - 06 - 15);
    let cases = [
        (
            loans(
                callable(102.0, LoanCallType::Hard),
                new_loan(12_000_000, on),
            ),
            1,
            RefinancingStatus::NotCallable,
        ),
        (
            loans(
                callable(102.0, LoanCallType::Hard),
                new_loan(10_199_999, date!(2025 - 07 - 01)),
            ),
            2,
            RefinancingStatus::MaximumTooSmall,
        ),
    ];
    for (mut builder, q, status) in cases {
        builder.refinancing(rule());
        let cs = evaluate(builder).expect("evaluation");
        assert_eq!(only_outcome(&cs, q).status, status);
        assert_never_issued(&cs, "NEW");
        for later in 0..4 {
            close(balance(&cs, "OLD", later), 9_800_000.0, "old balance");
        }
        close(
            cs.by_instrument["OLD"][&quarter(3)].interest_expense_cash,
            147_000.0,
            "old interest",
        );
    }
}

/// 490,000 of new money takes the issue to 10.29 million over 98%.
#[test]
fn new_money_joins_the_cash_pool() {
    let mut builder = loans(old_loan(), new_loan(12_000_000, MATURITY));
    builder.refinancing(RefinancingSpec {
        new_money: Some(usd(490_000)),
        ..rule()
    });
    let cs = evaluate(builder).expect("evaluation");
    let outcome = only_outcome(&cs, 4);
    close(outcome.issued, 10_500_000.0, "issued");
    close(outcome.new_money, 490_000.0, "new money");
    close(cs.equity_distribution[&quarter(4)], 1_343_000.0, "equity");
}

/// Fixed semi-annual bond on 30/360.
fn bond(id: &str, amount: i64, rate: f64, issue: Date, maturity: Date) -> Bond {
    {
    let __issue = issue;
    let __maturity = maturity;
    let __rate: finstack_quant_core::types::Rate = Rate::from_decimal(rate).expect("rate");
    finstack_quant_core::decimal::f64_to_decimal(__rate.as_decimal()).and_then(|__dec_rate| {
        let __schedule = finstack_quant_cashflows::builder::ScheduleParams::new(
            finstack_quant_cashflows::builder::ScheduleParamsInput {
                frequency: finstack_quant_core::dates::Tenor::semi_annual(),
                day_count: finstack_quant_core::dates::DayCount::Thirty360,
                business_day_convention: finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
                calendar_id: Some("usny".into()),
                stub: StubKind::None,
                grid: if finstack_quant_core::dates::DateExt::end_of_month(__issue) == __issue
                    && finstack_quant_core::dates::DateExt::end_of_month(__maturity) == __maturity
                {
                    finstack_quant_core::dates::GridMode::EndOfMonth
                } else {
                    finstack_quant_core::dates::GridMode::Natural
                },
                payment_lag_days: 0,
                adjust_accrual_dates: false,
            },
        )?;
        finstack_quant_valuations::instruments::fixed_income::bond::Bond::builder()
            .id((id).into())
            .notional(usd(amount))
            .issue_date(__issue)
            .maturity(__maturity)
            .cashflow_spec(finstack_quant_valuations::instruments::fixed_income::bond::CashflowSpec::Fixed(
                finstack_quant_cashflows::builder::FixedCouponSpec {
                    coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                    rate: __dec_rate,
                    schedule: __schedule,
                },
            ))
            .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
            .discount_curve_id(CurveId::from("USD-OIS"))
            .settlement_convention(finstack_quant_valuations::instruments::fixed_income::bond::BondSettlementConvention {
                settlement_days: 1,
                settlement_calendar_id: Some("usny".into()),
                ex_coupon_days: 0,
                ex_coupon_after_record: false,
                ex_coupon_calendar_id: Some("usny".into()),
            })
            .build()
    })
}
    .expect("bond")
}

/// 6% bond callable from its first coupon date.
fn callable_bond(price_pct_of_par: f64) -> Bond {
    let mut old = bond("OLD", 9_800_000, 0.06, ISSUE, date!(2028 - 01 - 01));
    old.call_put = Some(CallPutSchedule {
        calls: vec![CallPut {
            start: date!(2025 - 07 - 01),
            end: date!(2027 - 12 - 31),
            price_pct_of_par,
            make_whole: None,
        }],
        puts: Vec::new(),
    });
    old
}

/// Called at 98, debt of 9.8 million costs 9,604,000. That takes a new issue of
/// 9.8 million, and the discount is a negative premium.
#[test]
fn debt_called_below_par_costs_less_than_its_principal() {
    let on = date!(2025 - 07 - 01);
    for old in [
        FinancialStatementInstrument::Bond(callable_bond(98.0)),
        FinancialStatementInstrument::TermLoan(callable(98.0, LoanCallType::Hard)),
    ] {
        let mut builder = model(vec![
            old,
            FinancialStatementInstrument::TermLoan(new_loan(12_000_000, on)),
        ]);
        builder.refinancing(rule());
        let cs = evaluate(builder).expect("evaluation");
        let outcome = only_outcome(&cs, 2);
        assert_eq!(outcome.status, RefinancingStatus::Issued);
        close(outcome.issued, 9_800_000.0, "issued");
        close(outcome.principal_repaid, 9_800_000.0, "repaid");
        close(outcome.premium, -196_000.0, "premium");
        close(balance(&cs, "OLD", 2), 0.0, "old balance");
    }
}

/// A bond raises its face amount: 9.8 million at maturity, and 9,996,000 for a call
/// at 102.
#[test]
fn a_bond_can_be_the_new_debt() {
    let early = date!(2025 - 07 - 01);
    for (old, on, q, need) in [
        (old_loan(), MATURITY, 4, 9_800_000.0),
        (callable(102.0, LoanCallType::Hard), early, 2, 9_996_000.0),
    ] {
        let new = bond("NEW", 12_000_000, 0.08, on, date!(2030 - 01 - 01));
        let mut builder = model(vec![
            FinancialStatementInstrument::TermLoan(old),
            FinancialStatementInstrument::Bond(new),
        ]);
        builder.refinancing(rule());
        let cs = evaluate(builder).expect("evaluation");
        let outcome = only_outcome(&cs, q);
        assert_eq!(outcome.status, RefinancingStatus::Issued);
        close(outcome.issued, need, "issued");
        close(outcome.proceeds, need, "proceeds");
        close(balance(&cs, "NEW", q), need, "new balance");
        close(balance(&cs, "OLD", q), 0.0, "old balance");
    }
}

/// Loan drawn in the given amounts, all of which the commitment covers.
fn drawn_on(draws: &[(Date, i64)], oid_policy: OidPolicy) -> DdtlSpec {
    DdtlSpec {
        commitment: usd(draws.iter().map(|(_, amount)| amount).sum()),
        availability_start: draws[0].0,
        availability_end: draws[draws.len() - 1].0,
        draws: draws
            .iter()
            .map(|(date, amount)| DrawEvent {
                date: *date,
                amount: usd(*amount),
            })
            .collect(),
        commitment_steps: Vec::new(),
        usage_fee_bp: 0.into(),
        commitment_fee_bp: 0.into(),
        fee_base: CommitmentFeeBase::Undrawn,
        oid_policy: Some(oid_policy),
    }
}

/// Half of the loan is drawn at issue and half on 1 November, each at a 2%
/// discount. Repaid in July, it is never drawn again, so only the first 98,000 of
/// discount is ever expensed.
#[test]
fn a_draw_cancelled_by_the_refinancing_has_no_discount() {
    let half = 4_900_000;
    // 2% of each draw, or 196,000 shared by the two.
    for policy in [
        OidPolicy::WithheldBp(200.into()),
        OidPolicy::WithheldAmount(usd(196_000)),
        OidPolicy::SeparateAmount(usd(196_000)),
    ] {
        // The second date is in the model's first period.
        for (on, q) in [(date!(2025 - 07 - 01), 2), (date!(2025 - 03 - 01), 0)] {
            let mut old = old_loan();
            old.oid_eir = Some(
                finstack_quant_valuations::instruments::fixed_income::loan_terms::OidEirSpec::upfront_only(),
            );
            old.ddtl = Some(drawn_on(
                &[(ISSUE, half), (date!(2025 - 11 - 01), half)],
                policy.clone(),
            ));
            let mut builder = loans(old, new_loan(12_000_000, on));
            builder.refinancing(rule());
            let cs = evaluate(builder).expect("evaluation");
            let outcome = only_outcome(&cs, q);
            assert_eq!(outcome.status, RefinancingStatus::Issued);
            close(outcome.principal_repaid, 4_900_000.0, "repaid");
            let expensed = (0..QUARTERS).flat_map(|q| {
                let row = &cs.by_instrument["OLD"][&quarter(q)];
                [row.oid_amortization, row.oid_write_off]
                    .into_iter()
                    .flatten()
            });
            close(
                usd(0).checked_sum_exact(expensed).expect("sum"),
                98_000.0,
                "expensed",
            );
            for q in (q + 1)..QUARTERS {
                close(balance(&cs, "OLD", q), 0.0, "old balance");
            }
        }
    }
}

/// A loan of up to 100 million has a fixed discount of 12 million, so 9.8 million of
/// cash takes 21.8 million of principal.
#[test]
fn a_fixed_discount_adds_to_the_size_of_the_new_debt() {
    let discount = usd(12_000_000);
    for policy in [
        OidPolicy::WithheldAmount(discount),
        OidPolicy::SeparateAmount(discount),
    ] {
        let maximum = 100_000_000;
        let mut new = term_loan("NEW", maximum, 0.08, MATURITY, date!(2030 - 01 - 01));
        new.ddtl = Some(drawn_on(&[(MATURITY, maximum)], policy));
        let mut builder = loans(old_loan(), new);
        builder.refinancing(rule());
        let cs = evaluate(builder).expect("evaluation");
        let outcome = only_outcome(&cs, 4);
        assert_eq!(outcome.status, RefinancingStatus::Issued);
        close(outcome.issued, 21_800_000.0, "issued");
        close(outcome.principal_repaid, 9_800_000.0, "repaid");
        close(outcome.uncovered, 0.0, "uncovered");
    }
}

/// A pricing grid adds 50 bp before the new loan is issued at 8%. Its fee is then
/// spread as for a loan issued at 8.5%.
#[test]
fn the_fee_is_spread_at_the_margin_the_new_loan_starts_on() {
    let spread = |rate: f64, step_bp: Option<i64>| {
        let mut new = new_loan(12_000_000, MATURITY);
        new.oid_eir = Some(
            finstack_quant_valuations::instruments::fixed_income::loan_terms::OidEirSpec::upfront_only(),
        );
        new.rate = RateSpec::Fixed {
            rate: finstack_quant_core::decimal::f64_to_decimal(rate).expect("exact fixture rate"),
        };
        let mut builder = loans(old_loan(), new);
        builder.refinancing(rule());
        if let Some(step_bp) = step_bp {
            builder.pricing_grid(PricingGridSpec {
                facilities: FacilitySelection::Named(vec!["NEW".to_string()]),
                metric: "leverage".to_string(),
                tiers: vec![PricingTier {
                    max_threshold: None,
                    margin_delta_bp: step_bp.into(),
                    commitment_fee_delta_bp: 0.into(),
                }],
                delivery_days: 0,
                missing_metric: MissingMetric::Error,
            });
        }
        let cs = evaluate(builder).expect("evaluation");
        [4, 5, 6].map(|q| cs.by_instrument["NEW"][&quarter(q)].oid_amortization)
    };
    let expected = spread(0.085, None);
    assert_ne!(expected, spread(0.08, None));
    assert_eq!(spread(0.08, Some(50)), expected);
}

/// The old loan starts on 15 February, so its first coupon on 1 April is for 46 days
/// on 30/360. An early end does not move that coupon.
#[test]
fn an_early_refinancing_keeps_the_coupon_dates_before_it() {
    let mut old = term_loan("OLD", 9_800_000, 0.06, date!(2025 - 02 - 15), MATURITY);
    old.stub = StubKind::ShortFront;
    let mut builder = loans(old, new_loan(12_000_000, date!(2025 - 08 - 15)));
    builder.refinancing(rule());
    let cs = evaluate(builder).expect("evaluation");
    // 9.8 million x 6% x 46/360, then 90 days on 1 July and 44 days on 15 August.
    for (q, interest) in [(0, 0.0), (1, 75_133.33), (2, 218_866.67), (3, 0.0)] {
        close(
            cs.by_instrument["OLD"][&quarter(q)].interest_expense_cash,
            interest,
            "old interest",
        );
    }
}

/// A bond called at 103 on its coupon date.
#[test]
fn a_bond_is_retired_at_its_call_price() {
    let on = date!(2025 - 07 - 01);
    let mut builder = model(vec![
        FinancialStatementInstrument::Bond(callable_bond(103.0)),
        FinancialStatementInstrument::TermLoan(new_loan(12_000_000, on)),
    ]);
    builder.refinancing(rule());
    let cs = evaluate(builder).expect("evaluation");
    let outcome = only_outcome(&cs, 2);
    assert_eq!(outcome.status, RefinancingStatus::Issued);
    close(outcome.issued, 10_300_000.0, "issued");
    close(outcome.premium, 294_000.0, "premium");
    let old = &cs.by_instrument["OLD"][&quarter(2)];
    close(old.interest_expense_cash, 294_000.0, "coupon");
    close(old.debt_balance, 0.0, "old balance");
}

/// The bridge matures a quarter after it is issued and is itself refinanced.
#[test]
fn a_replacement_can_be_refinanced_when_it_matures() {
    let bridge = term_loan("BRIDGE", 9_800_000, 0.10, MATURITY, date!(2026 - 04 - 01));
    let mut builder = model(vec![
        FinancialStatementInstrument::TermLoan(old_loan()),
        FinancialStatementInstrument::TermLoan(bridge),
        FinancialStatementInstrument::TermLoan(new_loan(12_000_000, date!(2026 - 04 - 01))),
    ]);
    builder.refinancing(RefinancingSpec {
        replacement: "BRIDGE".to_string(),
        ..rule()
    });
    builder.refinancing(RefinancingSpec {
        retires: "BRIDGE".to_string(),
        ..rule()
    });
    let cs = evaluate(builder).expect("evaluation");
    for (q, balances) in [
        (3, [9_800_000.0, 0.0, 0.0]),
        (4, [0.0, 9_800_000.0, 0.0]),
        (5, [0.0, 0.0, 10_000_000.0]),
    ] {
        for (id, expected) in ["OLD", "BRIDGE", "NEW"].into_iter().zip(balances) {
            close(balance(&cs, id, q), expected, id);
        }
    }
    close(
        cs.by_instrument["BRIDGE"][&quarter(5)].interest_expense_cash,
        245_000.0,
        "bridge interest",
    );
}

/// Each path reads its own leverage, so the new loan exists on some paths only.
#[test]
fn simulated_paths_refinance_on_their_own_metrics() {
    let mut builder = loans(old_loan(), new_loan(12_000_000, MATURITY));
    builder
        .compute("new_debt", "cs.debt_balance.NEW")
        .expect("formula");
    builder.value_scalar("random_leverage", &[]);
    // A random walk from 5.0 without drift: about half the paths pass at 5.0.
    let mut walk = ForecastSpec::normal(0.0, 0.5, 11);
    if let ForecastSpec::Normal(changes) = &mut walk {
        changes.start = Some(5.0);
    }
    builder.forecast("random_leverage", walk);
    let mut random_gate = gated(RefinancingLimit::AtMost(5.0));
    random_gate.gate.as_mut().expect("gate").metric = "random_leverage".to_string();
    builder.refinancing(random_gate);
    let run = Evaluator::new()
        .evaluate_monte_carlo(
            &builder.build().expect("model"),
            &MonteCarloConfig::new(64, 7, ["new_debt"]).with_percentiles(vec![0.05, 0.95]),
            None,
        )
        .expect("simulation");
    for (probability, expected) in [(0.05, 0.0), (0.95, 10_000_000.0)] {
        let series = run
            .percentile_by_period("new_debt", probability)
            .expect("metric");
        let actual = series[&quarter(4)];
        assert!((actual - expected).abs() < 0.01, "{probability}: {actual}");
    }
}

/// A name inside a lag is checked like any other.
#[test]
fn a_gate_on_an_unknown_lagged_metric_is_rejected() {
    let mut builder = loans(old_loan(), new_loan(12_000_000, MATURITY));
    let mut gate = gated(RefinancingLimit::AtMost(4.5));
    gate.gate.as_mut().expect("gate").metric = "lag(nothing, 1)".to_string();
    builder.refinancing(gate);
    let error = builder.build().expect_err("unknown metric").to_string();
    assert!(error.contains("nothing"), "{error}");
}

/// Reported periods hold what happened, so a rule needs a forecast to act in.
#[test]
fn a_refinancing_without_a_forecast_period_is_rejected() {
    let mut builder = ModelBuilder::new("actuals only");
    builder
        .periods("2025Q1..2026Q3", Some("2026Q3"))
        .expect("quarters");
    for loan in [old_loan(), new_loan(12_000_000, MATURITY)] {
        builder.add_debt(
            loan.id.to_string(),
            FinancialStatementInstrument::TermLoan(loan),
        );
    }
    builder.refinancing(rule());
    let error = builder.build().expect_err("no forecast").to_string();
    assert!(error.contains("forecast"), "{error}");
}

#[test]
fn refinancings_that_do_not_fit_the_debt_are_rejected() {
    let build = |old: TermLoan, new: TermLoan, rules: Vec<RefinancingSpec>| {
        let mut builder = loans(old, new);
        for rule in rules {
            builder.refinancing(rule);
        }
        builder
            .build()
            .expect_err("invalid refinancing")
            .to_string()
    };
    let new = || new_loan(12_000_000, MATURITY);
    let mut in_amounts = new();
    in_amounts.amortization = AmortizationSpec::LinearTo {
        final_notional: usd(1_000_000),
    };
    let named = |retires: &str, replacement: &str| RefinancingSpec {
        retires: retires.to_string(),
        replacement: replacement.to_string(),
        ..rule()
    };
    let mut unknown_metric = gated(RefinancingLimit::AtMost(5.0));
    unknown_metric.gate.as_mut().expect("gate").metric = "nothing".to_string();
    for (error, expected) in [
        (
            build(old_loan(), new(), vec![named("OLD", "OTHER")]),
            "'OTHER'",
        ),
        (
            build(old_loan(), new(), vec![named("OLD", "OLD")]),
            "itself",
        ),
        (
            build(old_loan(), new(), vec![rule(), rule()]),
            "more than one",
        ),
        (build(old_loan(), in_amounts, vec![rule()]), "percent"),
        (
            build(old_loan(), new_loan(12_000_000, ISSUE), vec![rule()]),
            "comes after",
        ),
        (
            build(
                old_loan(),
                new(),
                vec![gated(RefinancingLimit::AtMost(f64::NAN))],
            ),
            "finite",
        ),
        (build(old_loan(), new(), vec![unknown_metric]), "'nothing'"),
        (
            build(
                old_loan(),
                new(),
                vec![RefinancingSpec {
                    new_money: Some(Money::from((1_i64, Currency::EUR))),
                    ..rule()
                }],
            ),
            "USD",
        ),
    ] {
        assert!(error.contains(expected), "{expected}: {error}");
    }
}
