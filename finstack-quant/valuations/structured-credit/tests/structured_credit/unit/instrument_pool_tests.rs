//! Deterministic pools of real instruments: schedule-driven flows, reserve
//! funding of draws, replenishment, and call/put exercise policies.

use finstack_quant_cashflows::CashflowScheduleSource;
use finstack_quant_cashflows::aggregation::cash_total;
use finstack_quant_cashflows::builder::RateSpec;
use finstack_quant_cashflows::builder::{DefaultModelSpec, PrepaymentModelSpec};
use finstack_quant_core::cashflow::CFKind;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::ScalarTimeSeries;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::InstrumentId;
use finstack_quant_valuations_core::results::structured_credit::TrancheSeniority;
use finstack_quant_valuations_fixed_income::bond::{Bond, CallPut, CallPutSchedule, CashflowSpec};
use finstack_quant_valuations_fixed_income::revolving_credit::{
    DrawRepayEvent, DrawRepaySpec, RevolvingCredit, RevolvingCreditFees,
};
use finstack_quant_valuations_fixed_income::term_loan::TermLoan;
use finstack_quant_valuations_structured_credit::structured_credit::{
    AssetPool, CallExercisePolicy, DealType, InstrumentCollateral, PutExercisePolicy,
    SimulationRun, StructuredCredit, Tranche, TrancheStructure,
};
use time::macros::date;

use finstack_quant_valuations_test_support::discount_forward_curves::flat_discount;
use finstack_quant_valuations_test_support::test_helpers::flat_forward_curve;

pub(crate) fn usd(amount: f64) -> Money {
    Money::new(amount, Currency::USD).expect("valid money fixture")
}

/// Fixed-rate revolver with one draw and one repayment inside its life.
pub(crate) fn fixed_revolver(issue_date: Date, maturity: Date) -> RevolvingCredit {
    RevolvingCredit::builder()
        .id(InstrumentId::new("RCF"))
        .commitment(usd(50_000_000.0))
        .drawn(usd(10_000_000.0))
        .issue_date(issue_date)
        .maturity(maturity)
        .rate(RateSpec::Fixed {
            rate: rust_decimal::Decimal::new(6, 2),
        })
        .day_count(DayCount::Act360)
        .yield_basis(finstack_quant_valuations_core::metrics::returns::YieldBasis::Act360)
        .frequency(Tenor::quarterly())
        .quote_compounding(finstack_quant_core::math::Compounding::QUARTERLY)
        .fees(RevolvingCreditFees::flat(25.0, 10.0, 5.0).expect("fees"))
        .draw_repay_spec(DrawRepaySpec::Deterministic(vec![
            DrawRepayEvent {
                date: date!(2024 - 03 - 01),
                amount: usd(5_000_000.0),
                is_draw: true,
            },
            DrawRepayEvent {
                date: date!(2025 - 06 - 01),
                amount: usd(3_000_000.0),
                is_draw: false,
            },
        ]))
        .discount_curve_id("USD-OIS".into())
        .recovery_rate(0.4)
        .business_day_convention(
            finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
        )
        .build()
        .expect("revolver")
}

pub(crate) struct DealSpec {
    pub(crate) collateral: InstrumentCollateral,
    pub(crate) reserve: f64,
    pub(crate) reserve_target: Option<f64>,
    pub(crate) closing: Date,
    pub(crate) maturity: Date,
    pub(crate) senior: f64,
    pub(crate) senior_coupon: f64,
    pub(crate) equity: f64,
}

