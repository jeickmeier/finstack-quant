//! Integration tests for mixed loan+bond+hedge waterfalls, step-down ECF
//! sweeps, cash-trap distribution gates, revolver availability (`cs.*`), and
//! dynamic revolver liquidity plugs.

use finstack_quant_cashflows::builder::{AmortizationSpec, CouponType, RateSpec};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{BusinessDayConvention, DayCount, PeriodId, StubKind, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::{DiscountCurve, ForwardCurve};
use finstack_quant_core::money::Money;
use finstack_quant_core::types::{CurveId, InstrumentId, Rate};
use finstack_quant_statements::builder::ModelBuilder;
use finstack_quant_statements::capital_structure::{
    DistributionGateSpec, EcfStepDownSpec, EcfSweepSpec, EcfSweepTier, EcfTerm, FacilitySelection,
    PaymentClassSpec, PaymentPriority, PrepaymentSpec, RevolverLiquiditySpec, WaterfallSpec,
};
use finstack_quant_statements::evaluator::{
    CapitalStructureWarning, EvalWarning, Evaluator, ObservationCutoff,
};
use finstack_quant_statements::types::{AmountOrScalar, FinancialStatementInstrument};
use finstack_quant_valuations::instruments::PayReceive;
use finstack_quant_valuations::instruments::fixed_income::bond::Bond;
use finstack_quant_valuations::instruments::fixed_income::revolving_credit::{
    DrawRepaySpec, RevolvingCredit, RevolvingCreditFees,
};
use finstack_quant_valuations::instruments::fixed_income::term_loan::TermLoan;
use time::macros::date;

fn usd(amount: f64) -> Money {
    Money::new(amount, Currency::USD).expect("finite fixture amount")
}

fn usd_market(base_date: finstack_quant_core::dates::Date) -> MarketContext {
    let disc = DiscountCurve::builder("USD-OIS")
        .base_date(base_date)
        .knots([(0.0, 1.0), (5.0, 0.85)])
        .day_count(DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("discount curve");
    let fwd = ForwardCurve::flat("USD-SOFR-3M", base_date, 0.045, DayCount::Act360)
        .expect("forward curve");
    MarketContext::new()
        .insert(disc)
        .expect("insert disc")
        .insert(fwd)
        .expect("insert fwd")
}

fn make_term_loan(
    id: &str,
    notional: f64,
    rate: f64,
    issue: finstack_quant_core::dates::Date,
    maturity: finstack_quant_core::dates::Date,
) -> TermLoan {
    let mut loan = TermLoan::example().expect("canonical term loan");
    loan.id = id.into();
    loan.notional_limit = usd(notional);
    loan.issue_date = issue;
    loan.maturity = maturity;
    loan.rate = RateSpec::Fixed { rate };
    loan.frequency = Tenor::quarterly();
    loan.day_count = DayCount::Act360;
    loan.business_day_convention = BusinessDayConvention::Following;
    loan.calendar_id = None;
    loan.amortization = AmortizationSpec::None;
    loan.coupon_type = CouponType::Cash;
    loan.call_schedule = None;
    loan
}

fn make_revolver(
    id: &str,
    commitment: f64,
    drawn: f64,
    issue: finstack_quant_core::dates::Date,
    maturity: finstack_quant_core::dates::Date,
) -> RevolvingCredit {
    let mut rcf = RevolvingCredit::example().expect("canonical revolver");
    rcf.id = id.into();
    rcf.commitment = usd(commitment);
    rcf.drawn = usd(drawn);
    rcf.issue_date = issue;
    rcf.maturity = maturity;
    rcf.rate = RateSpec::Fixed { rate: 0.08 };
    rcf.frequency = Tenor::quarterly();
    rcf.day_count = DayCount::Act360;
    rcf.fees = RevolvingCreditFees::flat(50.0, 0.0, 0.0).expect("flat commitment fee");
    rcf.draw_repay_spec = DrawRepaySpec::Deterministic(Vec::new());
    rcf.lc = None;
    rcf
}

fn make_bond(
    id: &str,
    notional: f64,
    rate: f64,
    issue: finstack_quant_core::dates::Date,
    maturity: finstack_quant_core::dates::Date,
) -> Bond {
    Bond::fixed(
        InstrumentId::new(id),
        usd(notional),
        Rate::from_decimal(rate).expect("rate"),
        issue,
        maturity,
        StubKind::ShortFront,
        CurveId::new("USD-OIS"),
    )
    .expect("fixed bond")
}

/// Canonical leveraged stack: RCF + 1L Term Loan (swept) + HY Senior Notes + IRS Hedge.
/// AllEligible must sweep only the eligible term loan/revolver and leave the bond
/// and IRS coupons intact; explicitly naming the bond or swap in a prepayment must fail.
#[test]
fn mixed_loan_bond_hedge_stack_allows_all_eligible_and_named_loan_sweep() {
    let issue = date!(2024 - 12 - 15);
    let as_of = issue;
    let maturity = date!(2027 - 12 - 15);
    let q1 = PeriodId::quarter(2025, 1).expect("quarter");
    let q2 = PeriodId::quarter(2025, 2).expect("quarter");
    let q3 = PeriodId::quarter(2025, 3).expect("quarter");

    let tl = make_term_loan("TL-1L", 1_000_000.0, 0.08, issue, maturity);
    let hy_bond = make_bond("HY-NOTES", 500_000.0, 0.10, issue, maturity);
    let swap = crate::rates_support::usd_irs_swap(
        "IRS-1".into(),
        usd(1_000_000.0),
        0.05,
        issue,
        maturity,
        PayReceive::Pay,
    )
    .expect("canonical swap");

    let build_model = |facilities: FacilitySelection| {
        let mut b = ModelBuilder::new("mixed-stack");
        b.periods("2025Q1..2025Q3", None).expect("periods");
        b.value(
            "cash",
            &[
                (q1, AmountOrScalar::scalar(500_000.0)),
                (q2, AmountOrScalar::scalar(500_000.0)),
                (q3, AmountOrScalar::scalar(500_000.0)),
            ],
        );
        b.value(
            "ebitda",
            &[
                (q1, AmountOrScalar::scalar(200_000.0)),
                (q2, AmountOrScalar::scalar(200_000.0)),
                (q3, AmountOrScalar::scalar(200_000.0)),
            ],
        );
        b.add_debt("TL-1L", FinancialStatementInstrument::TermLoan(tl.clone()));
        b.add_debt(
            "HY-NOTES",
            FinancialStatementInstrument::Bond(hy_bond.clone()),
        );
        b.add_debt(
            "IRS-1",
            FinancialStatementInstrument::InterestRateSwap(swap.clone()),
        );
        b.waterfall(WaterfallSpec {
            priority_of_payments: vec![
                PaymentPriority::Fees,
                PaymentPriority::Interest,
                PaymentPriority::Amortization,
                PaymentPriority::Sweep,
                PaymentPriority::Equity,
            ],
            available_cash_node: "cash".into(),
            ecf_sweep: Some(EcfSweepSpec {
                cash_measure: "ebitda".into(),
                deductions: Vec::new(),
                credits: Vec::new(),
                sweep_percentage: 0.50,
                facilities,
                payment_lag_days: None,
                step_down: None,
            }),
            ..Default::default()
        });
        b.build()
    };

    // Explicitly naming a bond or swap in `Named(...)` must still be rejected.
    assert!(build_model(FacilitySelection::Named(vec!["HY-NOTES".into()])).is_err());
    assert!(build_model(FacilitySelection::Named(vec!["IRS-1".into()])).is_err());

    // `AllEligible` succeeds, sweeps only TL-1L (100,000), and leaves HY-NOTES untouched at 500,000.
    let model = build_model(FacilitySelection::AllEligible).expect("mixed stack validates");
    let market = usd_market(as_of);
    let res = Evaluator::new()
        .evaluate_with_market(&model, &market, as_of, ObservationCutoff::FullSnapshot)
        .expect("mixed stack evaluates");
    let cs = res.cs_cashflows.as_ref().expect("cs_cashflows");
    assert!(
        (cs.get_component("sweep_prepayment", "TL-1L", &q1)
            .expect("tl sweep")
            - 100_000.0)
            .abs()
            < 1e-6
    );
    assert!(
        (cs.get_component("debt_balance", "TL-1L", &q1)
            .expect("tl bal")
            - 900_000.0)
            .abs()
            < 1e-6
    );
    assert!(
        (cs.get_component("sweep_prepayment", "HY-NOTES", &q1)
            .expect("bond sweep"))
        .abs()
            < 1e-9
    );
    assert!(
        (cs.get_component("debt_balance", "HY-NOTES", &q1)
            .expect("bond bal")
            - 500_000.0)
            .abs()
            < 1e-6
    );
    // Q2 interest on TL-1L reflects the reduced 900k balance after Q1's sweep.
    let tl_int_q1 = cs
        .get_component("interest_expense_cash", "TL-1L", &q1)
        .expect("q1 int");
    let tl_int_q2 = cs
        .get_component("interest_expense_cash", "TL-1L", &q2)
        .expect("q2 int");
    assert!(
        tl_int_q1 > 0.0 && tl_int_q2 < tl_int_q1,
        "rebuilt TL interest should drop after Q1 sweep ({tl_int_q2} vs {tl_int_q1})"
    );
}

/// Step-down ECF sweep (50% > 4.0x, 25% <= 4.0x, 0% <= 3.0x) plus
/// dollar-for-dollar voluntary prepayment credit (`EcfTerm::PaidVoluntaryPrepayment`).
#[test]
fn step_down_ecf_sweep_and_paid_voluntary_prepayment_credit() {
    let issue = date!(2025 - 01 - 01);
    let maturity = date!(2028 - 01 - 01);
    let q1 = PeriodId::quarter(2025, 1).expect("q1");
    let q2 = PeriodId::quarter(2025, 2).expect("q2");
    let q3 = PeriodId::quarter(2025, 3).expect("q3");

    let tl = make_term_loan("TL-1", 1_000_000.0, 0.04, issue, maturity);

    let mut b = ModelBuilder::new("step-down-ecf");
    b.periods("2025Q1..2025Q3", None).expect("periods");
    b.value(
        "cash",
        &[
            (q1, AmountOrScalar::scalar(400_000.0)),
            (q2, AmountOrScalar::scalar(400_000.0)),
            (q3, AmountOrScalar::scalar(400_000.0)),
        ],
    );
    b.value(
        "ecf_base",
        &[
            (q1, AmountOrScalar::scalar(100_000.0)),
            (q2, AmountOrScalar::scalar(100_000.0)),
            (q3, AmountOrScalar::scalar(100_000.0)),
        ],
    );
    b.value(
        "vol_prepay",
        &[
            (q1, AmountOrScalar::scalar(20_000.0)),
            (q2, AmountOrScalar::scalar(0.0)),
            (q3, AmountOrScalar::scalar(0.0)),
        ],
    );
    // Leverage steps down across quarters: 4.5x -> 3.8x -> 2.9x.
    b.value(
        "lev_proxy",
        &[
            (q1, AmountOrScalar::scalar(4.5)),
            (q2, AmountOrScalar::scalar(3.8)),
            (q3, AmountOrScalar::scalar(2.9)),
        ],
    );
    b.add_debt("TL-1", FinancialStatementInstrument::TermLoan(tl));
    b.waterfall(WaterfallSpec {
        priority_of_payments: vec![
            PaymentPriority::Fees,
            PaymentPriority::Interest,
            PaymentPriority::Amortization,
            PaymentPriority::VoluntaryPrepayment,
            PaymentPriority::Sweep,
            PaymentPriority::Equity,
        ],
        available_cash_node: "cash".into(),
        voluntary_prepayment: Some(PrepaymentSpec {
            amount: "vol_prepay".into(),
            facilities: FacilitySelection::AllEligible,
        }),
        ecf_sweep: Some(EcfSweepSpec {
            cash_measure: "ecf_base".into(),
            deductions: vec![EcfTerm::PaidVoluntaryPrepayment],
            credits: Vec::new(),
            sweep_percentage: 0.50,
            facilities: FacilitySelection::AllEligible,
            payment_lag_days: None,
            step_down: Some(EcfStepDownSpec {
                metric: "lev_proxy".into(),
                tiers: vec![
                    EcfSweepTier {
                        max_threshold: 3.0,
                        sweep_percentage: 0.0,
                    },
                    EcfSweepTier {
                        max_threshold: 4.0,
                        sweep_percentage: 0.25,
                    },
                ],
            }),
        }),
        ..Default::default()
    });
    let model = b.build().expect("valid step-down model");
    let market = usd_market(issue);
    let res = Evaluator::new()
        .evaluate_with_market(&model, &market, issue, ObservationCutoff::FullSnapshot)
        .expect("evaluates");
    let cs = res.cs_cashflows.as_ref().expect("cs_cashflows");

    // Q1: lev=4.5 (> 4.0 -> 50%), ECF = 100k - 20k voluntary = 80k -> sweep = 40k.
    assert!(
        (cs.get_component("voluntary_prepayment", "TL-1", &q1)
            .expect("q1 vol")
            - 20_000.0)
            .abs()
            < 1e-6
    );
    assert!(
        (cs.get_component("sweep_prepayment", "TL-1", &q1)
            .expect("q1 sweep")
            - 40_000.0)
            .abs()
            < 1e-6
    );
    // Q2: lev=3.8 (<= 4.0 -> 25%), ECF = 100k - 0 = 100k -> sweep = 25k.
    assert!(
        (cs.get_component("sweep_prepayment", "TL-1", &q2)
            .expect("q2 sweep")
            - 25_000.0)
            .abs()
            < 1e-6
    );
    // Q3: lev=2.9 (<= 3.0 -> 0%), sweep = 0.
    assert!(
        (cs.get_component("sweep_prepayment", "TL-1", &q3)
            .expect("q3 sweep"))
        .abs()
            < 1e-9
    );
}

/// Distribution lock-up gate traps excess cash into `retained_cash` or sweeps it
/// to `trap_sweep_facilities`, enforces `minimum_cash_node`, and rejects non-Boolean
/// gate conditions.
#[test]
fn distribution_gate_blocks_or_sweeps_excess_and_rejects_non_boolean() {
    let issue = date!(2025 - 01 - 01);
    let maturity = date!(2028 - 01 - 01);
    let q1 = PeriodId::quarter(2025, 1).expect("q1");
    let q2 = PeriodId::quarter(2025, 2).expect("q2");

    let run_case = |condition: &str, trap_sweep: Option<FacilitySelection>| {
        let tl = make_term_loan("TL-1", 500_000.0, 0.04, issue, maturity);
        let mut b = ModelBuilder::new("cash-trap");
        b.periods("2025Q1..2025Q2", None).expect("periods");
        b.value(
            "cash",
            &[
                (q1, AmountOrScalar::scalar(200_000.0)),
                (q2, AmountOrScalar::scalar(200_000.0)),
            ],
        );
        b.value(
            "min_cash",
            &[
                (q1, AmountOrScalar::scalar(50_000.0)),
                (q2, AmountOrScalar::scalar(50_000.0)),
            ],
        );
        b.value(
            "dscr",
            &[
                (q1, AmountOrScalar::scalar(1.10)), // below 1.25 -> locked
                (q2, AmountOrScalar::scalar(1.40)), // above 1.25 -> open
            ],
        );
        b.add_debt("TL-1", FinancialStatementInstrument::TermLoan(tl));
        b.waterfall(WaterfallSpec {
            priority_of_payments: vec![
                PaymentPriority::Fees,
                PaymentPriority::Interest,
                PaymentPriority::Amortization,
                PaymentPriority::Equity,
            ],
            available_cash_node: "cash".into(),
            minimum_cash_node: Some("min_cash".into()),
            distribution_gate: Some(DistributionGateSpec {
                condition: condition.into(),
                trap_sweep_facilities: trap_sweep,
            }),
            ..Default::default()
        });
        let model = b.build().expect("valid model");
        Evaluator::new().evaluate_with_market(
            &model,
            &usd_market(issue),
            issue,
            ObservationCutoff::FullSnapshot,
        )
    };

    // Case 1: Retain trapped cash on balance sheet.
    let res_retain = run_case("dscr >= 1.25", None).expect("retain gate evaluates");
    let cs_retain = res_retain.cs_cashflows.as_ref().expect("cs");
    assert_eq!(cs_retain.equity_distribution[&q1].amount(), 0.0);
    assert!(
        cs_retain.retained_cash[&q1].amount() > 50_000.0,
        "Q1 trapped excess + min_cash stays in retained_cash"
    );
    assert!(
        res_retain.meta.warnings.iter().any(|w| matches!(
            w,
            EvalWarning::CapitalStructure {
                period,
                warning: CapitalStructureWarning::DistributionBlocked { amount },
            } if *period == q1 && *amount > 0.0
        )),
        "Q1 must emit DistributionBlocked warning"
    );
    // Q2 gate opens: 50k min_cash retained, excess goes to equity.
    assert!((cs_retain.retained_cash[&q2].amount() - 50_000.0).abs() < 1e-6);
    assert!(cs_retain.equity_distribution[&q2].amount() > 100_000.0);

    // Case 2: Sweep trapped cash into TL-1.
    let res_sweep = run_case("dscr >= 1.25", Some(FacilitySelection::AllEligible))
        .expect("trap sweep evaluates");
    let cs_sweep = res_sweep.cs_cashflows.as_ref().expect("cs");
    assert_eq!(cs_sweep.equity_distribution[&q1].amount(), 0.0);
    assert!((cs_sweep.retained_cash[&q1].amount() - 50_000.0).abs() < 1e-6);
    assert!(
        cs_sweep
            .get_component("sweep_prepayment", "TL-1", &q1)
            .expect("trap sweep paid")
            > 100_000.0
    );

    // Case 3: Non-Boolean expression is rejected strictly.
    assert!(run_case("dscr", None).is_err());
}

/// Revolver availability components (`cs.commitment`, `cs.lc_outstanding`,
/// `cs.undrawn_capacity`, `cs.revolver_draw`) plus dynamic auto-draw on
/// operating/debt-service/min-cash shortfalls and auto-repay from excess cash,
/// verifying schedule rebuilds and exhaustion warnings.
#[test]
fn revolver_availability_and_dynamic_liquidity_plug_auto_draw_repay_and_exhaustion() {
    let issue = date!(2024 - 12 - 15);
    let as_of = issue;
    let maturity = date!(2027 - 12 - 15);
    let q1 = PeriodId::quarter(2025, 1).expect("q1");
    let q2 = PeriodId::quarter(2025, 2).expect("q2");
    let q3 = PeriodId::quarter(2025, 3).expect("q3");
    let q4 = PeriodId::quarter(2025, 4).expect("q4");

    let rcf = make_revolver("RCF", 500_000.0, 0.0, issue, maturity);
    let tl = make_term_loan("TL-1", 1_000_000.0, 0.08, issue, maturity);

    let mut b = ModelBuilder::new("revolver-plug");
    b.periods("2025Q1..2025Q4", None).expect("periods");
    // Q1: negative operating cash (-100k) + debt service + 50k min cash -> auto-draws RCF.
    // Q2: strong positive cash (400k) -> pays debt service, keeps 50k min cash, auto-repays RCF.
    // Q3: severe crisis (-800k) -> exhausts full 500k commitment and emits RevolverExhausted.
    // Q4: neutral cash (100k).
    b.value(
        "cash",
        &[
            (q1, AmountOrScalar::scalar(-100_000.0)),
            (q2, AmountOrScalar::scalar(400_000.0)),
            (q3, AmountOrScalar::scalar(-800_000.0)),
            (q4, AmountOrScalar::scalar(100_000.0)),
        ],
    );
    b.value(
        "min_cash",
        &[
            (q1, AmountOrScalar::scalar(50_000.0)),
            (q2, AmountOrScalar::scalar(50_000.0)),
            (q3, AmountOrScalar::scalar(50_000.0)),
            (q4, AmountOrScalar::scalar(50_000.0)),
        ],
    );
    // Downstream DSL formulas reading the new cs.* revolver components.
    b.compute("rcf_commit", "cs.commitment.RCF")
        .expect("formula");
    b.compute("rcf_undrawn", "cs.undrawn_capacity.RCF")
        .expect("formula");
    b.compute("rcf_draw", "cs.revolver_draw.RCF")
        .expect("formula");
    b.compute("rcf_lc", "cs.lc_outstanding.RCF")
        .expect("formula");

    b.add_debt("RCF", FinancialStatementInstrument::RevolvingCredit(rcf));
    b.add_debt("TL-1", FinancialStatementInstrument::TermLoan(tl));
    b.waterfall(WaterfallSpec {
        priority_of_payments: vec![
            PaymentPriority::Fees,
            PaymentPriority::Interest,
            PaymentPriority::Amortization,
            PaymentPriority::Equity,
        ],
        payment_classes: vec![PaymentClassSpec {
            id: "1L".into(),
            rank: 0,
            instrument_ids: vec!["RCF".into(), "TL-1".into()],
        }],
        available_cash_node: "cash".into(),
        minimum_cash_node: Some("min_cash".into()),
        revolver_liquidity: Some(RevolverLiquiditySpec {
            facility_ids: vec!["RCF".into()],
            auto_draw: true,
            auto_repay: true,
        }),
        ..Default::default()
    });

    let model = b.build().expect("valid revolver plug model");
    let res = Evaluator::new()
        .evaluate_with_market(
            &model,
            &usd_market(as_of),
            as_of,
            ObservationCutoff::FullSnapshot,
        )
        .expect("revolver plug evaluates");
    let cs = res.cs_cashflows.as_ref().expect("cs");

    // Q1: auto-draw covers -100k cash + debt service + 50k min cash -> balance = draw, undrawn = 500k - draw.
    let q1_draw = cs
        .get_component("revolver_draw", "RCF", &q1)
        .expect("q1 draw");
    assert!(
        q1_draw > 150_000.0,
        "expected draw > 150k to cover -100k cash + 50k min cash + debt service, got {q1_draw}"
    );
    assert!((cs.revolver_draws[&q1].amount() - q1_draw).abs() < 1e-6);
    assert!((res.get("rcf_draw", &q1).expect("dsl draw") - q1_draw).abs() < 1e-6);
    assert!((res.get("rcf_commit", &q1).expect("dsl commit") - 500_000.0).abs() < 1e-6);
    assert!((res.get("rcf_lc", &q1).expect("dsl lc")).abs() < 1e-9);
    let q1_undrawn = res.get("rcf_undrawn", &q1).expect("dsl undrawn");
    assert!((q1_undrawn - (500_000.0 - q1_draw)).abs() < 1e-6);
    assert!(
        (cs.retained_cash[&q1].amount() - 50_000.0).abs() < 1e-6,
        "minimum cash preserved after auto-draw"
    );
    assert_eq!(cs.equity_distribution[&q1].amount(), 0.0);

    // Q2: rebuilt schedule accrues interest on Q1's drawn balance, and excess cash auto-repays RCF to 0!
    let q2_rcf_int = cs
        .get_component("interest_expense_cash", "RCF", &q2)
        .expect("q2 rcf interest");
    assert!(
        q2_rcf_int > 0.0,
        "Q2 must accrue interest on Q1 dynamic revolver draw (got {q2_rcf_int})"
    );
    assert!(
        (cs.get_component("debt_balance", "RCF", &q2)
            .expect("q2 bal"))
        .abs()
            < 1e-6,
        "Q2 excess cash should fully auto-repay the RCF"
    );
    assert!(
        (cs.get_component("undrawn_capacity", "RCF", &q2)
            .expect("q2 undrawn")
            - 500_000.0)
            .abs()
            < 1e-6
    );
    assert!(cs.equity_distribution[&q2].amount() > 0.0);

    // Q3: -800k cash shortfall exceeds 500k commitment -> draws full 500k, emits RevolverExhausted.
    assert!(
        (cs.get_component("revolver_draw", "RCF", &q3)
            .expect("q3 draw")
            - 500_000.0)
            .abs()
            < 1e-6
    );
    assert!(
        (cs.get_component("undrawn_capacity", "RCF", &q3)
            .expect("q3 undrawn"))
        .abs()
            < 1e-6
    );
    assert!(
        res.meta.warnings.iter().any(|w| matches!(
            w,
            EvalWarning::CapitalStructure {
                period,
                warning: CapitalStructureWarning::RevolverExhausted { shortfall },
            } if *period == q3 && *shortfall > 300_000.0
        )),
        "Q3 must emit RevolverExhausted warning"
    );
}
