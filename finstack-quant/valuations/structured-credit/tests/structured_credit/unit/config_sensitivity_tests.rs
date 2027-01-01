//! Config-sensitivity tests: public stochastic knobs must move the price, and
//! the four 2026-09 audit probes stay green on the deterministic engine.
//!
//! Guards against the "silently inert config" class from the 2026-07
//! structured-credit audit: a parameter that passes validation but never
//! reaches the engine produces bit-identical results under a fixed seed, so
//! each test here varies exactly one input and asserts the output changes.

use finstack_quant_cashflows::builder::RateSpec;
use finstack_quant_cashflows::builder::{DefaultModelSpec, PrepaymentModelSpec, RecoveryModelSpec};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::money::Money;
use finstack_quant_models::credit::pool::StochasticPrepaySpec;
use finstack_quant_models::credit::pool::{CorrelationStructure, StochasticDefaultSpec};
use finstack_quant_valuations_core::results::structured_credit::{
    StochasticPricingResult, StructuredCreditPricingMode, TrancheSeniority,
};
use finstack_quant_valuations_structured_credit::structured_credit::{
    AssetPool, CoverageTestSpec, DealType, LossAllocationPolicy, PoolAsset, ReinvestmentCriteria,
    ReinvestmentPeriod, SimulationRun, StructuredCredit, Tranche, TrancheStructure,
    tranche_metrics,
};
use time::Month;

fn closing_date() -> Date {
    Date::from_calendar_date(2024, Month::January, 1).unwrap()
}

fn as_of() -> Date {
    Date::from_calendar_date(2024, Month::January, 1).unwrap()
}

fn legal_maturity() -> Date {
    Date::from_calendar_date(2026, Month::January, 1).unwrap()
}

