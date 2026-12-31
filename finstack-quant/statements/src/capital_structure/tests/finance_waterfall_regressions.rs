//! Regression coverage for priority allocation, paid-cash ECF and liabilities.
#![allow(clippy::expect_used, clippy::unwrap_used)]

use crate::capital_structure::waterfall::{
    WaterfallRuntimeMeta, execute_waterfall, march_claim, q1_2025, run_waterfall,
};
use finstack_quant_cashflows::builder::{CashFlowMeta, CashFlowSchedule};
use finstack_quant_core::cashflow::CFKind;
use finstack_quant_core::{
    cashflow::CashFlowParams,
    currency::Currency,
    dates::{Period, build_periods},
    money::Money,
};
use finstack_quant_statements::capital_structure::{
    CapitalStructureState, CashflowBreakdown, EcfSweepSpec, PaymentClassSpec, PaymentPriority,
    PikToggleSpec, PrincipalClaim, WaterfallSpec,
};
use finstack_quant_statements::{evaluator::EvaluationContext, types::NodeId};
use indexmap::IndexMap;
use std::sync::Arc;
use time::macros::date;

fn usd(amount: i64) -> Money {
    Money::from((amount, Currency::USD))
}

fn context(values: &[(&str, f64)]) -> EvaluationContext {
    context_for(&q1_2025(), values)
}

fn context_for(period: &Period, values: &[(&str, f64)]) -> EvaluationContext {
    let columns = values
        .iter()
        .enumerate()
        .map(|(index, (name, _))| (NodeId::new(*name), index))
        .collect();
    let mut context = EvaluationContext::new(
        period.get_id(),
        &finstack_quant_core::dates::PeriodPlan::new(
            finstack_quant_core::dates::PeriodCalendar::Gregorian,
            vec![period.clone()],
        )
        .expect("dated period"),
        Arc::new(columns),
        Arc::new(IndexMap::new()),
    );
    for (name, value) in values {
        context.set_value(name, *value).expect("declared node");
    }
    context
}

// 2025 daily observations for March 28, March 31 and April 1–3
// have Gregorian ordinals 87, 90 and 91–93.
fn reporting_period(range: &str) -> Period {
    let mut periods = build_periods(range, None)
        .expect("valid Gregorian dates")
        .into_periods();
    assert_eq!(periods.len(), 1);
    periods.remove(0)
}

fn interest_only_q1(
    ids: &[&str],
    balance: i64,
) -> (CapitalStructureState, IndexMap<String, CashflowBreakdown>) {
    let (mut state, flows) = loans(ids, balance);
    for id in ids {
        state
            .set_period_principal_flows(*id, &q1_2025(), Vec::new())
            .expect("no principal due");
    }
    (state, flows)
}

fn loans(
    ids: &[&str],
    balance: i64,
) -> (CapitalStructureState, IndexMap<String, CashflowBreakdown>) {
    let mut state = CapitalStructureState::new();
    let mut flows = IndexMap::new();
    for id in ids {
        state.opening_balances.insert((*id).into(), usd(balance));
        let mut flow = CashflowBreakdown::with_currency(Currency::USD);
        flow.debt_balance = usd(balance);
        flows.insert((*id).into(), flow);
    }
    (state, flows)
}

fn sweep(percentage: f64, target: Option<&str>) -> EcfSweepSpec {
    EcfSweepSpec {
        cash_measure: "ebitda".into(),
        deductions: vec![
            crate::capital_structure::EcfTerm::PaidCashInterest,
            crate::capital_structure::EcfTerm::PaidFees,
            crate::capital_structure::EcfTerm::PaidScheduledPrincipal,
        ],
        credits: Vec::new(),
        sweep_fraction: percentage,
        facilities: (target.map(str::to_owned)).map_or(
            crate::capital_structure::FacilitySelection::AllEligible,
            |id| crate::capital_structure::FacilitySelection::Named(vec![id]),
        ),
        payment_lag_days: None,
        step_down: None,
        price: None,
    }
}

fn waterfall_with_sweep(percentage: f64) -> WaterfallSpec {
    WaterfallSpec {
        priority_of_payments: vec![
            PaymentPriority::Fees,
            PaymentPriority::Interest,
            PaymentPriority::Amortization,
            PaymentPriority::Sweep,
            PaymentPriority::Equity,
        ],
        ecf_sweep: Some(sweep(percentage, None)),
        ..Default::default()
    }
}

fn payment_classes() -> Vec<PaymentClassSpec> {
    vec![
        PaymentClassSpec {
            id: "first-lien".into(),
            rank: 0,
            instrument_ids: vec!["senior".into()],
        },
        PaymentClassSpec {
            id: "second-lien".into(),
            rank: 1,
            instrument_ids: vec!["junior".into()],
        },
    ]
}

#[test]
fn prepayment_rungs_follow_configured_order_and_class_rank() {
    for (first, second, target, senior_paid, junior_paid) in [
        (
            PaymentPriority::MandatoryPrepayment,
            PaymentPriority::Sweep,
            "senior",
            100.0,
            0.0,
        ),
        (
            PaymentPriority::Sweep,
            PaymentPriority::MandatoryPrepayment,
            "junior",
            0.0,
            100.0,
        ),
    ] {
        let (mut state, flows) = interest_only_q1(&["senior", "junior"], 100);
        let spec = WaterfallSpec {
            priority_of_payments: vec![
                PaymentPriority::Fees,
                PaymentPriority::Interest,
                PaymentPriority::Amortization,
                first,
                second,
                PaymentPriority::Equity,
            ],
            ecf_sweep: Some(sweep(1.0, Some(target))),
            mandatory_prepayment: Some(crate::capital_structure::PrepaymentSpec {
                amount: "mandatory".into(),
                facilities: crate::capital_structure::FacilitySelection::AllEligible,
                price: None,
            }),
            payment_classes: payment_classes(),
            ..Default::default()
        };
        let result = run_waterfall(
            &context(&[("cash", 100.0), ("ebitda", 100.0), ("mandatory", 100.0)]),
            &spec,
            &mut state,
            &flows,
        )
        .expect("ordered waterfall");

        assert_eq!(
            result.flows["senior"].principal_payment.amount(),
            senior_paid
        );
        assert_eq!(
            result.flows["junior"].principal_payment.amount(),
            junior_paid
        );
        assert_eq!(result.equity_distribution.expect("residual").amount(), 0.0);
    }
}