/// CLO shell with a senior and an equity tranche, no fees, no prepayment or
/// default noise, and the given collateral and reserve.
pub(crate) fn deal_with(spec: DealSpec) -> StructuredCredit {
    let mut pool = AssetPool::new("POOL", DealType::Clo, Currency::USD);
    pool.instruments = Some(spec.collateral);
    pool.reserve_account = usd(spec.reserve);
    pool.reserve_target = spec.reserve_target.map(usd);
    let tranches = TrancheStructure::new(vec![
        Tranche::new(
            "EQ",
            0.0,
            10.0,
            TrancheSeniority::Equity,
            usd(spec.equity),
            RateSpec::Fixed {
                rate: rust_decimal::Decimal::new(0, 1),
            },
            spec.maturity,
        )
        .expect("equity"),
        Tranche::new(
            "A",
            10.0,
            100.0,
            TrancheSeniority::Senior,
            usd(spec.senior),
            RateSpec::Fixed {
                rate: finstack_quant_core::decimal::f64_to_decimal(spec.senior_coupon)
                    .expect("exact fixture rate"),
            },
            spec.maturity,
        )
        .expect("senior"),
    ])
    .expect("tranches");
    let mut deal = StructuredCredit::new_standard(
        finstack_quant_valuations_structured_credit::structured_credit::DealType::Clo,
        finstack_quant_valuations_structured_credit::structured_credit::StandardDealParams {
            id: "POOL-DEAL".into(),
            pool,
            tranches,
            closing_date: spec.closing,
            maturity: spec.maturity,
            discount_curve_id: "USD-OIS".into(),
            calendar_id: Some("nyse".into()),
        },
    )
    .expect("valid structured-credit dates");
    // Author the CLO fixture's revolver spread coefficient independently.
    deal.credit_model.correlation_structure = Some(
        finstack_quant_models::credit::pool::CorrelationStructure::flat(0.20)
            .expect("spread correlation"),
    );
    deal.credit_model.prepayment_spec =
        PrepaymentModelSpec::constant_cpr(0.0).expect("valid model");
    deal.credit_model.default_spec = DefaultModelSpec::constant_cdr(0.0).expect("valid model");
    deal
}

fn note_cash(run: &SimulationRun) -> f64 {
    let flows: Vec<_> = run
        .tranches
        .values()
        .flat_map(|tranche| tranche.cashflows.iter().copied())
        .collect();
    cash_total(&flows, Currency::USD)
        .expect("note cash")
        .amount()
}

pub(crate) fn market_with_curves(base: Date) -> MarketContext {
    let fixings: Vec<(Date, f64)> = (0..25)
        .rev()
        .map(|days| (base - time::Duration::days(days), 0.04))
        .collect();
    MarketContext::new()
        .insert(flat_discount("USD-OIS", base, 0.03, DayCount::Act360))
        .expect("insert market curve")
        .insert(flat_forward_curve(0.04, base, "USD-SOFR-3M"))
        .expect("insert market curve")
        .insert_series(
            ScalarTimeSeries::new(
                "FIXING:USD-SOFR-3M",
                fixings,
                None,
                finstack_quant_core::market_data::scalars::SeriesInterpolation::Step,
                finstack_quant_core::market_data::scalars::SeriesExtrapolation::Error,
            )
            .expect("fixings"),
        )
}

// Net lender cash from the standalone schedule includes the USD 10m
// opening draw returned over the life. References below use independent
// Act/360 event slices on USD 10m, 15m and 12m (60, 457 and 579 days),
// with 6% fixed, 25 bp undrawn, 10 bp usage and 5 bp on the commitment.
// The pass-through deals also release USD 50m of reserve.
fn assert_standalone_cash(
    facility: &RevolvingCredit,
    market: &MarketContext,
    closing: Date,
    expected: f64,
) {
    let schedule = facility
        .raw_cashflow_schedule(market, closing)
        .expect("standalone schedule");
    let flows: Vec<_> = schedule
        .get_flows()
        .iter()
        .map(|cf| (cf.get_date(), cf.get_amount()))
        .collect();
    let actual = cash_total(&flows, Currency::USD).expect("standalone cash");
    assert!(
        (actual.amount() - expected).abs() < 1.0,
        "standalone cash {actual} vs USD {expected}"
    );
}