fn fixed_market() -> MarketContext {
    let curve = DiscountCurve::builder("USD-OIS")
        .base_date(as_of())
        .knots(vec![(0.0, 1.0), (5.0, 0.90)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("discount curve");
    MarketContext::new()
        .insert(curve)
        .expect("insert market curve")
}

/// Ten equal names so the systematic/idiosyncratic split has something to
/// correlate: with a single asset, per-name default dispersion is invariant
/// to asset correlation and the sensitivity assertions would be vacuous.
fn pool() -> AssetPool {
    let mut pool = AssetPool::new("POOL", DealType::Abs, Currency::USD);
    for i in 0..10 {
        pool.assets.push(PoolAsset::fixed_rate_bond(
            format!("A{i}"),
            Money::new(100_000.0, Currency::USD).expect("valid money fixture"),
            0.06,
            legal_maturity(),
            DayCount::Thirty360,
        ));
    }
    pool
}

fn tranches() -> TrancheStructure {
    TrancheStructure::new(vec![
        Tranche::new(
            "SR",
            0.0,
            80.0,
            TrancheSeniority::Senior,
            Money::new(800_000.0, Currency::USD).expect("valid money fixture"),
            RateSpec::Fixed {
                rate: rust_decimal::Decimal::new(5, 2),
            },
            legal_maturity(),
        )
        .unwrap(),
        Tranche::new(
            "EQ",
            80.0,
            100.0,
            TrancheSeniority::Equity,
            Money::new(200_000.0, Currency::USD).expect("valid money fixture"),
            RateSpec::Fixed {
                rate: rust_decimal::Decimal::new(0, 1),
            },
            legal_maturity(),
        )
        .unwrap(),
    ])
    .unwrap()
}

/// Both variants of every test share this deal id, so `derive_seed` gives
/// them identical Monte Carlo draws — any output difference is the config.
fn structured_credit() -> StructuredCredit {
    let mut sc = StructuredCredit::new_standard(
        finstack_quant_valuations_structured_credit::structured_credit::DealType::Abs,
        finstack_quant_valuations_structured_credit::structured_credit::StandardDealParams {
            id: "ABS-CFG-SENS".into(),
            pool: pool(),
            tranches: tranches(),
            closing_date: closing_date(),
            maturity: legal_maturity(),
            discount_curve_id: "USD-OIS".into(),
            calendar_id: None,
        },
    )
    .expect("valid structured-credit dates")
    .with_calendar_id("nyse");
    sc.credit_model.prepayment_spec = PrepaymentModelSpec::constant_cpr(0.0).expect("valid model");
    sc.credit_model.default_spec = DefaultModelSpec::constant_cdr(0.0).expect("valid model");
    sc.credit_model.recovery_spec = RecoveryModelSpec::constant(0.40, 0).expect("valid model");
    sc.credit_model.stochastic_prepay_spec = Some(StochasticPrepaySpec::Deterministic(
        sc.credit_model.prepayment_spec.clone(),
    ));
    sc.credit_model.factor_mean_reversion = Some(0.0);
    sc.stochastic_seed = Some(42);
    sc
}

fn price(sc: &StructuredCredit, market: &MarketContext) -> StochasticPricingResult {
    sc.price_stochastic_with_mode(
        market,
        as_of(),
        StructuredCreditPricingMode::MonteCarlo {
            num_paths: 512,
            antithetic: false,
        },
        None,
    )
    .expect("stochastic pricing")
}

/// Higher selected copula correlation concentrates defaults on adverse
/// paths even with a fixed flat spread coefficient (Vasicek 2002).
#[test]
fn copula_correlation_widens_the_loss_distribution() {
    let market = fixed_market();

    let mut low = structured_credit();
    low.instrument_pricing_overrides
        .model_config
        .structured_credit_pool_granularity =
        Some(finstack_quant_models::credit::pool::PoolGranularity::PerName);
    low.credit_model.stochastic_default_spec =
        Some(StochasticDefaultSpec::gaussian_copula(0.25, 0.05));

    let mut high = low.clone();
    high.credit_model.stochastic_default_spec =
        Some(StochasticDefaultSpec::gaussian_copula(0.25, 0.60));

    let low_result = price(&low, &market);
    let high_result = price(&high, &market);

    assert!(
        high_result.unexpected_loss.amount() > low_result.unexpected_loss.amount() + 1.0,
        "asset correlation must widen the loss distribution: rho=0.05 UL {}, rho=0.60 UL {}",
        low_result.unexpected_loss.amount(),
        high_result.unexpected_loss.amount()
    );
}

#[test]
fn scalar_pool_rejects_sector_dependence() {
    let mut deal = structured_credit();
    deal.credit_model.correlation_structure =
        Some(CorrelationStructure::sectored(0.30, 0.10).expect("sector inputs"));
    let result = deal.price_stochastic_with_mode(
        &fixed_market(),
        as_of(),
        StructuredCreditPricingMode::MonteCarlo {
            num_paths: 10,
            antithetic: false,
        },
        None,
    );
    let err = result.expect_err("sector dependence cannot be reduced to one factor");
    assert!(
        matches!(err, finstack_quant_core::Error::Validation(_)),
        "expected validation error for unused/sectored correlation_structure, got {err:?}"
    );
}

/// The intensity-process mean reversion κ must reach the systematic factor:
/// κ sets the factor autocorrelation `φ = e^{−κ/12}`, so κ=0 (persistent
/// factor) and κ=5 (fast mean reversion) must produce different loss
/// distributions. A silently inert κ yields bit-identical results under the
/// shared seed.
#[test]
fn intensity_mean_reversion_changes_the_loss_distribution() {
    let market = fixed_market();

    let mut persistent = structured_credit();
    persistent.credit_model.factor_mean_reversion = None;
    persistent.credit_model.stochastic_default_spec =
        Some(StochasticDefaultSpec::lognormal_intensity(0.10, 0.5, 0.0).expect("valid intensity"));

    let mut mean_reverting = persistent.clone();
    mean_reverting.credit_model.stochastic_default_spec =
        Some(StochasticDefaultSpec::lognormal_intensity(0.10, 0.5, 5.0).expect("valid intensity"));

    let persistent_result = price(&persistent, &market);
    let reverting_result = price(&mean_reverting, &market);

    assert!(
        (persistent_result.unexpected_loss.amount() - reverting_result.unexpected_loss.amount())
            .abs()
            > 1e-6,
        "mean reversion must change the loss distribution: kappa=0 UL {}, kappa=5 UL {}",
        persistent_result.unexpected_loss.amount(),
        reverting_result.unexpected_loss.amount()
    );
}

// ── The four 2026-09 audit probes, kept as permanent sensitivity tests ─────
//
// Each probe reproduces one Blocker of the 2026-09-15 structured-credit
// audit on the deterministic engine and asserts the fixed behavior with a
// one-input change: price basis, loss allocation, coverage-test position and
// deal-level reinvestment.

fn deterministic(deal: &StructuredCredit, market: &MarketContext) -> SimulationRun {
    deal.run_simulation(market, as_of())
        .expect("deterministic run")
}

fn tranche_mut<'a>(deal: &'a mut StructuredCredit, id: &str) -> &'a mut Tranche {
    deal.tranches
        .tranches
        .iter_mut()
        .find(|t| t.id.as_str() == id)
        .expect("tranche")
}

