//! Regression coverage for capital-structure review findings.
#![allow(clippy::expect_used, clippy::unwrap_used)]

use crate::capital_structure::waterfall::run_waterfall;
use finstack_quant_cashflows::CashflowScheduleSource;
use finstack_quant_cashflows::builder::{
    AmortizationSpec, CashFlowMeta, CashFlowSchedule, CouponType, FloatingRateSpec, RateSpec,
};
use finstack_quant_core::cashflow::CFKind;
use finstack_quant_core::cashflow::CashFlowParams;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::PeriodId;
use finstack_quant_core::dates::{Date, DayCount, StubKind, build_periods};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::{DiscountCurve, ForwardCurve};
use finstack_quant_core::money::Money;
use finstack_quant_core::types::{CurveId, InstrumentId, Rate};
use finstack_quant_statements::builder::ModelBuilder;
use finstack_quant_statements::capital_structure::{
    CapitalStructureState, CashflowBreakdown, EcfSweepSpec, PaymentPriority, PikToggleSpec,
    WaterfallSpec, calculate_period_flows,
};
use finstack_quant_statements::evaluator::EvaluationContext;
use finstack_quant_statements::evaluator::Evaluator;
use finstack_quant_statements::types::FinancialStatementInstrument;
use finstack_quant_statements::types::{AmountOrScalar, NodeId};
use finstack_quant_valuations::instruments::PayReceive;
use finstack_quant_valuations::instruments::fixed_income::bond::Bond;
use finstack_quant_valuations::instruments::fixed_income::loan_terms::DrawEvent;
use finstack_quant_valuations::instruments::fixed_income::term_loan::{
    CommitmentFeeBase, DdtlSpec, OidPolicy, TermLoan,
};
use indexmap::IndexMap;
use rust_decimal::Decimal;
use std::sync::Arc;
use time::macros::date;