/// A pool of one revolver, with a reserve at least equal to its commitment
/// and a pass-through waterfall, distributes exactly the facility's own
/// interest and fees, and returns every dollar of drawn balance and reserve.
#[test]
fn single_revolver_pool_reproduces_the_standalone_schedule() {
    let closing = date!(2024 - 01 - 01);
    let maturity = date!(2027 - 01 - 01);
    let facility = fixed_revolver(closing, maturity);
    let market = MarketContext::new();

    assert_standalone_cash(&facility, &market, closing, 12_797_154.166_667);

    let deal = deal_with(DealSpec {
        collateral: InstrumentCollateral {
            revolvers: vec![facility],
            ..Default::default()
        },
        reserve: 50_000_000.0,
        reserve_target: None,
        closing,
        maturity,
        senior: 9_000_000.0,
        senior_coupon: 0.05,
        equity: 1_000_000.0,
    });
    let run = deal.run_simulation(&market, closing).expect("pool run");
    // The registry valuation path routes through the same engine.
    let market_with_discount = MarketContext::new()
        .insert(flat_discount("USD-OIS", closing, 0.03, DayCount::Act360))
        .expect("insert market curve");
    let pv = finstack_quant_valuations_core::instruments::Instrument::value(
        &deal,
        &market_with_discount,
        closing,
    )
    .expect("deal value");
    assert!(pv.amount().is_finite() && pv.amount() > 0.0);

    let distributed = note_cash(&run);
    // Total cash to the notes = facility interest and fees + drawn balance
    // repaid + reserve released at deal end.
    let expected_total = 62_797_154.166_667;
    assert!(
        (distributed - expected_total).abs() < 1.0,
        "tranche cash {distributed} vs facility cash {expected_total}"
    );

    let d = &run.diagnostics;
    assert_eq!(d.draws_from_reserve, usd(5_000_000.0));
    assert_eq!(d.draws_from_principal, usd(0.0));
    assert_eq!(d.unfunded_draws, usd(0.0));
    assert_eq!(d.reserve_replenished, usd(0.0));
    // The draw on 2024-03-01 takes the reserve to 45M, where it stays.
    let after_draw = d
        .reserve_balance_path
        .iter()
        .find(|(date, _)| *date >= date!(2024 - 03 - 01))
        .expect("period after the draw");
    assert_eq!(after_draw.1, usd(45_000_000.0));
    assert_eq!(
        d.reserve_balance_path.last().expect("last period").1,
        usd(45_000_000.0)
    );
}

/// Revolver repayments replenish the reserve toward its target before
/// counting as principal collections.
#[test]
fn revolver_repayments_replenish_the_reserve_toward_target() {
    let closing = date!(2024 - 01 - 01);
    let maturity = date!(2027 - 01 - 01);
    let facility = fixed_revolver(closing, maturity);
    let market = MarketContext::new();
    let deal = deal_with(DealSpec {
        collateral: InstrumentCollateral {
            revolvers: vec![facility],
            ..Default::default()
        },
        reserve: 50_000_000.0,
        reserve_target: Some(50_000_000.0),
        closing,
        maturity,
        senior: 9_000_000.0,
        senior_coupon: 0.05,
        equity: 1_000_000.0,
    });
    let run = deal.run_simulation(&market, closing).expect("pool run");
    let d = &run.diagnostics;
    // The 3M repayment tops the reserve back up from 45M to 48M; the terminal
    // repayment then fills the remaining 2M of room, so 5M is diverted in all.
    assert_eq!(d.reserve_replenished, usd(5_000_000.0));
    let after_repayment = d
        .reserve_balance_path
        .iter()
        .find(|(date, _)| *date >= date!(2025 - 06 - 01))
        .expect("period after the repayment");
    assert_eq!(after_repayment.1, usd(48_000_000.0));
    assert_eq!(
        d.reserve_balance_path.last().expect("last period").1,
        usd(50_000_000.0)
    );
    // Replenished cash is released at deal end, so total note cash is unchanged.
    let distributed = note_cash(&run);
    assert!((distributed - 62_797_154.166_667).abs() < 1.0);
}