/// A scheduled reduction is effective whether or not its cash is paid, so
/// the principal it removes cannot be swept. A sweep ordered ahead of
/// amortization therefore prepays the junior loan, and the senior payment it
/// starved is real arrears, reported apart from the debt balance.
#[test]
fn a_sweep_ahead_of_amortization_cannot_prepay_scheduled_principal() {
    let (mut state, mut flows) = loans(&["senior", "junior"], 100);
    flows.get_mut("senior").expect("senior").principal_payment = usd(100);
    flows.get_mut("senior").expect("senior").debt_balance = usd(0);
    state
        .set_period_principal_flows("senior", &q1_2025(), vec![march_claim(100)])
        .expect("Q1 claim");
    state
        .set_period_principal_flows("junior", &q1_2025(), Vec::new())
        .expect("no junior claim");
    let spec = WaterfallSpec {
        priority_of_payments: vec![
            PaymentPriority::Fees,
            PaymentPriority::Interest,
            PaymentPriority::Sweep,
            PaymentPriority::Amortization,
            PaymentPriority::Equity,
        ],
        ecf_sweep: Some(sweep(1.0, None)),
        payment_classes: payment_classes(),
        ..Default::default()
    };
    let result = run_waterfall(
        &context(&[("cash", 100.0), ("ebitda", 100.0)]),
        &spec,
        &mut state,
        &flows,
    )
    .expect("sweep before amortization");

    let (senior, junior) = (&result.flows["senior"], &result.flows["junior"]);
    assert_eq!(junior.principal_payment.amount(), 100.0);
    assert_eq!(junior.debt_balance.amount(), 0.0);
    assert_eq!(senior.principal_payment.amount(), 0.0);
    // The senior reduction took effect; its unpaid cash is arrears.
    assert_eq!(senior.debt_balance.amount(), 0.0);
    assert_eq!(senior.principal_arrears.map(|a| a.amount()), Some(100.0));
    assert_eq!(
        state.principal_shortfall["senior"][0].amount.amount(),
        100.0
    );
    assert_eq!(result.warnings.len(), 1);
}

#[test]
fn ecf_deducts_cash_interest_fees_and_scheduled_arrears_actually_paid() {
    let (mut state, mut flows) = loans(&["loan"], 1_000);
    let loan = flows.get_mut("loan").expect("loan");
    loan.interest_expense_cash = usd(10);
    loan.fees = usd(5);
    loan.principal_payment = usd(10);
    loan.debt_balance = usd(990);
    state
        .set_period_principal_flows("loan", &q1_2025(), vec![march_claim(10)])
        .expect("Q1 claim");
    state.interest_shortfall.insert("loan".into(), usd(90));
    state.fee_shortfall.insert("loan".into(), usd(15));
    state.principal_shortfall.insert(
        "loan".into(),
        vec![PrincipalClaim::at_par(
            date!(2024 - 12 - 31),
            date!(2024 - 12 - 31),
            usd(20),
        )],
    );
    let spec = waterfall_with_sweep(0.5);
    let result = run_waterfall(
        &context(&[("cash", 300.0), ("ebitda", 300.0)]),
        &spec,
        &mut state,
        &flows,
    )
    .expect("arrears funded before sweep");

    let loan = &result.flows["loan"];
    assert_eq!(loan.interest_expense_cash.amount(), 100.0);
    assert_eq!(loan.fees.amount(), 20.0);
    // ECF = 300 - 100 interest - 20 fees - 30 amortization = 150.
    // Principal = 30 scheduled + 75 sweep; the other 75 remains for equity.
    assert_eq!(loan.principal_payment.amount(), 105.0);
    assert_eq!(result.equity_distribution.expect("residual").amount(), 75.0);
    assert!(state.interest_shortfall.is_empty());
    assert!(state.fee_shortfall.is_empty());
    assert!(state.principal_shortfall.is_empty());
}

#[test]
fn ecf_does_not_reserve_cash_for_a_later_interest_priority() {
    let (mut state, mut flows) = interest_only_q1(&["loan"], 1_000);
    flows.get_mut("loan").expect("loan").interest_expense_cash = usd(100);
    let spec = WaterfallSpec {
        priority_of_payments: vec![
            PaymentPriority::Fees,
            PaymentPriority::Sweep,
            PaymentPriority::Interest,
            PaymentPriority::Amortization,
            PaymentPriority::Equity,
        ],
        ecf_sweep: Some(sweep(0.5, None)),
        ..Default::default()
    };
    let result = run_waterfall(
        &context(&[("cash", 200.0), ("ebitda", 200.0)]),
        &spec,
        &mut state,
        &flows,
    )
    .expect("sweep precedes interest");
    assert_eq!(result.flows["loan"].principal_payment.amount(), 100.0);
    assert_eq!(result.flows["loan"].interest_expense_cash.amount(), 100.0);
    assert_eq!(result.equity_distribution.expect("residual").amount(), 0.0);
}

#[test]
fn full_principal_repayment_preserves_earned_unpaid_interest() {
    let (mut state, mut flows) = interest_only_q1(&["loan"], 1_000);
    flows.get_mut("loan").expect("loan").accrued_interest = usd(25);
    let spec = waterfall_with_sweep(1.0);
    let result = run_waterfall(
        &context(&[("cash", 1_000.0), ("ebitda", 1_000.0)]),
        &spec,
        &mut state,
        &flows,
    )
    .expect("full principal repayment");
    let loan = &result.flows["loan"];
    assert_eq!(loan.debt_balance.amount(), 0.0);
    assert_eq!(loan.principal_payment.amount(), 1_000.0);
    assert_eq!(loan.interest_expense_cash.amount(), 0.0);
    assert_eq!(loan.interest_expense_pik.amount(), 0.0);
    assert_eq!(loan.accrued_interest.amount(), 25.0);
}

/// A PIK request never touches the coupon due in the period it is made in:
/// with no cash the coupon is overdue cash interest, carried as arrears and
/// not capitalized, and earned accrual is untouched.
#[test]
fn a_pik_request_leaves_the_current_coupon_and_its_arrears_in_cash() {
    for due_coupon in [0, 50] {
        let (mut state, mut flows) = interest_only_q1(&["loan"], 1_000);
        let loan = flows.get_mut("loan").expect("loan");
        loan.accrued_interest = usd(25);
        loan.interest_expense_cash = usd(due_coupon);
        let spec = WaterfallSpec {
            pik_toggle: Some(PikToggleSpec {
                liquidity_metric: "cash".into(),
                threshold: 100.0,
                elections: vec![crate::capital_structure::PikElectionSpec {
                    instrument_id: "loan".into(),
                    pik_fraction: rust_decimal::Decimal::ONE,
                    min_coupon_periods: 0,
                    notice_days: 0,
                    pik_margin_step_bp: rust_decimal::Decimal::ZERO,
                }],
            }),
            ..Default::default()
        };
        let result = run_waterfall(&context(&[("cash", 0.0)]), &spec, &mut state, &flows)
            .expect("waterfall with a PIK request");
        let loan = &result.flows["loan"];
        assert_eq!(loan.debt_balance, usd(1_000));
        assert_eq!(loan.interest_expense_pik.amount(), 0.0);
        assert_eq!(loan.interest_arrears, Some(usd(due_coupon)));
        assert_eq!(loan.accrued_interest.amount(), 25.0);
        assert_eq!(result.pik_request, Some(true));
        assert!(result.postings.is_empty());
    }
}

