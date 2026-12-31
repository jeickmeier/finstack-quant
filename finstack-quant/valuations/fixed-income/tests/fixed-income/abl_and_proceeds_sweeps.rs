//! Integration tests for Slice 4: corporate ABL borrowing bases, overadvance
//! auto-paydown, revolving credit term-out conversion, and event-driven
//! mandatory proceeds sweeps on term loans.

use std::collections::BTreeMap;

use finstack_quant_cashflows::CashflowProvider;
use finstack_quant_cashflows::builder::{
    AmortizationSpec, LevelPaymentResetPolicy, PrepaymentApplicationOrder, RateSpec,
};
use finstack_quant_core::cashflow::CFKind;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{BusinessDayConvention, Date, DayCount, StubKind, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::{Attributes, CurveId, InstrumentId};
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::metrics::{MetricId, returns::YieldBasis};
use finstack_quant_valuations_fixed_income::loan_terms::{
    CommitmentStep, LetterOfCreditSpec, ProceedsEvent, ProceedsSource, ProceedsSweepRule,
};
use finstack_quant_valuations_fixed_income::revolving_credit::{
    AblBalanceUpdate, AblCollateralCategory, AblReserve, CorporateBorrowingBaseSpec,
    DrawRepayEvent, DrawRepaySpec, OveradvancePolicy, RevolverTermOutSpec, RevolvingCredit,
    RevolvingCreditFees,
};
use finstack_quant_valuations_fixed_income::term_loan::{TermLoan, TermLoanCovenantEvents};
use rust_decimal::Decimal;
use rust_decimal_macros::dec;
use time::macros::date;

fn usd(amount: f64) -> Money {
    Money::new(amount, Currency::USD).expect("finite USD amount")
}

fn usd_market(base: Date) -> MarketContext {
    let disc = DiscountCurve::builder("USD-OIS")
        .base_date(base)
        .knots([(0.0, 1.0), (5.0, 0.85)])
        .day_count(DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("discount curve");
    MarketContext::new().insert(disc).expect("insert disc")
}

fn base_revolver(issue: Date, maturity: Date, commitment: f64, drawn: f64) -> RevolvingCredit {
    RevolvingCredit::builder()
        .id(InstrumentId::new("ABL-RCF"))
        .commitment(usd(commitment))
        .drawn(usd(drawn))
        .issue_date(issue)
        .maturity(maturity)
        .rate(RateSpec::Fixed {
            rate: rust_decimal::Decimal::new(8, 2),
        })
        .day_count(DayCount::Thirty360)
        .yield_basis(YieldBasis::Act360)
        .frequency(Tenor::quarterly())
        .quote_compounding(finstack_quant_core::math::Compounding::QUARTERLY)
        .fees(RevolvingCreditFees::flat(50.0, 0.0, 25.0).expect("fees"))
        .draw_repay_spec(DrawRepaySpec::Deterministic(Vec::new()))
        .discount_curve_id(CurveId::new("USD-OIS"))
        .credit_curve_id_opt(None)
        .recovery_rate(0.40)
        .stub(StubKind::None)
        .business_day_convention(BusinessDayConvention::Unadjusted)
        .attributes(Attributes::new())
        .build()
        .expect("valid revolver")
}

#[test]
fn corporate_abl_collateral_borrowing_base_caps_availability_and_keeps_fees_on_commitment() {
    let issue = date!(2025 - 01 - 01);
    let maturity = date!(2026 - 01 - 01);

    // Collateral:
    // - A/R: 10M * 85% = 8.5M
    // - Inventory: 10M * 50% = 5.0M -> sublimit 4.0M -> concentration cap 25% of gross BB:
    //   b <= (0.25 / 0.75) * 8.5M = 2.833333...M (gross = 11.333333...M)
    // - Dilution reserve: 0.333333...M -> net opening BB = 11.0M (commitment = 15M).
    // Update on 2025-07-01: A/R drops to 6M (5.1M advance), Inventory cap = 1.7M -> gross 6.8M - 0.8M reserve = 6.0M!
    let bb = CorporateBorrowingBaseSpec::Collateral {
        categories: vec![
            AblCollateralCategory {
                name: "ar".into(),
                eligible_balance: usd(10_000_000.0),
                advance_rate: 0.85,
                sublimit: None,
                max_concentration: None,
            },
            AblCollateralCategory {
                name: "inventory".into(),
                eligible_balance: usd(10_000_000.0),
                advance_rate: 0.50,
                sublimit: Some(usd(4_000_000.0)),
                max_concentration: Some(0.25),
            },
        ],
        reserves: vec![AblReserve {
            name: "dilution".into(),
            amount: usd(333_333.333_333_333_3),
        }],
        balance_updates: vec![AblBalanceUpdate {
            date: date!(2025 - 07 - 01),
            category_balances: BTreeMap::from([("ar".into(), usd(6_000_000.0))]),
            reserves: Some(vec![AblReserve {
                name: "dilution".into(),
                amount: usd(800_000.0),
            }]),
        }],
    };

    let mut rcf = base_revolver(issue, maturity, 15_000_000.0, 8_000_000.0);
    rcf.borrowing_base = Some(bb);
    rcf.overadvance_policy = OveradvancePolicy::AutoPaydown;
    rcf.validate().expect("valid ABL revolver");

    // Opening BB = 11M < 15M commitment -> effective_limit = 11M, available_capacity = 3M.
    assert!((rcf.borrowing_base_at(issue).expect("bb").amount() - 11_000_000.0).abs() < 1e-2);
    assert!((rcf.effective_limit_at(issue).amount() - 11_000_000.0).abs() < 1e-2);
    assert!((rcf.effective_limit_at(date!(2025 - 07 - 01)).amount() - 6_000_000.0).abs() < 1e-2);

    let market = usd_market(issue);
    let priced = rcf
        .price_with_metrics(
            &market,
            issue,
            &[MetricId::custom("available_capacity")],
            Default::default(),
        )
        .expect("available_capacity metric");
    let avail = priced.get_measures()[&MetricId::custom("available_capacity")];
    assert!(
        (avail - 3_000_000.0).abs() < 1e-2,
        "available_capacity must use min(commitment, bb) - drawn = 3M, got {avail}"
    );

    // Draw above BB (8M + 4M = 12M > 11M BB, even though <= 15M commitment) must be rejected!
    let mut bad_draw = rcf.clone();
    bad_draw.draw_repay_spec = DrawRepaySpec::Deterministic(vec![DrawRepayEvent {
        date: date!(2025 - 03 - 01),
        amount: usd(4_000_000.0),
        is_draw: true,
    }]);
    assert!(
        bad_draw.validate().is_err(),
        "draw exceeding borrowing base must fail validation"
    );

    // Cashflow schedule under AutoPaydown:
    // - Q1 & Q2: drawn = 8M, contractual commitment = 15M -> undrawn = 7M ->
    //   quarterly commitment fee = 7M * 50bp / 4 = 8,750; facility fee = 15M * 25bp / 4 = 9,375.
    // - On 2025-07-01: BB drops to 6M -> automatic CFKind::PrePayment cure of 2M!
    // - Q3 & Q4: drawn = 6M -> quarterly interest = 6M * 8% / 4 = 120,000 (down from 160,000).
    let sched = rcf.cashflow_schedule(&market, issue).expect("schedule");
    let cure = sched
        .get_flows()
        .iter()
        .find(|f| f.get_kind() == CFKind::PrePayment && f.get_date() == date!(2025 - 07 - 01))
        .expect("mandatory auto-paydown cure on 2025-07-01");
    assert!((cure.get_amount().amount() - 2_000_000.0).abs() < 1e-4);

    let q1_commit_fee = sched
        .get_flows()
        .iter()
        .find(|f| f.get_kind() == CFKind::CommitmentFee && f.get_date() == date!(2025 - 04 - 01))
        .expect("q1 commitment fee");
    assert!(
        (q1_commit_fee.get_amount().amount() - 8_750.0).abs() < 1e-2,
        "commitment fee must accrue on contractual undrawn (7M), got {}",
        q1_commit_fee.get_amount()
    );
    let q3_int = sched
        .get_flows()
        .iter()
        .find(|f| f.get_kind() == CFKind::Fixed && f.get_date() == date!(2025 - 10 - 01))
        .expect("q3 interest");
    assert!(
        (q3_int.get_amount().amount() - 120_000.0).abs() < 1e-2,
        "Q3 interest must reflect post-cure 6M balance (120k), got {}",
        q3_int.get_amount()
    );
}

#[test]
fn overadvance_policy_error_vs_auto_paydown_and_lc_hard_limit() {
    let issue = date!(2025 - 01 - 01);
    let maturity = date!(2026 - 01 - 01);
    let step_date = date!(2025 - 07 - 01);

    let mut rcf = base_revolver(issue, maturity, 10_000_000.0, 8_000_000.0);
    rcf.commitment_steps = vec![CommitmentStep {
        date: step_date,
        amount: usd(5_000_000.0),
        reduction_fee_bp: Decimal::ZERO,
    }];

    // Default OveradvancePolicy::Error rejects step-down below drawn balance.
    assert!(rcf.validate().is_err());

    // AutoPaydown accepts and emits a 3M CFKind::PrePayment cure on step_date.
    rcf.overadvance_policy = OveradvancePolicy::AutoPaydown;
    rcf.validate().expect("auto paydown valid");
    let sched = rcf
        .cashflow_schedule(&usd_market(issue), issue)
        .expect("schedule");
    let cure = sched
        .get_flows()
        .iter()
        .find(|f| f.get_kind() == CFKind::PrePayment && f.get_date() == step_date)
        .expect("auto paydown flow");
    assert!((cure.get_amount().amount() - 3_000_000.0).abs() < 1e-4);

    // Schedule borrowing base dropping below LC outstanding alone must STILL error even under AutoPaydown!
    let mut lc_breach = base_revolver(issue, maturity, 10_000_000.0, 4_000_000.0);
    lc_breach.overadvance_policy = OveradvancePolicy::AutoPaydown;
    lc_breach.lc = Some(LetterOfCreditSpec {
        sublimit: usd(5_000_000.0),
        outstanding: usd(4_000_000.0),
        fee_bp: Some(150.0),
        fronting_fee_bp: 12.5,
        leq: 0.5,
        events: Vec::new(),
    });
    lc_breach.borrowing_base = Some(CorporateBorrowingBaseSpec::Schedule {
        caps: vec![(issue, usd(10_000_000.0)), (step_date, usd(3_000_000.0))],
    });
    assert!(
        lc_breach.validate().is_err(),
        "LC outstanding (4M) exceeding borrowing base (3M) cannot be cured by cash paydown"
    );
}

#[test]
fn revolver_term_out_converts_to_level_payment_amortizing_leg_with_fee_and_margin_step() {
    let issue = date!(2025 - 01 - 01);
    let conversion = date!(2026 - 01 - 01);
    let maturity = date!(2027 - 01 - 01);
    let market = usd_market(issue);

    let mut rcf = base_revolver(issue, maturity, 10_000_000.0, 4_000_000.0);
    rcf.term_out = Some(RevolverTermOutSpec {
        conversion_date: conversion,
        amortization: AmortizationSpec::LevelPayment {
            start: None,
            end: None,
            final_notional: Some(usd(0.0)),
            amortization_periods: None,
            reset_policy: LevelPaymentResetPolicy::ReamortizeOnReset,
        },
        term_out_fee_bp: dec!(50), // 50 bp * 4M = 20,000 one-off fee
        term_out_margin_step_bp: dec!(200), // 8% -> 10% after conversion
    });
    rcf.validate().expect("valid term-out revolver");

    // Draws after conversion_date are rejected.
    let mut bad_draw = rcf.clone();
    bad_draw.draw_repay_spec = DrawRepaySpec::Deterministic(vec![DrawRepayEvent {
        date: date!(2026 - 04 - 01),
        amount: usd(1_000_000.0),
        is_draw: true,
    }]);
    assert!(bad_draw.validate().is_err());

    let sched = rcf
        .cashflow_schedule(&market, issue)
        .expect("term-out schedule");

    // 1. Term-out fee on conversion_date = 20,000.
    let fee = sched
        .get_flows()
        .iter()
        .find(|f| f.get_kind() == CFKind::Fee && f.get_date() == conversion)
        .expect("term-out conversion fee");
    assert!((fee.get_amount().amount() - 20_000.0).abs() < 1e-2);

    // 2. Undrawn commitment fees cease after conversion_date.
    assert!(
        sched
            .get_flows()
            .iter()
            .filter(|f| f.get_kind() == CFKind::CommitmentFee)
            .all(|f| f.get_date() <= conversion),
        "commitment fees must cease after term-out conversion"
    );

    // Independent amortization table in USD for four end-of-quarter
    // installments of 1,063,271.510869 on 4M at 2.5% per quarter.
    // Check each component within a tenth of a cent.
    for (date, interest, principal) in [
        (date!(2026 - 04 - 01), 100_000.0, 963_271.510_869),
        (date!(2026 - 07 - 01), 75_918.212_228, 987_353.298_641),
        (date!(2026 - 10 - 01), 51_234.379_762, 1_012_037.131_107),
        (date!(2027 - 01 - 01), 25_933.451_485, 1_037_338.059_384),
    ] {
        for (kinds, expected) in [
            (&[CFKind::Fixed][..], interest),
            (&[CFKind::Amortization, CFKind::Notional][..], principal),
        ] {
            let mut rows = sched.get_flows().iter().filter(|row| {
                row.get_date() == date
                    && kinds.contains(&row.get_kind())
                    && row.get_amount().amount() > 0.0
            });
            let amount = rows
                .next()
                .expect("term-out installment")
                .get_amount()
                .amount();
            assert!(
                (amount - expected).abs() < 1e-3,
                "{date}, {kinds:?}: {amount} vs {expected}"
            );
            assert!(rows.next().is_none(), "duplicate installment on {date}");
        }
    }
    let balances = sched.outstanding_by_date().expect("term-out balances");
    assert!(balances.last().expect("closing balance").1.amount().abs() < 1e-2);
}

#[test]
fn term_loan_proceeds_sweeps_apply_de_minimis_reinvestment_window_and_order_override() {
    let issue = date!(2025 - 01 - 01);
    let maturity = date!(2026 - 01 - 01);
    let market = usd_market(issue);

    // 4-quarter straight-line amortizing term loan (1,000,000 -> 0 => 250k/quarter).
    // Default loan order = InverseOrder; AssetDisposal rule overrides to ForwardOrder!
    // Event on 2025-02-01: 600k net proceeds, 200k reinvested -> 400k eligible.
    // De-minimis basket = 150k -> 250k excess * 100% = 250k sweep!
    // Reinvestment window = 30 days -> due on 2025-03-03 (before Q1 amort on 2025-04-01)!
    // Under ForwardOrder override, the 250k sweep credits Q1's 250k scheduled installment to 0!
    let mut loan = TermLoan::example().expect("example");
    loan.id = "TL-PROCEEDS".into();
    loan.notional_limit = usd(1_000_000.0);
    loan.issue_date = issue;
    loan.maturity = maturity;
    loan.rate = RateSpec::Fixed {
        rate: rust_decimal::Decimal::new(8, 2),
    };
    loan.frequency = Tenor::quarterly();
    loan.day_count = DayCount::Thirty360;
    loan.business_day_convention = BusinessDayConvention::Unadjusted;
    loan.calendar_id = None;
    loan.stub = StubKind::None;
    loan.amortization = AmortizationSpec::LinearTo {
        final_notional: usd(0.0),
    };
    loan.prepayment_application_order = PrepaymentApplicationOrder::InverseOrder;
    loan.covenants = Some(TermLoanCovenantEvents {
        proceeds_rules: vec![
            ProceedsSweepRule {
                source: ProceedsSource::AssetDisposal,
                sweep_fraction: 1.0,
                de_minimis_threshold: Some(usd(150_000.0)),
                reinvestment_window_days: Some(30),
                application_order: Some(PrepaymentApplicationOrder::ForwardOrder),
            },
            ProceedsSweepRule {
                source: ProceedsSource::Insurance,
                sweep_fraction: 0.5,
                de_minimis_threshold: Some(usd(100_000.0)),
                reinvestment_window_days: None,
                application_order: None,
            },
        ],
        proceeds_events: vec![
            ProceedsEvent {
                date: date!(2025 - 02 - 01),
                source: ProceedsSource::AssetDisposal,
                net_proceeds: usd(600_000.0),
                reinvested_amount: Some(usd(200_000.0)),
            },
            // Below de-minimis basket (80k <= 100k): produces zero sweep!
            ProceedsEvent {
                date: date!(2025 - 05 - 01),
                source: ProceedsSource::Insurance,
                net_proceeds: usd(80_000.0),
                reinvested_amount: None,
            },
        ],
        ..Default::default()
    });
    loan.validate().expect("valid proceeds loan");

    let sched = loan.cashflow_schedule(&market, issue).expect("schedule");
    let sweeps: Vec<_> = sched
        .get_flows()
        .iter()
        .filter(|f| f.get_kind() == CFKind::PrePayment)
        .collect();
    assert_eq!(
        sweeps.len(),
        1,
        "only AssetDisposal exceeds de-minimis basket"
    );
    assert_eq!(sweeps[0].get_date(), date!(2025 - 03 - 03));
    assert!((sweeps[0].get_amount().amount() - 250_000.0).abs() < 1e-4);

    // ForwardOrder override credits Q1 (2025-04-01) scheduled installment to 0;
    // Q2, Q3, Q4 each pay 250k!
    let amorts: Vec<(Date, f64)> = sched
        .get_flows()
        .iter()
        .filter(|f| f.get_kind() == CFKind::Amortization)
        .map(|f| (f.get_date(), f.get_amount().amount()))
        .collect();
    assert_eq!(
        amorts.len(),
        3,
        "Q1 amortized installment credited by ForwardOrder: {amorts:?}"
    );
    assert_eq!(amorts[0].0, date!(2025 - 07 - 01));
    for &(_, amt) in &amorts {
        assert!((amt - 250_000.0).abs() < 1e-2);
    }

    // Now test the same event under ProRata override: remaining 4 installments scale by 750/1000 = 0.75 (187.5k each).
    let mut prorata_loan = loan;
    prorata_loan.covenants.as_mut().expect("cov").proceeds_rules[0].application_order =
        Some(PrepaymentApplicationOrder::ProRata);
    let pr_sched = prorata_loan
        .cashflow_schedule(&market, issue)
        .expect("prorata schedule");
    let pr_amorts: Vec<f64> = pr_sched
        .get_flows()
        .iter()
        .filter(|f| f.get_kind() == CFKind::Amortization)
        .map(|f| f.get_amount().amount())
        .collect();
    assert_eq!(pr_amorts.len(), 4);
    for amt in pr_amorts {
        assert!(
            (amt - 187_500.0).abs() < 1e-2,
            "ProRata must scale remaining installments to 187.5k, got {amt}"
        );
    }
}