/// A mixed pool (fixed, floating and callable bonds, a delayed-draw term loan
/// and a revolver) runs with every draw funded from the reserve; the
/// first-call policy redeems the callable bond early.
#[test]
fn mixed_pool_funds_draws_and_exercises_calls() {
    let closing = date!(2024 - 01 - 15);
    let maturity = date!(2034 - 01 - 15);
    let market = market_with_curves(closing);
    let collateral = |policy: CallExercisePolicy| InstrumentCollateral {
        bonds: vec![
            Bond::example().expect("fixed bond"),
            Bond::example_floating().expect("floating bond"),
            Bond::example_callable().expect("callable bond"),
        ],
        term_loans: vec![TermLoan::example_floating_with_ddtl().expect("ddtl")],
        revolvers: vec![fixed_revolver(closing, date!(2027 - 01 - 15))],
        call_exercise: policy,
        ..Default::default()
    };
    let build = |policy| {
        deal_with(DealSpec {
            collateral: collateral(policy),
            reserve: 30_000_000.0,
            reserve_target: None,
            closing,
            maturity,
            senior: 11_700_000.0,
            senior_coupon: 0.05,
            equity: 1_300_000.0,
        })
    };

    let contractual = (build(CallExercisePolicy::Contractual))
        .run_simulation(&market, closing)
        .expect("contractual run");
    let first_call = (build(CallExercisePolicy::FirstCall))
        .run_simulation(&market, closing)
        .expect("first-call run");

    for run in [&contractual, &first_call] {
        let d = &run.diagnostics;
        // Revolver draw 5M plus the two delayed draws (10M + 5M) after closing.
        assert_eq!(d.draws_from_reserve, usd(20_000_000.0));
        assert_eq!(d.draws_from_principal, usd(0.0));
        assert_eq!(d.unfunded_draws, usd(0.0));
        let final_reserve = d.reserve_balance_path.last().expect("last").1.amount();
        assert!(
            (final_reserve - 10_000_000.0).abs() < 1e-6,
            "final reserve {final_reserve}"
        );
    }

    // Offline ACT/360 ledger with QuantLib 1.43 SOFR dates. Start at USD
    // 43m of par plus reserve. Project 4% simple three-month fixings and
    // amortize 1% of drawn original par per quarter on the delayed draw.
    // Charge 25 bp on usage and 50 bp on undrawn (20m, 10m, 5m, then zero).
    // The 2027 call on the 5% bond adds USD 30k and removes 14 USD 25k coupons.
    assert!((note_cash(&contractual) - 54_347_950.390_410_69).abs() < 1e-6);
    assert!((note_cash(&first_call) - 54_027_950.390_410_69).abs() < 1e-6);
}

fn callable_eight_percent_bond(calls: Vec<CallPut>, puts: Vec<CallPut>) -> Bond {
    let mut bond = Bond::example().expect("bond");
    bond.id = InstrumentId::new("B-8");
    bond.cashflow_spec =
        CashflowSpec::fixed(0.08, Tenor::semi_annual(), DayCount::Thirty360).expect("coupon");
    bond.quote_compounding = finstack_quant_core::math::Compounding::SEMI_ANNUAL;
    bond.call_put = Some(CallPutSchedule { calls, puts });
    bond
}

fn one_day(date: Date, price: f64) -> CallPut {
    CallPut {
        start: date,
        end: date,
        price_pct_of_par: price,
        make_whole: None,
    }
}

fn first_senior_principal_date(run: &SimulationRun) -> Date {
    run.tranches["A"]
        .principal_flows
        .first()
        .map(|(date, _)| *date)
        .expect("senior principal")
}