#[test]
fn shortfall_categories_cannot_collide_with_instrument_ids() {
    for ids in [
        ["A", "fees::A", "principal::A"],
        ["principal::A", "fees::A", "A"],
    ] {
        let (mut state, mut flows) = loans(&ids, 1_000);
        let a = flows.get_mut("A").expect("A");
        a.fees = usd(10);
        a.principal_payment = usd(30);
        a.debt_balance = usd(970);
        state
            .set_period_principal_flows("A", &q1_2025(), vec![march_claim(30)])
            .expect("Q1 claim");
        for id in ["fees::A", "principal::A"] {
            state
                .set_period_principal_flows(id, &q1_2025(), Vec::new())
                .expect("interest only");
        }
        flows
            .get_mut("fees::A")
            .expect("namespaced id")
            .interest_expense_cash = usd(20);
        flows
            .get_mut("principal::A")
            .expect("namespaced id")
            .interest_expense_cash = usd(40);
        let result = run_waterfall(
            &context(&[("cash", 0.0)]),
            &WaterfallSpec::default(),
            &mut state,
            &flows,
        )
        .expect("unrestricted instrument ids");

        assert_eq!(state.fee_shortfall["A"].amount(), 10.0);
        assert_eq!(state.principal_shortfall["A"], [march_claim(30)]);
        assert_eq!(state.interest_shortfall["fees::A"].amount(), 20.0);
        assert_eq!(state.interest_shortfall["principal::A"].amount(), 40.0);
        let arrears = |id: &str| result.flows[id].interest_arrears.map(|a| a.amount());
        assert_eq!(arrears("fees::A"), Some(20.0));
        assert_eq!(arrears("principal::A"), Some(40.0));
        assert_eq!(result.flows["fees::A"].accrued_interest.amount(), 0.0);
    }
}

#[test]
fn delayed_principal_settlement_does_not_reduce_economic_balance_twice() {
    let (mut state, mut flows) = loans(&["loan"], 100);
    let economic_period = reporting_period("2025D090..2025D090");
    flows.get_mut("loan").expect("loan").debt_balance = usd(90);
    state
        .set_period_principal_flows("loan", &economic_period, Vec::new())
        .expect("economic movement without cash");
    let first = run_waterfall(
        &context_for(&economic_period, &[("cash", 0.0)]),
        &WaterfallSpec::default(),
        &mut state,
        &flows,
    )
    .expect("principal date");
    assert_eq!(first.flows["loan"].debt_balance.amount(), 90.0);
    assert_eq!(first.flows["loan"].principal_payment.amount(), 0.0);

    state.advance_period();
    let cash_period = reporting_period("2025D091..2025D091");
    flows.get_mut("loan").expect("loan").principal_payment = usd(10);
    state
        .set_period_principal_flows(
            "loan",
            &cash_period,
            vec![PrincipalClaim::at_par(
                date!(2025 - 04 - 01),
                date!(2025 - 03 - 31),
                usd(10),
            )],
        )
        .expect("delayed cash claim");
    let second = run_waterfall(
        &context_for(&cash_period, &[("cash", 10.0)]),
        &WaterfallSpec::default(),
        &mut state,
        &flows,
    )
    .expect("cash settlement");
    assert_eq!(second.flows["loan"].debt_balance.amount(), 90.0);
    assert_eq!(second.flows["loan"].principal_payment.amount(), 10.0);
}

#[test]
fn delayed_settlement_remains_payable_after_economic_principal_is_swept() {
    let (mut state, mut flows) = loans(&["loan"], 90);
    let period = reporting_period("2025D091..2025D091");
    let loan = flows.get_mut("loan").expect("loan");
    loan.debt_balance = usd(90);
    loan.principal_payment = usd(10);
    state
        .set_period_principal_flows(
            "loan",
            &period,
            vec![PrincipalClaim::at_par(
                date!(2025 - 04 - 01),
                date!(2025 - 03 - 31),
                usd(10),
            )],
        )
        .expect("delayed cash claim");
    let spec = WaterfallSpec {
        priority_of_payments: vec![
            PaymentPriority::Fees,
            PaymentPriority::Interest,
            PaymentPriority::Sweep,
            PaymentPriority::Amortization,
            PaymentPriority::Equity,
        ],
        ecf_sweep: Some(sweep(1.0, None)),
        ..Default::default()
    };
    let result = run_waterfall(
        &context_for(&period, &[("cash", 100.0), ("ebitda", 100.0)]),
        &spec,
        &mut state,
        &flows,
    )
    .expect("prepay economic balance then settle dated claim");
    assert_eq!(result.flows["loan"].principal_payment.amount(), 100.0);
    assert_eq!(result.flows["loan"].debt_balance.amount(), 0.0);
    assert_eq!(result.equity_distribution.expect("residual").amount(), 0.0);
    assert!(state.principal_shortfall.is_empty());
}

#[test]
fn early_unpaid_principal_is_carried_without_creating_debt_before_its_economic_date() {
    let (mut state, mut flows) = loans(&["loan"], 100);
    let cash_period = reporting_period("2025D087..2025D087");
    let loan = flows.get_mut("loan").expect("loan");
    loan.debt_balance = usd(100);
    loan.principal_payment = usd(10);
    state
        .set_period_principal_flows(
            "loan",
            &cash_period,
            vec![PrincipalClaim::at_par(
                date!(2025 - 03 - 28),
                date!(2025 - 04 - 02),
                usd(10),
            )],
        )
        .expect("early cash claim");
    let first = run_waterfall(
        &context_for(&cash_period, &[("cash", 0.0)]),
        &WaterfallSpec::default(),
        &mut state,
        &flows,
    )
    .expect("unpaid early cash claim");
    assert_eq!(first.flows["loan"].debt_balance.amount(), 100.0);
    assert_eq!(state.principal_shortfall["loan"][0].amount, usd(10));

    state.advance_period();
    let economic_period = reporting_period("2025D092..2025D092");
    let loan = flows.get_mut("loan").expect("loan");
    loan.debt_balance = usd(90);
    loan.principal_payment = usd(0);
    state
        .set_period_principal_flows("loan", &economic_period, Vec::new())
        .expect("economic date of carried claim");
    let second = run_waterfall(
        &context_for(&economic_period, &[("cash", 10.0)]),
        &WaterfallSpec::default(),
        &mut state,
        &flows,
    )
    .expect("settle carried claim after economic date");
    assert_eq!(second.flows["loan"].debt_balance.amount(), 90.0);
    assert_eq!(second.flows["loan"].principal_payment.amount(), 10.0);
    assert!(state.principal_shortfall.is_empty());
}

