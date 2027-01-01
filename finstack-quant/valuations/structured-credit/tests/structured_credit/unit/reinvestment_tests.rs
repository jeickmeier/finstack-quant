//! Deal-level reinvestment: `pool.reinvestment_period` alone decides which
//! notes are held flat, which amortize inside the window, and what the
//! recycled principal buys. The 2026-09-15 audit found reinvestment silently
//! inert unless every note also carried per-tranche revolving flags.

use finstack_quant_cashflows::builder::RateSpec;
use finstack_quant_cashflows::builder::{DefaultModelSpec, PrepaymentModelSpec, RecoveryModelSpec};
use finstack_quant_core::FxHashMap;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::money::Money;
use finstack_quant_valuations_core::results::structured_credit::TrancheSeniority;
use finstack_quant_valuations_fixed_income::bond::Bond;
use finstack_quant_valuations_structured_credit::structured_credit::{
    AssetPool, CoverageTestAction, CoverageTestSpec, DealType, InstrumentCollateral, PoolAsset,
    ReinvestmentAssumptions, ReinvestmentCriteria, ReinvestmentPeriod, StructuredCredit, Tranche,
    TrancheCashflows, TrancheStructure,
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

const CLOSE: (i32, u8, u8) = (2024, 1, 1);
const WINDOW_END: (i32, u8, u8) = (2027, 1, 1);
const MATURITY: (i32, u8, u8) = (2032, 1, 1);

fn window(amortizing: &[&str], assumptions: Option<ReinvestmentAssumptions>) -> ReinvestmentPeriod {
    ReinvestmentPeriod {
        end: d(WINDOW_END.0, WINDOW_END.1, WINDOW_END.2),
        is_active: true,
        criteria: ReinvestmentCriteria::default(),
        amortizing_tranches: amortizing.iter().map(|id| (*id).to_string()).collect(),
        assumptions: assumptions.or(Some(ReinvestmentAssumptions {
            spread_bp: 800.0,
            price_pct: 100.0,
            maturity_months: 96,
            forward_curve_id: None,
            reset_lag_days: None,
            all_in_floor_bp: None,
            day_count: DayCount::Act360,
        })),
    }
}

/// Five-class CLO from the audit: ten 10M bullet loans at 8%, A 60 / B 15 /
/// C 10 / D 5 / E 10 (equity). 20% CPR supplies principal to recycle; no
/// defaults unless `cdr` says otherwise.
fn clo(
    period: Option<ReinvestmentPeriod>,
    cdr: f64,
    tests: Vec<CoverageTestSpec>,
) -> (StructuredCredit, Date) {
    let close = d(CLOSE.0, CLOSE.1, CLOSE.2);
    let maturity = d(MATURITY.0, MATURITY.1, MATURITY.2);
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
    pool.reinvestment_period = period;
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
                id: "CLO-REINVEST".into(),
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
        PrepaymentModelSpec::constant_cpr(0.20).expect("valid model");
    deal.credit_model.default_spec = DefaultModelSpec::constant_cdr(cdr).expect("valid model");
    deal.credit_model.recovery_spec = RecoveryModelSpec::constant(0.4, 0).expect("valid model");
    (deal, close)
}

fn simulate(
    period: Option<ReinvestmentPeriod>,
    cdr: f64,
    tests: Vec<CoverageTestSpec>,
) -> FxHashMap<String, TrancheCashflows> {
    let (deal, as_of) = clo(period, cdr, tests);
    let market = market(as_of);
    deal.run_simulation(&market, as_of)
        .map(|run| run.tranches)
        .expect("simulation")
}

fn assert_held_flat(note: &TrancheCashflows) {
    assert!(
        note.principal_flows
            .iter()
            .all(|(date, _)| *date > window_end()),
        "{} must receive no principal while the deal reinvests",
        note.tranche_id
    );
}

fn window_end() -> Date {
    d(WINDOW_END.0, WINDOW_END.1, WINDOW_END.2)
}

#[test]
fn every_note_is_held_flat_inside_the_window_by_default() {
    let results = simulate(Some(window(&[], None)), 0.0, Vec::new());
    for note in ["A", "B", "C", "D"] {
        assert_held_flat(&results[note]);
        assert!(
            results[note].deferred_flows.is_empty(),
            "{note} keeps its coupon on the recycled pool"
        );
    }
    // Offline quarterly prepayment at 20% annual CPR on USD 100m at par.
    let first = results["A"].principal_flows[0];
    assert_eq!(first.0, d(2027, 1, 4));
    assert!((first.1.amount() - 5_425_839.099_682_417).abs() < 1e-6);
    assert!((results["A"].total_principal.amount() - 60_000_000.0).abs() < 1e-6);
    assert!(results["A"].final_balance.amount() < 1.0);

    let control = simulate(None, 0.0, Vec::new());
    let first = control["A"].principal_flows[0];
    assert_eq!(first.0, d(2024, 4, 1));
    assert!((first.1.amount() - 5_425_839.099_682_417).abs() < 1e-6);
}

#[test]
fn amortizing_tranches_are_paid_down_inside_the_window() {
    let results = simulate(Some(window(&["A"], None)), 0.0, Vec::new());
    // Offline quarterly reductions of the USD 100m bullet at 20% annual
    // CPR. The twelfth payment rolls past January 1 under NYSE Following.
    let expected = [
        5_425_839.099_682_417,
        5_131_441.800_325_992,
        4_853_018.024_746_457,
        4_589_701.075_245_128,
        4_340_671.279_745_934,
        4_105_153.440_260_793_5,
        3_882_414.419_797_165_3,
        3_671_760.860_196_102,
        3_472_537.023_796_747,
        3_284_122.752_208_634_7,
        3_105_931.535_837_732_3,
    ];
    let principal = &results["A"].principal_flows;
    for (index, payment) in expected.iter().enumerate() {
        assert!(principal[index].0 <= window_end());
        assert!((principal[index].1.amount() - payment).abs() < 1e-6);
    }
    assert!(principal[expected.len()].0 > window_end());
    for junior in ["B", "C", "D"] {
        assert_held_flat(&results[junior]);
    }
    let held_flat = simulate(Some(window(&[], None)), 0.0, Vec::new());
    // Independent 32-quarter ACT/360 projection with sequential debt
    // principal, 20% annual CPR and NYSE Following settlement.
    assert!((results["E"].total_interest.amount() - 8_334_477.355_568_07).abs() < 1e-6);
    assert!((held_flat["E"].total_interest.amount() - 13_669_449.597_168_019).abs() < 1e-6);
}

#[test]
fn reinvestment_assumptions_change_the_replacement_collateral() {
    let pro_rata = simulate(Some(window(&[], None)), 0.0, Vec::new());
    // Replacement loans at a 3.50% fixed coupon bought at 99 with a six-year
    // tenor, against an 8% pool cloned at par.
    let assumed = simulate(
        Some(window(
            &[],
            Some(ReinvestmentAssumptions {
                spread_bp: 350.0,
                price_pct: 99.0,
                maturity_months: 72,
                forward_curve_id: None,
                reset_lag_days: None,
                all_in_floor_bp: None,
                day_count: DayCount::Act360,
            }),
        )),
        0.0,
        Vec::new(),
    );
    // Offline April-July ACT/360 projection at 91 days with USD
    // 5,425,839.099682 recycled and USD 5.55m annual debt coupons.
    for (book, expected) in [
        (&pro_rata, 619_305.555_555_555_5),
        (&assumed, 558_071.520_688_151_9),
    ] {
        let second = book["E"].interest_flows[1];
        assert_eq!(second.0, d(2024, 7, 1));
        assert!((second.1.amount() - expected).abs() < 1e-6);
    }
    // Lifetime ACT/360 ledger with 11 purchases. The six-year replacement
    // bullets and extra par bought at 99 repay the notes by legal final.
    assert!((pro_rata["E"].total_interest.amount() - 13_669_449.597_168_019).abs() < 1e-6);
    assert!((assumed["E"].total_interest.amount() - 4_548_717.305_042_665).abs() < 1e-6);
    for note in ["A", "B", "C", "D"] {
        assert_held_flat(&assumed[note]);
        assert!(
            assumed[note].final_balance.amount() < 1.0,
            "{note} is repaid in full: the par build at 99 and the bullets maturing \
             inside the deal's life cover the notes"
        );
    }
}

/// `all_in_floor_bp` is quoted in basis points: a 600bp floor under a 350bp
/// fixed replacement coupon buys the same collateral as a 600bp coupon with no
/// floor. A floor read as a decimal (600 = 60,000%) would explode the residual.
#[test]
fn reinvestment_all_in_floor_is_quoted_in_basis_points() {
    let assumptions = |spread_bp: f64, all_in_floor_bp: Option<f64>| {
        Some(window(
            &[],
            Some(ReinvestmentAssumptions {
                spread_bp,
                price_pct: 100.0,
                maturity_months: 72,
                forward_curve_id: None,
                reset_lag_days: None,
                all_in_floor_bp,
                day_count: DayCount::Act360,
            }),
        ))
    };
    let floored = simulate(assumptions(350.0, Some(600.0)), 0.0, Vec::new());
    let coupon = simulate(assumptions(600.0, None), 0.0, Vec::new());
    let unfloored = simulate(assumptions(350.0, None), 0.0, Vec::new());
    // The same 91-day projection with par purchases at 6% and 3.5%.
    for (book, expected) in [
        (&floored, 591_874.924_551_605_6),
        (&coupon, 591_874.924_551_605_6),
        (&unfloored, 557_586.635_796_668_1),
    ] {
        let second = book["E"].interest_flows[1];
        assert_eq!(second.0, d(2024, 7, 1));
        assert!((second.1.amount() - expected).abs() < 1e-6);
    }
    // In the 350 bp par case only the first 21 quarters distribute to
    // equity. Later excess spread goes toward deferred debt interest.
    assert!((floored["E"].total_interest.amount() - 9_461_729.496_039_33).abs() < 1e-6);
    assert!((coupon["E"].total_interest.amount() - 9_461_729.496_039_33).abs() < 1e-6);
    assert!((unfloored["E"].total_interest.amount() - 4_402_182.385_229_685).abs() < 1e-6);
}

#[test]
fn synthetic_purchases_mature_no_later_than_legal_final() {
    let results = simulate(
        Some(window(
            &[],
            Some(ReinvestmentAssumptions {
                spread_bp: 800.0,
                price_pct: 100.0,
                maturity_months: 240,
                forward_curve_id: None,
                reset_lag_days: None,
                all_in_floor_bp: None,
                day_count: DayCount::Act360,
            }),
        )),
        0.0,
        Vec::new(),
    );
    let legal_final = d(2032, 1, 2); // NYSE Following
    for note in ["A", "B", "C", "D", "E"] {
        assert!(
            results[note].final_balance.amount() < 1.0,
            "{note} must be repaid by legal final even though the purchases were \
             booked with a twenty-year tenor, final balance {}",
            results[note].final_balance.amount()
        );
        assert!(
            results[note]
                .writedown_flows
                .iter()
                .all(|(_, amount)| amount.amount() < 1.0),
            "{note} suffers no write-down: the replacement collateral matures with the deal"
        );
        assert!(
            results[note]
                .principal_flows
                .iter()
                .all(|(date, _)| *date <= legal_final),
            "{note} receives no principal after legal final"
        );
    }
}

#[test]
fn reinvest_action_routes_the_cure_into_the_window_budget() {
    // A 1.10 D test fails once 5% CDR erodes the collateral. Inside the
    // reinvestment window a `Reinvest` cure is recycled with the principal
    // proceeds, while `PayDownSenior` redeems A regardless of the hold-flat.
    let pay_down = simulate(
        Some(window(&[], None)),
        0.05,
        vec![CoverageTestSpec::oc("D", 1.10)],
    );
    let reinvest = simulate(
        Some(window(&[], None)),
        0.05,
        vec![CoverageTestSpec {
            action: CoverageTestAction::Reinvest,
            ..CoverageTestSpec::oc("D", 1.10)
        }],
    );
    assert_held_flat(&reinvest["A"]);
    // Offline 50-digit Decimal quarterly projection at 5% CDR, 20% CPR and 40%
    // immediate recovery. PayDownSenior shrinks debt by x = (L*D - N)/L =
    // 472,030.846497; Reinvest adds x = L*D - N = 519,233.931146 to collateral
    // (Record 12 item 4), leaving USD 61,586.692451 for equity.
    let first = pay_down["A"].principal_flows[0];
    assert_eq!(first.0, d(2024, 7, 1));
    assert!((first.1.amount() - 6_773_307.252_523_503).abs() < 1e-6);
    let control = simulate(Some(window(&[], None)), 0.05, vec![]);
    for (book, expected) in [
        (&control, 580_820.623_597_689_8),
        (&pay_down, 108_789.777_101_122_66),
        (&reinvest, 61_586.692_451_465_95),
    ] {
        let second = book["E"].interest_flows[1];
        assert_eq!(second.0, d(2024, 7, 1));
        assert!((second.1.amount() - expected).abs() < 1e-6);
    }
    assert!(
        reinvest["A"].total_interest.amount() > pay_down["A"].total_interest.amount(),
        "the recycled cure keeps A outstanding longer and earning its coupon"
    );
}

#[test]
fn instrument_collateral_pools_cannot_reinvest() {
    let close = d(CLOSE.0, CLOSE.1, CLOSE.2);
    let maturity = d(MATURITY.0, MATURITY.1, MATURITY.2);
    let mut pool = AssetPool::new("P", DealType::Clo, Currency::USD);
    pool.instruments = Some(InstrumentCollateral {
        bonds: vec![Bond::example().expect("fixed bond")],
        ..Default::default()
    });
    let tranches = TrancheStructure::new(vec![
        Tranche::new(
            "A",
            0.0,
            100.0,
            TrancheSeniority::Senior,
            usd(1_000_000.0),
            RateSpec::Fixed {
                rate: rust_decimal::Decimal::new(5, 2),
            },
            maturity,
        )
        .expect("tranche"),
    ])
    .expect("structure");
    let mut deal = StructuredCredit::new_standard(
        finstack_quant_valuations_structured_credit::structured_credit::DealType::Clo,
        finstack_quant_valuations_structured_credit::structured_credit::StandardDealParams {
            id: "CLO-INSTR".into(),
            pool,
            tranches,
            closing_date: close,
            maturity,
            discount_curve_id: "USD-OIS".into(),
            calendar_id: None,
        },
    )
    .expect("valid structured-credit dates")
    .with_calendar_id("nyse");
    deal.pool.reinvestment_period = Some(window(&[], None));
    let err = deal
        .run_simulation(&market(close), close)
        .expect_err("instrument pools reject reinvestment periods");
    assert!(
        err.to_string()
            .contains("reinvestment_period is not supported for instrument collateral"),
        "unexpected error: {err}"
    );
}

#[test]
fn amortizing_tranches_must_name_debt_classes_of_the_deal() {
    for (ids, expected) in [
        (&["E"][..], "is the equity class"),
        (&["X"][..], "is not a tranche of the deal"),
    ] {
        let (mut deal, as_of) = clo(None, 0.0, Vec::new());
        deal.pool.reinvestment_period = Some(window(ids, None));
        let err = deal
            .run_simulation(&market(as_of), as_of)
            .expect_err("invalid amortizing tranche is rejected");
        assert!(
            err.to_string().contains(expected),
            "{ids:?}: unexpected error {err}"
        );
    }
}