/// Exercise policies on a single 8% callable bond against a 3% curve.
#[test]
fn exercise_policies_redeem_when_they_should() {
    let closing = date!(2024 - 01 - 15);
    let maturity = date!(2034 - 01 - 15);
    let call_date = date!(2026 - 01 - 15);
    let put_date = date!(2027 - 01 - 15);
    let market = MarketContext::new()
        .insert(flat_discount("USD-OIS", closing, 0.03, DayCount::Act360))
        .expect("insert market curve");

    let run_with = |policy: CallExercisePolicy, put: PutExercisePolicy, price: Option<f64>| {
        let mut bond = callable_eight_percent_bond(
            vec![one_day(call_date, 101.0)],
            vec![one_day(put_date, 100.0)],
        );
        bond.instrument_pricing_overrides
            .market_quotes
            .quoted_clean_price_pct = price;
        let deal = deal_with(DealSpec {
            collateral: InstrumentCollateral {
                bonds: vec![bond],
                call_exercise: policy,
                put_exercise: put,
                ..Default::default()
            },
            reserve: 0.0,
            reserve_target: None,
            closing,
            maturity,
            senior: 900_000.0,
            senior_coupon: 0.05,
            equity: 100_000.0,
        });
        deal.run_simulation(&market, closing).expect("run")
    };

    // Contractual: principal only at maturity.
    let run = run_with(
        CallExercisePolicy::Contractual,
        PutExercisePolicy::Never,
        None,
    );
    assert!(first_senior_principal_date(&run) >= maturity);

    // Refinancing incentive: 8% coupon vs ~3% refinancing = 500 bp saving.
    let run = run_with(
        CallExercisePolicy::RefinancingIncentive {
            threshold_bp: 100.0,
        },
        PutExercisePolicy::Never,
        None,
    );
    assert_eq!(first_senior_principal_date(&run), call_date);
    let run = run_with(
        CallExercisePolicy::RefinancingIncentive {
            threshold_bp: 600.0,
        },
        PutExercisePolicy::Never,
        None,
    );
    assert!(first_senior_principal_date(&run) >= maturity);

    // First call redeems at the first window regardless of rates.
    let run = run_with(
        CallExercisePolicy::FirstCall,
        PutExercisePolicy::Never,
        None,
    );
    assert_eq!(first_senior_principal_date(&run), call_date);

    // Yield-to-worst: a 120 price makes the 101 call the worst outcome; a 90
    // price makes maturity the worst outcome.
    let run = run_with(
        CallExercisePolicy::Worst,
        PutExercisePolicy::Never,
        Some(120.0),
    );
    assert_eq!(first_senior_principal_date(&run), call_date);
    let run = run_with(
        CallExercisePolicy::Worst,
        PutExercisePolicy::Never,
        Some(90.0),
    );
    assert!(first_senior_principal_date(&run) >= maturity);

    // First put redeems at the put window.
    let run = run_with(
        CallExercisePolicy::Contractual,
        PutExercisePolicy::FirstPut,
        None,
    );
    assert_eq!(first_senior_principal_date(&run), put_date);
}

/// A delayed-draw calendar the reserve cannot fund fails at preparation
/// naming the shortfall date.
#[test]
fn unfundable_draw_calendar_fails_at_preparation() {
    let closing = date!(2024 - 01 - 15);
    let market = market_with_curves(closing);
    let deal = deal_with(DealSpec {
        collateral: InstrumentCollateral {
            term_loans: vec![TermLoan::example_floating_with_ddtl().expect("ddtl")],
            ..Default::default()
        },
        reserve: 1_000_000.0,
        reserve_target: None,
        closing,
        maturity: date!(2031 - 01 - 15),
        senior: 9_000_000.0,
        senior_coupon: 0.05,
        equity: 1_000_000.0,
    });
    let err = deal
        .run_simulation(&market, closing)
        .expect_err("10M draw against a 1M reserve must fail");
    let message = err.to_string();
    assert!(
        message.contains("exceeds the reserve") && message.contains("2024-04-15"),
        "{message}"
    );
}