#[test]
fn contractual_pik_follows_its_economic_date_without_double_capitalization() {
    let (mut state, mut flows) = loans(&["loan"], 100);
    let economic_period = reporting_period("2025D090..2025D090");
    flows.get_mut("loan").expect("loan").debt_balance = usd(110);
    state
        .set_period_principal_flows("loan", &economic_period, Vec::new())
        .expect("PIK economic date");
    let first = run_waterfall(
        &context_for(&economic_period, &[("cash", 0.0)]),
        &WaterfallSpec::default(),
        &mut state,
        &flows,
    )
    .expect("economic PIK capitalization");
    assert_eq!(first.flows["loan"].debt_balance.amount(), 110.0);

    state.advance_period();
    let payment_period = reporting_period("2025D091..2025D091");
    flows.get_mut("loan").expect("loan").interest_expense_pik = usd(10);
    state
        .set_period_principal_flows("loan", &payment_period, Vec::new())
        .expect("later PIK reporting date");
    let second = run_waterfall(
        &context_for(&payment_period, &[("cash", 0.0)]),
        &WaterfallSpec::default(),
        &mut state,
        &flows,
    )
    .expect("PIK already capitalized");
    assert_eq!(second.flows["loan"].debt_balance.amount(), 110.0);
    assert_eq!(second.flows["loan"].interest_expense_pik.amount(), 10.0);
}

#[test]
fn advance_principal_cannot_be_repaid_again_before_its_economic_date() {
    for (initial_cash, later_payment) in [(5, 95), (10, 90)] {
        let (mut state, mut flows) = loans(&["loan"], 100);
        let first_period = reporting_period("2025D087..2025D087");
        let loan = flows.get_mut("loan").expect("loan");
        loan.debt_balance = usd(100);
        loan.principal_payment = usd(10);
        state
            .set_period_principal_flows(
                "loan",
                &first_period,
                vec![PrincipalClaim::at_par(
                    date!(2025 - 03 - 28),
                    date!(2025 - 04 - 02),
                    usd(10),
                )],
            )
            .expect("advance settlement");
        let first = run_waterfall(
            &context_for(&first_period, &[("cash", initial_cash as f64)]),
            &WaterfallSpec::default(),
            &mut state,
            &flows,
        )
        .expect("partially or fully paid advance principal");
        assert_eq!(first.flows["loan"].debt_balance.amount(), 100.0);
        assert_eq!(first.flows["loan"].principal_payment, usd(initial_cash));

        state.advance_period();
        let middle_period = reporting_period("2025D091..2025D091");
        flows.get_mut("loan").expect("loan").principal_payment = usd(0);
        state
            .set_period_principal_flows("loan", &middle_period, Vec::new())
            .expect("economic date still in the future");
        let spec = waterfall_with_sweep(1.0);
        let middle = run_waterfall(
            &context_for(&middle_period, &[("cash", 100.0), ("ebitda", 100.0)]),
            &spec,
            &mut state,
            &flows,
        )
        .expect("sweep only principal not already settled in cash");
        assert_eq!(middle.flows["loan"].principal_payment, usd(later_payment));
        assert_eq!(middle.flows["loan"].debt_balance.amount(), 10.0);
        assert_eq!(
            middle.equity_distribution.expect("residual"),
            usd(initial_cash)
        );
        assert!(state.principal_shortfall.is_empty());

        state.advance_period();
        let final_period = reporting_period("2025D092..2025D092");
        flows.get_mut("loan").expect("loan").debt_balance = usd(0);
        state
            .set_period_principal_flows("loan", &final_period, Vec::new())
            .expect("economic date of already settled principal");
        let last = run_waterfall(
            &context_for(&final_period, &[("cash", 100.0), ("ebitda", 100.0)]),
            &spec,
            &mut state,
            &flows,
        )
        .expect("retire the advance-payment timing item");
        assert_eq!(last.flows["loan"].principal_payment.amount(), 0.0);
        assert_eq!(last.flows["loan"].debt_balance.amount(), 0.0);
        assert!(state.principal_advance_payments.is_empty());
    }
}

#[test]
fn residual_rebuild_reserves_due_principal_ahead_of_future_installments() {
    for (initial_cash, sweep_first, ebitda, later_payment) in
        [(100, false, 100.0, 0), (75, true, 50.0, 25)]
    {
        let (mut state, mut flows) = loans(&["loan"], 100);
        let schedule = CashFlowSchedule::from_flows(
            vec![
                {
                    let cash = usd(50);
                    CashFlowParams::new(
                        date!(2025 - 04 - 04),
                        None,
                        cash,
                        CFKind::Amortization,
                        0.0,
                        None,
                    )
                    .with_principal(cash.checked_neg(), date!(2025 - 04 - 02))
                    .build()
                    .expect("valid cashflow")
                },
                {
                    let cash = usd(50);
                    CashFlowParams::new(
                        date!(2025 - 03 - 31),
                        None,
                        cash,
                        CFKind::Amortization,
                        0.0,
                        None,
                    )
                    .with_principal(cash.checked_neg(), date!(2025 - 04 - 03))
                    .build()
                    .expect("valid cashflow")
                },
            ],
            Some(finstack_quant_cashflows::builder::Opening {
                opening_date: time::macros::date!(2025 - 01 - 01),
                balance: finstack_quant_core::money::Money::new(100.0, Currency::USD)
                    .expect("principal"),
                through_date: time::macros::date!(2025 - 12 - 31),
            }),
            CashFlowMeta {
                issue_date: Some(date!(2025 - 01 - 01)),
                ..finstack_quant_cashflows::builder::CashFlowMeta::new(
                    finstack_quant_cashflows::builder::CashflowRepresentation::Contractual,
                )
            },
        )
        .expect("valid schedule fixture");
        state.residual_schedules.insert("loan".into(), schedule);
        let first_period = reporting_period("2025D090..2025D090");
        let loan = flows.get_mut("loan").expect("loan");
        loan.debt_balance = usd(100);
        loan.principal_payment = usd(50);
        state
            .set_period_principal_flows(
                "loan",
                &first_period,
                vec![PrincipalClaim::at_par(
                    date!(2025 - 03 - 31),
                    date!(2025 - 04 - 03),
                    usd(50),
                )],
            )
            .expect("advance is economically later than the other installment");
        let mut spec = waterfall_with_sweep(1.0);
        if sweep_first {
            spec.priority_of_payments = vec![
                PaymentPriority::Fees,
                PaymentPriority::Interest,
                PaymentPriority::Sweep,
                PaymentPriority::Amortization,
                PaymentPriority::Equity,
            ];
        }

        let first = run_waterfall(
            &context_for(
                &first_period,
                &[("cash", initial_cash as f64), ("ebitda", ebitda)],
            ),
            &spec,
            &mut state,
            &flows,
        )
        .expect("settle advance and prepay remaining debt");
        assert_eq!(first.flows["loan"].principal_payment, usd(initial_cash));
        assert_eq!(first.flows["loan"].debt_balance.amount(), 50.0);
        // The advance paid on 31 March becomes effective on 3 April, so 50
        // is still outstanding in between.
        let balance_before_advance = usd(50);

        state.advance_period();
        let middle_period = reporting_period("2025D092..2025D092");
        let loan = flows.get_mut("loan").expect("loan");
        loan.debt_balance = balance_before_advance;
        loan.principal_payment = usd(0);
        state
            .set_period_principal_flows("loan", &middle_period, Vec::new())
            .expect("no cash due before the retained advance date");
        let middle = run_waterfall(
            &context_for(&middle_period, &[("cash", 0.0)]),
            &WaterfallSpec::default(),
            &mut state,
            &flows,
        )
        .expect("reserved advance reconciles with rebuilt economic principal");
        assert_eq!(middle.flows["loan"].debt_balance.amount(), 50.0);
        assert_eq!(middle.flows["loan"].principal_payment.amount(), 0.0);
        if sweep_first {
            assert_eq!(state.principal_shortfall["loan"][0].amount, usd(25));
        }

        state.advance_period();
        let last_period = reporting_period("2025D093..2025D093");
        flows.get_mut("loan").expect("loan").debt_balance = usd(0);
        state
            .set_period_principal_flows("loan", &last_period, Vec::new())
            .expect("protected installment becomes economically effective");
        let last = run_waterfall(
            &context_for(&last_period, &[("cash", 25.0)]),
            &WaterfallSpec::default(),
            &mut state,
            &flows,
        )
        .expect("settle any carried arrears without duplicating principal");
        assert_eq!(last.flows["loan"].debt_balance.amount(), 0.0);
        assert_eq!(last.flows["loan"].principal_payment, usd(later_payment));
        assert!(state.principal_shortfall.is_empty());
        assert!(state.principal_advance_payments.is_empty());
    }
}

