//! Regressions from the 2026-09-17 credit-analyst coverage audit.
//!
//! Each test pins one measured audit probe: the `drawn` anchor
//! semantic shared by both engines, the typed schedule conventions, and the
//! credit-risk visibility of the undrawn commitment.

use finstack_quant_cashflows::builder::RateSpec;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{DayCount, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::money::Money;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::metrics::MetricId;
use finstack_quant_valuations_core::pricer::ModelKey;
use finstack_quant_valuations_fixed_income::revolving_credit::{
    CreditSpreadProcessSpec, DrawRepayEvent, DrawRepaySpec, McConfig, RevolvingCredit,
    RevolvingCreditFees, StochasticUtilizationSpec, UtilizationProcess,
};
use time::macros::date;

const COMMITMENT: finstack_quant_core::dates::Date = date!(2024 - 01 - 15);
const AS_OF: finstack_quant_core::dates::Date = date!(2025 - 01 - 15);
const MATURITY: finstack_quant_core::dates::Date = date!(2030 - 01 - 15);

fn usd(amount: f64) -> Money {
    Money::new(amount, Currency::USD).expect("money")
}

fn market() -> MarketContext {
    MarketContext::new()
        .insert(
            DiscountCurve::builder("USD-OIS")
                .base_date(AS_OF)
                .day_count(DayCount::Act365F)
                .knots([
                    (0.0, 1.0),
                    (1.0, 0.960_789_439_152_323_2),
                    (10.0, 0.670_320_046_035_639_3),
                ])
                .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
                .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                .build()
                .expect("curve"),
        )
        .expect("insert market curve")
}

fn mc_overrides()
-> finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides {
    finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides::default()
        .with_mc_paths(16)
        .with_mc_antithetic(false)
        .with_mc_seed_scenario("base")
}

fn seasoned(draw_repay_spec: DrawRepaySpec) -> RevolvingCredit {
    let mut builder = RevolvingCredit::builder()
        .id("RC-ANCHOR".into())
        .commitment(usd(10_000_000.0))
        .drawn(usd(4_000_000.0))
        .issue_date(COMMITMENT)
        .maturity(MATURITY)
        .rate(RateSpec::Fixed {
            rate: rust_decimal::Decimal::new(7, 2),
        })
        .day_count(DayCount::Act360)
        .yield_basis(finstack_quant_valuations_core::metrics::returns::YieldBasis::Act360)
        .frequency(Tenor::quarterly())
        .quote_compounding(finstack_quant_core::math::Compounding::QUARTERLY)
        .fees(RevolvingCreditFees::flat(50.0, 0.0, 0.0).expect("fees"))
        .discount_curve_id("USD-OIS".into())
        .recovery_rate(0.4)
        .business_day_convention(
            finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
        );
    if matches!(draw_repay_spec, DrawRepaySpec::Stochastic(_)) {
        builder = builder.instrument_pricing_overrides(mc_overrides());
    }
    builder
        .draw_repay_spec(draw_repay_spec)
        .build()
        .expect("facility")
}

fn zero_vol_stochastic() -> DrawRepaySpec {
    DrawRepaySpec::Stochastic(Box::new(StochasticUtilizationSpec {
        utilization_process: UtilizationProcess::MeanReverting {
            theta: 0.4,
            kappa: 1.0,
            sigma: 0.0,
            spread_sensitivity: 0.0,
        },
        mc_config: Some(McConfig {
            correlation_matrix: None,
            credit_spread_process: CreditSpreadProcessSpec::Constant(0.0),
            interest_rate_process: None,
            util_credit_corr: None,
        }),
    }))
}

fn metrics(facility: &RevolvingCredit, model: ModelKey) -> (f64, f64, f64) {
    let result = finstack_quant_valuations_fixed_income::FIXED_INCOME
        .pricers()
        .price_with_metrics(
            facility,
            model,
            &market(),
            AS_OF,
            &[
                MetricId::custom("utilization_rate"),
                MetricId::custom("available_capacity"),
            ],
            Default::default(),
        )
        .expect("price with metrics");
    (
        result.value.amount(),
        result.get_measures()[&MetricId::custom("utilization_rate")],
        result.get_measures()[&MetricId::custom("available_capacity")],
    )
}

/// Audit probe A: with the same fields, the deterministic and the
/// zero-volatility stochastic engine must read the same anchor balance.
/// Before the fix the deterministic engine replayed a historical draw on top
/// of `drawn` (PV 7.09M, utilization 0.60) while the stochastic engine
/// started from `drawn` (PV 4.76M, utilization 0.40).
#[test]
fn drawn_amount_is_the_anchor_balance_in_both_modes() {
    let deterministic = seasoned(DrawRepaySpec::Deterministic(vec![]));
    let stochastic = seasoned(zero_vol_stochastic());

    let (pv_det, util_det, avail_det) = metrics(&deterministic, ModelKey::Discounting);
    let (pv_sto, util_sto, avail_sto) = metrics(&stochastic, ModelKey::MonteCarloThreeFactor);

    assert!(
        (util_det - 0.4).abs() < 1e-12,
        "deterministic utilization {util_det}"
    );
    assert!(
        (util_sto - 0.4).abs() < 1e-12,
        "stochastic utilization {util_sto}"
    );
    assert!((avail_det - 6_000_000.0).abs() < 1e-6);
    assert!((avail_sto - 6_000_000.0).abs() < 1e-6);
    // Same anchor balance, same flat utilization: the two engines differ only
    // by the stochastic engine's midpoint funding convention, which is inert
    // when utilization never moves.
    assert!(
        (pv_det - pv_sto).abs() < 1.0,
        "deterministic PV {pv_det} vs zero-vol stochastic PV {pv_sto}"
    );
}

/// Record 10 §1: deterministic events on or before `issue_date` are rejected,
/// while historical events in `(issue_date, as_of]` replay from `issue_date`
/// into the live opening balance at `as_of` (and future events after `as_of`
/// move the balance forward on their dates).
#[test]
fn deterministic_event_on_or_before_the_valuation_date_is_rejected() {
    // Event on or before issue_date is rejected at construction.
    let on_issue = RevolvingCredit::builder()
        .id("RC-ON-ISSUE".into())
        .commitment(usd(10_000_000.0))
        .drawn(usd(4_000_000.0))
        .issue_date(COMMITMENT)
        .maturity(MATURITY)
        .rate(RateSpec::Fixed {
            rate: rust_decimal::Decimal::new(7, 2),
        })
        .day_count(DayCount::Act360)
        .yield_basis(finstack_quant_valuations_core::metrics::returns::YieldBasis::Act360)
        .frequency(Tenor::quarterly())
        .quote_compounding(finstack_quant_core::math::Compounding::QUARTERLY)
        .fees(RevolvingCreditFees::flat(50.0, 0.0, 0.0).expect("fees"))
        .draw_repay_spec(DrawRepaySpec::Deterministic(vec![DrawRepayEvent {
            date: COMMITMENT,
            amount: usd(2_000_000.0),
            is_draw: true,
        }]))
        .discount_curve_id("USD-OIS".into())
        .recovery_rate(0.4)
        .business_day_convention(
            finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
        )
        .build();
    assert!(
        on_issue.is_err(),
        "event on or before issue_date must be rejected"
    );

    // Historical event in `(issue_date, as_of]` replays from `issue_date`:
    // 4M opening + 2M historical draw on 2024-06-15 => 6M live balance at AS_OF.
    let historical = seasoned(DrawRepaySpec::Deterministic(vec![DrawRepayEvent {
        date: date!(2024 - 06 - 15),
        amount: usd(2_000_000.0),
        is_draw: true,
    }]));
    let (_, util_hist, avail_hist) = metrics(&historical, ModelKey::Discounting);
    assert!(
        (util_hist - 0.6).abs() < 1e-12,
        "historical draw must replay into live utilization 0.6, got {util_hist}"
    );
    assert!(
        (avail_hist - 4_000_000.0).abs() < 1e-6,
        "historical draw must reduce available capacity to 4M, got {avail_hist}"
    );

    // The same event dated after the valuation date leaves utilization at 0.4
    // on AS_OF and moves the balance forward on 2025-06-15.
    let future = seasoned(DrawRepaySpec::Deterministic(vec![DrawRepayEvent {
        date: date!(2025 - 06 - 15),
        amount: usd(2_000_000.0),
        is_draw: true,
    }]));
    let (_, util, avail) = metrics(&future, ModelKey::Discounting);
    assert!(
        (util - 0.4).abs() < 1e-12,
        "utilization is read at the valuation date"
    );
    assert!((avail - 6_000_000.0).abs() < 1e-6);
}

// ---------------------------------------------------------------------------
// Task 2: typed schedule conventions
// ---------------------------------------------------------------------------

fn conventions(
    calendar_id: Option<&str>,
    bdc: finstack_quant_core::dates::BusinessDayConvention,
    payment_lag_days: u32,
    maturity: finstack_quant_core::dates::Date,
) -> finstack_quant_core::Result<RevolvingCredit> {
    RevolvingCredit::builder()
        .id("RC-CAL".into())
        .commitment(usd(10_000_000.0))
        .drawn(usd(4_000_000.0))
        .issue_date(AS_OF)
        .maturity(maturity)
        .rate(RateSpec::Fixed {
            rate: rust_decimal::Decimal::new(7, 2),
        })
        .day_count(DayCount::Act360)
        .yield_basis(finstack_quant_valuations_core::metrics::returns::YieldBasis::Act360)
        .frequency(Tenor::quarterly())
        .quote_compounding(finstack_quant_core::math::Compounding::QUARTERLY)
        .fees(RevolvingCreditFees::flat(50.0, 0.0, 0.0).expect("fees"))
        .draw_repay_spec(DrawRepaySpec::Deterministic(vec![]))
        .discount_curve_id("USD-OIS".into())
        .recovery_rate(0.4)
        .calendar_id_opt(calendar_id.map(str::to_string).map(Into::into))
        .business_day_convention(bdc)
        .payment_lag_days(payment_lag_days)
        .build()
}

fn payment_dates_in(
    facility: &RevolvingCredit,
    year: i32,
    month: time::Month,
) -> Vec<finstack_quant_core::dates::Date> {
    use finstack_quant_cashflows::CashflowScheduleSource;
    let schedule = facility
        .raw_cashflow_schedule(&market(), AS_OF)
        .expect("schedule");
    let mut dates: Vec<_> = schedule
        .get_flows()
        .iter()
        .map(|cf| cf.get_date())
        .filter(|d| d.year() == year && d.month() == month)
        .collect();
    dates.sort();
    dates.dedup();
    dates
}

/// Audit probe: 2029-01-15 is Martin Luther King Day. Only the typed
/// `calendar_id` moves the payment; attributes metadata is inert and an
/// unknown calendar fails validation.
#[test]
fn calendar_id_is_the_only_way_to_adjust_for_holidays() {
    use finstack_quant_core::dates::BusinessDayConvention;
    use finstack_quant_core::types::Attributes;

    let weekends =
        conventions(None, BusinessDayConvention::ModifiedFollowing, 0, MATURITY).expect("facility");
    assert_eq!(
        payment_dates_in(&weekends, 2029, time::Month::January),
        vec![date!(2029 - 01 - 15)]
    );

    let usny = conventions(
        Some("usny"),
        BusinessDayConvention::ModifiedFollowing,
        0,
        MATURITY,
    )
    .expect("facility");
    assert_eq!(
        payment_dates_in(&usny, 2029, time::Month::January),
        vec![date!(2029 - 01 - 16)]
    );

    let mut meta_only = weekends;
    meta_only.attributes = Attributes::new().with_meta("calendar_id", "usny");
    assert_eq!(
        payment_dates_in(&meta_only, 2029, time::Month::January),
        vec![date!(2029 - 01 - 15)],
        "attributes metadata must not drive the schedule"
    );

    let err = conventions(
        Some("usnyx"),
        BusinessDayConvention::ModifiedFollowing,
        0,
        MATURITY,
    )
    .expect_err("unknown calendar must fail validation")
    .to_string();
    assert!(err.contains("usnyx"), "{err}");
}

/// A payment lag moves settlement, not accrual: the accrual factor of the
/// first period is unchanged while its payment date rolls forward by the lag.
#[test]
fn payment_lag_moves_the_payment_date_but_not_the_accrual() {
    use finstack_quant_cashflows::CashflowScheduleSource;
    use finstack_quant_core::dates::BusinessDayConvention;

    let flat = conventions(
        Some("usny"),
        BusinessDayConvention::ModifiedFollowing,
        0,
        MATURITY,
    )
    .expect("facility");
    let lagged = conventions(
        Some("usny"),
        BusinessDayConvention::ModifiedFollowing,
        2,
        MATURITY,
    )
    .expect("facility");
    let first = |f: &RevolvingCredit| {
        let schedule = f.raw_cashflow_schedule(&market(), AS_OF).expect("schedule");
        schedule
            .get_flows()
            .iter()
            .find(|cf| matches!(cf.get_kind(), finstack_quant_core::cashflow::CFKind::Fixed))
            .cloned()
            .expect("interest flow")
    };
    let (a, b) = (first(&flat), first(&lagged));
    // 2025-04-15 is a Tuesday: two business days later is Thursday 17th.
    assert_eq!(a.get_date(), date!(2025 - 04 - 15));
    assert_eq!(b.get_date(), date!(2025 - 04 - 17));
    assert!((a.get_accrual_factor() - b.get_accrual_factor()).abs() < 1e-15);
    assert!((a.get_amount().amount() - b.get_amount().amount()).abs() < 1e-9);
}

/// `Preceding` rolls a weekend maturity payment back to the Friday; Modified
/// Following rolls it forward to the Monday.
#[test]
fn business_day_convention_is_honoured_on_payment_dates() {
    use finstack_quant_core::dates::BusinessDayConvention;

    // 2026-01-18 is a Sunday.
    let maturity = date!(2026 - 01 - 18);
    let following =
        conventions(None, BusinessDayConvention::ModifiedFollowing, 0, maturity).expect("facility");
    let preceding =
        conventions(None, BusinessDayConvention::Preceding, 0, maturity).expect("facility");
    assert_eq!(
        payment_dates_in(&following, 2026, time::Month::January),
        vec![date!(2026 - 01 - 19)]
    );
    assert_eq!(
        payment_dates_in(&preceding, 2026, time::Month::January),
        vec![date!(2026 - 01 - 16)]
    );
}

// ---------------------------------------------------------------------------
// Task 4: commitment schedule
// ---------------------------------------------------------------------------

use finstack_quant_core::cashflow::CFKind;
use finstack_quant_valuations_fixed_income::loan_terms::{CommitmentStep, FeeStep, MarginStep};

fn flows_of(facility: &RevolvingCredit) -> Vec<finstack_quant_core::cashflow::CashFlow> {
    use finstack_quant_cashflows::CashflowScheduleSource;
    facility
        .raw_cashflow_schedule(&market(), AS_OF)
        .expect("schedule")
        .get_flows()
        .to_vec()
}

fn stepped(
    drawn: f64,
    draw_repay_spec: DrawRepaySpec,
    steps: Vec<CommitmentStep>,
) -> finstack_quant_core::Result<RevolvingCredit> {
    let mut builder = RevolvingCredit::builder()
        .id("RC-STEP".into())
        .commitment(usd(10_000_000.0))
        .drawn(usd(drawn))
        .issue_date(AS_OF)
        .maturity(date!(2027 - 01 - 15))
        .rate(RateSpec::Fixed {
            rate: rust_decimal::Decimal::new(7, 2),
        })
        .day_count(DayCount::Act360)
        .yield_basis(finstack_quant_valuations_core::metrics::returns::YieldBasis::Act360)
        .frequency(Tenor::quarterly())
        .quote_compounding(finstack_quant_core::math::Compounding::QUARTERLY)
        .fees(RevolvingCreditFees::flat(50.0, 0.0, 0.0).expect("fees"))
        .discount_curve_id("USD-OIS".into())
        .recovery_rate(0.4)
        .commitment_steps(steps)
        .business_day_convention(
            finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
        );
    if matches!(draw_repay_spec, DrawRepaySpec::Stochastic(_)) {
        builder = builder.instrument_pricing_overrides(mc_overrides());
    }
    builder.draw_repay_spec(draw_repay_spec).build()
}

const STEP_DATE: finstack_quant_core::dates::Date = date!(2026 - 01 - 15);

fn step_to_6m() -> Vec<CommitmentStep> {
    vec![CommitmentStep {
        date: STEP_DATE,
        amount: usd(6_000_000.0),
        reduction_fee_bp: rust_decimal_macros::dec!(25),
    }]
}

/// A commitment step-down shrinks the commitment-fee base from the step date
/// and charges the reduction fee on the reduced amount on that date.
#[test]
fn commitment_step_down_reprices_fees_and_charges_the_reduction_fee() {
    let facility = stepped(
        5_000_000.0,
        DrawRepaySpec::Deterministic(vec![]),
        step_to_6m(),
    )
    .expect("facility");
    let flows = flows_of(&facility);

    // Commitment fee for 2025-10-15 -> 2026-01-15 (92 days) on 5M undrawn.
    let before = flows
        .iter()
        .find(|cf| cf.get_kind() == CFKind::CommitmentFee && cf.get_date() == date!(2026 - 01 - 15))
        .expect("fee before the step");
    assert!((before.get_amount().amount() - 6_388.888_888_888_889).abs() < 1e-6);
    // Commitment fee for 2026-01-15 -> 2026-04-15 (90 days) on 1M undrawn.
    let after = flows
        .iter()
        .find(|cf| cf.get_kind() == CFKind::CommitmentFee && cf.get_date() == date!(2026 - 04 - 15))
        .expect("fee after the step");
    assert!(
        (after.get_amount().amount() - 1_250.0).abs() < 1e-6,
        "{}",
        after.get_amount()
    );
    // Reduction fee: 4M reduced at 25 bp on the step date.
    let reduction = flows
        .iter()
        .find(|cf| cf.get_kind() == CFKind::Fee && cf.get_date() == STEP_DATE)
        .expect("reduction fee");
    assert!((reduction.get_amount().amount() - 10_000.0).abs() < 1e-6);
}

/// A step below the drawn balance is rejected at construction; the analyst
/// dates the repayment.
#[test]
fn commitment_step_below_the_drawn_balance_is_rejected() {
    let err = stepped(
        7_000_000.0,
        DrawRepaySpec::Deterministic(vec![]),
        step_to_6m(),
    )
    .expect_err("7M drawn cannot step to 6M")
    .to_string();
    assert!(err.contains("below the drawn balance"), "{err}");

    // With a 1M repayment dated on the step it is accepted.
    stepped(
        7_000_000.0,
        DrawRepaySpec::Deterministic(vec![DrawRepayEvent {
            date: STEP_DATE,
            amount: usd(1_000_000.0),
            is_draw: false,
        }]),
        step_to_6m(),
    )
    .expect("repayment on the step date makes the schedule feasible");
}

/// Record 11 §2 phased funding on a commitment step:
/// - Stepping commitment 10M -> 6M while 5M is drawn leaves held `drawn = 5M`
///   unchanged on `STEP_DATE` (no artificial immediate prepayment) and resets
///   latent utilization to `5/6`, which then mean-reverts smoothly toward `theta = 0.5`.
/// - Stepping commitment 10M -> 4M (below held 5M) under `MandatoryPrepayment`
///   books the mandatory 1M prepayment directly on `STEP_DATE`.
#[test]
fn stochastic_utilization_books_the_principal_implied_by_a_commitment_step() {
    use finstack_quant_valuations_fixed_income::revolving_credit::OveradvancePolicy;

    let mut facility =
        stepped(5_000_000.0, zero_vol_stochastic_at(0.5), step_to_6m()).expect("facility");
    facility.instrument_pricing_overrides.model_config.mc_paths = Some(2);
    let (_, result) = super::captured(&facility, &market(), AS_OF);
    let schedule = result.paths[0].schedule.as_ref().expect("schedule");
    let balances = schedule.outstanding_by_date().expect("balances");
    let step_bal = balances
        .iter()
        .rev()
        .find(|(d, _)| *d <= STEP_DATE)
        .expect("balance at step")
        .1
        .amount();
    assert!(
        (step_bal - 5_000_000.0).abs() < 1e-6,
        "non-breaching step 10M->6M must leave held drawn 5M unchanged on STEP_DATE, got {step_bal}"
    );
    // Subsequent weekly OU drift pulls utilization from 5/6 back toward 0.5,
    // so terminal repayment is strictly below 5M and above 3M.
    let terminal = schedule
        .get_flows()
        .iter()
        .find(|cf| cf.get_kind() == CFKind::Notional && cf.get_date() == date!(2027 - 01 - 15))
        .expect("terminal repayment")
        .get_amount()
        .amount();
    assert!(
        terminal < 5_000_000.0 && terminal > 3_000_000.0,
        "expected smooth OU reversion after reset to 5/6, terminal={terminal}"
    );

    // Breaching step 10M -> 4M with AutoPaydown books a 1M repayment on STEP_DATE.
    let step_to_4m = vec![CommitmentStep {
        date: STEP_DATE,
        amount: usd(4_000_000.0),
        reduction_fee_bp: rust_decimal_macros::dec!(25),
    }];
    let mut breaching =
        stepped(5_000_000.0, zero_vol_stochastic_at(0.5), step_to_4m).expect("breaching");
    breaching.overadvance_policy = OveradvancePolicy::AutoPaydown;
    breaching.instrument_pricing_overrides.model_config.mc_paths = Some(2);
    let (_, b_res) = super::captured(&breaching, &market(), AS_OF);
    let b_flows = b_res.paths[0]
        .schedule
        .as_ref()
        .expect("schedule")
        .get_flows();
    let step_prepay = b_flows
        .iter()
        .find(|cf| cf.get_kind() == CFKind::PrePayment && cf.get_date() == STEP_DATE)
        .expect("mandatory prepayment on STEP_DATE")
        .get_amount()
        .amount();
    assert!(
        (step_prepay - 1_000_000.0).abs() < 1e-6,
        "mandatory prepayment must equal 1M, got {step_prepay}"
    );
}

fn zero_vol_stochastic_at(target: f64) -> DrawRepaySpec {
    DrawRepaySpec::Stochastic(Box::new(StochasticUtilizationSpec {
        utilization_process: UtilizationProcess::MeanReverting {
            theta: target,
            kappa: 1.0,
            sigma: 0.0,
            spread_sensitivity: 0.0,
        },
        mc_config: Some(McConfig {
            correlation_matrix: None,
            credit_spread_process: CreditSpreadProcessSpec::Constant(0.0),
            interest_rate_process: None,
            util_credit_corr: None,
        }),
    }))
}

/// `available_capacity` and `utilization_rate` read the commitment in force
/// on the valuation date.
#[test]
fn capacity_metrics_read_the_stepped_commitment() {
    let facility = stepped(
        5_000_000.0,
        DrawRepaySpec::Deterministic(vec![]),
        step_to_6m(),
    )
    .expect("facility");
    let after = date!(2026 - 03 - 01);
    let result = finstack_quant_valuations_fixed_income::FIXED_INCOME
        .pricers()
        .price_with_metrics(
            &facility,
            ModelKey::Discounting,
            &market(),
            after,
            &[
                MetricId::custom("utilization_rate"),
                MetricId::custom("available_capacity"),
            ],
            Default::default(),
        )
        .expect("metrics");
    let util = result.get_measures()[&MetricId::custom("utilization_rate")];
    let avail = result.get_measures()[&MetricId::custom("available_capacity")];
    assert!((util - 0.833_333_333_333_333_4).abs() < 1e-12, "{util}");
    assert!((avail - 1_000_000.0).abs() < 1e-6, "{avail}");
}

// ---------------------------------------------------------------------------
// Task 5: margin and fee steps
// ---------------------------------------------------------------------------

fn with_steps(
    draw_repay_spec: DrawRepaySpec,
    margin_steps: Vec<MarginStep>,
    fee_steps: Vec<FeeStep>,
) -> RevolvingCredit {
    let mut fees = RevolvingCreditFees::flat(50.0, 0.0, 0.0).expect("fees");
    fees.steps = fee_steps;
    let mut builder = RevolvingCredit::builder()
        .id("RC-MARGIN".into())
        .commitment(usd(10_000_000.0))
        .drawn(usd(5_000_000.0))
        .issue_date(AS_OF)
        .maturity(date!(2027 - 01 - 15))
        .rate(RateSpec::Fixed {
            rate: rust_decimal::Decimal::new(7, 2),
        })
        .day_count(DayCount::Act360)
        .yield_basis(finstack_quant_valuations_core::metrics::returns::YieldBasis::Act360)
        .frequency(Tenor::quarterly())
        .quote_compounding(finstack_quant_core::math::Compounding::QUARTERLY)
        .fees(fees)
        .discount_curve_id("USD-OIS".into())
        .recovery_rate(0.4)
        .margin_steps(margin_steps)
        .business_day_convention(
            finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
        );
    if matches!(draw_repay_spec, DrawRepaySpec::Stochastic(_)) {
        builder = builder.instrument_pricing_overrides(mc_overrides());
    }
    builder
        .draw_repay_spec(draw_repay_spec)
        .build()
        .expect("facility")
}

fn interest_on(
    flows: &[finstack_quant_core::cashflow::CashFlow],
    date: finstack_quant_core::dates::Date,
) -> f64 {
    flows
        .iter()
        .find(|cf| cf.get_kind() == CFKind::Fixed && cf.get_date() == date)
        .map(|cf| cf.get_amount().amount())
        .expect("interest flow")
}

/// A +100 bp margin step on an accrual boundary raises every later interest
/// flow by exactly `balance × 100 bp × dt` and leaves earlier ones unchanged.
#[test]
fn margin_step_reprices_interest_from_its_date() {
    let base = with_steps(DrawRepaySpec::Deterministic(vec![]), vec![], vec![]);
    let stepped = with_steps(
        DrawRepaySpec::Deterministic(vec![]),
        vec![MarginStep {
            date: date!(2026 - 07 - 15),
            delta_bp: rust_decimal_macros::dec!(100),
        }],
        vec![],
    );
    let (a, b) = (flows_of(&base), flows_of(&stepped));
    assert!(
        (interest_on(&a, date!(2026 - 07 - 15)) - interest_on(&b, date!(2026 - 07 - 15))).abs()
            < 1e-9
    );
    // 92 days at 7% and 8% on $5m Act/360.
    assert!((interest_on(&a, date!(2026 - 10 - 15)) - 89_444.444_444_444_44).abs() < 5e-7);
    assert!((interest_on(&b, date!(2026 - 10 - 15)) - 102_222.222_222_222_22).abs() < 5e-7);
}

/// A fee step changes only the fee it names, from its date.
#[test]
fn fee_step_changes_only_the_named_fee() {
    let base = with_steps(DrawRepaySpec::Deterministic(vec![]), vec![], vec![]);
    let stepped = with_steps(
        DrawRepaySpec::Deterministic(vec![]),
        vec![],
        vec![FeeStep {
            date: date!(2026 - 07 - 15),
            commitment_delta_bp: 25.0,
            usage_delta_bp: 0.0,
            facility_delta_bp: 0.0,
        }],
    );
    let (a, b) = (flows_of(&base), flows_of(&stepped));
    let fee = |flows: &[finstack_quant_core::cashflow::CashFlow],
               d: finstack_quant_core::dates::Date| {
        flows
            .iter()
            .find(|cf| cf.get_kind() == CFKind::CommitmentFee && cf.get_date() == d)
            .map(|cf| cf.get_amount().amount())
            .expect("commitment fee")
    };
    assert!((fee(&a, date!(2026 - 07 - 15)) - fee(&b, date!(2026 - 07 - 15))).abs() < 1e-9);
    // 92 days at 50 and 75 bp on $5m undrawn.
    assert!((fee(&a, date!(2026 - 10 - 15)) - 6_388.888_888_888_889).abs() < 5e-7);
    assert!((fee(&b, date!(2026 - 10 - 15)) - 9_583.333_333_333_334).abs() < 5e-7);
    assert!(
        (interest_on(&a, date!(2026 - 10 - 15)) - interest_on(&b, date!(2026 - 10 - 15))).abs()
            < 1e-9
    );
}

/// A margin step inside an accrual period is honoured by both engines, and
/// the deterministic and zero-volatility stochastic interest agree.
#[test]
fn intra_period_margin_step_is_honoured_by_both_engines() {
    let step = MarginStep {
        date: date!(2026 - 08 - 15),
        delta_bp: rust_decimal_macros::dec!(100),
    };
    let deterministic = with_steps(
        DrawRepaySpec::Deterministic(vec![]),
        vec![step.clone()],
        vec![],
    );
    let stochastic = with_steps(zero_vol_stochastic_at(0.5), vec![step], vec![]);
    let det_flows = flows_of(&deterministic);
    let sto_flows = flows_of(&stochastic);
    // 2026-07-15 -> 2026-08-15 at 7% (31 days), 2026-08-15 -> 2026-10-15 at 8% (61 days).
    let expected = 97_916.666_666_666_67;
    let det = interest_on(&det_flows, date!(2026 - 10 - 15));
    let sto = interest_on(&sto_flows, date!(2026 - 10 - 15));
    assert!(
        (det - expected).abs() < 1e-6,
        "deterministic {det} vs {expected}"
    );
    assert!(
        (sto - expected).abs() < 1e-6,
        "stochastic {sto} vs {expected}"
    );
}

// ---------------------------------------------------------------------------
// Task 6: letter-of-credit sub-facility
// ---------------------------------------------------------------------------

use finstack_quant_cashflows::builder::FloatingRateSpec;
use finstack_quant_core::market_data::term_structures::{ForwardCurve, HazardCurve};
use finstack_quant_valuations_fixed_income::loan_terms::{LcEvent, LetterOfCreditSpec};

fn sofr_plus(spread_bp: i64) -> RateSpec {
    RateSpec::Floating(FloatingRateSpec {
        index_id: "USD-SOFR-3M".into(),
        forward_curve_id: Some("USD-SOFR-3M".into()),
        spread_bp: rust_decimal::Decimal::from(spread_bp),
        gearing: rust_decimal::Decimal::ONE,
        gearing_includes_spread: true,
        index_floor_bp: Some(rust_decimal::Decimal::ZERO),
        all_in_cap_bp: None,
        all_in_floor_bp: None,
        index_cap_bp: None,
        overnight_index_constraints: None,
        reset_lag_days: 0,
        fixing_calendar_id: None,
        compounding: finstack_quant_cashflows::builder::FloatingLegCompounding::Simple,
        overnight_basis: None,
        index_day_count: None,
    })
}

fn market_with_forward() -> MarketContext {
    market()
        .insert(
            ForwardCurve::flat(
                "USD-SOFR-3M",
                AS_OF,
                0.04,
                finstack_quant_core::dates::DayCount::Act365F,
            )
            .expect("forward"),
        )
        .expect("insert market curve")
}

fn lc_spec(outstanding: f64, events: Vec<LcEvent>, leq: f64) -> LetterOfCreditSpec {
    LetterOfCreditSpec {
        sublimit: usd(4_000_000.0),
        outstanding: usd(outstanding),
        events,
        fee_bp: None,
        fronting_fee_bp: 12.5,
        leq,
    }
}

fn with_lc(
    draw_repay_spec: DrawRepaySpec,
    lc: LetterOfCreditSpec,
    credit: Option<&str>,
) -> finstack_quant_core::Result<RevolvingCredit> {
    let mut fees = RevolvingCreditFees::flat(50.0, 0.0, 0.0).expect("fees");
    fees.usage_fee_tiers = vec![
        finstack_quant_cashflows::builder::FeeTier {
            threshold: rust_decimal::Decimal::ZERO,
            bp: rust_decimal::Decimal::ZERO,
        },
        finstack_quant_cashflows::builder::FeeTier {
            threshold: rust_decimal::Decimal::new(5, 1),
            bp: rust_decimal::Decimal::from(25),
        },
    ];
    let mut builder = RevolvingCredit::builder()
        .id("RC-LC".into())
        .commitment(usd(10_000_000.0))
        .drawn(usd(3_000_000.0))
        .issue_date(AS_OF)
        .maturity(date!(2027 - 01 - 15))
        .rate(sofr_plus(325))
        .day_count(DayCount::Act360)
        .yield_basis(finstack_quant_valuations_core::metrics::returns::YieldBasis::Act360)
        .frequency(Tenor::quarterly())
        .quote_compounding(finstack_quant_core::math::Compounding::QUARTERLY)
        .fees(fees)
        .discount_curve_id("USD-OIS".into())
        .credit_curve_id_opt(credit.map(Into::into))
        .recovery_rate(0.4)
        .lc_opt(Some(lc))
        .business_day_convention(
            finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
        );
    if matches!(draw_repay_spec, DrawRepaySpec::Stochastic(_)) {
        builder = builder.instrument_pricing_overrides(mc_overrides());
    }
    builder.draw_repay_spec(draw_repay_spec).build()
}

fn flow_amount(
    flows: &[finstack_quant_core::cashflow::CashFlow],
    kind: CFKind,
    date: finstack_quant_core::dates::Date,
) -> f64 {
    flows
        .iter()
        .find(|cf| cf.get_kind() == kind && cf.get_date() == date)
        .map(|cf| cf.get_amount().amount())
        .expect("required fee")
}

/// 10M line, 3M drawn, 2M LC at the 325 bp margin plus 12.5 bp fronting:
/// commitment fee on 5M, LC fee and fronting fee on 2M, and the usage-fee
/// tier evaluated at 50% (drawn plus LC).
#[test]
fn letters_of_credit_reduce_availability_and_pay_lc_and_fronting_fees() {
    use finstack_quant_cashflows::CashflowScheduleSource;
    let facility = with_lc(
        DrawRepaySpec::Deterministic(vec![]),
        lc_spec(2_000_000.0, vec![], 0.0),
        None,
    )
    .expect("facility");
    let flows = facility
        .raw_cashflow_schedule(&market_with_forward(), AS_OF)
        .expect("schedule")
        .get_flows()
        .to_vec();
    let pay = date!(2025 - 04 - 15);
    // Fee amounts in USD over 90 Act/360 days.
    assert!((flow_amount(&flows, CFKind::CommitmentFee, pay) - 6_250.0).abs() < 1e-6);
    assert!((flow_amount(&flows, CFKind::LcFee, pay) - 16_250.0).abs() < 1e-6);
    assert!((flow_amount(&flows, CFKind::FrontingFee, pay) - 625.0).abs() < 1e-6);
    // Usage fee tier at 50% utilization (3M drawn + 2M LC) applies 25 bp to the drawn 3M.
    assert!((flow_amount(&flows, CFKind::UsageFee, pay) - 1_875.0).abs() < 1e-6);

    let result = finstack_quant_valuations_fixed_income::FIXED_INCOME
        .pricers()
        .price_with_metrics(
            &facility,
            ModelKey::Discounting,
            &market_with_forward(),
            AS_OF,
            &[MetricId::custom("available_capacity")],
            Default::default(),
        )
        .expect("metrics");
    assert!(
        (result.get_measures()[&MetricId::custom("available_capacity")] - 5_000_000.0).abs() < 1e-6
    );
}

/// An LC issuance inside a period slices the accrual: the LC fee for the
/// period is `2M × 325 bp × 30/360 + 3M × 325 bp × 60/360`.
#[test]
fn lc_issuance_inside_a_period_slices_the_accrual() {
    use finstack_quant_cashflows::CashflowScheduleSource;
    let facility = with_lc(
        DrawRepaySpec::Deterministic(vec![]),
        lc_spec(
            2_000_000.0,
            vec![LcEvent {
                date: date!(2025 - 02 - 14),
                amount: usd(1_000_000.0),
                is_issue: true,
            }],
            0.0,
        ),
        None,
    )
    .expect("facility");
    let flows = facility
        .raw_cashflow_schedule(&market_with_forward(), AS_OF)
        .expect("schedule")
        .get_flows()
        .to_vec();
    let expected = 21_666.666_666_666_668;
    let actual = flow_amount(&flows, CFKind::LcFee, date!(2025 - 04 - 15));
    assert!((actual - expected).abs() < 1e-6, "{actual} vs {expected}");
}

/// The default leg funds `lc.leq × LC` at par and recovers it at R: on a
/// flat hazard the PV falls by exactly the extra loss.
#[test]
fn lc_draw_at_default_enters_the_default_leg() {
    let hazard = HazardCurve::builder("BORROWER-HZ")
        .base_date(AS_OF)
        .recovery_rate(0.4)
        .day_count(DayCount::Act365F)
        .knots([(1.0, 0.05), (5.0, 0.05)])
        .build()
        .expect("hazard");
    let m = market_with_forward()
        .insert(hazard)
        .expect("insert market curve");
    let value = |leq: f64| {
        let facility = with_lc(
            DrawRepaySpec::Deterministic(vec![]),
            lc_spec(2_000_000.0, vec![], leq),
            Some("BORROWER-HZ"),
        )
        .expect("facility");
        facility.value(&m, AS_OF).expect("pv").amount()
    };
    let (no_draw, half) = (value(0.0), value(0.5));
    // Offline 50-digit Decimal USD PV of quarterly SOFR + 325 bp, fee tiers and
    // exact continuous open-window recovery (Record 11 §8) at 5% hazard, 40%
    // recovery and 4% discount. The half-draw case funds a further $1m on default.
    assert!(half < no_draw);
    assert!((no_draw - 3_196_309.485_789_498).abs() < 1e-6, "{no_draw}");
    assert!((half - 3_141_399.556_259_923).abs() < 1e-6, "{half}");
}

/// A stochastic utilization path never exceeds `1 − LC / C`.
#[test]
fn stochastic_utilization_is_capped_by_outstanding_letters_of_credit() {
    let spec = DrawRepaySpec::Stochastic(Box::new(StochasticUtilizationSpec {
        utilization_process: UtilizationProcess::MeanReverting {
            theta: 0.95,
            kappa: 3.0,
            sigma: 0.3,
            spread_sensitivity: 0.0,
        },
        mc_config: Some(McConfig {
            correlation_matrix: None,
            credit_spread_process: CreditSpreadProcessSpec::Constant(0.0),
            interest_rate_process: None,
            util_credit_corr: None,
        }),
    }));
    let mut facility = with_lc(spec, lc_spec(2_000_000.0, vec![], 0.0), None).expect("facility");
    facility.instrument_pricing_overrides.model_config.mc_paths = Some(16);
    let (_, result) = super::captured(&facility, &market_with_forward(), AS_OF);
    for path in &result.paths {
        let utilization = path.states.iter().step_by(3).copied();
        assert!(
            utilization.clone().all(|u| u <= 0.8 + 1e-12),
            "utilization must stay below 1 - LC/C = 0.8: {:?}",
            utilization.collect::<Vec<_>>()
        );
    }
}

/// Validation: LC outstanding above the sublimit, drawn plus LC above the
/// commitment, and a fixed-rate facility without `lc.fee_bp` are rejected.
#[test]
fn lc_validation_rejects_infeasible_sublimits() {
    let over_sublimit = with_lc(
        DrawRepaySpec::Deterministic(vec![]),
        lc_spec(5_000_000.0, vec![], 0.0),
        None,
    )
    .expect_err("5M LC above the 4M sublimit")
    .to_string();
    assert!(over_sublimit.contains("sublimit"), "{over_sublimit}");

    let mut fixed = with_lc(
        DrawRepaySpec::Deterministic(vec![]),
        lc_spec(2_000_000.0, vec![], 0.0),
        None,
    )
    .expect("facility");
    fixed.rate = RateSpec::Fixed {
        rate: rust_decimal::Decimal::new(7, 2),
    };
    let err = fixed
        .validate()
        .expect_err("fixed rate needs lc.fee_bp")
        .to_string();
    assert!(err.contains("fee_bp"), "{err}");
}

// ---------------------------------------------------------------------------
// Task 7: quote metrics
// ---------------------------------------------------------------------------

/// Flat 4% curve on ACT/365F, consistent between discounting and the index.
fn flat_consistent_market() -> MarketContext {
    let disc = DiscountCurve::builder("USD-OIS")
        .base_date(AS_OF)
        .day_count(DayCount::Act365F)
        .knots([
            (0.0, 1.0),
            (1.0, 0.960_789_439_152_323_2),
            (10.0, 0.670_320_046_035_639_3),
        ])
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("curve");
    let fwd = ForwardCurve::flat(
        "USD-SOFR-3M",
        AS_OF,
        0.04,
        finstack_quant_core::dates::DayCount::Act365F,
    )
    .expect("forward");
    MarketContext::new()
        .insert(disc)
        .expect("insert market curve")
        .insert(fwd)
        .expect("insert market curve")
}

fn quote_facility(
    rate: RateSpec,
    drawn: f64,
    quoted_clean_price_pct: Option<f64>,
    quoted_dm: Option<f64>,
) -> RevolvingCredit {
    let mut facility = RevolvingCredit::builder()
        .id("RC-QUOTE".into())
        .commitment(usd(10_000_000.0))
        .drawn(usd(drawn))
        .issue_date(AS_OF)
        .maturity(date!(2028 - 01 - 15))
        .rate(rate)
        .day_count(DayCount::Act360)
        .yield_basis(finstack_quant_valuations_core::metrics::returns::YieldBasis::Act360)
        .frequency(Tenor::quarterly())
        .quote_compounding(finstack_quant_core::math::Compounding::QUARTERLY)
        .fees(RevolvingCreditFees::flat(50.0, 0.0, 0.0).expect("fees"))
        .draw_repay_spec(DrawRepaySpec::Deterministic(vec![]))
        .discount_curve_id("USD-OIS".into())
        .recovery_rate(0.0)
        .business_day_convention(
            finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
        )
        .build()
        .expect("facility");
    facility
        .instrument_pricing_overrides
        .market_quotes
        .quoted_clean_price_pct = quoted_clean_price_pct;
    facility
        .instrument_pricing_overrides
        .market_quotes
        .quoted_discount_margin = quoted_dm;
    facility
}

fn quote_metric(facility: &RevolvingCredit, market: &MarketContext, id: MetricId) -> f64 {
    let result = finstack_quant_valuations_fixed_income::FIXED_INCOME
        .pricers()
        .price_with_metrics(
            facility,
            ModelKey::Discounting,
            market,
            AS_OF,
            std::slice::from_ref(&id),
            Default::default(),
        )
        .expect("metric");
    result.get_measures()[&id]
}

/// A par quote on a fully drawn facility solves to its contractual margin
/// (within the ACT/360 coupon versus continuous-curve basis), while the
/// model value reprices at zero margin by construction: the schedule already
/// carries the margin income.
#[test]
fn discount_margin_of_a_par_quoted_facility_is_the_contractual_margin() {
    let m = flat_consistent_market();
    let par = quote_facility(sofr_plus(300), 10_000_000.0, Some(100.0), None);
    let dm = quote_metric(&par, &m, MetricId::DiscountMargin);
    assert!((dm - 0.03).abs() < 0.001, "par-quoted dm {dm}");

    let model = quote_facility(sofr_plus(300), 10_000_000.0, None, None);
    let dm = quote_metric(&model, &m, MetricId::DiscountMargin);
    assert!(dm.abs() < 1e-8, "model dm {dm}");
}

/// A 98 clean quote on the drawn balance solves to a margin above the
/// contractual one; the margin-quoted price round-trips.
#[test]
fn discount_margin_and_price_from_dm_round_trip_a_quote() {
    let m = flat_consistent_market();
    let quoted = quote_facility(sofr_plus(300), 5_000_000.0, Some(98.0), None);
    let dm = quote_metric(&quoted, &m, MetricId::DiscountMargin);
    assert!(dm > 0.03, "a discount should widen the margin: {dm}");

    let at_dm = quote_facility(sofr_plus(300), 5_000_000.0, None, Some(dm));
    let price = quote_metric(&at_dm, &m, MetricId::custom("price_from_dm"));
    assert!((price - 98.0).abs() < 1e-6, "price {price}");

    // The par-quoted margin prices back to par.
    let par = quote_facility(sofr_plus(300), 10_000_000.0, Some(100.0), None);
    let dm_par = quote_metric(&par, &m, MetricId::DiscountMargin);
    let at_par = quote_facility(sofr_plus(300), 10_000_000.0, None, Some(dm_par));
    let price = quote_metric(&at_par, &m, MetricId::custom("price_from_dm"));
    assert!((price - 100.0).abs() < 1e-6, "price {price}");
}

/// The model target excludes flows paid between the valuation date and
/// settlement, as the solved flows do: a seasoned facility whose coupon falls
/// inside a T+5 settlement window still reprices at zero model margin.
#[test]
fn model_discount_margin_excludes_flows_inside_the_settlement_window() {
    // The October 20 accrual start falls on Sunday. Its term rate fixes on Monday, October 21.
    let m = flat_consistent_market().insert_series(
        finstack_quant_core::market_data::scalars::ScalarTimeSeries::new(
            "FIXING:USD-SOFR-3M",
            vec![(date!(2024 - 10 - 21), 0.04)],
            None,
            finstack_quant_core::market_data::scalars::SeriesInterpolation::Step,
            finstack_quant_core::market_data::scalars::SeriesExtrapolation::Error,
        )
        .expect("fixings"),
    );
    let mut facility = quote_facility(sofr_plus(300), 10_000_000.0, None, None);
    facility.issue_date = date!(2024 - 10 - 20);
    facility.maturity = date!(2028 - 01 - 20);
    facility.settlement_days = 5;
    let settlement = facility.settlement_date(AS_OF).expect("settlement");
    let window_flows = {
        use finstack_quant_cashflows::CashflowScheduleSource;
        facility
            .raw_cashflow_schedule(&m, AS_OF)
            .expect("schedule")
            .get_flows()
            .to_vec()
    }
    .into_iter()
    .filter(|cf| cf.get_date() > AS_OF && cf.get_date() <= settlement)
    .count();
    assert!(window_flows > 0, "fixture needs a flow inside the window");

    let dm = quote_metric(&facility, &m, MetricId::DiscountMargin);
    assert!(dm.abs() < 1e-8, "model dm {dm}");
}

/// Accrued interest on a seasoned facility is the pro-rata share of the
/// current period's interest on the facility day count.
#[test]
fn accrued_interest_is_pro_rata_within_the_current_period() {
    let mut facility = quote_facility(
        RateSpec::Fixed {
            rate: rust_decimal::Decimal::new(6, 2),
        },
        5_000_000.0,
        None,
        None,
    );
    facility.issue_date = date!(2024 - 10 - 15);
    // Valuation 2025-01-15 sits 92 days into the 2024-10-15 -> 2025-01-15 ... no:
    // the period is 2025-01-15 -> 2025-04-15 with settlement on its start, so
    // accrued is zero there; move settlement 30 days in.
    facility.settlement_days = 0;
    let market = flat_consistent_market();
    let at_start = quote_metric(&facility, &market, MetricId::Accrued);
    assert!(
        at_start.abs() < 1e-9,
        "settlement on an accrual start accrues nothing: {at_start}"
    );

    let mut later = facility;
    later.settlement_days = 21; // 21 weekdays ≈ 29 calendar days after 2025-01-15
    let settlement = later.settlement_date(AS_OF).expect("settlement");
    assert_eq!(settlement, date!(2025 - 02 - 13));
    let accrued = quote_metric(&later, &market, MetricId::Accrued);
    let expected = 24_166.666_666_666_668;
    assert!(
        (accrued - expected).abs() < 1e-6,
        "accrued {accrued} vs {expected}"
    );
}

/// Yield to maturity rises as the quoted price falls, and a par quote on a
/// fully drawn fixed line yields its coupon within compounding effects.
#[test]
fn yield_to_maturity_moves_inversely_with_the_quote() {
    let m = flat_consistent_market();
    let par = quote_facility(
        RateSpec::Fixed {
            rate: rust_decimal::Decimal::new(6, 2),
        },
        10_000_000.0,
        Some(100.0),
        None,
    );
    let discount = quote_facility(
        RateSpec::Fixed {
            rate: rust_decimal::Decimal::new(6, 2),
        },
        10_000_000.0,
        Some(98.0),
        None,
    );
    let y_par = quote_metric(&par, &m, MetricId::Ytm);
    let y_disc = quote_metric(&discount, &m, MetricId::Ytm);
    assert!(y_par > 0.06 - 1e-9 && y_par < 0.07, "par yield {y_par}");
    assert!(y_disc > y_par, "{y_disc} vs {y_par}");
}

/// Running all-in rate: interest on the drawn balance plus the commitment
/// fee on the undrawn, over the drawn balance.
#[test]
fn all_in_rate_is_cash_cost_over_time_weighted_drawn_balance() {
    let facility = quote_facility(
        RateSpec::Fixed {
            rate: rust_decimal::Decimal::new(7, 2),
        },
        5_000_000.0,
        None,
        None,
    );
    let rate = quote_metric(&facility, &flat_consistent_market(), MetricId::AllInRate);
    // Record 12 §4: (5M × 7% + 5M × 0.5%) accrued on ACT/360 divided by
    // 5M funded balance-time on ACT/365F => 0.075 × 365 / 360 = 0.07604166666666667.
    assert!(
        (rate - 0.076_041_666_666_666_67).abs() < 1e-12,
        "all-in {rate}"
    );
}

// ---------------------------------------------------------------------------
// Task 9: credit-risk visibility of the undrawn commitment
// ---------------------------------------------------------------------------

fn knot_hazard() -> HazardCurve {
    HazardCurve::builder("BORROWER-HZ")
        .base_date(AS_OF)
        .recovery_rate(0.4)
        .day_count(DayCount::Act365F)
        .knots([(1.0, 0.03), (3.0, 0.04), (5.0, 0.05)])
        .build()
        .expect("hazard")
}

fn exposure_facility(drawn: f64, leq: f64, credit: bool) -> RevolvingCredit {
    RevolvingCredit::builder()
        .id("RC-EXPOSURE".into())
        .commitment(usd(10_000_000.0))
        .drawn(usd(drawn))
        .issue_date(AS_OF)
        .maturity(date!(2028 - 01 - 15))
        .rate(sofr_plus(325))
        .day_count(DayCount::Act360)
        .yield_basis(finstack_quant_valuations_core::metrics::returns::YieldBasis::Act360)
        .frequency(Tenor::quarterly())
        .quote_compounding(finstack_quant_core::math::Compounding::QUARTERLY)
        .fees(RevolvingCreditFees::flat(50.0, 0.0, 0.0).expect("fees"))
        .draw_repay_spec(DrawRepaySpec::Deterministic(vec![]))
        .discount_curve_id("USD-OIS".into())
        .credit_curve_id_opt(credit.then(|| "BORROWER-HZ".into()))
        .recovery_rate(0.4)
        .leq(leq)
        .business_day_convention(
            finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
        )
        .build()
        .expect("facility")
}

fn measure(facility: &RevolvingCredit, market: &MarketContext, id: MetricId) -> f64 {
    let result = finstack_quant_valuations_fixed_income::FIXED_INCOME
        .pricers()
        .price_with_metrics(
            facility,
            ModelKey::Discounting,
            market,
            AS_OF,
            std::slice::from_ref(&id),
            Default::default(),
        )
        .expect("metric");
    result
        .get_measures()
        .iter()
        .find(|(k, _)| k.to_string().starts_with(&id.to_string()))
        .map(|(_, v)| *v)
        .unwrap_or_else(|| panic!("metric {id} missing from {:?}", result.get_measures()))
}

/// A positive `leq` without any default model is rejected by the standalone
/// pricer instead of silently pricing no draw at default.
#[test]
fn leq_without_a_default_model_is_rejected() {
    let facility = exposure_facility(1_000_000.0, 0.5, false);
    let err = facility
        .value(&market_with_forward(), AS_OF)
        .expect_err("leq needs a default model")
        .to_string();
    assert!(err.contains("leq"), "{err}");
    // Zero leq prices fine without a curve.
    exposure_facility(1_000_000.0, 0.0, false)
        .value(&market_with_forward(), AS_OF)
        .expect("no contingent exposure");
}

/// Audit probe: the z-spread fallback sees the undrawn line only through its
/// fee annuity, while direct-intensity `Hazard01` with `leq` carries the
/// contingent exposure. Requesting quote-space `Cs01` on a knot-built
/// (uncalibrated) hazard curve fails closed naming the missing recipe.
#[test]
fn undrawn_exposure_shows_in_hazard_cs01_but_not_in_the_z_spread_fallback() {
    let market = market_with_forward()
        .insert(knot_hazard())
        .expect("insert market curve");
    // Record 12 §§7-8: CS01 without a credit curve fails closed unless the
    // caller explicitly elects `attributes.meta["cs01_experiment"] = "z_spread"`.
    let implicit_err = finstack_quant_valuations_fixed_income::FIXED_INCOME
        .pricers()
        .price_with_metrics(
            &exposure_facility(1_000_000.0, 0.0, false),
            ModelKey::Discounting,
            &market,
            AS_OF,
            &[MetricId::Cs01],
            Default::default(),
        )
        .expect_err("implicit z-spread CS01 fallback must be rejected")
        .to_string();
    assert!(
        implicit_err.contains("cs01_experiment"),
        "expected cs01_experiment error, got {implicit_err}"
    );

    let mut z_facility = exposure_facility(1_000_000.0, 0.0, false);
    z_facility.attributes = z_facility
        .attributes
        .with_meta("cs01_experiment", "z_spread");
    let z_spread = measure(&z_facility, &market, MetricId::Cs01);
    let hazard_no_leq = measure(
        &exposure_facility(1_000_000.0, 0.0, true),
        &market,
        MetricId::Hazard01,
    );
    let hazard_leq = measure(
        &exposure_facility(1_000_000.0, 0.5, true),
        &market,
        MetricId::Hazard01,
    );
    // Offline quarterly DCF with ±1 bp on the quarterly-compounded
    // zero curve. Allow rounding in the USD per bp central difference.
    assert!(
        (z_spread - (-316.631_330_621_195_96)).abs() < 1e-8,
        "{z_spread}"
    );
    // Offline 50-digit Decimal exact continuous open-window default integration
    // (Record 11 §8) including 2-day post-maturity pending recovery on 2028-01-15..17.
    assert!(
        (hazard_no_leq - (-186.564_922_082_331_5)).abs() < 1e-8,
        "{hazard_no_leq}"
    );
    assert!(
        (hazard_leq - (-872.017_816_907_693)).abs() < 1e-8,
        "{hazard_leq}"
    );
    // Bucketed direct-intensity series reconciles to the parallel figure.
    let bucketed = measure(
        &exposure_facility(1_000_000.0, 0.5, true),
        &market,
        MetricId::BucketedHazard01,
    );
    assert!(
        (bucketed - hazard_leq).abs() < 0.02 * hazard_leq.abs(),
        "bucketed {bucketed} vs parallel {hazard_leq}"
    );
    let unreplayable_err = finstack_quant_valuations_fixed_income::FIXED_INCOME
        .pricers()
        .price_with_metrics(
            &exposure_facility(1_000_000.0, 0.5, true),
            ModelKey::Discounting,
            &market,
            AS_OF,
            &[MetricId::Cs01],
            Default::default(),
        )
        .expect_err("uncalibrated knot hazard curve must reject quote-space CS01")
        .to_string();
    assert!(
        unreplayable_err.contains("calibration recipe"),
        "expected missing recipe error, got {unreplayable_err}"
    );
}

#[test]
fn parallel_hazard01_uses_central_difference_when_only_an_expired_parameter_is_zero()
-> finstack_quant_core::Result<()> {
    let hazard = HazardCurve::builder("BORROWER-HZ")
        .base_date(COMMITMENT)
        .day_count(DayCount::Act365F)
        .recovery_rate(0.4)
        .knots([(0.5, 0.0), (5.0, 0.03)])
        .build()?
        .condition(AS_OF)?;
    assert_eq!(hazard.hazard_rates(), &[0.03]);

    let facility = exposure_facility(1_000_000.0, 0.5, true);
    let market = market_with_forward();
    let base = market.insert(hazard)?;
    // Offline 50-digit Decimal exact continuous open-window default integration
    // (Record 11 §8) including 2-day post-maturity pending recovery, central ±1 bp at 3%.
    let expected = -888.826_053_424_719;
    let actual = measure(&facility, &base, MetricId::Hazard01);
    assert!(
        (actual - expected).abs() < 1e-8,
        "reported {actual}, reference {expected}"
    );
    Ok(())
}

#[test]
fn parallel_hazard01_uses_forward_difference_when_a_live_parameter_is_zero()
-> finstack_quant_core::Result<()> {
    let hazard = HazardCurve::builder("BORROWER-HZ")
        .base_date(COMMITMENT)
        .day_count(DayCount::Act365F)
        .recovery_rate(0.4)
        .knots([(0.5, 0.02), (2.0, 0.0), (5.0, 0.03)])
        .build()?
        .condition(AS_OF)?;
    assert_eq!(hazard.hazard_rates(), &[0.0, 0.03]);
    assert!(hazard.with_parallel_hazard_rate_bump_bp(-1.0).is_err());

    let facility = exposure_facility(1_000_000.0, 0.5, true);
    let market = market_with_forward();
    let base = market.insert(hazard)?;
    // Offline 50-digit Decimal exact continuous open-window default integration
    // (Record 11 §8), first 364 days at zero hazard then 3%, one-sided +1 bp.
    let expected = -915.587_023_289_752;
    let actual = measure(&facility, &base, MetricId::Hazard01);
    assert!(
        (actual - expected).abs() < 1e-8,
        "reported {actual}, reference {expected}"
    );
    Ok(())
}

/// `exposure_at_default` = drawn + leq × undrawn (+ LC leq × LC face).
#[test]
fn exposure_at_default_counts_the_contingent_undrawn_and_lc_draws() {
    let market = market_with_forward()
        .insert(knot_hazard())
        .expect("insert market curve");
    let ead = measure(
        &exposure_facility(1_000_000.0, 0.5, true),
        &market,
        MetricId::custom("exposure_at_default"),
    );
    assert!((ead - 5_500_000.0).abs() < 1e-6, "ead {ead}");

    let mut with_lc = exposure_facility(1_000_000.0, 0.5, true);
    with_lc.lc = Some(lc_spec(2_000_000.0, vec![], 0.5));
    let ead = measure(&with_lc, &market, MetricId::custom("exposure_at_default"));
    // 1M drawn + 0.5 × (10M − 1M − 2M) + 0.5 × 2M.
    assert!((ead - 5_500_000.0).abs() < 1e-6, "ead with LC {ead}");
}

/// `expected_loss` is the value removed by the default model: positive with
/// a curve, larger with `leq`, zero without a curve.
#[test]
fn expected_loss_grows_with_the_contingent_exposure() {
    let market = market_with_forward()
        .insert(knot_hazard())
        .expect("insert market curve");
    let el_0 = measure(
        &exposure_facility(1_000_000.0, 0.0, true),
        &market,
        MetricId::custom("expected_loss"),
    );
    let el_half = measure(
        &exposure_facility(1_000_000.0, 0.5, true),
        &market,
        MetricId::custom("expected_loss"),
    );
    assert!(el_0 > 0.0, "{el_0}");
    assert!(el_half > el_0, "{el_half} vs {el_0}");
    let none = measure(
        &exposure_facility(1_000_000.0, 0.0, false),
        &market,
        MetricId::custom("expected_loss"),
    );
    assert_eq!(none, 0.0);
}

// ---------------------------------------------------------------------------
// Task 10: upfront fee percentage and OID effective rate
// ---------------------------------------------------------------------------

use finstack_quant_valuations_fixed_income::loan_terms::{ScheduledFee, UpfrontFee};

fn origination_facility(upfront: Option<UpfrontFee>, fees_bp: f64) -> RevolvingCredit {
    let mut fees = RevolvingCreditFees::flat(fees_bp, 0.0, 0.0).expect("fees");
    fees.upfront_fee = upfront;
    RevolvingCredit::builder()
        .id("RC-ORIG".into())
        .commitment(usd(10_000_000.0))
        .drawn(usd(10_000_000.0))
        .issue_date(date!(2025 - 02 - 15))
        .maturity(date!(2028 - 02 - 15))
        .rate(RateSpec::Fixed {
            rate: rust_decimal::Decimal::new(7, 2),
        })
        .day_count(DayCount::Act360)
        .yield_basis(finstack_quant_valuations_core::metrics::returns::YieldBasis::Act360)
        .frequency(Tenor::quarterly())
        .quote_compounding(finstack_quant_core::math::Compounding::QUARTERLY)
        .fees(fees)
        .draw_repay_spec(DrawRepaySpec::Deterministic(vec![]))
        .discount_curve_id("USD-OIS".into())
        .recovery_rate(0.0)
        .business_day_convention(
            finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
        )
        .build()
        .expect("facility")
}

/// A percentage upfront fee prices exactly like the equivalent amount.
#[test]
fn percentage_upfront_fee_equals_the_equivalent_amount() {
    let pct = origination_facility(Some(UpfrontFee::FractionOfCommitment(0.02)), 0.0);
    let amount = origination_facility(Some(UpfrontFee::Amount(usd(200_000.0))), 0.0);
    let none = origination_facility(None, 0.0);
    let m = market();
    let (pv_pct, pv_amt, pv_none) = (
        pct.value(&m, AS_OF).expect("pv").amount(),
        amount.value(&m, AS_OF).expect("pv").amount(),
        none.value(&m, AS_OF).expect("pv").amount(),
    );
    assert!((pv_pct - pv_amt).abs() < 1e-9);
    // Offline quarterly 7% Act/360 DCF on $10m at 4% Act/365F.
    // Initial funding and any $200k fee settle Feb 15, 31 days forward.
    assert!((pv_none - 862_465.864_641_600_3).abs() < 5e-7, "{pv_none}");
    assert!((pv_pct - 1_061_787.565_418_683_2).abs() < 5e-7, "{pv_pct}");
    // JSON round trip of both variants.
    let json = serde_json::to_string(&pct).expect("json");
    let back: RevolvingCredit = serde_json::from_str(&json).expect("round trip");
    assert!(
        matches!(back.fees.upfront_fee, Some(UpfrontFee::FractionOfCommitment(p)) if (p - 0.02).abs() < 1e-15)
    );
}

/// The origination effective rate with a 2% upfront fee exceeds the running
/// all-in rate, and excluding fees from the EIR removes it.
#[test]
fn oid_effective_rate_exceeds_the_running_rate_with_an_upfront_fee() {
    let m = market();
    let mut with_fee = origination_facility(Some(UpfrontFee::FractionOfCommitment(0.02)), 0.0);
    with_fee.oid_eir =
        Some(finstack_quant_valuations_fixed_income::loan_terms::OidEirSpec { include_fees: true });
    let run = |facility: &RevolvingCredit| {
        finstack_quant_valuations_fixed_income::FIXED_INCOME
            .pricers()
            .price_with_metrics(
                facility,
                ModelKey::Discounting,
                &m,
                AS_OF,
                &[MetricId::EffectiveInterestAdjustment],
                Default::default(),
            )
            .expect("metrics")
    };
    let result = run(&with_fee);
    let eir = result.get_measures()[&MetricId::OidEirRate];
    // 7% ACT/360 quarterly coupon: the money-weighted running rate is a
    // little above 7% on an annual basis; a 2% discount adds ~70 bp a year
    // over three years.
    assert!(eir > 0.075 && eir < 0.085, "eir {eir}");

    let mut without_fees = with_fee;
    without_fees.oid_eir = Some(
        finstack_quant_valuations_fixed_income::loan_terms::OidEirSpec {
            include_fees: false,
        },
    );
    let plain = run(&without_fees).get_measures()[&MetricId::OidEirRate];
    assert!(
        plain < eir && plain > 0.069 && plain < 0.075,
        "plain {plain}"
    );
}

/// `oid_eir_rate` is requestable by itself, with no `oid_eir` spec, and equals
/// what an `effective_interest_adjustment` request stores. Both orders give one answer.
#[test]
fn oid_effective_rate_is_requestable_directly() {
    let m = market();
    let facility = origination_facility(Some(UpfrontFee::FractionOfCommitment(0.02)), 0.0);
    assert!(facility.oid_eir.is_none());
    let run = |ids: &[&str]| {
        let ids: Vec<MetricId> = ids.iter().map(|id| MetricId::custom(*id)).collect();
        finstack_quant_valuations_fixed_income::FIXED_INCOME
            .pricers()
            .price_with_metrics(
                &facility,
                ModelKey::Discounting,
                &m,
                AS_OF,
                &ids,
                Default::default(),
            )
            .expect("metrics")
    };
    let rate = MetricId::OidEirRate;
    let total = MetricId::EffectiveInterestAdjustment;
    let direct = run(&["oid_eir_rate"]);
    let side = run(&["effective_interest_adjustment"]);
    assert_eq!(direct.get_measures()[&rate], side.get_measures()[&rate]);
    assert_eq!(direct.get_measures()[&total], side.get_measures()[&total]);
    for ids in [
        ["oid_eir_rate", "effective_interest_adjustment"],
        ["effective_interest_adjustment", "oid_eir_rate"],
    ] {
        let both = run(&ids);
        assert_eq!(both.get_measures()[&rate], direct.get_measures()[&rate]);
        assert_eq!(both.get_measures()[&total], direct.get_measures()[&total]);
    }
}

// ---------------------------------------------------------------------------
// Task 11: scheduled fees and custom-deal recipes
// ---------------------------------------------------------------------------

/// An amendment fee appears once on its date, survival-weighted like every
/// other flow, and raises the PV by its discounted amount.
#[test]
fn scheduled_fee_is_paid_once_on_its_date() {
    let mut facility = seasoned(DrawRepaySpec::Deterministic(vec![]));
    facility.scheduled_fees = vec![ScheduledFee {
        date: date!(2026 - 03 - 01),
        amount: usd(100_000.0),
    }];
    facility.validate().expect("valid");
    let flows = flows_of(&facility);
    let fees: Vec<_> = flows
        .iter()
        .filter(|cf| cf.get_kind() == CFKind::Fee)
        .collect();
    assert_eq!(fees.len(), 1);
    assert_eq!(fees[0].get_date(), date!(2026 - 03 - 01));
    assert!((fees[0].get_amount().amount() - 100_000.0).abs() < 1e-9);
    let base = seasoned(DrawRepaySpec::Deterministic(vec![]))
        .value(&market(), AS_OF)
        .expect("pv")
        .amount();
    let with_fee = facility.value(&market(), AS_OF).expect("pv").amount();
    // Offline 4% Act/365F DCF on a $4m drawn position with $6m
    // undrawn at 50 bp. The amendment fee settles 410 days forward.
    assert!((base - 4_692_433.158_927_584).abs() < 5e-7, "{base}");
    assert!(
        (with_fee - 4_788_039.455_263_101_5).abs() < 5e-7,
        "{with_fee}"
    );
}

/// Term-out recipe: the commitment steps to the drawn balance on the
/// term-out date and the balance amortizes on dated repayments; no
/// commitment fee accrues after the term-out and the notional flows follow
/// the amortization.
#[test]
fn term_out_recipe_stops_availability_and_amortizes() {
    let term_out = date!(2026 - 01 - 15);
    let mut facility = seasoned(DrawRepaySpec::Deterministic(
        [
            date!(2026 - 04 - 15),
            date!(2026 - 07 - 15),
            date!(2026 - 10 - 15),
            date!(2027 - 01 - 15),
        ]
        .into_iter()
        .map(|date| DrawRepayEvent {
            date,
            amount: usd(1_000_000.0),
            is_draw: false,
        })
        .collect(),
    ));
    // Availability ends at the term-out and the commitment then follows the
    // amortizing balance, so nothing is undrawn.
    facility.commitment_steps = [
        (term_out, 4_000_000.0),
        (date!(2026 - 04 - 15), 3_000_000.0),
        (date!(2026 - 07 - 15), 2_000_000.0),
        (date!(2026 - 10 - 15), 1_000_000.0),
        (date!(2027 - 01 - 15), 0.0),
    ]
    .into_iter()
    .map(|(date, amount)| CommitmentStep {
        date,
        amount: usd(amount),
        reduction_fee_bp: rust_decimal_macros::dec!(0),
    })
    .collect();
    facility.validate().expect("valid");
    let flows = flows_of(&facility);
    assert!(
        flows
            .iter()
            .filter(|cf| cf.get_kind() == CFKind::CommitmentFee)
            .all(|cf| cf.get_date() <= term_out),
        "no commitment fee after the term-out: {:?}",
        flows
            .iter()
            .filter(|cf| cf.get_kind() == CFKind::CommitmentFee)
            .map(|cf| (cf.get_date(), cf.get_amount().amount()))
            .collect::<Vec<_>>()
    );
    let repaid: Vec<_> = flows
        .iter()
        .filter(|cf| {
            cf.get_kind() == CFKind::Notional
                && cf.get_date() > term_out
                && cf.get_date() < MATURITY
        })
        .map(|cf| cf.get_amount().amount())
        .collect();
    assert_eq!(repaid, [1_000_000.0; 4]);
}

/// Clean-down recipe: a repayment into the window and a redraw out of it
/// leave no interest inside the window while the commitment fee runs on the
/// full commitment.
#[test]
fn clean_down_recipe_zeroes_the_balance_inside_the_window() {
    let facility = seasoned(DrawRepaySpec::Deterministic(vec![
        DrawRepayEvent {
            date: date!(2026 - 01 - 15),
            amount: usd(4_000_000.0),
            is_draw: false,
        },
        DrawRepayEvent {
            date: date!(2026 - 02 - 14),
            amount: usd(4_000_000.0),
            is_draw: true,
        },
    ]));
    let flows = flows_of(&facility);
    // Period 2026-01-15 -> 2026-04-15: 30 days at zero balance, then 60 days on 4M.
    let interest = interest_on(&flows, date!(2026 - 04 - 15));
    assert!(
        (interest - 46_666.666_666_666_664).abs() < 1e-6,
        "{interest}"
    );
    let fee = flows
        .iter()
        .find(|cf| cf.get_kind() == CFKind::CommitmentFee && cf.get_date() == date!(2026 - 04 - 15))
        .map(|cf| cf.get_amount().amount())
        .expect("commitment fee");
    let expected = 9_166.666_666_666_666;
    assert!((fee - expected).abs() < 1e-6, "{fee} vs {expected}");
}

// ---------------------------------------------------------------------------
// Review follow-ups: accordions, historical steps
// ---------------------------------------------------------------------------

/// An accordion (commitment step up) lets a later draw exceed the opening
/// commitment; the default-leg replay and the capacity metric read the
/// stepped commitment.
#[test]
fn accordion_allows_draws_above_the_opening_commitment() {
    // The later valuation sits inside a coupon period that reset on
    // 2026-01-15, so that fixing must be on the market.
    let market = market_with_forward()
        .insert(knot_hazard())
        .expect("insert market curve")
        .insert_series(
            finstack_quant_core::market_data::scalars::ScalarTimeSeries::new(
                "FIXING:USD-SOFR-3M",
                vec![(date!(2026 - 01 - 15), 0.04)],
                None,
                finstack_quant_core::market_data::scalars::SeriesInterpolation::Step,
                finstack_quant_core::market_data::scalars::SeriesExtrapolation::Error,
            )
            .expect("fixings"),
        );
    let mut facility = exposure_facility(8_000_000.0, 0.5, true);
    facility.commitment_steps = vec![CommitmentStep {
        date: date!(2026 - 01 - 15),
        amount: usd(15_000_000.0),
        reduction_fee_bp: rust_decimal_macros::dec!(0),
    }];
    facility.draw_repay_spec = DrawRepaySpec::Deterministic(vec![DrawRepayEvent {
        date: date!(2026 - 02 - 01),
        amount: usd(4_000_000.0),
        is_draw: true,
    }]);
    facility.validate().expect("accordion facility");
    let pv = facility
        .value(&market, AS_OF)
        .expect("prices with the default leg");
    assert!(pv.amount().is_finite());
    let result = finstack_quant_valuations_fixed_income::FIXED_INCOME
        .pricers()
        .price_with_metrics(
            &facility,
            ModelKey::Discounting,
            &market,
            date!(2026 - 01 - 20),
            &[MetricId::custom("available_capacity")],
            Default::default(),
        )
        .expect("metrics");
    // 15M commitment less the 8M anchor balance once the accordion is in
    // force and before the scheduled draw.
    assert!(
        (result.get_measures()[&MetricId::custom("available_capacity")] - 7_000_000.0).abs() < 1e-6
    );
}

/// A commitment step dated before the valuation date is history: the
/// stochastic engine books no principal for it and starts from the anchor
/// balance.
#[test]
fn historical_commitment_steps_book_no_principal() {
    let mut facility = seasoned(zero_vol_stochastic_at(0.5));
    facility.instrument_pricing_overrides.model_config.mc_paths = Some(4);
    facility.commitment = usd(20_000_000.0);
    facility.commitment_steps = vec![CommitmentStep {
        date: date!(2024 - 07 - 15),
        amount: usd(10_000_000.0),
        reduction_fee_bp: rust_decimal_macros::dec!(25),
    }];
    facility.drawn = usd(5_000_000.0);
    facility.validate().expect("seasoned facility");
    let (_, result) = super::captured(&facility, &market(), AS_OF);
    let flows = result.paths[0]
        .schedule
        .as_ref()
        .expect("schedule")
        .get_flows()
        .to_vec();
    let notional: Vec<_> = flows
        .iter()
        .filter(|cf| cf.get_kind() == CFKind::Notional)
        .map(|cf| (cf.get_date(), cf.get_amount().amount()))
        .collect();
    assert_eq!(
        notional.len(),
        1,
        "only the terminal repayment: {notional:?}"
    );
    assert!((notional[0].1 - 5_000_000.0).abs() < 1e-6, "{notional:?}");
    assert!(
        flows.iter().all(|cf| cf.get_kind() != CFKind::Fee),
        "the historical reduction fee is not re-charged"
    );
}