/// Instrument-pool twin of the cross-account funding test: with no reserve, a
/// revolver draw is funded from the period's principal collections first,
/// the residual principal then tops up the senior coupon shortfall, and the
/// deal reports no unfunded draw.
#[test]
fn principal_funds_the_draw_first_and_then_the_senior_coupon_shortfall() {
    let closing = date!(2024 - 01 - 01);
    let maturity = date!(2027 - 01 - 01);
    let market = MarketContext::new();
    // 8M repaid on 2024-02-15 and 5M drawn on 2024-03-01, both inside the
    // first quarterly period.
    let facility = {
        let mut facility = fixed_revolver(closing, maturity);
        facility.draw_repay_spec = DrawRepaySpec::Deterministic(vec![
            DrawRepayEvent {
                date: date!(2024 - 02 - 15),
                amount: usd(8_000_000.0),
                is_draw: false,
            },
            DrawRepayEvent {
                date: date!(2024 - 03 - 01),
                amount: usd(5_000_000.0),
                is_draw: true,
            },
        ]);
        facility
    };
    let build = |covers: Option<bool>| {
        let mut deal = deal_with(DealSpec {
            collateral: InstrumentCollateral {
                revolvers: vec![facility.clone()],
                ..Default::default()
            },
            reserve: 0.0,
            reserve_target: None,
            closing,
            maturity,
            senior: 9_000_000.0,
            senior_coupon: 0.20,
            equity: 1_000_000.0,
        });
        deal.principal_covers_senior_interest = covers;
        deal
    };
    let funded = (build(None))
        .run_simulation(&market, closing)
        .expect("funded");
    let separate = (build(Some(false)))
        .run_simulation(&market, closing)
        .expect("separate");
    let first = date!(2024 - 04 - 01);
    let on = |flows: &[(Date, Money)]| -> f64 {
        let period: Vec<_> = flows
            .iter()
            .copied()
            .filter(|(date, _)| *date == first)
            .collect();
        cash_total(&period, Currency::USD)
            .expect("first-period cash")
            .amount()
    };

    for run in [&funded, &separate] {
        let d = &run.diagnostics;
        assert_eq!(d.draws_from_reserve, usd(0.0));
        assert_eq!(d.draws_from_principal, usd(5_000_000.0));
        assert_eq!(d.unfunded_draws, usd(0.0));
    }
    let a_coupon = 455_000.0; // USD 9m at 20% for 91 Act/360 days.
    let a = &funded.tranches["A"];
    // Later periods collect no principal at all, so only the first period's
    // coupon can be topped up.
    assert!(
        on(&a.deferred_flows) < 1.0,
        "the residual principal tops up A's first coupon, got {}",
        on(&a.deferred_flows)
    );
    assert!(
        (on(&a.interest_flows) - a_coupon).abs() < 1.0,
        "A's first coupon is whole: {} vs {a_coupon}",
        on(&a.interest_flows)
    );
    // The facility earns USD 151,179.17 over 45 days at USD 10m,
    // 15 at USD 2m and 31 at USD 7m, including commitment and usage fees.
    // The USD 3m net repayment tops up only the combined account.
    let separate_a = &separate.tranches["A"];
    assert!((on(&separate_a.interest_flows) - 151_179.166_667).abs() < 1.0);
    assert!((on(&separate_a.deferred_flows) - 303_820.833_333).abs() < 1.0);
    assert!((on(&separate_a.principal_flows) - 3_000_000.0).abs() < 1.0);
    assert!((on(&a.principal_flows) - 2_696_179.166_667).abs() < 1.0);
    for note in [a, separate_a] {
        assert!((on(&note.cashflows) - 3_151_179.166_667).abs() < 1.0);
    }
}