// Dated principal claims, arrears and advance reserves (STATEMENTS-CAPITAL-004)

fn amortize_then_sweep() -> WaterfallSpec {
    WaterfallSpec {
        priority_of_payments: vec![
            PaymentPriority::Fees,
            PaymentPriority::Interest,
            PaymentPriority::Amortization,
            PaymentPriority::Sweep,
            PaymentPriority::Equity,
        ],
        ecf_sweep: Some(sweep(1.0, None)),
        ..Default::default()
    }
}

/// The record's example: a 20 reduction effective 31 March on a 100 loan is
/// due on 15 April. Outstanding principal is 80 from 31 March whatever
/// happens to the cash; the missed cash is arrears until it is paid.
#[test]
fn a_reduction_takes_effect_on_its_date_and_missed_cash_is_arrears() {
    let (mut state, mut flows) = loans(&["loan"], 80);
    let april = reporting_period("2025M04..2025M04");
    let loan = flows.get_mut("loan").expect("loan");
    loan.debt_balance = usd(80);
    loan.principal_payment = usd(20);
    let claim = PrincipalClaim::at_par(date!(2025 - 04 - 15), date!(2025 - 03 - 31), usd(20));
    let claim_id = claim.id.clone();
    state
        .set_period_principal_flows("loan", &april, vec![claim])
        .expect("claim due in April");

    // April has 5 of cash: a partial payment on the due date.
    let paid = run_waterfall(
        &context_for(&april, &[("cash", 5.0)]),
        &WaterfallSpec::default(),
        &mut state,
        &flows,
    )
    .expect("partial payment");
    let loan = &paid.flows["loan"];
    assert_eq!(loan.principal_payment.amount(), 5.0);
    assert_eq!(loan.debt_balance.amount(), 80.0);
    assert_eq!(loan.principal_arrears, Some(usd(15)));
    let carried = &state.principal_shortfall["loan"][0];
    assert_eq!(carried.id, claim_id);
    assert_eq!((carried.amount, carried.face), (usd(15), usd(15)));
    assert_eq!(carried.payments.len(), 1);
    assert_eq!(carried.payments[0].date, date!(2025 - 04 - 15));
    assert_eq!(carried.payments[0].amount, usd(5));

    // May pays the arrears late. The claim keeps its identity and dates, and
    // settling it does not reduce the 80 again.
    state.advance_period();
    let may = reporting_period("2025M05..2025M05");
    let loan = flows.get_mut("loan").expect("loan");
    loan.principal_payment = usd(0);
    state
        .set_period_principal_flows("loan", &may, Vec::new())
        .expect("nothing new due");
    let settled = run_waterfall(
        &context_for(&may, &[("cash", 100.0)]),
        &WaterfallSpec::default(),
        &mut state,
        &flows,
    )
    .expect("late payment");
    let loan = &settled.flows["loan"];
    assert_eq!(loan.principal_payment.amount(), 15.0);
    assert_eq!(loan.debt_balance.amount(), 80.0);
    assert_eq!(loan.principal_arrears, Some(usd(0)));
    assert!(state.principal_shortfall.is_empty());
    assert_eq!(
        settled.equity_distribution.expect("residual").amount(),
        85.0
    );
}

/// Cash paid before its reduction takes effect is reserved: the face stays
/// in outstanding principal until the effective date and cannot be prepaid
/// a second time.
#[test]
fn principal_paid_ahead_is_reserved_until_its_effective_date() {
    let (mut state, mut flows) = loans(&["loan"], 100);
    let march = reporting_period("2025M03..2025M03");
    let loan = flows.get_mut("loan").expect("loan");
    loan.debt_balance = usd(100);
    loan.principal_payment = usd(10);
    state
        .set_period_principal_flows(
            "loan",
            &march,
            vec![PrincipalClaim::at_par(
                date!(2025 - 03 - 20),
                date!(2025 - 04 - 10),
                usd(10),
            )],
        )
        .expect("early cash claim");
    let first = run_waterfall(
        &context_for(&march, &[("cash", 500.0), ("ebitda", 500.0)]),
        &amortize_then_sweep(),
        &mut state,
        &flows,
    )
    .expect("pay ahead, then sweep");
    let loan = &first.flows["loan"];
    // 10 scheduled and 90 swept: the reserved 10 cannot be swept as well.
    assert_eq!(loan.scheduled_principal, Some(usd(10)));
    assert_eq!(loan.sweep_prepayment, Some(usd(90)));
    assert_eq!(loan.principal_advance_reserve, Some(usd(10)));
    assert_eq!(loan.debt_balance.amount(), 10.0);
    assert_eq!(state.principal_advance_payments["loan"][0].face, usd(10));

    // On 10 April the reduction takes effect: the schedule closes at zero
    // and the reserve is released without any further cash.
    state.advance_period();
    let april = reporting_period("2025M04..2025M04");
    let loan = flows.get_mut("loan").expect("loan");
    loan.debt_balance = usd(0);
    loan.principal_payment = usd(0);
    state
        .set_period_principal_flows("loan", &april, Vec::new())
        .expect("nothing due");
    let second = run_waterfall(
        &context_for(&april, &[("cash", 500.0), ("ebitda", 500.0)]),
        &amortize_then_sweep(),
        &mut state,
        &flows,
    )
    .expect("effective date");
    let loan = &second.flows["loan"];
    assert_eq!(loan.principal_payment.amount(), 0.0);
    assert_eq!(loan.debt_balance.amount(), 0.0);
    assert_eq!(loan.principal_advance_reserve, Some(usd(0)));
    assert!(state.principal_advance_payments.is_empty());
}