/// Audit probe 1 — a seasoned note at factor 0.5 has half the PV of the new
/// issue and the SAME price per 100 of CURRENT face (it used to be quoted per
/// original face, i.e. near 50).
#[test]
fn seasoned_note_prices_per_current_face() {
    let market = fixed_market();
    let new_issue = structured_credit();
    let mut seasoned = structured_credit();
    seasoned.pool.assets.truncate(6);
    tranche_mut(&mut seasoned, "SR").current_balance =
        Money::new(400_000.0, Currency::USD).expect("money");

    let fresh =
        tranche_metrics(&new_issue, "SR", &market, as_of(), None, &[]).expect("new-issue metrics");
    let aged =
        tranche_metrics(&seasoned, "SR", &market, as_of(), None, &[]).expect("seasoned metrics");
    // Independent 24-month ACT/360 bullet ledger at 5%. QuantLib NYSE
    // following dates and a flat forward implied by the five-year 0.90
    // discount factor, ACT/365F. Prices are per USD 100 of current face.
    for (note, factor, pv) in [
        (fresh, 1.0, 846_356.056_198_355_7),
        (aged, 0.5, 423_178.028_099_177_9),
    ] {
        assert_eq!(note.factor, factor);
        assert!((note.pv - pv).abs() < 1e-6, "PV {}", note.pv);
        let quote = note.clean_price_pct.expect("positive current face");
        assert!(
            (quote - 105.794_507_024_794_47).abs() < 1e-6,
            "price {quote}"
        );
    }
}

/// Audit probe 2 — the loss-allocation policy reaches the notes: under
/// `WriteDown` a loss beyond the equity is written off the senior note when
/// the default happens, under `ParPreserving` the note keeps its par and the
/// same shortfall is realized only at legal final.
#[test]
fn loss_allocation_policy_changes_the_senior_note_flows() {
    let market = fixed_market();
    let mut base = structured_credit();
    base.credit_model.default_spec = DefaultModelSpec::constant_cdr(0.30).expect("valid model");
    base.credit_model.recovery_spec = RecoveryModelSpec::constant(0.40, 0).expect("valid model");

    let mut written_down = base.clone();
    written_down.loss_allocation = Some(LossAllocationPolicy::WriteDown);
    let mut par_preserving = base;
    par_preserving.loss_allocation = Some(LossAllocationPolicy::ParPreserving);

    let wd = deterministic(&written_down, &market);
    let pp = deterministic(&par_preserving, &market);
    // Two years of 70% annual survival leave USD 490k performing and
    // USD 204k recovered. Equity absorbs the first USD 200k of loss.
    let legal_final = time::macros::date!(2026 - 01 - 02);
    for result in [&wd, &pp] {
        let senior = &result.tranches["SR"];
        assert!((senior.total_writedown.amount() - 106_000.0).abs() < 1e-6);
        assert!((senior.total_principal.amount() - 694_000.0).abs() < 1e-6);
        assert_eq!(
            senior.principal_flows.last().expect("principal").0,
            legal_final
        );
    }
    let at_final = &pp.tranches["SR"].writedown_flows;
    assert_eq!(at_final.len(), 1);
    assert_eq!(at_final[0].0, legal_final);
    assert!((at_final[0].1.amount() - 106_000.0).abs() < 1e-6);
    // The fourteenth monthly default first exhausts junior protection.
    let first = wd.tranches["SR"]
        .writedown_flows
        .first()
        .expect("senior loss");
    assert_eq!(first.0, time::macros::date!(2025 - 03 - 03));
    assert!((first.1.amount() - 4_239.635_754_924_646).abs() < 1e-6);
}