/// Dated terms flow through the pool seam: a revolver with a commitment step
/// (reduction fee included) and a margin step distributes exactly its own
/// standalone interest and fees when held alone in a pass-through pool.
#[test]
fn stepped_revolver_pool_reproduces_the_standalone_schedule() {
    use finstack_quant_valuations_fixed_income::loan_terms::{CommitmentStep, MarginStep};
    let closing = date!(2024 - 01 - 01);
    let maturity = date!(2027 - 01 - 01);
    let mut facility = fixed_revolver(closing, maturity);
    facility.commitment_steps = vec![CommitmentStep {
        date: date!(2025 - 07 - 01),
        amount: usd(30_000_000.0),
        reduction_fee_bp: rust_decimal_macros::dec!(25),
    }];
    facility.margin_steps = vec![MarginStep {
        date: date!(2026 - 01 - 01),
        delta_bp: rust_decimal_macros::dec!(100),
    }];
    facility.validate().expect("stepped facility");
    let market = MarketContext::new();

    // USD 50k reduction fee, 549 days at the lower commitment and
    // 365 days at a 100 bp higher coupon, independently accrued.
    assert_standalone_cash(&facility, &market, closing, 12_877_320.833_333);
    assert_standalone_cash(
        &fixed_revolver(closing, maturity),
        &market,
        closing,
        12_797_154.166_667,
    );

    let deal = deal_with(DealSpec {
        collateral: InstrumentCollateral {
            revolvers: vec![facility],
            ..Default::default()
        },
        reserve: 50_000_000.0,
        reserve_target: None,
        closing,
        maturity,
        senior: 9_000_000.0,
        senior_coupon: 0.05,
        equity: 1_000_000.0,
    });
    let run = deal.run_simulation(&market, closing).expect("pool run");
    let distributed = note_cash(&run);
    let expected_total = 62_877_320.833_333;
    assert!(
        (distributed - expected_total).abs() < 1.0,
        "tranche cash {distributed} vs facility cash {expected_total}"
    );
}

/// Letters of credit flow through the pool seam: the LC and fronting fees are
/// bucketed as fee components, so a single-revolver pass-through pool with an
/// LC sublimit distributes exactly the facility's own interest and fees.
#[test]
fn revolver_with_letters_of_credit_pool_reproduces_the_standalone_schedule() {
    use finstack_quant_valuations_fixed_income::loan_terms::LetterOfCreditSpec;
    let closing = date!(2024 - 01 - 01);
    let maturity = date!(2027 - 01 - 01);
    let mut facility = fixed_revolver(closing, maturity);
    facility.lc = Some(LetterOfCreditSpec {
        sublimit: usd(10_000_000.0),
        outstanding: usd(4_000_000.0),
        events: Vec::new(),
        fee_bp: Some(200.0),
        fronting_fee_bp: 12.5,
        leq: 0.0,
    });
    facility
        .validate()
        .expect("facility with letters of credit");
    let market = MarketContext::new();

    // USD 4m of letters of credit for 1,096 Act/360 days earns
    // 200 bp plus 12.5 bp fronting and reduces the undrawn fee base.
    assert_standalone_cash(&facility, &market, closing, 13_025_487.50);
    let schedule = facility
        .raw_cashflow_schedule(&market, closing)
        .expect("LC schedule");
    for kind in [CFKind::LcFee, CFKind::FrontingFee] {
        assert_eq!(
            schedule
                .get_flows()
                .iter()
                .filter(|cf| cf.get_kind() == kind && cf.get_amount().amount() > 0.0)
                .count(),
            12
        );
    }

    let deal = deal_with(DealSpec {
        collateral: InstrumentCollateral {
            revolvers: vec![facility],
            ..Default::default()
        },
        reserve: 50_000_000.0,
        reserve_target: None,
        closing,
        maturity,
        senior: 9_000_000.0,
        senior_coupon: 0.05,
        equity: 1_000_000.0,
    });
    let run = deal.run_simulation(&market, closing).expect("pool run");
    let distributed = note_cash(&run);
    let expected_total = 63_025_487.50;
    assert!(
        (distributed - expected_total).abs() < 1.0,
        "tranche cash {distributed} vs facility cash {expected_total}"
    );
}