/// Scheduled principal is always dated and reconciles exactly: nothing is
/// synthesized from an aggregate, and a claim list that misses the
/// contractual cash by a cent is rejected.
#[test]
fn scheduled_principal_needs_dated_claims_that_reconcile_exactly() {
    let (mut state, mut flows) = loans(&["loan"], 80);
    let april = reporting_period("2025M04..2025M04");
    let loan = flows.get_mut("loan").expect("loan");
    loan.debt_balance = usd(80);
    loan.principal_payment = usd(20);
    let context = context_for(&april, &[("cash", 100.0)]);

    let error = execute_waterfall(
        &context,
        &WaterfallSpec::default(),
        &mut state,
        &flows,
        &WaterfallRuntimeMeta {
            pool_currency: None,
            ..Default::default()
        },
    )
    .expect_err("no dated claims")
    .to_string();
    assert!(error.contains("no dated principal claims"), "{error}");

    let short = Money::new(19.99, Currency::USD).expect("money");
    state
        .set_period_principal_flows(
            "loan",
            &april,
            vec![PrincipalClaim::at_par(
                date!(2025 - 04 - 15),
                date!(2025 - 03 - 31),
                short,
            )],
        )
        .expect("claim");
    let error = execute_waterfall(
        &context,
        &WaterfallSpec::default(),
        &mut state,
        &flows,
        &WaterfallRuntimeMeta {
            pool_currency: None,
            ..Default::default()
        },
    )
    .expect_err("claims a cent short")
    .to_string();
    assert!(error.contains("do not reconcile"), "{error}");
    assert!(state.closing_balances.is_empty());
}

// Exact allocation, residual treatment and conservation (STATEMENTS-CAPITAL-006)

fn cents(value: i64) -> Money {
    Money::from_decimal(rust_decimal::Decimal::new(value, 2), Currency::USD)
}

fn no_equity() -> WaterfallSpec {
    WaterfallSpec {
        priority_of_payments: vec![
            PaymentPriority::Fees,
            PaymentPriority::Interest,
            PaymentPriority::Amortization,
        ],
        ..Default::default()
    }
}

/// The record's example: five cents across three equal two-cent claims pay
/// two, two and one by instrument id, whatever the row order, and the unpaid
/// cent is carried.
#[test]
fn five_cents_across_three_claims_are_paid_in_whole_cents_by_stable_id() {
    for order in [["a", "b", "c"], ["c", "a", "b"]] {
        let (mut state, mut flows) = interest_only_q1(&order, 100);
        for flow in flows.values_mut() {
            flow.interest_expense_cash = cents(2);
        }
        let result = run_waterfall(
            &context(&[("cash", 0.05)]),
            &WaterfallSpec::default(),
            &mut state,
            &flows,
        )
        .expect("five cents");
        let paid = |id: &str| result.flows[id].interest_expense_cash;
        assert_eq!(
            (paid("a"), paid("b"), paid("c")),
            (cents(2), cents(2), cents(1))
        );
        assert_eq!(result.flows["c"].interest_arrears, Some(cents(1)));
        assert_eq!(state.interest_shortfall["c"], cents(1));
        assert_eq!(result.equity_distribution, Some(cents(0)));
    }
}

/// Every unpaid amount is carried, however small: a claim below one cent
/// that goes unpaid is not noise.
#[test]
fn a_subcent_claim_that_goes_unpaid_is_carried_exactly() {
    let (mut state, mut flows) = interest_only_q1(&["loan"], 100);
    let tenth_of_a_cent = Money::from_decimal(rust_decimal::Decimal::new(1, 3), Currency::USD);
    flows.get_mut("loan").expect("loan").interest_expense_cash = tenth_of_a_cent;
    let result = run_waterfall(
        &context(&[("cash", 0.0)]),
        &WaterfallSpec::default(),
        &mut state,
        &flows,
    )
    .expect("no cash");
    assert_eq!(result.flows["loan"].interest_arrears, Some(tenth_of_a_cent));
    assert_eq!(state.interest_shortfall["loan"], tenth_of_a_cent);
    assert_eq!(result.warnings.len(), 1);
}

/// The record's example: a 15 residual is an equity distribution when
/// Equity is the terminal priority and retained cash when it is absent.
#[test]
fn the_residual_goes_to_equity_only_when_equity_is_the_terminal_priority() {
    for (spec, equity, retained) in [(WaterfallSpec::default(), 15, 0), (no_equity(), 0, 15)] {
        let (mut state, mut flows) = interest_only_q1(&["loan"], 100);
        flows.get_mut("loan").expect("loan").interest_expense_cash = usd(5);
        let result = run_waterfall(&context(&[("cash", 20.0)]), &spec, &mut state, &flows)
            .expect("residual");
        assert_eq!(result.equity_distribution, Some(usd(equity)));
        assert_eq!(result.retained_cash, Some(usd(retained)));
        assert_eq!(result.available_cash, Some(usd(20)));
    }
}

/// A negative pool is a funding shortfall: nothing is allocated and every
/// claim is carried.
#[test]
fn a_negative_pool_allocates_nothing_and_reports_the_shortfall() {
    let (mut state, mut flows) = interest_only_q1(&["loan"], 100);
    let loan = flows.get_mut("loan").expect("loan");
    loan.interest_expense_cash = usd(5);
    loan.fees = usd(2);
    let result = run_waterfall(
        &context(&[("cash", -10.0)]),
        &WaterfallSpec::default(),
        &mut state,
        &flows,
    )
    .expect("negative pool");
    assert_eq!(result.available_cash, Some(usd(0)));
    assert_eq!(result.equity_distribution, Some(usd(0)));
    assert_eq!(result.flows["loan"].interest_expense_cash, usd(0));
    assert_eq!(state.interest_shortfall["loan"], usd(5));
    assert_eq!(state.fee_shortfall["loan"], usd(2));
    // The funding shortfall and the two unpaid claims are all reported.
    assert_eq!(result.warnings.len(), 3);
}