fn swap_market(forward_rate: f64) -> MarketContext {
    let as_of = date!(2025 - 01 - 01);
    let discount = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .knots([(0.0, 1.0), (5.0, 0.90)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("valid discount curve");
    let forward = ForwardCurve::flat("USD-SOFR-3M", as_of, forward_rate, DayCount::Act360)
        .expect("valid signed forward curve");
    MarketContext::new()
        .insert(discount)
        .expect("insert market curve")
        .insert(forward)
        .expect("insert market curve")
}

#[test]
fn declared_swap_kind_nets_negative_rates_and_zero_fixed_legs() {
    let as_of = date!(2025 - 01 - 01);
    let period = build_periods("2025..2025", None)
        .expect("annual period")
        .into_periods()
        .remove(0);
    // Independent Decimal worksheet, USD. A 100,000 swap has one
    // semiannual 30/360 fixed payment and three Act/360 payments in 2025.
    // The flat curve quotes a continuous rate r. The term fixings settle
    // Jan 6, Apr 3 and Jul 3. Index tenors d are 91, 91, 92 days, versus
    // coupon spans a of 90, 91, 92. Each floating payment before applying
    // the holder sign is 100,000 × (exp(r d/360) - 1) × a/d.
    // Allow 1e-9 USD for binary64 projection and aggregation noise.
    let pay_negative = [249.68429384547045, 252.45856377708677, 255.2292903344904];
    let receive_negative = [-249.68429384547045, -252.45856377708677, -255.2292903344904];
    let receive_positive = [250.31623862640748, 253.09753016670092, 255.88237710967846];
    for (
        side,
        fixed_rate,
        forward_rate,
        fixed,
        floating,
        expected_expense,
        expected_income,
        equity,
    ) in [
        (
            PayReceive::Receive,
            0.01,
            -0.01,
            500.,
            pay_negative,
            0.,
            1257.3721479570477,
            10000.,
        ),
        (
            PayReceive::Pay,
            0.01,
            -0.01,
            -500.,
            receive_negative,
            1257.3721479570477,
            0.,
            8742.627852042953,
        ),
        (
            PayReceive::Receive,
            0.,
            -0.01,
            0.,
            pay_negative,
            0.,
            757.3721479570477,
            10000.,
        ),
        (
            PayReceive::Pay,
            0.,
            -0.01,
            0.,
            receive_negative,
            757.3721479570477,
            0.,
            9242.627852042953,
        ),
        (
            PayReceive::Pay,
            -0.02,
            0.01,
            1000.,
            receive_positive,
            0.,
            1759.296145902787,
            10000.,
        ),
    ] {
        let swap = crate::rates_support::usd_irs_swap(
            "IRS".into(),
            Money::from((100_000_i64, Currency::USD)),
            fixed_rate,
            as_of,
            date!(2027 - 01 - 01),
            side,
        )
        .expect("canonical signed IRS");
        let market = swap_market(forward_rate);
        let raw = swap
            .raw_cashflow_schedule(&market, as_of)
            .expect("raw IRS schedule");
        for (kind, date, expected) in [
            (CFKind::Floating, date!(2025 - 04 - 01), floating[0]),
            (CFKind::Fixed, date!(2025 - 07 - 01), fixed),
            (CFKind::Floating, date!(2025 - 07 - 01), floating[1]),
            (CFKind::Floating, date!(2025 - 10 - 01), floating[2]),
        ] {
            let row = raw
                .get_flows()
                .iter()
                .find(|flow| flow.get_date() == date && flow.get_kind() == kind)
                .expect("dated swap coupon");
            let amount = row.get_amount().amount();
            assert!(
                (amount - expected).abs() < 1e-9,
                "{date} {kind:?}: {amount} vs {expected}"
            );
        }
        // The two legs have the same sign throughout this contract, so
        // opposite-sign inference alone could not recognize the hedge.
        if fixed_rate != 0.0 {
            for row in raw.get_flows() {
                assert_eq!(row.get_amount().amount().signum(), fixed.signum());
            }
        }

        let (flows, closing, funding) =
            calculate_period_flows(&swap, &period, swap.notional, &market, as_of, None)
                .expect("declared IRS period flows");
        assert_eq!(closing.amount(), 0.0);
        assert_eq!(funding.amount(), 0.0);
        assert_eq!(flows.debt_balance.amount(), 0.0);
        assert_eq!(flows.accrued_interest.amount(), 0.0);
        assert!((flows.interest_expense_cash.amount() - expected_expense).abs() < 1e-9);
        assert!((flows.interest_income_cash_or_zero().amount() - expected_income).abs() < 1e-9);

        // Explicit schedule dates still cannot turn a hedge notional into funding.
        let mut dated_meta = raw.get_meta().clone();
        dated_meta.issue_date = Some(period.get_start());
        let dated = CashFlowSchedule::from_flows(
            raw.get_flows().to_vec(),
            raw.get_opening().copied(),
            dated_meta,
        )
        .expect("valid schedule fixture");
        let (_, closing, funding) = calculate_period_flows(
            &swap,
            &period,
            Money::from((0_i64, Currency::USD)),
            &market,
            as_of,
            Some(crate::capital_structure::SuppliedSchedule::holder(&dated)),
        )
        .expect("dated hedge schedule");
        assert_eq!(closing.amount(), 0.0);
        assert_eq!(funding.amount(), 0.0);

        for waterfall in [false, true] {
            let mut builder = {
                let mut model_builder = ModelBuilder::new("signed-swap");
                model_builder.add_debt(
                    "IRS",
                    FinancialStatementInstrument::InterestRateSwap(swap.clone()),
                );
                model_builder
            };
            if waterfall {
                builder.waterfall(WaterfallSpec {
                    priority_of_payments: vec![
                        PaymentPriority::Fees,
                        PaymentPriority::Interest,
                        PaymentPriority::Amortization,
                        PaymentPriority::Equity,
                    ],
                    ..Default::default()
                });
            }
            let model = {
                let mut model_builder_1 = builder;
                model_builder_1
                    .periods("2025..2025", None)
                    .expect("valid annual period");
                model_builder_1.value(
                    "cash",
                    &[(period.get_id(), AmountOrScalar::scalar(10_000.0))],
                );
                model_builder_1
                    .compute("balance", "cs.debt_balance.IRS")
                    .expect("hedge balance");
                model_builder_1
                    .compute("expense", "cs.interest_expense_cash.IRS")
                    .expect("expense formula");
                model_builder_1
                    .compute("income", "cs.interest_income.IRS")
                    .expect("income formula");
                model_builder_1
                    .build()
                    .expect("both swap sides are supported")
            };
            let result = Evaluator::new()
                .evaluate_with_market(
                    &model,
                    &market,
                    as_of,
                    crate::evaluator::ObservationCutoff::FullSnapshot,
                )
                .expect("signed IRS evaluation");
            assert_eq!(result.get("balance", &period.get_id()), Some(0.0));
            assert!(
                (result.get("expense", &period.get_id()).expect("expense") - expected_expense)
                    .abs()
                    < 1e-9,
                "side={side:?}, fixed={fixed_rate}, forward={forward_rate}, waterfall={waterfall}"
            );
            assert!(
                (result.get("income", &period.get_id()).expect("income") - expected_income).abs()
                    < 1e-9
            );
            if waterfall {
                let cashflows = result.cs_cashflows.expect("capital structure");
                assert!(
                    (cashflows.equity_distribution[&period.get_id()].amount() - equity).abs()
                        < 1e-9
                );
            }
        }
    }
}

#[test]
fn canonical_negative_debt_coupons_are_income() {
    let as_of = date!(2025 - 01 - 01);
    let period = build_periods("2025..2025", None)
        .expect("annual period")
        .into_periods()
        .remove(0);
    let mut negative_loan = loan(as_of);
    let floating = FloatingRateSpec {
        index_id: "USD-SOFR-3M".into(),
        forward_curve_id: Some("USD-SOFR-3M".into()),
        spread_bp: Decimal::ZERO,
        gearing: Decimal::ONE,
        gearing_includes_spread: true,
        index_floor_bp: None,
        all_in_floor_bp: None,
        all_in_cap_bp: None,
        index_cap_bp: None,
        overnight_index_constraints: None,
        reset_lag_days: 0,
        fixing_calendar_id: None,
        compounding: finstack_quant_cashflows::builder::FloatingLegCompounding::Simple,
        overnight_basis: None,
        index_day_count: None,
    };
    negative_loan.rate = RateSpec::Floating(floating);
    let market = swap_market(-0.01);
    let spec = FinancialStatementInstrument::TermLoan(negative_loan);
    let instrument: finstack_quant_valuations::instruments::json_loader::InstrumentJson =
        spec.clone().into();
    let instrument = instrument.into_boxed().expect("valid negative-rate debt");
    let raw = instrument
        .raw_cashflow_schedule(&market, as_of)
        .expect("negative coupon schedule");
    // Decimal worksheet on $100, with continuous -1% projected to
    // 91, 91, 92 day term fixings and 90, 91, 92 day Act/360 accruals
    // as in the signed swap. Negative borrower coupons are income.
    for (date, coupon) in [
        (date!(2025 - 04 - 01), -0.24968429384547045),
        (date!(2025 - 07 - 01), -0.25245856377708675),
        (date!(2025 - 10 - 01), -0.2552292903344904),
    ] {
        let row = raw
            .get_flows()
            .iter()
            .find(|flow| {
                flow.get_date() == date
                    && matches!(flow.get_kind(), CFKind::Floating | CFKind::Stub)
            })
            .expect("dated coupon");
        assert!(
            (row.get_amount().amount() - coupon).abs() < 1e-9,
            "{date}: {}",
            row.get_amount().amount()
        );
    }
    let model = {
        let mut model_builder = ModelBuilder::new("negative-debt");
        model_builder.add_debt("DEBT", spec);
        model_builder
            .periods("2025..2025", None)
            .expect("annual period");
        model_builder
            .compute("expense", "cs.interest_expense_cash.DEBT")
            .expect("expense");
        model_builder
            .compute("income", "cs.interest_income.DEBT")
            .expect("income");
        model_builder.build().expect("negative-rate debt model")
    };
    let result = Evaluator::new()
        .evaluate_with_market(
            &model,
            &market,
            as_of,
            crate::evaluator::ObservationCutoff::FullSnapshot,
        )
        .expect("negative-rate debt evaluation");
    assert_eq!(result.get("expense", &period.get_id()), Some(0.0));
    assert!(
        (result.get("income", &period.get_id()).expect("income") - 0.7573721479570477).abs() < 1e-9
    );
}

#[test]
fn unmodeled_rate_option_schedule_is_rejected_explicitly() {
    let option = finstack_quant_valuations::instruments::rates::swaption::Swaption::example()
        .expect("canonical swaption fixture");
    let as_of = date!(2025 - 01 - 01);
    let period = build_periods("2025..2025", None)
        .expect("annual period")
        .into_periods()
        .remove(0);
    let error = calculate_period_flows(
        &option,
        &period,
        Money::from((0_i64, Currency::USD)),
        &MarketContext::new(),
        as_of,
        None,
    )
    .expect_err("unmodeled contingent payouts must not appear as zero income");
    assert!(
        error.to_string().contains(
            "no fixed contractual cashflow schedule before exercise and settlement determination"
        ),
        "unexpected error: {error}"
    );
    let model = {
        let mut model_builder = ModelBuilder::new("placeholder-option");
        model_builder.add_debt("OPTION", FinancialStatementInstrument::Swaption(option));
        model_builder
            .periods("2025..2025", None)
            .expect("annual period");
        model_builder.build().expect("valid model specification")
    };
    let error = Evaluator::new()
        .evaluate_with_market(
            &model,
            &MarketContext::new(),
            as_of,
            crate::evaluator::ObservationCutoff::FullSnapshot,
        )
        .expect_err("runtime must reject the unsupported payoff too");
    assert!(
        error.to_string().contains(
            "no fixed contractual cashflow schedule before exercise and settlement determination"
        ),
        "unexpected error: {error}"
    );
}

#[test]
fn pik_toggle_rejects_hedge_targets_and_keeps_explicit_debt_targets() {
    let as_of = date!(2025 - 01 - 01);
    let swap = crate::rates_support::usd_irs_swap(
        "IRS".into(),
        Money::from((100_000_i64, Currency::USD)),
        0.01,
        as_of,
        date!(2027 - 01 - 01),
        PayReceive::Pay,
    )
    .expect("canonical IRS");
    let waterfall = |targets| WaterfallSpec {
        priority_of_payments: vec![
            PaymentPriority::Fees,
            PaymentPriority::Interest,
            PaymentPriority::Amortization,
            PaymentPriority::Equity,
        ],
        pik_toggle: Some(PikToggleSpec {
            liquidity_metric: "cash".into(),
            threshold: 100.0,
            elections: Vec::<String>::into_iter(targets)
                .map(|instrument_id| crate::capital_structure::PikElectionSpec {
                    instrument_id,
                    pik_fraction: rust_decimal::Decimal::ONE,
                    min_coupon_periods: 0,
                    notice_days: 0,
                    pik_margin_step_bp: rust_decimal::Decimal::ZERO,
                })
                .collect(),
        }),
        ..Default::default()
    };
    for targets in [vec!["IRS".into()], Vec::new()] {
        let error = {
            let mut model_builder = ModelBuilder::new("hedge-pik");
            model_builder.add_debt(
                "IRS",
                FinancialStatementInstrument::InterestRateSwap(swap.clone()),
            );
            model_builder.waterfall(waterfall(targets.clone()));
            model_builder
                .periods("2025..2025", None)
                .expect("annual period");
            model_builder.value(
                "cash",
                &[(
                    PeriodId::annual(2025).expect("valid annual period"),
                    AmountOrScalar::scalar(10.0),
                )],
            );
            model_builder
                .build()
                .expect_err("hedge payments cannot become borrowing principal")
        };
        assert!(
            error.to_string().contains(if !targets.is_empty() {
                "not a term loan"
            } else {
                "must list each loan"
            }),
            "{error}"
        );
    }
    {
        let mut model_builder = ModelBuilder::new("debt-pik");
        model_builder.add_debt("TL", FinancialStatementInstrument::TermLoan(loan(as_of)));
        model_builder.waterfall(waterfall(vec!["TL".into()]));
        model_builder
            .periods("2025..2025", None)
            .expect("annual period");
        model_builder.value(
            "cash",
            &[(
                PeriodId::annual(2025).expect("valid annual period"),
                AmountOrScalar::scalar(10.0),
            )],
        );
        model_builder
            .build()
            .expect("explicit debt-only PIK target remains valid")
    };
}

fn loan(issue: Date) -> TermLoan {
    let mut loan = TermLoan::example().expect("valid term-loan example");
    loan.id = InstrumentId::new("TL");
    loan.notional_limit = Money::from((100_i64, Currency::USD));
    loan.issue_date = issue;
    loan.maturity = date!(2027 - 01 - 01);
    loan.stub = StubKind::ShortFront;
    loan.rate = RateSpec::Fixed {
        rate: rust_decimal::Decimal::new(0, 1),
    };
    loan.amortization = AmortizationSpec::None;
    loan
}

fn oid_loan(issue: Date, oid_bp: u32) -> TermLoan {
    let mut loan = loan(issue);
    loan.ddtl = Some(DdtlSpec {
        commitment: loan.notional_limit,
        availability_start: issue,
        availability_end: date!(2025 - 12 - 31),
        draws: vec![DrawEvent {
            date: issue,
            amount: loan.notional_limit,
        }],
        commitment_steps: vec![],
        usage_fee_bp: Decimal::ZERO,
        commitment_fee_bp: Decimal::ZERO,
        fee_base: CommitmentFeeBase::Undrawn,
        oid_policy: Some(OidPolicy::WithheldBp(Decimal::from(oid_bp))),
    });
    loan
}

fn no_funding_schedule(
    initial: f64,
    issue: Date,
    flows: Vec<finstack_quant_core::cashflow::CashFlow>,
) -> finstack_quant_core::Result<CashFlowSchedule> {
    CashFlowSchedule::from_flows(
        flows,
        Some(finstack_quant_cashflows::builder::Opening {
            opening_date: issue,
            balance: finstack_quant_core::money::Money::new(initial, Currency::USD)?,
            through_date: time::macros::date!(2035 - 12 - 31),
        }),
        CashFlowMeta {
            issue_date: Some(issue),
            ..finstack_quant_cashflows::builder::CashFlowMeta::new(
                finstack_quant_cashflows::builder::CashflowRepresentation::Contractual,
            )
        },
    )
}

fn empty_debt_context() -> (
    PeriodId,
    EvaluationContext,
    CapitalStructureState,
    IndexMap<String, CashflowBreakdown>,
) {
    let period = PeriodId::quarter(2025, 1).expect("valid quarter");
    let mut context = EvaluationContext::new(
        period,
        &finstack_quant_core::dates::build_periods("2025Q1..2025Q4", None).expect("2025 quarters"),
        Arc::new([(NodeId::new("cash"), 0)].into_iter().collect()),
        Arc::new(IndexMap::new()),
    );
    context.set_value("cash", 10.0).expect("known node");
    let mut state = CapitalStructureState::new();
    state
        .opening_balances
        .insert("TL".into(), Money::from((100_i64, Currency::USD)));
    state
        .set_period_principal_flows(
            "TL",
            &crate::capital_structure::waterfall::q1_2025(),
            Vec::new(),
        )
        .expect("no principal due");
    let mut flow = CashflowBreakdown::with_currency(Currency::USD);
    flow.debt_balance = Money::from((100_i64, Currency::USD));
    let flows = IndexMap::from([("TL".to_string(), flow)]);
    (period, context, state, flows)
}

fn ecf_sweep() -> EcfSweepSpec {
    EcfSweepSpec {
        cash_measure: "cash".into(),
        deductions: vec![
            crate::capital_structure::EcfTerm::PaidCashInterest,
            crate::capital_structure::EcfTerm::PaidFees,
            crate::capital_structure::EcfTerm::PaidScheduledPrincipal,
        ],
        credits: Vec::new(),
        sweep_fraction: 0.5,
        facilities: crate::capital_structure::FacilitySelection::Named(vec!["TL".into()]),
        payment_lag_days: None,
        step_down: None,
        price: None,
    }
}

#[test]
fn loan_issuance_is_funded_once_before_on_and_after_first_period_start() {
    let q1 = PeriodId::quarter(2025, 1).expect("valid quarter");
    let q2 = PeriodId::quarter(2025, 2).expect("valid quarter");
    for issue in [
        date!(2024 - 01 - 01),
        date!(2025 - 01 - 01),
        date!(2025 - 01 - 15),
    ] {
        for waterfall in [false, true] {
            let mut builder = {
                let mut model_builder = ModelBuilder::new("issuance");
                model_builder.add_debt("TL", FinancialStatementInstrument::TermLoan(loan(issue)));
                model_builder
            };
            if waterfall {
                builder.waterfall(WaterfallSpec::default());
            }
            let model = {
                let mut model_builder_1 = builder;
                model_builder_1
                    .periods("2025Q1..2025Q2", None)
                    .expect("valid periods");
                model_builder_1.value(
                    "cash",
                    &[
                        (q1, AmountOrScalar::scalar(10.0)),
                        (q2, AmountOrScalar::scalar(10.0)),
                    ],
                );
                model_builder_1
                    .compute("balance", "cs.debt_balance.TL")
                    .expect("valid capital-structure formula");
                model_builder_1.build().expect("valid model")
            };
            let results = Evaluator::new()
                .evaluate_with_market(
                    &model,
                    &MarketContext::new(),
                    date!(2025 - 01 - 01),
                    crate::evaluator::ObservationCutoff::FullSnapshot,
                )
                .expect("issuance evaluation");
            for period in [q1, q2] {
                assert_eq!(
                    results.get("balance", &period),
                    Some(100.0),
                    "issue={issue}, waterfall={waterfall}, period={period}"
                );
            }
        }
    }
}

#[test]
fn plain_evaluate_generates_fixed_rate_capital_structure_cashflows() {
    let q1 = PeriodId::quarter(2025, 1).expect("valid quarter");
    let q2 = PeriodId::quarter(2025, 2).expect("valid quarter");
    let mut fixed = loan(date!(2024 - 01 - 01));
    fixed.rate = RateSpec::Fixed {
        rate: rust_decimal::Decimal::new(8, 2),
    };
    let mut model = {
        let mut model_builder = ModelBuilder::new("plain capital structure");
        model_builder.add_debt("TL", FinancialStatementInstrument::TermLoan(fixed));
        model_builder
            .periods("2025Q1..2025Q2", None)
            .expect("valid periods");
        model_builder.value(
            "cash",
            &[
                (q1, AmountOrScalar::scalar(10.0)),
                (q2, AmountOrScalar::scalar(12.0)),
            ],
        );
        model_builder
            .compute("interest", "cs.interest_expense.TL")
            .expect("valid capital-structure formula");
        model_builder.build().expect("valid model")
    };

    let plain = Evaluator::new().evaluate(&model).expect("plain evaluation");
    let empty_market = Evaluator::new()
        .evaluate_with_market(
            &model,
            &MarketContext::new(),
            date!(2025 - 01 - 01),
            crate::evaluator::ObservationCutoff::FullSnapshot,
        )
        .expect("empty-market evaluation");

    let cashflows = plain
        .cs_cashflows
        .as_ref()
        .expect("capital-structure cashflows");
    assert_eq!(
        serde_json::to_value(cashflows).expect("serialize"),
        serde_json::to_value(empty_market.cs_cashflows.as_ref().expect("cashflows"))
            .expect("serialize"),
    );
    // Prepared evaluation (sensitivity, goal seek) sees the same capital
    // structure as plain evaluation.
    let mut evaluator = Evaluator::new();
    let plan = evaluator.prepare(&model).expect("prepare");
    let prepared = evaluator
        .evaluate_prepared(&model, &plan)
        .expect("prepared evaluation");
    // $100 at 8% on Act/360. Jan 1 and Apr 1 settle 92 and 90 days.
    for route in [&plain, &empty_market, &prepared] {
        for (period, target) in [(q1, 2.0444444444444443), (q2, 2.0)] {
            let paid = route.get("interest", &period).expect("coupon");
            assert!((paid - target).abs() < 1e-9, "{period}: {paid}");
        }
    }
    assert_eq!(
        serde_json::to_value(prepared.cs_cashflows.as_ref().expect("prepared cashflows"))
            .expect("serialize"),
        serde_json::to_value(cashflows).expect("serialize"),
    );
    for period in [q1, q2] {
        assert_eq!(
            prepared.get("interest", &period),
            plain.get("interest", &period)
        );
    }

    // No as-of cutoff: an actual is used as given, where evaluating with a
    // market as of the first period's start would hide it until period end.
    let mut rows = model.periods.to_vec();
    rows[0] = finstack_quant_core::dates::Period::new(
        rows[0].get_id(),
        model.periods.get_calendar(),
        true,
    )
    .unwrap();
    model.periods =
        finstack_quant_core::dates::PeriodPlan::new(model.periods.get_calendar(), rows).unwrap();
    let plain = Evaluator::new().evaluate(&model).expect("plain evaluation");
    assert_eq!(
        plain.get_source("cash", &q1),
        Some(finstack_quant_statements::evaluator::CellSource::Value)
    );
    assert_eq!(plain.get("cash", &q1), Some(10.0));
    assert!(plain.cs_cashflows.is_some());
}

#[test]
fn plain_evaluate_names_instruments_that_need_market_data() {
    let swap = crate::rates_support::usd_irs_swap(
        "IRS".into(),
        Money::from((100_000_i64, Currency::USD)),
        0.01,
        date!(2025 - 01 - 01),
        date!(2027 - 01 - 01),
        PayReceive::Pay,
    )
    .expect("canonical IRS");
    let q1 = PeriodId::quarter(2025, 1).expect("valid quarter");
    let model = {
        let mut model_builder = ModelBuilder::new("floating capital structure");
        model_builder.add_debt("IRS", FinancialStatementInstrument::InterestRateSwap(swap));
        model_builder
            .periods("2025Q1..2025Q1", None)
            .expect("valid periods");
        model_builder.value("cash", &[(q1, AmountOrScalar::scalar(10.0))]);
        model_builder.build().expect("valid model")
    };

    let err = Evaluator::new()
        .evaluate(&model)
        .expect_err("a swap needs a forward curve");
    assert_eq!(err.kind(), finstack_quant_core::ErrorKind::NotFound);
    let message = err.to_string();
    assert!(message.contains("'IRS'"), "{message}");
    assert!(message.contains("evaluate_with_market"), "{message}");

    Evaluator::new()
        .evaluate_with_market(
            &model,
            &swap_market(0.03),
            date!(2025 - 01 - 01),
            crate::evaluator::ObservationCutoff::FullSnapshot,
        )
        .expect("the swap evaluates against a market");
}

#[test]
fn bond_issuance_is_funded_once_before_on_and_after_first_period_start() {
    let q1 = PeriodId::quarter(2025, 1).expect("valid quarter");
    let q2 = PeriodId::quarter(2025, 2).expect("valid quarter");
    for issue in [
        date!(2024 - 01 - 01),
        date!(2025 - 01 - 01),
        date!(2025 - 01 - 15),
    ] {
        let bond = {
    let __issue = issue;
    let __maturity = date!(2027 - 01 - 01);
    let __rate: finstack_quant_core::types::Rate = Rate::from_decimal(0.0).expect("valid coupon");
    finstack_quant_core::decimal::f64_to_decimal(__rate.as_decimal()).and_then(|__dec_rate| {
        let __schedule = finstack_quant_cashflows::builder::ScheduleParams::new(
            finstack_quant_cashflows::builder::ScheduleParamsInput {
                frequency: finstack_quant_core::dates::Tenor::semi_annual(),
                day_count: finstack_quant_core::dates::DayCount::Thirty360,
                business_day_convention: finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
                calendar_id: Some("usny".into()),
                stub: StubKind::ShortFront,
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
            .id(InstrumentId::new("BOND"))
            .notional(Money::from((100_i64, Currency::USD)))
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
            .discount_curve_id(CurveId::new("USD-OIS"))
            .settlement_convention(finstack_quant_valuations::instruments::fixed_income::bond::BondSettlementConvention {
                settlement_days: 1,
                settlement_calendar_id: None,
                ex_coupon_days: 0,
                ex_coupon_after_record: false,
                ex_coupon_calendar_id: Some("usny".into()),
            })
            .build()
    })
}
        .expect("valid bond");
        for waterfall in [false, true] {
            let mut builder = {
                let mut model_builder = ModelBuilder::new("bond opening");
                model_builder.add_debt("BOND", FinancialStatementInstrument::Bond(bond.clone()));
                model_builder
            };
            if waterfall {
                builder.waterfall(WaterfallSpec {
                    priority_of_payments: vec![
                        PaymentPriority::Fees,
                        PaymentPriority::Interest,
                        PaymentPriority::Amortization,
                        PaymentPriority::Equity,
                    ],
                    ..Default::default()
                });
            }
            let model = {
                let mut model_builder_1 = builder;
                model_builder_1
                    .periods("2025Q1..2025Q2", None)
                    .expect("valid periods");
                model_builder_1.value(
                    "cash",
                    &[
                        (q1, AmountOrScalar::scalar(10.0)),
                        (q2, AmountOrScalar::scalar(10.0)),
                    ],
                );
                model_builder_1
                    .compute("balance", "cs.debt_balance.BOND")
                    .expect("valid capital-structure formula");
                model_builder_1
                    .build()
                    .expect("bond waterfall has no prepayment priority")
            };
            let results = Evaluator::new()
                .evaluate_with_market(
                    &model,
                    &MarketContext::new(),
                    date!(2025 - 01 - 01),
                    crate::evaluator::ObservationCutoff::FullSnapshot,
                )
                .expect("bond evaluation");
            for period in [q1, q2] {
                assert_eq!(
                    results.get("balance", &period),
                    Some(100.0),
                    "issue={issue}, waterfall={waterfall}, period={period}"
                );
            }
        }
    }
}

#[test]
fn oid_funding_preserves_loan_face_and_cash_at_boundaries() {
    let periods = build_periods("2025Q1..2025Q2", None)
        .expect("valid periods")
        .into_periods();
    let market = MarketContext::new();
    // An explicit 100 draw enters at the issue date. Withholding
    // 200bp leaves 98 cash, and full withholding leaves zero.
    for (issue, opening_face, funding_face, proceeds) in [
        (date!(2024 - 12 - 31), 100, 0, 0.),
        (date!(2025 - 01 - 01), 0, 100, 98.),
        (date!(2025 - 01 - 15), 0, 100, 98.),
    ] {
        for (oid_bp, expected_cash, expected_proceeds) in
            [(200, -98.0, proceeds), (10_000, 0.0, 0.)]
        {
            let loan = oid_loan(issue, oid_bp);
            let raw = loan
                .raw_cashflow_schedule(&market, periods[0].get_start())
                .expect("valid DDTL OID schedule");
            let draw = raw
                .get_flows()
                .iter()
                .find(|flow| {
                    flow.get_principal_delta()
                        .is_some_and(|delta| delta.amount() > 0.0)
                })
                .expect("DDTL draw preserves principal separately from cash");

            assert_eq!(draw.get_amount().amount(), expected_cash);
            assert_eq!(
                draw.get_principal_delta().expect("draw face").amount(),
                100.0
            );
            let opening = Money::from((i64::from(opening_face), Currency::USD));
            let (flows, closing, funding) = calculate_period_flows(
                &loan,
                &periods[0],
                opening,
                &market,
                periods[0].get_start(),
                None,
            )
            .expect("OID does not reduce principal funding");
            assert_eq!(closing.amount(), 100.0, "issue={issue}, oid_bp={oid_bp}");
            assert_eq!(funding.amount(), f64::from(funding_face));
            assert_eq!(
                flows.funding_principal.expect("principal").amount(),
                f64::from(funding_face)
            );
            assert_eq!(
                flows.funding_proceeds.expect("proceeds").amount(),
                expected_proceeds
            );
            for waterfall in [false, true] {
                let mut builder = {
                    let mut model_builder = ModelBuilder::new("OID funding");
                    model_builder
                        .add_debt("TL", FinancialStatementInstrument::TermLoan(loan.clone()));
                    model_builder
                };
                if waterfall {
                    builder.waterfall(WaterfallSpec::default());
                }
                let model = {
                    let mut model_builder_1 = builder;
                    model_builder_1
                        .periods("2025Q1..2025Q2", None)
                        .expect("valid periods");
                    model_builder_1.value(
                        "cash",
                        &[
                            (periods[0].get_id(), AmountOrScalar::scalar(10.0)),
                            (periods[1].get_id(), AmountOrScalar::scalar(10.0)),
                        ],
                    );
                    model_builder_1
                        .compute("balance", "cs.debt_balance.TL")
                        .expect("balance formula");
                    model_builder_1.build().expect("valid OID model")
                };
                let result = Evaluator::new()
                    .evaluate_with_market(
                        &model,
                        &market,
                        periods[0].get_start(),
                        crate::evaluator::ObservationCutoff::FullSnapshot,
                    )
                    .expect("OID model evaluation");
                for period in &periods {
                    assert_eq!(
                        result.get("balance", &period.get_id()),
                        Some(100.0),
                        "issue={issue}, oid_bp={oid_bp}, waterfall={waterfall}"
                    );
                    if waterfall {
                        let cashflows = result.cs_cashflows.as_ref().expect("debt cashflows");
                        assert_eq!(
                            cashflows.equity_distribution[&period.get_id()].amount(),
                            10.0
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn oid_funding_preserves_custom_bond_face_with_separate_cash_dates() {
    let market = MarketContext::new();
    let periods = build_periods("2025Q1..2025Q2", None)
        .expect("valid periods")
        .into_periods();
    // The same discounted proceeds settle in Q1 in all six cases.
    // Opening face differs on Jan 1 for explicit versus implicit funding.
    for (issue, settlement, initial_face, delta, opening, principal) in [
        (
            date!(2024 - 12 - 31),
            date!(2025 - 01 - 01),
            0.,
            100.,
            100,
            0.,
        ),
        (
            date!(2024 - 12 - 31),
            date!(2025 - 01 - 01),
            100.,
            0.,
            100,
            0.,
        ),
        (
            date!(2025 - 01 - 01),
            date!(2025 - 01 - 02),
            0.,
            100.,
            0,
            100.,
        ),
        (
            date!(2025 - 01 - 01),
            date!(2025 - 01 - 02),
            100.,
            0.,
            100,
            0.,
        ),
        (
            date!(2025 - 01 - 15),
            date!(2025 - 01 - 16),
            0.,
            100.,
            0,
            100.,
        ),
        (
            date!(2025 - 01 - 15),
            date!(2025 - 01 - 16),
            100.,
            0.,
            0,
            100.,
        ),
    ] {
        let funding = CashFlowParams::new(
            settlement,
            None,
            Money::from((-98_i64, Currency::USD)),
            CFKind::Notional,
            0.0,
            None,
        )
        .with_principal(
            Money::new(delta, Currency::USD).expect("funded face"),
            issue,
        )
        .build()
        .expect("valid cashflow");
        let schedule = CashFlowSchedule::from_flows(
            vec![funding, {
                let cash = Money::from((100_i64, Currency::USD));
                CashFlowParams::new(
                    date!(2027 - 01 - 01),
                    None,
                    cash,
                    CFKind::Notional,
                    0.0,
                    None,
                )
                .with_principal(
                    Money::from((-100_i64, Currency::USD)),
                    date!(2027 - 01 - 01),
                )
                .build()
                .expect("valid cashflow")
            }],
            Some(finstack_quant_cashflows::builder::Opening {
                opening_date: issue,
                balance: finstack_quant_core::money::Money::new(initial_face, Currency::USD)
                    .expect("initial face"),
                through_date: date!(2027 - 01 - 01),
            }),
            CashFlowMeta {
                issue_date: Some(issue),
                ..finstack_quant_cashflows::builder::CashFlowMeta::new(
                    finstack_quant_cashflows::builder::CashflowRepresentation::Contractual,
                )
            },
        )
        .expect("valid schedule fixture");
        let bond = {
    let __issue = issue;
    let __maturity = date!(2027 - 01 - 01);
    let __rate: finstack_quant_core::types::Rate = Rate::from_decimal(0.0).expect("zero coupon");
    finstack_quant_core::decimal::f64_to_decimal(__rate.as_decimal()).and_then(|__dec_rate| {
        let __schedule = finstack_quant_cashflows::builder::ScheduleParams::new(
            finstack_quant_cashflows::builder::ScheduleParamsInput {
                frequency: finstack_quant_core::dates::Tenor::semi_annual(),
                day_count: finstack_quant_core::dates::DayCount::Thirty360,
                business_day_convention: finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
                calendar_id: Some("usny".into()),
                stub: StubKind::ShortFront,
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
            .id(InstrumentId::new("BOND"))
            .notional(Money::from((100_i64, Currency::USD)))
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
            .discount_curve_id(CurveId::new("USD-OIS"))
            .settlement_convention(finstack_quant_valuations::instruments::fixed_income::bond::BondSettlementConvention {
                settlement_days: 1,
                settlement_calendar_id: None,
                ex_coupon_days: 0,
                ex_coupon_after_record: false,
                ex_coupon_calendar_id: Some("usny".into()),
            })
            .custom_cashflows_opt(Some(schedule))
            .build()
    })
}
        .expect("valid bond");
        let raw = bond
            .raw_cashflow_schedule(&market, periods[0].get_start())
            .expect("custom discounted issuance");
        assert_eq!(raw.get_flows()[0].get_amount().amount(), -98.0);
        assert_eq!(raw.get_flows()[0].get_date(), settlement);
        let (flows, closing, funding) = calculate_period_flows(
            &bond,
            &periods[0],
            Money::from((i64::from(opening), Currency::USD)),
            &market,
            periods[0].get_start(),
            None,
        )
        .expect("bond issuance");
        assert_eq!(closing.amount(), 100.0);
        assert_eq!(funding.amount(), principal);
        assert_eq!(
            flows.funding_principal.expect("principal").amount(),
            principal
        );
        assert_eq!(flows.funding_proceeds.expect("proceeds").amount(), 98.0);
        for waterfall in [false, true] {
            let mut builder = {
                let mut model_builder = ModelBuilder::new("custom OID bond");
                model_builder.add_debt("BOND", FinancialStatementInstrument::Bond(bond.clone()));
                model_builder
            };
            if waterfall {
                builder.waterfall(WaterfallSpec {
                    priority_of_payments: vec![
                        PaymentPriority::Fees,
                        PaymentPriority::Interest,
                        PaymentPriority::Amortization,
                        PaymentPriority::Equity,
                    ],
                    ..Default::default()
                });
            }
            let model = {
                let mut model_builder_1 = builder;
                model_builder_1
                    .periods("2025Q1..2025Q2", None)
                    .expect("valid periods");
                model_builder_1.value(
                    "cash",
                    &[
                        (periods[0].get_id(), AmountOrScalar::scalar(10.0)),
                        (periods[1].get_id(), AmountOrScalar::scalar(10.0)),
                    ],
                );
                model_builder_1
                    .compute("balance", "cs.debt_balance.BOND")
                    .expect("balance formula");
                model_builder_1.build().expect("valid custom bond model")
            };
            let result = Evaluator::new()
                .evaluate_with_market(
                    &model,
                    &market,
                    periods[0].get_start(),
                    crate::evaluator::ObservationCutoff::FullSnapshot,
                )
                .expect("custom bond evaluation");
            for period in &periods {
                assert_eq!(
                    result.get("balance", &period.get_id()),
                    Some(100.0),
                    "issue={issue}, initial_face={initial_face}, waterfall={waterfall}"
                );
                if waterfall {
                    let cashflows = result.cs_cashflows.as_ref().expect("debt cashflows");
                    assert_eq!(
                        cashflows.equity_distribution[&period.get_id()].amount(),
                        10.0
                    );
                }
            }
        }
    }
}

#[test]
fn schedule_without_funding_books_issuance_once_and_does_not_resurrect_paid_debt() {
    let periods = build_periods("2025Q1..2025Q2", None)
        .expect("valid periods")
        .into_periods();
    let market = MarketContext::new();
    let zero = Money::from((0_i64, Currency::USD));
    for (issue, opening_face, funding_face) in [
        (date!(2024 - 01 - 01), 100, 0.),
        (date!(2025 - 01 - 01), 100, 0.),
        (date!(2025 - 01 - 15), 0, 100.),
    ] {
        let redemption = CashFlowParams::new(
            date!(2027 - 01 - 01),
            None,
            Money::from((100_i64, Currency::USD)),
            CFKind::Notional,
            0.,
            None,
        )
        .with_principal(
            Money::from((-100_i64, Currency::USD)),
            date!(2027 - 01 - 01),
        )
        .build()
        .expect("redemption");
        let schedule =
            no_funding_schedule(100.0, issue, vec![redemption]).expect("valid principal schedule");
        let instrument = {
    let __issue = issue;
    let __maturity = date!(2027 - 01 - 01);
    let __rate: finstack_quant_core::types::Rate = Rate::from_decimal(0.).expect("zero coupon");
    finstack_quant_core::decimal::f64_to_decimal(__rate.as_decimal()).and_then(|__dec_rate| {
        let __schedule = finstack_quant_cashflows::builder::ScheduleParams::new(
            finstack_quant_cashflows::builder::ScheduleParamsInput {
                frequency: finstack_quant_core::dates::Tenor::semi_annual(),
                day_count: finstack_quant_core::dates::DayCount::Thirty360,
                business_day_convention: finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
                calendar_id: Some("usny".into()),
                stub: StubKind::ShortFront,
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
            .id(InstrumentId::new("TL"))
            .notional(Money::from((100_i64, Currency::USD)))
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
            .discount_curve_id(CurveId::new("USD-OIS"))
            .settlement_convention(finstack_quant_valuations::instruments::fixed_income::bond::BondSettlementConvention {
                settlement_days: 1,
                settlement_calendar_id: None,
                ex_coupon_days: 0,
                ex_coupon_after_record: false,
                ex_coupon_calendar_id: Some("usny".into()),
            })
            .custom_cashflows_opt(Some(schedule))
            .build()
    })
}
        .expect("bond");
        let capital = crate::support::bond_flows(
            [("TL", instrument.clone())],
            "2025Q1..2025Q2",
            periods[0].get_start(),
        );
        let first = &capital.by_instrument["TL"][&periods[0].get_id()];
        assert_eq!(first.debt_balance.amount(), 100.0);
        assert_eq!(
            first.funding_principal.expect("funding").amount(),
            funding_face
        );
        assert_eq!(first.funding_proceeds, Some(zero));
        assert_eq!(
            capital.by_instrument["TL"][&periods[1].get_id()].funding_principal,
            Some(zero)
        );
        for waterfall in [false, true] {
            let opening = Money::from((i64::from(opening_face), Currency::USD));
            let (flows, closing, funding) = calculate_period_flows(
                &instrument,
                &periods[0],
                opening,
                &market,
                periods[0].get_start(),
                None,
            )
            .expect("issuance flows");
            assert_eq!(closing.amount(), 100.0);
            assert_eq!(funding.amount(), funding_face);
            // The breakdown reports the principal funding established, apart
            // from its cash: this schedule has no funding leg, so no proceeds.
            assert_eq!(
                flows.funding_principal.expect("principal").amount(),
                funding_face
            );
            assert_eq!(flows.funding_proceeds, Some(zero));
            if waterfall {
                let (_, context, mut state, _) = empty_debt_context();
                state.opening_balances.insert("TL".into(), opening);
                // Nothing is due: the economic close is the schedule's own.
                state
                    .set_period_principal_flows("TL", &periods[0], Vec::new())
                    .expect("no principal due");
                let result = run_waterfall(
                    &context,
                    &WaterfallSpec::default(),
                    &mut state,
                    &[("TL".into(), flows)].into_iter().collect(),
                )
                .expect("issuance waterfall");
                assert_eq!(result.flows["TL"].debt_balance.amount(), 100.0);
            }
        }
        // A paid-off ledger cannot be read against the stale raw schedule,
        // which still carries the principal: the mismatch is an error, not a
        // resurrected or rescaled balance. The runtime rebuilds the residual
        // schedule after every balance change, so it never meets this.
        let error = calculate_period_flows(
            &instrument,
            &periods[1],
            zero,
            &market,
            periods[0].get_start(),
            None,
        )
        .expect_err("a paid-off ledger disagrees with the raw schedule")
        .to_string();
        assert!(error.contains("opens at 0 USD"), "{error}");
        assert!(error.contains("carries 100 USD"), "{error}");
    }
}

#[test]
fn implicit_issuance_rejects_negative_principal_and_keeps_zero_at_zero() {
    let period = build_periods("2025Q1..2025Q1", None)
        .expect("valid period")
        .into_periods()
        .remove(0);
    let market = MarketContext::new();
    let zero = Money::from((0_i64, Currency::USD));
    assert!(
        no_funding_schedule(-100.0, date!(2025 - 01 - 15), vec![]).is_err_and(|error| error
            .to_string()
            .contains("invalid opening balance or principal coverage"))
    );
    let instrument =
        no_funding_schedule(0.0, date!(2025 - 01 - 15), vec![]).expect("zero principal");
    let (_, closing, funding) = calculate_period_flows(
        &Bond::example().expect("valid bond"),
        &period,
        zero,
        &market,
        period.get_start(),
        Some(crate::capital_structure::SuppliedSchedule::holder(
            &instrument,
        )),
    )
    .expect("zero principal");
    assert_eq!(closing.amount(), 0.0);
    assert_eq!(funding.amount(), 0.0);
}

// USD 100 at 8% Act/360. Each of 90, 91 and 92 days accrues
// on the prior capitalized face. Use a sub-cent binary64 tolerance.
fn check_pik_schedule(schedule: &CashFlowSchedule) {
    for (date, amount) in [
        (date!(2025 - 04 - 01), 2.0),
        (date!(2025 - 07 - 01), 2.062666666666667),
        (date!(2025 - 10 - 01), 2.1275034074074077),
    ] {
        let pik = schedule
            .get_flows()
            .iter()
            .find(|row| row.get_kind() == CFKind::Pik && row.get_date() == date)
            .expect("capitalization");
        let delta = pik.get_principal_delta().expect("PIK delta");
        assert!((delta.amount() - amount).abs() < 1e-9, "{date}: {delta}");
    }
}

#[test]
fn newly_funded_loan_preserves_contractual_pik_in_its_first_period() {
    let period = PeriodId::annual(2025).expect("valid annual period");
    let issue = date!(2025 - 01 - 01);
    let mut loan = loan(issue);
    loan.rate = RateSpec::Fixed {
        rate: rust_decimal::Decimal::new(8, 2),
    };
    loan.coupon_type = CouponType::Pik;
    let market = MarketContext::new();
    let schedule = loan
        .raw_cashflow_schedule(&market, issue)
        .expect("valid PIK schedule");
    check_pik_schedule(&schedule);
    let expected = 106.19017007407408;
    for waterfall in [false, true] {
        let mut builder = {
            let mut model_builder = ModelBuilder::new("PIK issuance");
            model_builder.add_debt("TL", FinancialStatementInstrument::TermLoan(loan.clone()));
            model_builder
        };
        if waterfall {
            builder.waterfall(WaterfallSpec::default());
        }
        let model = {
            let mut model_builder_1 = builder;
            model_builder_1
                .periods("2025..2025", None)
                .expect("valid annual period");
            model_builder_1.value("cash", &[(period, AmountOrScalar::scalar(10.0))]);
            model_builder_1
                .compute("balance", "cs.debt_balance.TL")
                .expect("valid capital-structure formula");
            model_builder_1.build().expect("valid model")
        };
        let results = Evaluator::new()
            .evaluate_with_market(
                &model,
                &market,
                issue,
                crate::evaluator::ObservationCutoff::FullSnapshot,
            )
            .expect("PIK issuance evaluation");
        let actual = results
            .get("balance", &period)
            .expect("evaluated debt balance");
        assert!(
            (actual - expected).abs() < 1e-9,
            "waterfall={waterfall}: actual={actual}, expected={expected}"
        );
    }
}

#[test]
fn contractual_pik_is_redeemed_at_maturity_and_capitalized_once() {
    let period = PeriodId::annual(2025).expect("valid annual period");
    let next = PeriodId::annual(2026).expect("valid annual period");
    let issue = date!(2025 - 01 - 01);
    let mut loan = loan(issue);
    loan.maturity = date!(2025 - 10 - 01);
    loan.rate = RateSpec::Fixed {
        rate: rust_decimal::Decimal::new(8, 2),
    };
    loan.coupon_type = CouponType::Pik;
    let market = MarketContext::new();
    let schedule = loan
        .raw_cashflow_schedule(&market, issue)
        .expect("PIK maturity schedule");
    check_pik_schedule(&schedule);
    let expected_pik = 6.190170074074074;
    let expected_principal = 106.19017007407408;
    for waterfall in [false, true] {
        let mut builder = {
            let mut model_builder = ModelBuilder::new("PIK maturity");
            model_builder.add_debt("TL", FinancialStatementInstrument::TermLoan(loan.clone()));
            model_builder
        };
        if waterfall {
            builder.waterfall(WaterfallSpec::default());
        }
        let model = {
            let mut model_builder_1 = builder;
            model_builder_1
                .periods("2025..2026", None)
                .expect("valid annual periods");
            model_builder_1.value(
                "cash",
                &[
                    (period, AmountOrScalar::scalar(200.0)),
                    (next, AmountOrScalar::scalar(200.0)),
                ],
            );
            model_builder_1
                .compute("balance", "cs.debt_balance.TL")
                .expect("balance formula");
            model_builder_1
                .compute("principal", "cs.principal_payment.TL")
                .expect("principal formula");
            model_builder_1
                .compute("pik", "cs.interest_expense_pik.TL")
                .expect("PIK formula");
            model_builder_1.build().expect("valid maturity model")
        };
        let result = Evaluator::new()
            .evaluate_with_market(
                &model,
                &market,
                issue,
                crate::evaluator::ObservationCutoff::FullSnapshot,
            )
            .expect("PIK maturity evaluation");
        assert!(
            (result.get("principal", &period).expect("principal") - expected_principal).abs()
                < 1e-9,
            "waterfall={waterfall}"
        );
        assert!(
            (result.get("pik", &period).expect("PIK") - expected_pik).abs() < 1e-9,
            "waterfall={waterfall}"
        );
        assert_eq!(
            result.get("balance", &period),
            Some(0.0),
            "waterfall={waterfall}"
        );
        assert_eq!(
            result.get("balance", &next),
            Some(0.0),
            "waterfall={waterfall}"
        );
        assert_eq!(result.get("principal", &next), Some(0.0));
    }
}

#[test]
fn loan_swept_after_issuance_stays_repaid_in_later_periods() {
    let periods: Vec<_> = (1..=3)
        .map(|quarter| PeriodId::quarter(2025, quarter).expect("quarter"))
        .collect();
    let model = {
        let mut model_builder = ModelBuilder::new("issuance then sweep");
        model_builder.add_debt(
            "TL",
            FinancialStatementInstrument::TermLoan(loan(date!(2025 - 01 - 15))),
        );
        model_builder.waterfall(WaterfallSpec {
            priority_of_payments: vec![
                PaymentPriority::Fees,
                PaymentPriority::Interest,
                PaymentPriority::Amortization,
                PaymentPriority::Sweep,
                PaymentPriority::Equity,
            ],
            ecf_sweep: Some(EcfSweepSpec {
                sweep_fraction: 1.0,
                ..ecf_sweep()
            }),
            ..Default::default()
        });
        model_builder
            .periods("2025Q1..2025Q3", None)
            .expect("quarterly periods");
        model_builder.value(
            "cash",
            &[
                (periods[0], AmountOrScalar::scalar(0.0)),
                (periods[1], AmountOrScalar::scalar(100.0)),
                (periods[2], AmountOrScalar::scalar(100.0)),
            ],
        );
        model_builder
            .compute("balance", "cs.debt_balance.TL")
            .expect("balance formula");
        model_builder
            .compute("principal", "cs.principal_payment.TL")
            .expect("principal formula");
        model_builder.build().expect("valid model")
    };
    let result = Evaluator::new()
        .evaluate_with_market(
            &model,
            &MarketContext::new(),
            date!(2025 - 01 - 01),
            crate::evaluator::ObservationCutoff::FullSnapshot,
        )
        .expect("issuance and sweep");
    assert_eq!(result.get("balance", &periods[0]), Some(100.0));
    assert_eq!(result.get("balance", &periods[1]), Some(0.0));
    assert_eq!(result.get("principal", &periods[1]), Some(100.0));
    assert_eq!(result.get("balance", &periods[2]), Some(0.0));
    assert_eq!(result.get("principal", &periods[2]), Some(0.0));
}

#[test]
fn named_prepayment_without_its_priority_is_rejected_before_state_changes() {
    for mandatory in [true, false] {
        let (_, context, mut state, flows) = empty_debt_context();
        let spec = WaterfallSpec {
            mandatory_prepayment: (mandatory.then(|| "20".into())).map(|amount: String| {
                crate::capital_structure::PrepaymentSpec {
                    amount,
                    facilities: crate::capital_structure::FacilitySelection::AllEligible,
                    price: None,
                }
            }),
            voluntary_prepayment: ((!mandatory).then(|| "20".into())).map(|amount: String| {
                crate::capital_structure::PrepaymentSpec {
                    amount,
                    facilities: crate::capital_structure::FacilitySelection::AllEligible,
                    price: None,
                }
            }),
            ..Default::default()
        };
        let node_name = if mandatory {
            "mandatory_prepayment"
        } else {
            "voluntary_prepayment"
        };
        assert!(
            spec.validate()
                .expect_err("sizing nodes require their payment priority")
                .to_string()
                .contains(node_name)
        );
        let error = run_waterfall(&context, &spec, &mut state, &flows)
            .expect_err("invalid waterfall must not allocate principal");
        assert!(error.to_string().contains(node_name));
        assert_eq!(state.opening_balances["TL"].amount(), 100.0);
        assert!(state.closing_balances.is_empty());
    }
}

#[test]
fn named_prepayment_priorities_consume_the_shared_cash_pool() {
    let (_, context, mut state, flows) = empty_debt_context();
    let spec = WaterfallSpec {
        priority_of_payments: vec![
            PaymentPriority::Fees,
            PaymentPriority::Interest,
            PaymentPriority::Amortization,
            PaymentPriority::MandatoryPrepayment,
            PaymentPriority::VoluntaryPrepayment,
            PaymentPriority::Equity,
        ],
        mandatory_prepayment: Some(crate::capital_structure::PrepaymentSpec {
            amount: "20".into(),
            facilities: crate::capital_structure::FacilitySelection::AllEligible,
            price: None,
        }),
        voluntary_prepayment: Some(crate::capital_structure::PrepaymentSpec {
            amount: "20".into(),
            facilities: crate::capital_structure::FacilitySelection::AllEligible,
            price: None,
        }),
        ..Default::default()
    };
    let result = run_waterfall(&context, &spec, &mut state, &flows)
        .expect("configured priorities cap their payments");
    let debt = &result.flows["TL"];
    let equity = result.equity_distribution.expect("waterfall residual");
    assert_eq!(debt.principal_payment.amount(), 10.0);
    assert_eq!(debt.debt_balance.amount(), 90.0);
    assert_eq!(equity.amount(), 0.0);
    assert_eq!(result.available_cash.expect("available").amount(), 10.0);
}

#[test]
fn positive_ecf_requires_sweep_even_with_other_prepayment_priorities() {
    for priority in [
        PaymentPriority::MandatoryPrepayment,
        PaymentPriority::VoluntaryPrepayment,
    ] {
        let spec = WaterfallSpec {
            priority_of_payments: vec![
                PaymentPriority::Fees,
                PaymentPriority::Interest,
                PaymentPriority::Amortization,
                priority,
                PaymentPriority::Equity,
            ],
            mandatory_prepayment: (priority == PaymentPriority::MandatoryPrepayment).then(|| {
                crate::capital_structure::PrepaymentSpec {
                    amount: "0".into(),
                    facilities: crate::capital_structure::FacilitySelection::AllEligible,
                    price: None,
                }
            }),
            voluntary_prepayment: (priority == PaymentPriority::VoluntaryPrepayment).then(|| {
                crate::capital_structure::PrepaymentSpec {
                    amount: "0".into(),
                    facilities: crate::capital_structure::FacilitySelection::AllEligible,
                    price: None,
                }
            }),
            ecf_sweep: Some(ecf_sweep()),
            ..Default::default()
        };
        assert!(
            spec.validate()
                .expect_err("only Sweep executes the ECF bucket")
                .to_string()
                .contains("requires the `Sweep`")
        );
    }
}

#[test]
fn ecf_sweep_priority_pays_the_sized_sweep_and_preserves_cash() {
    let (_, context, mut state, flows) = empty_debt_context();
    let spec = WaterfallSpec {
        priority_of_payments: vec![
            PaymentPriority::Fees,
            PaymentPriority::Interest,
            PaymentPriority::Amortization,
            PaymentPriority::Sweep,
            PaymentPriority::Equity,
        ],
        ecf_sweep: Some(ecf_sweep()),
        ..Default::default()
    };
    let result = run_waterfall(&context, &spec, &mut state, &flows)
        .expect("positive ECF has its Sweep priority");
    let debt = &result.flows["TL"];
    let equity = result.equity_distribution.expect("waterfall residual");
    assert_eq!(debt.principal_payment.amount(), 5.0);
    assert_eq!(debt.debt_balance.amount(), 95.0);
    assert_eq!(equity.amount(), 5.0);
    assert_eq!(result.available_cash.expect("available").amount(), 10.0);
}

/// PIK that capitalizes inside the quarter but settles after it raises a
/// newly funded balance in the quarter it is effective, as it does for a
/// balance carried in.
#[test]
fn newly_funded_balance_capitalizes_pik_on_its_effective_date() {
    let periods = build_periods("2025Q1..2025Q2", None)
        .expect("valid periods")
        .into_periods();
    let issue = date!(2025 - 01 - 15);
    let flows = vec![
        CashFlowParams::new(
            // Dated at its capitalization (record CORE-CONVENTIONS-015 #6).
            date!(2025 - 03 - 31),
            None,
            Money::zero(Currency::USD),
            CFKind::Pik,
            0.0,
            None,
        )
        .with_principal(
            Money::new(5.0, Currency::USD).expect("valid PIK delta"),
            date!(2025 - 03 - 31),
        )
        .build()
        .expect("valid cashflow"),
        {
            let cash = Money::new(105.0, Currency::USD).expect("valid redemption principal");
            CashFlowParams::new(
                date!(2027 - 01 - 01),
                None,
                cash,
                CFKind::Notional,
                0.0,
                None,
            )
            .with_principal(
                Money::from((-105_i64, Currency::USD)),
                date!(2027 - 01 - 01),
            )
            .build()
            .expect("valid cashflow")
        },
    ];
    let instrument = CashFlowSchedule::from_flows(
        flows,
        Some(finstack_quant_cashflows::builder::Opening {
            opening_date: issue,
            balance: finstack_quant_core::money::Money::new(100.0, Currency::USD)
                .expect("valid decimal principal"),
            through_date: date!(2027 - 01 - 01),
        }),
        CashFlowMeta {
            issue_date: Some(issue),
            ..finstack_quant_cashflows::builder::CashFlowMeta::new(
                finstack_quant_cashflows::builder::CashflowRepresentation::Contractual,
            )
        },
    )
    .expect("valid schedule fixture");
    let market = MarketContext::new();
    let bond = {
    let __issue = issue;
    let __maturity = date!(2027 - 01 - 01);
    let __rate: finstack_quant_core::types::Rate = Rate::from_decimal(0.05).expect("coupon");
    finstack_quant_core::decimal::f64_to_decimal(__rate.as_decimal()).and_then(|__dec_rate| {
        let __schedule = finstack_quant_cashflows::builder::ScheduleParams::new(
            finstack_quant_cashflows::builder::ScheduleParamsInput {
                frequency: finstack_quant_core::dates::Tenor::semi_annual(),
                day_count: finstack_quant_core::dates::DayCount::Thirty360,
                business_day_convention: finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
                calendar_id: Some("usny".into()),
                stub: StubKind::ShortFront,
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
            .id(InstrumentId::new("PIK"))
            .notional(Money::from((100_i64, Currency::USD)))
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
            .discount_curve_id(CurveId::new("USD-OIS"))
            .settlement_convention(finstack_quant_valuations::instruments::fixed_income::bond::BondSettlementConvention {
                settlement_days: 1,
                settlement_calendar_id: None,
                ex_coupon_days: 0,
                ex_coupon_after_record: false,
                ex_coupon_calendar_id: Some("usny".into()),
            })
            .custom_cashflows_opt(Some(instrument))
            .build()
    })
}
    .expect("bond");
    let close = |opening: i64| {
        calculate_period_flows(
            &bond,
            &periods[0],
            Money::from((opening, Currency::USD)),
            &market,
            periods[0].get_start(),
            None,
        )
        .map(|(_, closing, _)| closing.amount())
    };
    // Funded on the period boundary: the ledger opens at zero and closes on
    // the dated schedule, face plus the capitalized coupon.
    assert_eq!(close(0).expect("newly funded"), 105.0);
    // A ledger that already holds the face disagrees with that schedule.
    assert!(close(100).is_err());
}