/// Audit probe 3 — an OC test on the senior class sits AFTER that class's
/// coupon: a failing test diverts the residual into senior principal, it
/// never traps or defers the senior coupon it protects (the audit found the
/// senior coupon trapped).
#[test]
fn failing_coverage_test_does_not_trap_the_coupon_it_protects() {
    let market = fixed_market();
    let untested = structured_credit();
    let tested = StructuredCredit {
        coverage_triggers: vec![CoverageTestSpec::oc("SR", 2.0)],
        ..structured_credit()
    };

    let without = deterministic(&untested, &market);
    let with = deterministic(&tested, &market);
    let senior_with = &with.tranches["SR"];
    let senior_without = &without.tranches["SR"];
    // First period: ACT/360 on USD 800k at 5% over 31 days. The pool
    // delivers USD 5k on 30/360. All excess goes to a single recipient.
    let first_date = time::macros::date!(2024 - 02 - 01);
    for note in [senior_with, senior_without] {
        let (date, coupon) = note.interest_flows[0];
        assert_eq!(date, first_date);
        assert!((coupon.amount() - 3_444.444_444_444_444_3).abs() < 1e-6);
        assert_eq!(note.total_deferred.amount(), 0.0);
        assert_eq!(note.total_pik.amount(), 0.0);
        assert!((note.total_principal.amount() - 800_000.0).abs() < 1e-6);
    }
    let equity = without.tranches["EQ"].cashflows.first().expect("residual");
    assert_eq!(equity.0, first_date);
    assert!((equity.1.amount() - 1_555.555_555_555_555_7).abs() < 1e-6);
    assert!(
        with.tranches["EQ"]
            .cashflows
            .iter()
            .all(|(date, _)| *date != first_date)
    );
    let diverted = senior_with.principal_flows.first().expect("diversion");
    assert_eq!(diverted.0, first_date);
    assert!((diverted.1.amount() - 1_555.555_555_555_555_7).abs() < 1e-6);
    assert_eq!(senior_without.principal_flows.len(), 1);
    assert_eq!(
        senior_without.principal_flows[0].0,
        time::macros::date!(2026 - 01 - 02)
    );
}

/// Audit probe 4 — a deal-level reinvestment period is not inert: opening a
/// window retains collateral principal (no senior paydown inside it), and
/// listing the note in `amortizing_tranches` pays it down again.
#[test]
fn reinvestment_window_moves_the_senior_paydown() {
    let market = fixed_market();
    let mut base = structured_credit();
    base.credit_model.prepayment_spec =
        PrepaymentModelSpec::constant_cpr(0.20).expect("valid model");
    let window_end = Date::from_calendar_date(2025, Month::January, 1).expect("date");

    let mut retained = base.clone();
    retained.pool.reinvestment_period = Some(ReinvestmentPeriod {
        end: window_end,
        is_active: true,
        criteria: ReinvestmentCriteria::default(),
        amortizing_tranches: Vec::new(),
        assumptions: Some(
            finstack_quant_valuations_structured_credit::structured_credit::ReinvestmentAssumptions {
                spread_bp: 600.0,
                price_pct: 100.0,
                maturity_months: 120,
                forward_curve_id: None,
                reset_lag_days: None,
                all_in_floor_bp: None,
                day_count: finstack_quant_core::dates::DayCount::Act360,
            },
        ),
    });
    let mut amortizing = retained.clone();
    amortizing
        .pool
        .reinvestment_period
        .as_mut()
        .expect("window")
        .amortizing_tranches = vec!["SR".to_string()];

    let no_window = deterministic(&base, &market);
    let with_window = deterministic(&retained, &market);
    let with_amortizing = deterministic(&amortizing, &market);

    // Independent 20% annual prepayment survival schedule on USD 1m.
    // Eleven payments fall inside the window. The twelfth rolls past
    // January 1, 2025. Compare each receipt in USD to within roundoff.
    let expected = [
        18_423.470_126_248_343,
        18_084.045_874_755_54,
        17_750.874_995_820_286,
        17_423.842_280_619_996,
        17_102.834_642_878_65,
        16_787.741_079_761_33,
        16_478.452_633_491_124,
        16_174.862_353_671_16,
        15_876.865_260_302_187,
        15_584.358_307_480_617,
        15_297.240_347_765_917,
    ];
    for run in [&no_window, &with_amortizing] {
        let flows = &run.tranches["SR"].principal_flows;
        let inside: Vec<_> = flows
            .iter()
            .filter(|(date, _)| *date <= window_end)
            .collect();
        assert_eq!(inside.len(), expected.len());
        for ((_, amount), reference) in inside.into_iter().zip(expected) {
            assert!((amount.amount() - reference).abs() < 1e-6);
        }
    }
    let retained_note = &with_window.tranches["SR"];
    assert_eq!(
        retained_note
            .principal_flows
            .first()
            .expect("first paydown")
            .0,
        time::macros::date!(2025 - 01 - 02)
    );
    assert!((retained_note.total_principal.amount() - 800_000.0).abs() < 1e-6);
}