/// The waterfall is evaluated without debt claims: the whole pool is
/// residual. Only a structure with no currency at all has nothing to run.
#[test]
fn a_debt_free_period_still_evaluates_the_pool() {
    let empty = IndexMap::new();
    let context = context(&[("cash", 40.0)]);
    let mut state = CapitalStructureState::new();

    let with_equity = execute_waterfall(
        &context,
        &WaterfallSpec::default(),
        &mut state,
        &empty,
        &WaterfallRuntimeMeta {
            pool_currency: Some(Currency::USD),
            ..Default::default()
        },
    )
    .expect("debt-free");
    assert_eq!(with_equity.available_cash, Some(usd(40)));
    assert_eq!(with_equity.equity_distribution, Some(usd(40)));
    assert_eq!(with_equity.retained_cash, Some(usd(0)));

    let retained = execute_waterfall(
        &context,
        &no_equity(),
        &mut state,
        &empty,
        &WaterfallRuntimeMeta {
            pool_currency: Some(Currency::USD),
            ..Default::default()
        },
    )
    .expect("debt-free, no equity");
    assert_eq!(retained.retained_cash, Some(usd(40)));

    let nothing = execute_waterfall(
        &context,
        &WaterfallSpec::default(),
        &mut state,
        &empty,
        &WaterfallRuntimeMeta {
            pool_currency: None,
            ..Default::default()
        },
    )
    .expect("no currency");
    assert!(nothing.available_cash.is_none() && nothing.equity_distribution.is_none());

    // Zero claims on existing instruments run the same way.
    let (mut state, flows) = interest_only_q1(&["loan"], 100);
    let result =
        run_waterfall(&context, &WaterfallSpec::default(), &mut state, &flows).expect("no claims");
    assert_eq!(result.equity_distribution, Some(usd(40)));
}

/// Allocatable cash reconciles exactly to what was paid plus the residual,
/// and each instrument's payment does not depend on the order of the rows.
#[test]
fn allocation_is_exact_and_independent_of_row_order() {
    let claims = [
        ("alpha", 94_892_500_i64, 13_556_071, 72_813_815),
        ("beta", 14_753_112, 2_107_587, 11_320_498),
        ("gamma", 333, 47, 256),
    ];
    let mut by_order = Vec::new();
    for order in [[0, 1, 2], [2, 1, 0], [1, 2, 0]] {
        let ids: Vec<&str> = order.iter().map(|index| claims[*index].0).collect();
        let (mut state, mut flows) = interest_only_q1(&ids, 1_000_000_000);
        for (id, amount, fee, _) in claims {
            let flow = flows.get_mut(id).expect("loan");
            flow.interest_expense_cash = cents(amount);
            flow.fees = cents(fee);
        }
        let result = run_waterfall(
            &context(&[("cash", 997_982.74)]),
            &WaterfallSpec::default(),
            &mut state,
            &flows,
        )
        .expect("short cash");
        // Exact rational quotas on 84,134,569 cents after fees, largest remainders first.
        assert_eq!(result.available_cash, Some(cents(99_798_274)));
        assert_eq!(result.equity_distribution, Some(usd(0)));
        for (id, _, fee, paid) in claims {
            let flow = &result.flows[id];
            assert_eq!(flow.fees, cents(fee));
            assert_eq!(flow.interest_expense_cash, cents(paid));
            assert_eq!(flow.principal_payment, usd(0));
        }
        by_order.push(claims.map(|(id, ..)| {
            (
                result.flows[id].fees,
                result.flows[id].interest_expense_cash,
            )
        }));
    }
    assert_eq!(by_order[0], by_order[1]);
    assert_eq!(by_order[0], by_order[2]);
}

// Agreement-defined prepayments and ECF sweeps (STATEMENTS-CAPITAL-007)

use crate::capital_structure::{EcfTerm, FacilitySelection, PrepaymentOutcome, PrepaymentSpec};

fn input(expression: &str) -> EcfTerm {
    EcfTerm::Input {
        expression: expression.into(),
    }
}

fn elected_sweep(facilities: FacilitySelection) -> WaterfallSpec {
    WaterfallSpec {
        priority_of_payments: vec![
            PaymentPriority::Fees,
            PaymentPriority::Interest,
            PaymentPriority::Amortization,
            PaymentPriority::Sweep,
        ],
        ecf_sweep: Some(EcfSweepSpec {
            cash_measure: "measure".into(),
            deductions: vec![input("capex"), input("taxes")],
            credits: Vec::new(),
            sweep_fraction: 0.5,
            facilities,
            payment_lag_days: None,
            step_down: None,
            price: None,
        }),
        ..Default::default()
    }
}

/// The record's example: a cash measure of 95 with 35 of elected deductions
/// is 60 of ECF, and a 50% sweep requests 30. With 22 in the pool and 18 of
/// eligible principal after reserves, 18 is paid and 4 stays in the pool.
#[test]
fn the_sweep_pays_the_least_of_its_request_the_cash_and_eligible_principal() {
    // 28 outstanding, of which 10 was paid ahead of its reduction and is
    // reserved: 18 is eligible.
    let (mut state, mut flows) = loans(&["loan"], 28);
    let march = reporting_period("2025M03..2025M03");
    flows.get_mut("loan").expect("loan").debt_balance = usd(28);
    state.principal_advance_payments.insert(
        "loan".into(),
        vec![PrincipalClaim::at_par(
            date!(2025 - 02 - 20),
            date!(2025 - 04 - 10),
            usd(10),
        )],
    );
    state
        .set_period_principal_flows("loan", &march, Vec::new())
        .expect("nothing due");
    let result = run_waterfall(
        &context_for(
            &march,
            &[
                ("cash", 22.0),
                ("measure", 95.0),
                ("capex", 25.0),
                ("taxes", 10.0),
            ],
        ),
        &elected_sweep(FacilitySelection::AllEligible),
        &mut state,
        &flows,
    )
    .expect("sweep");

    assert_eq!(
        result.prepayments,
        [PrepaymentOutcome {
            kind: PaymentPriority::Sweep,
            requested: usd(30),
            paid: usd(18),
            unpaid: usd(12),
            carried: Money::from((0_i64, Currency::USD)),
            premium: usd(0),
            not_callable: Vec::new(),
        }]
    );
    assert_eq!(result.flows["loan"].sweep_prepayment, Some(usd(18)));
    assert_eq!(result.flows["loan"].debt_balance, usd(10));
    // No Equity priority: the 4 left in the pool is retained.
    assert_eq!(result.retained_cash, Some(usd(4)));
    // The unpaid request is reported, not carried as arrears.
    assert!(state.principal_shortfall.is_empty());
}

/// Nothing is deducted unless the agreement elects it: the paid debt
/// service terms are the amounts the earlier priorities actually allocated.
#[test]
fn deductions_and_credits_are_only_the_elected_terms() {
    let run = |deductions: Vec<EcfTerm>, credits: Vec<EcfTerm>| {
        let (mut state, mut flows) = loans(&["loan"], 1_000);
        let loan = flows.get_mut("loan").expect("loan");
        loan.interest_expense_cash = usd(10);
        loan.fees = usd(2);
        loan.principal_payment = usd(8);
        loan.debt_balance = usd(992);
        state
            .set_period_principal_flows("loan", &q1_2025(), vec![march_claim(8)])
            .expect("Q1 claim");
        let mut spec = elected_sweep(FacilitySelection::AllEligible);
        let sweep = spec.ecf_sweep.as_mut().expect("sweep");
        sweep.deductions = deductions;
        sweep.credits = credits;
        sweep.sweep_fraction = 1.0;
        let result = run_waterfall(
            &context(&[("cash", 500.0), ("measure", 100.0), ("refund", 5.0)]),
            &spec,
            &mut state,
            &flows,
        )
        .expect("sweep");
        result.prepayments[0].requested
    };
    // No election: the measure alone, although 20 of debt service was paid.
    assert_eq!(run(Vec::new(), Vec::new()), usd(100));
    assert_eq!(run(vec![EcfTerm::PaidCashInterest], Vec::new()), usd(90));
    assert_eq!(
        run(
            vec![
                EcfTerm::PaidCashInterest,
                EcfTerm::PaidFees,
                EcfTerm::PaidScheduledPrincipal
            ],
            vec![input("refund")]
        ),
        usd(85)
    );
    // A negative ECF requests nothing.
    assert_eq!(
        run(vec![input("measure"), input("refund")], Vec::new()),
        usd(0)
    );
}

/// Eligibility is elected: a named list repays only those facilities, and
/// `all_eligible` repays every one by class and pro rata.
#[test]
fn a_prepayment_repays_only_its_elected_facilities() {
    let mandatory = |facilities: FacilitySelection| WaterfallSpec {
        priority_of_payments: vec![
            PaymentPriority::Fees,
            PaymentPriority::Interest,
            PaymentPriority::Amortization,
            PaymentPriority::MandatoryPrepayment,
            PaymentPriority::Equity,
        ],
        mandatory_prepayment: Some(PrepaymentSpec {
            amount: "request".into(),
            facilities,
            price: None,
        }),
        ..Default::default()
    };
    let run = |facilities: FacilitySelection, request: f64| {
        let (mut state, flows) = interest_only_q1(&["term_loan", "revolver"], 100);
        run_waterfall(
            &context(&[("cash", 500.0), ("request", request)]),
            &mandatory(facilities),
            &mut state,
            &flows,
        )
    };

    let all = run(FacilitySelection::AllEligible, 60.0).expect("all eligible");
    assert_eq!(all.flows["term_loan"].mandatory_prepayment, Some(usd(30)));
    assert_eq!(all.flows["revolver"].mandatory_prepayment, Some(usd(30)));

    let named = run(FacilitySelection::Named(vec!["revolver".into()]), 60.0).expect("named");
    assert_eq!(named.flows["term_loan"].mandatory_prepayment, Some(usd(0)));
    assert_eq!(named.flows["revolver"].mandatory_prepayment, Some(usd(60)));
    // A request beyond the named facility's principal pays what is eligible.
    let capped = run(FacilitySelection::Named(vec!["revolver".into()]), 160.0).expect("capped");
    assert_eq!(
        capped.prepayments[0],
        PrepaymentOutcome {
            kind: PaymentPriority::MandatoryPrepayment,
            requested: usd(160),
            paid: usd(100),
            unpaid: usd(60),
            carried: Money::from((0_i64, Currency::USD)),
            premium: usd(0),
            not_callable: Vec::new(),
        }
    );
    assert_eq!(capped.flows["term_loan"].debt_balance, usd(100));

    // A negative request and an unknown facility are errors.
    let error = run(FacilitySelection::AllEligible, -5.0)
        .expect_err("negative request")
        .to_string();
    assert!(error.contains("negative"), "{error}");
    let error = run(FacilitySelection::Named(vec!["ghost".into()]), 5.0)
        .expect_err("unknown facility")
        .to_string();
    assert!(error.contains("'ghost'"), "{error}");
}

/// Each prepayment and its priority are supplied together, a zero-percentage
/// sweep included; an empty or repeated facility list and sizing inputs that
/// read a same-period `cs` output are rejected.
#[test]
fn prepayment_elections_are_validated_before_any_period() {
    let mut zero = elected_sweep(FacilitySelection::AllEligible);
    zero.ecf_sweep.as_mut().expect("sweep").sweep_fraction = 0.0;
    zero.validate()
        .expect("a zero-percentage sweep with its priority");
    zero.priority_of_payments
        .retain(|p| *p != PaymentPriority::Sweep);
    assert!(zero.validate().is_err());
    let mut missing = elected_sweep(FacilitySelection::AllEligible);
    missing.ecf_sweep = None;
    assert!(missing.validate().is_err());

    for facilities in [
        FacilitySelection::Named(Vec::new()),
        FacilitySelection::Named(vec!["a".into(), "a".into()]),
    ] {
        assert!(elected_sweep(facilities).validate().is_err());
    }

    let mut reads_output = elected_sweep(FacilitySelection::AllEligible);
    reads_output.ecf_sweep.as_mut().expect("sweep").deductions =
        vec![input("cs.interest_expense_cash.total")];
    let error = reads_output
        .validate()
        .expect_err("cs deduction")
        .to_string();
    assert!(error.contains("cs.interest_expense_cash.total"), "{error}");
    assert!(error.contains("ecf_sweep"), "{error}");

    // The wire form is explicit.
    let spec: EcfSweepSpec = serde_json::from_value(serde_json::json!({
        "cash_measure": "ebitda",
        "deductions": [{"type": "input", "expression": "capex"}, {"type": "paid_cash_interest"}],
        "sweep_fraction": 0.5,
        "facilities": {"named": ["TL"]}
    }))
    .expect("explicit sweep");
    assert_eq!(spec.facilities, FacilitySelection::Named(vec!["TL".into()]));
    assert!(
        serde_json::from_value::<EcfSweepSpec>(serde_json::json!({
            "cash_measure": "ebitda", "sweep_fraction": 0.5
        }))
        .is_err(),
        "the eligible facilities must be elected"
    );
    let all: FacilitySelection =
        serde_json::from_value(serde_json::json!("all_eligible")).expect("all");
    assert_eq!(all, FacilitySelection::AllEligible);
}
