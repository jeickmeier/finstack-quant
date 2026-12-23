//! Tests covering structured credit instrument-level stochastic helpers and loss math.

use finstack_quant_cashflows::builder::PrepaymentModelSpec;
use finstack_quant_cashflows::builder::RateSpec;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::money::Money;
use finstack_quant_models::correlation::RecoverySpec;
use finstack_quant_models::credit::pool::StochasticPrepaySpec;
use finstack_quant_models::credit::pool::{CorrelationStructure, StochasticDefaultSpec};
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::instruments::pricing_overrides::ScenarioPricingOverrides;
use finstack_quant_valuations_core::results::structured_credit::{
    StructuredCreditPricingMode, TrancheSeniority,
};
use finstack_quant_valuations_structured_credit::structured_credit::{
    AssetPool, DealType, HedgeSwap, OasConfig, PoolAsset, ScenarioGrid, StructuredCredit, Tranche,
    TrancheStructure, tranche_breakeven_cdr, tranche_discount_margin, tranche_metrics, tranche_oas,
    tranche_scenario_table,
};
use time::Month;

fn closing_date() -> Date {
    Date::from_calendar_date(2024, Month::January, 1).unwrap()
}

fn legal_maturity() -> Date {
    Date::from_calendar_date(2030, Month::January, 1).unwrap()
}

fn simple_pool(balance: f64) -> AssetPool {
    let mut pool = AssetPool::new("POOL", DealType::Abs, Currency::USD);
    if balance > 0.0 {
        pool.assets.push(PoolAsset::fixed_rate_bond(
            "A1",
            Money::new(balance, Currency::USD).expect("valid money fixture"),
            0.06,
            Date::from_calendar_date(2029, Month::January, 1).unwrap(),
            finstack_quant_core::dates::DayCount::Thirty360,
        ));
    }
    pool
}

fn single_tranche_structure(balance: f64) -> TrancheStructure {
    let tranche = Tranche::new(
        "SENIOR",
        0.0,
        100.0,
        finstack_quant_valuations_core::results::structured_credit::TrancheSeniority::Senior,
        Money::new(balance, Currency::USD).expect("valid money fixture"),
        RateSpec::Fixed { rate: 0.05 },
        legal_maturity(),
    )
    .unwrap();
    TrancheStructure::new(vec![tranche]).unwrap()
}

fn discount_curve(base_date: Date) -> DiscountCurve {
    DiscountCurve::builder("USD-OIS")
        .base_date(base_date)
        .knots(vec![(0.0, 1.0), (5.0, 0.95)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("discount curve")
}

fn build_sc(id: &str, pool_balance: f64) -> StructuredCredit {
    let pool = simple_pool(pool_balance);
    let tranches = single_tranche_structure(pool_balance);
    StructuredCredit::new_standard(
        finstack_quant_valuations_structured_credit::structured_credit::DealType::Abs,
        finstack_quant_valuations_structured_credit::structured_credit::StandardDealParams {
            id: id.into(),
            pool,
            tranches,
            closing_date: closing_date(),
            maturity: legal_maturity(),
            discount_curve_id: "USD-OIS".into(),
            calendar_id: None,
        },
    )
    .expect("valid structured-credit dates")
    .with_calendar_id("nyse")
}

#[test]
fn stochastic_pricing_zero_notional_returns_validation_error() {
    let mut sc = build_sc("ABS-ZERO", 1_000_000.0);
    sc.pool.assets.clear();
    sc.tranches.tranches[0].current_balance = Money::from((0_i64, Currency::USD));
    let mut market = MarketContext::new();
    market = market
        .insert(discount_curve(closing_date()))
        .expect("insert market curve");

    let err = sc
        .price_stochastic_with_mode(
            &market,
            closing_date(),
            StructuredCreditPricingMode::default(),
            None,
        )
        .expect_err("zero-notional stochastic pricing should be rejected");

    assert!(err.to_string().contains("positive pool notional"));
}

#[test]
fn stochastic_pricing_is_deterministic_and_returns_tranche_results() {
    let sc = build_sc("ABS-DETERMINISTIC", 1_000_000.0);
    let mut market = MarketContext::new();
    market = market
        .insert(discount_curve(closing_date()))
        .expect("insert market curve");

    let as_of = closing_date();
    let first = sc
        .price_stochastic_with_mode(
            &market,
            as_of,
            StructuredCreditPricingMode::MonteCarlo {
                num_paths: 2,
                antithetic: false,
            },
            None,
        )
        .expect("stochastic pricing");
    let second = sc
        .price_stochastic_with_mode(
            &market,
            as_of,
            StructuredCreditPricingMode::MonteCarlo {
                num_paths: 2,
                antithetic: false,
            },
            None,
        )
        .expect("stochastic pricing");

    assert!(first.npv.amount().is_finite());
    assert_eq!(first.tranche_results.len(), 1);
    assert_eq!(
        first.pricing_mode,
        StructuredCreditPricingMode::MonteCarlo {
            num_paths: 2,
            antithetic: false,
        }
    );
    assert_eq!(first.npv.amount(), second.npv.amount());
    assert_eq!(first.tranche_results.len(), second.tranche_results.len());
}

#[test]
fn monte_carlo_rejects_fewer_than_two_independent_estimators() {
    let sc = build_sc("ABS-MC-TOO-FEW", 1_000_000.0);
    let market = MarketContext::new()
        .insert(discount_curve(closing_date()))
        .expect("insert market curve");

    for num_paths in [0, 1] {
        for antithetic in [false, true] {
            let err = sc
                .price_stochastic_with_mode(
                    &market,
                    closing_date(),
                    StructuredCreditPricingMode::MonteCarlo {
                        num_paths,
                        antithetic,
                    },
                    None,
                )
                .expect_err("MC uncertainty requires two independent estimators");

            assert!(
                err.to_string()
                    .contains("at least two independent estimators"),
                "num_paths={num_paths}, antithetic={antithetic}: {err}"
            );
        }
    }
}

#[test]
fn cleanup_call_validation_rejects_invalid_thresholds() {
    let sc = build_sc("ABS-CLEANUP", 1_000_000.0);
    let with_cleanup = |threshold: f64| StructuredCredit {
        cleanup_call_decimal: Some(threshold),
        ..sc.clone()
    };

    assert!(with_cleanup(0.10).validate_invariants().is_ok());
    assert!(with_cleanup(0.0).validate_invariants().is_err());
    assert!(with_cleanup(1.0).validate_invariants().is_err());
    assert!(with_cleanup(f64::NAN).validate_invariants().is_err());
}

#[test]
fn monte_carlo_parallel_path_evaluation_is_reproducible() {
    let sc = build_sc("ABS-MC-REPRO", 1_000_000.0);
    let mut market = MarketContext::new();
    market = market
        .insert(discount_curve(closing_date()))
        .expect("insert market curve");
    let mode = StructuredCreditPricingMode::MonteCarlo {
        num_paths: 4,
        antithetic: true,
    };

    let first = sc
        .price_stochastic_with_mode(&market, closing_date(), mode.clone(), None)
        .expect("first MC price");
    let second = sc
        .price_stochastic_with_mode(&market, closing_date(), mode, None)
        .expect("second MC price");

    assert_eq!(first.num_paths, 8);
    assert_eq!(first.npv.amount(), second.npv.amount());
    assert_eq!(
        first.tranche_results[0].npv.amount(),
        second.tranche_results[0].npv.amount()
    );
}

#[test]
fn correlation_constructor_rejects_invalid_matrix() {
    let err =
        CorrelationStructure::matrix(vec![1.0, 0.2, 0.2], vec!["A".to_string(), "B".to_string()])
            .expect_err("wrong-sized correlation matrix must fail");
    assert!(err.to_string().contains("Invalid matrix size"));
}

#[test]
fn stochastic_helper_methods_toggle_flags() {
    let mut sc = build_sc("ABS-STOCHASTIC", 1_000_000.0);
    assert!(!sc.is_stochastic());

    sc.enable_stochastic(finstack_quant_models::credit::pool::PoolGranularity::PerName)
        .expect("valid built-in defaults");
    assert!(sc.is_stochastic());
    assert!(sc.credit_model.stochastic_prepay_spec.is_some());
    assert!(sc.credit_model.stochastic_default_spec.is_some());
    assert!(sc.credit_model.correlation_structure.is_some());

    sc.disable_stochastic();
    assert!(!sc.is_stochastic());
    assert!(sc.credit_model.stochastic_prepay_spec.is_none());
    assert!(sc.credit_model.stochastic_default_spec.is_none());
    assert!(sc.credit_model.correlation_structure.is_none());
}

#[test]
fn enable_stochastic_populates_specs_for_each_deal_family() {
    let mut abs = build_sc("ABS-DEFAULTS", 1_000_000.0);
    abs.enable_stochastic(finstack_quant_models::credit::pool::PoolGranularity::PerName)
        .expect("valid built-in defaults");
    assert!(abs.is_stochastic());

    let pool = |deal_type| AssetPool::new("POOL", deal_type, Currency::USD);
    let tranches = || single_tranche_structure(1_000_000.0);
    let (close, legal) = (closing_date(), legal_maturity());
    for sc in [
        StructuredCredit::new_standard(
            finstack_quant_valuations_structured_credit::structured_credit::DealType::Rmbs,
            finstack_quant_valuations_structured_credit::structured_credit::StandardDealParams {
                id: "RMBS".into(),
                pool: pool(DealType::Rmbs),
                tranches: tranches(),
                closing_date: close,
                maturity: legal,
                discount_curve_id: "USD-OIS".into(),
                calendar_id: None,
            },
        ),
        StructuredCredit::new_standard(
            finstack_quant_valuations_structured_credit::structured_credit::DealType::Clo,
            finstack_quant_valuations_structured_credit::structured_credit::StandardDealParams {
                id: "CLO".into(),
                pool: pool(DealType::Clo),
                tranches: tranches(),
                closing_date: close,
                maturity: legal,
                discount_curve_id: "USD-OIS".into(),
                calendar_id: None,
            },
        ),
        StructuredCredit::new_standard(
            finstack_quant_valuations_structured_credit::structured_credit::DealType::Cmbs,
            finstack_quant_valuations_structured_credit::structured_credit::StandardDealParams {
                id: "CMBS".into(),
                pool: pool(DealType::Cmbs),
                tranches: tranches(),
                closing_date: close,
                maturity: legal,
                discount_curve_id: "USD-OIS".into(),
                calendar_id: None,
            },
        ),
        StructuredCredit::new_standard(
            finstack_quant_valuations_structured_credit::structured_credit::DealType::Abs,
            finstack_quant_valuations_structured_credit::structured_credit::StandardDealParams {
                id: "CARD".into(),
                pool: pool(DealType::Card),
                tranches: tranches(),
                closing_date: close,
                maturity: legal,
                discount_curve_id: "USD-OIS".into(),
                calendar_id: None,
            },
        ),
    ] {
        let mut sc = sc.expect("valid structured-credit dates");
        sc.enable_stochastic(finstack_quant_models::credit::pool::PoolGranularity::PerName)
            .expect("valid built-in defaults");
        assert!(sc.credit_model.stochastic_prepay_spec.is_some());
        assert!(sc.credit_model.stochastic_default_spec.is_some());
        assert!(sc.credit_model.correlation_structure.is_some());
    }
}

// Offline CPython projection of the USD 1m ABS with QuantLib NYSE
// Following dates. Monthly 1.5% ABS speed, 2% annual CDR, 45% recovery
// at a 12-month lag. The 5% ACT/360 note receives at most the 6% 30/360
// asset interest after the mid-period default haircut. Discount at a
// constant continuous ACT/365F rate implied by the 5y factor 0.95.
// Deterministic credit inputs give identical paths. Discount the same
// schedule at the base mark and apply the declared -10% scenario offline.
// USD 1e-8 covers accrual and summation rounding across the loans and recovery tail.
const ABS_MARK: f64 = 1_082_860.615_269_827;
const ABS_DOWN_TEN: f64 = 974_574.553_742_844_3;

#[test]
fn price_with_metrics_returns_base_value_when_no_metrics_or_hedges() {
    let sc = build_sc("ABS-STANDALONE", 1_000_000.0).with_calendar_id("nyse");
    let mut market = MarketContext::new();
    market = market
        .insert(discount_curve(closing_date()))
        .expect("insert market curve");

    let result = sc
        .price_with_metrics(&market, closing_date(), &[], Default::default())
        .expect("standalone pricing");
    let expected_value = sc.value(&market, closing_date()).expect("base value");

    assert_eq!(result.instrument_id, "ABS-STANDALONE");
    assert!((result.value.amount() - ABS_MARK).abs() < 1e-8);
    assert_eq!(result.value.currency(), Currency::USD);
    assert!(result.measures.is_empty());
    assert_eq!(result.value, expected_value);
    assert_eq!(result.as_of, closing_date());
}

#[test]
fn standalone_pricing_applies_scenario_price_shock_once() {
    let mut sc = build_sc("ABS-STANDALONE-SCENARIO", 1_000_000.0);
    let market = MarketContext::new()
        .insert(discount_curve(closing_date()))
        .expect("insert market curve");
    let baseline = sc
        .price_with_metrics(&market, closing_date(), &[], Default::default())
        .expect("baseline standalone pricing")
        .value
        .amount();
    sc.scenario_pricing_overrides =
        ScenarioPricingOverrides::default().with_scenario_price_shock_decimal(-0.10);

    let shocked = sc
        .price_with_metrics(&market, closing_date(), &[], Default::default())
        .expect("shocked standalone pricing")
        .value
        .amount();

    assert!((baseline - ABS_MARK).abs() < 1e-8);
    assert!((shocked - ABS_DOWN_TEN).abs() < 1e-8);
}

#[test]
fn tranche_and_stochastic_pricing_apply_scenario_price_shock_once() {
    let market = MarketContext::new()
        .insert(discount_curve(closing_date()))
        .expect("insert market curve");
    let baseline = build_sc("ABS-SPECIALIZED-SCENARIO", 1_000_000.0);
    let baseline_tranche = baseline
        .value_tranche("SENIOR", &market, closing_date())
        .expect("baseline tranche value")
        .amount();
    let baseline_stochastic = baseline
        .price_stochastic_with_mode(
            &market,
            closing_date(),
            StructuredCreditPricingMode::MonteCarlo {
                num_paths: 4,
                antithetic: true,
            },
            None,
        )
        .expect("baseline stochastic value");

    let mut shocked = baseline;
    shocked.scenario_pricing_overrides =
        ScenarioPricingOverrides::default().with_scenario_price_shock_decimal(-0.10);
    let shocked_tranche = shocked
        .value_tranche("SENIOR", &market, closing_date())
        .expect("shocked tranche value")
        .amount();
    let shocked_stochastic = shocked
        .price_stochastic_with_mode(
            &market,
            closing_date(),
            StructuredCreditPricingMode::MonteCarlo {
                num_paths: 4,
                antithetic: true,
            },
            None,
        )
        .expect("shocked stochastic value");

    assert!((baseline_tranche - ABS_MARK).abs() < 1e-8);
    assert!((shocked_tranche - ABS_DOWN_TEN).abs() < 1e-8);
    for (result, expected, clean) in [
        (&baseline_stochastic, ABS_MARK, 108.286_061_526_982_69),
        (&shocked_stochastic, ABS_DOWN_TEN, 97.457_455_374_284_42),
    ] {
        assert!((result.npv.amount() - expected).abs() < 1e-8);
        assert!((result.clean_price - clean).abs() < 1e-8);
        assert_eq!(result.tranche_results.len(), 1);
        let tranche = &result.tranche_results[0];
        assert_eq!(tranche.tranche_id, "SENIOR");
        assert!((tranche.npv.amount() - expected).abs() < 1e-8);
    }
}

#[test]
fn structured_credit_pricing_conveniences_validate_before_market_access() {
    let mut sc = build_sc("ABS-INVALID", 1_000_000.0);
    sc.cleanup_call_decimal = Some(-0.5);
    let market = MarketContext::new();

    let grid = ScenarioGrid {
        cprs: vec![0.05],
        cdrs: vec![0.01],
        severities: vec![0.40],
        recovery_lag: None,
    };
    let errors = [
        sc.run_simulation(&market, closing_date())
            .map(|run| run.tranches)
            .expect_err("invalid simulation")
            .to_string(),
        (sc).tranche_cashflows("missing", &market, closing_date())
            .expect_err("invalid tranche cashflows")
            .to_string(),
        sc.value_tranche("missing", &market, closing_date())
            .expect_err("invalid tranche value")
            .to_string(),
        tranche_metrics(&sc, "missing", &market, closing_date(), None, &[])
            .expect_err("invalid tranche metrics")
            .to_string(),
        tranche_breakeven_cdr(&sc, "missing", &market, closing_date())
            .expect_err("invalid breakeven cdr")
            .to_string(),
        tranche_discount_margin(&sc, "missing", &market, closing_date(), 99.0)
            .expect_err("invalid discount margin")
            .to_string(),
        tranche_oas(
            &sc,
            "missing",
            &market,
            closing_date(),
            99.0,
            &OasConfig::default(),
        )
        .expect_err("invalid oas")
        .to_string(),
        tranche_scenario_table(&sc, "missing", &market, closing_date(), &grid)
            .expect_err("invalid scenario table")
            .to_string(),
        sc.price_with_metrics(&market, closing_date(), &[], Default::default())
            .expect_err("invalid metric pricing")
            .to_string(),
        sc.price_stochastic(&market, closing_date(), None, None, None)
            .expect_err("invalid stochastic pricing")
            .to_string(),
        sc.price_stochastic_with_mode(
            &market,
            closing_date(),
            StructuredCreditPricingMode::MonteCarlo {
                num_paths: 4,
                antithetic: true,
            },
            None,
        )
        .expect_err("invalid explicit stochastic pricing")
        .to_string(),
    ];

    for message in errors {
        assert!(
            message.contains("cleanup_call_decimal"),
            "unexpected error ordering: {message}"
        );
    }
}

#[test]
fn hedge_pricing_validates_nested_swap_before_market_access() {
    let mut swap = finstack_quant_valuations_rates::irs::InterestRateSwap::example()
        .expect("example hedge swap");
    swap.fixed_leg.end = swap.fixed_leg.start;
    swap.float_leg.end = swap.float_leg.start;
    let mut sc = build_sc("ABS-INVALID-HEDGE", 1_000_000.0);
    sc.hedge_swaps.push(HedgeSwap::new(swap));

    let err = sc
        .price_with_metrics(
            &MarketContext::new(),
            closing_date(),
            &[],
            Default::default(),
        )
        .expect_err("invalid nested hedge must fail before missing curves");
    let message = err.to_string();
    assert!(
        message.contains("end") || message.contains("start") || message.contains("date"),
        "unexpected nested hedge validation error: {message}"
    );
    assert!(!message.contains("Curve not found"));
}

/// Regression: the `pv_std_error` of a large-PV deal stays accurate when using
/// the Welford variance form.
///
/// Exercises the `E[X²] - E[X]²` catastrophic-cancellation fix (N1): runs a
/// 500-path MC on a $50 M pool and asserts that `pv_std_error` is positive,
/// finite, and not spuriously collapsed. The companion internal unit test in
/// `engine.rs` uses synthetic controlled PVs for a tighter accuracy assertion.
#[test]
fn mc_variance_no_catastrophic_cancellation_on_large_pv_deal() {
    // 24-month ABS, $50 M notional → mean PV in the $47–49 M range.
    let close = Date::from_calendar_date(2024, Month::January, 1).unwrap();
    let maturity = Date::from_calendar_date(2026, Month::January, 1).unwrap();

    let mut pool = AssetPool::new("POOL-LARGE", DealType::Abs, Currency::USD);
    pool.assets.push(PoolAsset::fixed_rate_bond(
        "A1",
        Money::new(50_000_000.0, Currency::USD).expect("valid money fixture"),
        0.07,
        maturity,
        finstack_quant_core::dates::DayCount::Thirty360,
    ));

    let tranche = Tranche::new(
        "SR",
        0.0,
        100.0,
        TrancheSeniority::Senior,
        Money::new(50_000_000.0, Currency::USD).expect("valid money fixture"),
        RateSpec::Fixed { rate: 0.05 },
        maturity,
    )
    .unwrap();

    let mut sc = StructuredCredit::new_standard(
        finstack_quant_valuations_structured_credit::structured_credit::DealType::Abs,
        finstack_quant_valuations_structured_credit::structured_credit::StandardDealParams {
            id: "ABS-LARGE-PV".into(),
            pool,
            tranches: TrancheStructure::new(vec![tranche]).unwrap(),
            closing_date: close,
            maturity,
            discount_curve_id: "USD-OIS".into(),
            calendar_id: None,
        },
    )
    .expect("valid structured-credit dates")
    .with_calendar_id("nyse");

    // Factor-correlated default spec: moderate base CDR with inter-path
    // dispersion driven by the systemic factor. Correlation=0.5 means paths
    // span a wide range of CDR outcomes → non-trivial PV variance.
    use finstack_quant_cashflows::builder::DefaultModelSpec;
    sc.credit_model.default_spec = DefaultModelSpec::constant_cdr(0.05).expect("valid model");
    sc.credit_model.stochastic_default_spec = Some(StochasticDefaultSpec::factor_correlated(
        sc.credit_model.default_spec.clone(),
        1.0, // factor_loading: full single-factor exposure
        0.5, // correlation: 50% systemic loading → meaningful path spread
    ));
    sc.credit_model.stochastic_prepay_spec = Some(StochasticPrepaySpec::Deterministic(
        sc.credit_model.prepayment_spec.clone(),
    ));
    sc.credit_model.correlation_structure =
        Some(CorrelationStructure::flat(0.3).expect("valid correlation"));

    let market = MarketContext::new()
        .insert(
            DiscountCurve::builder("USD-OIS")
                .base_date(close)
                .knots(vec![(0.0, 1.0), (2.0, 0.96), (5.0, 0.90)])
                .day_count(finstack_quant_core::dates::DayCount::Act365F)
                .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
                .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                .build()
                .unwrap(),
        )
        .expect("insert market curve");

    let result = sc
        .price_stochastic_with_mode(
            &market,
            close,
            StructuredCreditPricingMode::MonteCarlo {
                num_paths: 500,
                antithetic: false,
            },
            None,
        )
        .expect("stochastic pricing on large-PV deal");

    let mean_pv = result.npv.amount();
    let std_error = result.pv_std_error;

    // (a) std_error must be strictly positive and finite.
    assert!(
        std_error > 0.0,
        "pv_std_error must be strictly positive (not clamped to 0); got {std_error}."
    );
    assert!(
        std_error.is_finite(),
        "pv_std_error must be finite; got {std_error}"
    );

    // (b) Coefficient of variation of the mean must be in a sane range.
    //     A collapsed std_error of ~0 fails the lower bound.
    let cv = std_error / mean_pv.abs().max(1.0);
    assert!(
        cv > 1e-7,
        "pv_std_error / mean_pv = {cv:.3e} is suspiciously small; \
         expected meaningful dispersion from factor-correlated defaults."
    );
    assert!(
        cv < 0.5,
        "pv_std_error / mean_pv = {cv:.3e} is unreasonably large; \
         got mean_pv={mean_pv:.0}, std_error={std_error:.0}"
    );
}

/// Repeated calls with the same seed must produce bit-identical NPVs at
/// both four estimators and the minimum valid count of two. Separately,
/// the reference Philox substream must produce finite normal draws.
#[test]
fn philox_rng_discipline_determinism_and_stream_sanity() {
    use finstack_quant_cashflows::builder::DefaultModelSpec;
    use finstack_quant_models::monte_carlo::rng::philox::PhiloxRng;
    use finstack_quant_models::monte_carlo::traits::RandomStream;

    let close = Date::from_calendar_date(2024, Month::January, 1).unwrap();
    let maturity = Date::from_calendar_date(2026, Month::January, 1).unwrap();

    // Build a deal with factor-correlated defaults so `has_stochastic_rates()`
    // returns true and the RNG is actually exercised on every path.
    let mut pool = AssetPool::new("POOL-PHILOX", DealType::Abs, Currency::USD);
    pool.assets.push(PoolAsset::fixed_rate_bond(
        "A1",
        Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
        0.06,
        maturity,
        finstack_quant_core::dates::DayCount::Thirty360,
    ));
    let tranche = Tranche::new(
        "SR",
        0.0,
        100.0,
        TrancheSeniority::Senior,
        Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
        RateSpec::Fixed { rate: 0.05 },
        maturity,
    )
    .unwrap();
    let mut sc = StructuredCredit::new_standard(
        finstack_quant_valuations_structured_credit::structured_credit::DealType::Abs,
        finstack_quant_valuations_structured_credit::structured_credit::StandardDealParams {
            id: "ABS-PHILOX".into(),
            pool,
            tranches: TrancheStructure::new(vec![tranche]).unwrap(),
            closing_date: close,
            maturity,
            discount_curve_id: "USD-OIS".into(),
            calendar_id: None,
        },
    )
    .expect("valid structured-credit dates")
    .with_calendar_id("nyse");

    sc.credit_model.default_spec = DefaultModelSpec::constant_cdr(0.02).expect("valid model");
    sc.credit_model.stochastic_default_spec = Some(StochasticDefaultSpec::factor_correlated(
        sc.credit_model.default_spec.clone(),
        1.0,
        0.4,
    ));
    sc.credit_model.stochastic_prepay_spec = Some(StochasticPrepaySpec::Deterministic(
        sc.credit_model.prepayment_spec.clone(),
    ));
    sc.credit_model.correlation_structure =
        Some(CorrelationStructure::flat(0.3).expect("valid correlation"));

    let market = MarketContext::new()
        .insert(
            DiscountCurve::builder("USD-OIS")
                .base_date(close)
                .knots(vec![(0.0, 1.0), (2.0, 0.96), (5.0, 0.90)])
                .day_count(finstack_quant_core::dates::DayCount::Act365F)
                .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
                .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                .build()
                .unwrap(),
        )
        .expect("insert market curve");

    let mode_4 = StructuredCreditPricingMode::MonteCarlo {
        num_paths: 4,
        antithetic: false,
    };

    // ── Assertion 1: repeated-run determinism ─────────────────────────────
    // Both calls use the same instrument/date-derived seed; results must be bit-identical.
    let run1 = sc
        .price_stochastic_with_mode(&market, close, mode_4.clone(), None)
        .expect("first stochastic run");
    let run2 = sc
        .price_stochastic_with_mode(&market, close, mode_4, None)
        .expect("second stochastic run");

    assert_eq!(
        run1.npv.amount(),
        run2.npv.amount(),
        "repeated MC runs with the same seed must produce bit-identical NPVs; \
         got run1={} run2={}",
        run1.npv.amount(),
        run2.npv.amount(),
    );
    assert_eq!(
        run1.tranche_results[0].npv.amount(),
        run2.tranche_results[0].npv.amount(),
        "repeated MC runs must produce bit-identical tranche NPVs"
    );

    // Reproducibility must also hold at the minimum valid estimator count.
    let mode_2 = StructuredCreditPricingMode::MonteCarlo {
        num_paths: 2,
        antithetic: false,
    };
    let minimum_run_a = sc
        .price_stochastic_with_mode(&market, close, mode_2.clone(), None)
        .expect("two-estimator run A");
    let minimum_run_b = sc
        .price_stochastic_with_mode(&market, close, mode_2, None)
        .expect("two-estimator run B");

    assert_eq!(
        minimum_run_a.npv.amount(),
        minimum_run_b.npv.amount(),
        "two-estimator MC must be bit-identical across runs"
    );

    // Independently sanity-check the Philox substream API used by the engine.
    let mut philox_path0 = PhiloxRng::new(42).substream(0);
    // 24 months (2-year deal, monthly)
    let month_count = 24usize;
    let philox_normals: Vec<f64> = (0..month_count)
        .map(|_| philox_path0.next_std_normal().expect("normal draw"))
        .collect();

    for (i, &z) in philox_normals.iter().enumerate() {
        assert!(
            z.is_finite(),
            "Philox substream(0) normal draw {i} must be finite, got {z}"
        );
    }

    // The two-estimator NPV must be finite and in a plausible range
    // (within 20% of par for a 2-year 5%-coupon ABS near fair value).
    let npv = minimum_run_a.npv.amount();
    assert!(
        npv.is_finite(),
        "two-estimator NPV must be finite, got {npv}"
    );
    assert!(
        npv > 800_000.0 && npv < 1_200_000.0,
        "two-estimator NPV must be near par (800k–1200k), got {npv}"
    );
}

/// An explicit Monte Carlo mode prices the canonical deal end-to-end through
/// `price_stochastic_with_mode`, produces a finite NPV and echoes the mode it
/// was run with on the result.
#[test]
fn explicit_monte_carlo_mode_prices_canonical_deal() {
    let sc = build_sc("ABS-MODE-PARITY", 1_000_000.0);
    let close = closing_date();
    let market = MarketContext::new()
        .insert(discount_curve(close))
        .expect("insert market curve");

    let mc = sc
        .price_stochastic_with_mode(
            &market,
            close,
            StructuredCreditPricingMode::MonteCarlo {
                num_paths: 8,
                antithetic: true,
            },
            None,
        )
        .expect("MonteCarlo mode must price");

    assert_eq!(
        mc.pricing_mode,
        StructuredCreditPricingMode::MonteCarlo {
            num_paths: 8,
            antithetic: true,
        }
    );
    assert_eq!(mc.num_paths, 16, "antithetic pairs double the path count");
    assert!(
        mc.npv.amount().is_finite(),
        "NPV must be finite, got {}",
        mc.npv.amount()
    );
    assert_eq!(
        mc.tranche_results.len(),
        sc.tranches.tranches.len(),
        "one result per tranche"
    );
}

// ---------------------------------------------------------------------------
// Reproducibility across stochastic configurations. Economic reference values
// are derived in stochastic_waterfall_matches_independent_cashflow_vectors below.
// The former self-captured hashes encoded unrestricted coupon/principal funding;
// see docs/audits/2026-09-08-production-remediation-progress.md, slice 14.
// ---------------------------------------------------------------------------

use finstack_quant_valuations_core::results::structured_credit::{
    StochasticPricingResult, TranchePricingResult,
};

fn hash_money(state: &mut u64, money: &finstack_quant_core::money::Money) {
    *state = state.rotate_left(5);
    *state ^= money.amount().to_bits();
}

fn hash_tranche(state: &mut u64, tranche: &TranchePricingResult) {
    for value in [
        tranche.npv.amount(),
        tranche.expected_loss.amount(),
        tranche.unexpected_loss.amount(),
        tranche.expected_shortfall.amount(),
        tranche.attach_pct,
        tranche.detach_pct,
        tranche.wal,
        tranche.paths_with_principal as f64,
        tranche.credit_duration,
    ] {
        *state = state.rotate_left(7);
        *state ^= value.to_bits();
    }
}

/// Order-sensitive FNV-style fold over every numeric field of the result.
fn result_bit_hash(result: &StochasticPricingResult) -> u64 {
    let mut state: u64 = 0xcbf2_9ce4_8422_2325;
    hash_money(&mut state, &result.npv);
    for value in [
        result.clean_price,
        result.dirty_price,
        result.pv_std_error,
        result.pv_confidence_interval.0,
        result.pv_confidence_interval.1,
        result.es_confidence,
    ] {
        state = state.rotate_left(7);
        state ^= value.to_bits();
    }
    hash_money(&mut state, &result.expected_loss);
    hash_money(&mut state, &result.unexpected_loss);
    hash_money(&mut state, &result.expected_shortfall);
    state = state.rotate_left(result.num_paths as u32 | 1);
    for tranche in &result.tranche_results {
        hash_tranche(&mut state, tranche);
    }
    state
}

#[test]
fn stochastic_pricing_result_is_reproducible_across_configurations() {
    // (label, deal id, spec builder applied to a fresh ABS deal, pricing mode)
    struct Case {
        label: &'static str,
        stochastic: bool,
        mode: StructuredCreditPricingMode,
    }

    let cases = [
        Case {
            label: "abs_mc",
            stochastic: false,
            mode: StructuredCreditPricingMode::MonteCarlo {
                num_paths: 100,
                antithetic: false,
            },
        },
        // Antithetic pairing must run against a STOCHASTIC spec: with
        // deterministic specs the factor draws never touch the result, so an
        // antithetic ABS case would hash identically to `abs_mc` and pin
        // nothing.
        Case {
            label: "clo_standard_mc_antithetic",
            stochastic: true,
            mode: StructuredCreditPricingMode::MonteCarlo {
                num_paths: 50,
                antithetic: true,
            },
        },
        Case {
            label: "clo_standard_mc",
            stochastic: true,
            mode: StructuredCreditPricingMode::MonteCarlo {
                num_paths: 100,
                antithetic: false,
            },
        },
        Case {
            label: "factor_correlated_mc",
            stochastic: false,
            mode: StructuredCreditPricingMode::MonteCarlo {
                num_paths: 50,
                antithetic: true,
            },
        },
    ];

    for case in &cases {
        let mut sc = build_sc(case.label, 1_000_000.0);
        // Preserve the original economic inputs of this bit-level benchmark:
        // a contractual long first period and 18% annual CPR. Constructor
        // payment-date and monthly-speed defaults have separate regressions.
        sc.first_payment_date = Date::from_calendar_date(2025, Month::February, 1).expect("date");
        sc.credit_model.prepayment_spec =
            PrepaymentModelSpec::constant_cpr(0.18).expect("valid model");
        if case.stochastic {
            sc.credit_model.stochastic_prepay_spec = Some(StochasticPrepaySpec::factor_correlated(
                PrepaymentModelSpec::constant_cpr(0.15).expect("valid model"),
                0.25,
                0.15,
            ));
            sc.instrument_pricing_overrides
                .model_config
                .structured_credit_pool_granularity =
                Some(finstack_quant_models::credit::pool::PoolGranularity::PerName);
            sc.credit_model.stochastic_default_spec =
                Some(StochasticDefaultSpec::gaussian_copula(0.03, 0.20));
            sc.credit_model.correlation_structure =
                Some(CorrelationStructure::sectored(0.30, 0.10).expect("valid correlation"));
        } else if case.label == "factor_correlated_mc" {
            use finstack_quant_cashflows::builder::DefaultModelSpec;
            sc.credit_model.default_spec =
                DefaultModelSpec::constant_cdr(0.05).expect("valid model");
            sc.credit_model.stochastic_default_spec =
                Some(StochasticDefaultSpec::factor_correlated(
                    sc.credit_model.default_spec.clone(),
                    1.0,
                    0.5,
                ));
            sc.credit_model.stochastic_prepay_spec = Some(StochasticPrepaySpec::Deterministic(
                sc.credit_model.prepayment_spec.clone(),
            ));
            sc.credit_model.correlation_structure =
                Some(CorrelationStructure::flat(0.3).expect("valid correlation"));
        }

        let market = MarketContext::new()
            .insert(discount_curve(closing_date()))
            .expect("insert market curve");
        let result = sc
            .price_stochastic_with_mode(&market, closing_date(), case.mode.clone(), None)
            .unwrap_or_else(|err| panic!("{} should price: {err}", case.label));

        let repeated = sc
            .price_stochastic_with_mode(&market, closing_date(), case.mode.clone(), None)
            .expect("repeat pricing");
        assert_eq!(
            result_bit_hash(&result),
            result_bit_hash(&repeated),
            "{}",
            case.label
        );
    }
}

/// Closed-form cash vectors, independent of the waterfall and simulation code.
/// Four actual/360 coupons fall on Apr 2, Jul 2, Oct 2 and Jan 2; the year has
/// 91, 91, 92 and 92 days. Prepayments occur after interest; defaults earn half
/// the period coupon. No fees, funded accounts, discounting or reinvestment.
#[test]
fn stochastic_waterfall_matches_independent_cashflow_vectors() {
    use finstack_quant_cashflows::builder::{DefaultModelSpec, RecoveryModelSpec};
    use finstack_quant_core::dates::{DayCount, Tenor};
    use time::macros::date;
    let start = date!(2024 - 01 - 02);
    let market = MarketContext::new()
        .insert(
            DiscountCurve::builder("USD-OIS")
                .base_date(start)
                .knots([(0.0, 1.0), (5.0, 1.0)])
                .day_count(finstack_quant_core::dates::DayCount::Act365F)
                .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
                .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                .build()
                .unwrap(),
        )
        .expect("insert market curve");
    // Offline USD waterfall ledgers on Act/360 quarters of 91, 91, 92,
    // 92 days. 36% CPR or CDR, mid-period defaults, 40% prompt recovery.
    // The first 20M of losses exhausts equity. Zero rates make PV equal
    // to receipts. A microdollar permits floating-point summation noise.
    // (maturity, CPR, CDR, senior PV, equity PV, deal PV, senior loss, deal loss)
    for (end, cpr, cdr, senior_value, equity_value, deal_value, senior_loss, loss) in [
        (
            date!(2024 - 04 - 02),
            0.36,
            0.0,
            81_769_444.444_444_45,
            20_000_000.0,
            101_769_444.444_444_45,
            0.0,
            0.0,
        ),
        (
            date!(2024 - 04 - 02),
            0.0,
            0.36,
            81_676_041.834_259_64,
            13_665_631.459_994_951,
            95_341_673.294_254_6,
            0.0,
            6_334_368.540_005_049,
        ),
        (
            date!(2025 - 01 - 02),
            0.36,
            0.0,
            86_063_219.470_750_29,
            20_000_000.0,
            106_063_219.470_750_29,
            0.0,
            0.0,
        ),
        (
            date!(2025 - 01 - 02),
            0.0,
            0.36,
            84_143_163.915_194_73,
            0.0,
            84_143_163.915_194_73,
            1_600_000.0,
            21_600_000.0,
        ),
    ] {
        let mut pool = AssetPool::new("REFERENCE", DealType::Abs, Currency::USD);
        pool.assets.push(PoolAsset::fixed_rate_bond(
            "LOAN",
            Money::new(100_000_000.0, Currency::USD).unwrap(),
            0.07,
            end,
            DayCount::Act360,
        ));
        let tranches = TrancheStructure::new(vec![
            Tranche::new(
                "SR",
                0.0,
                80.0,
                TrancheSeniority::Senior,
                Money::new(80_000_000.0, Currency::USD).unwrap(),
                RateSpec::Fixed { rate: 0.20 },
                end,
            )
            .unwrap(),
            Tranche::new(
                "EQ",
                80.0,
                100.0,
                TrancheSeniority::Equity,
                Money::new(20_000_000.0, Currency::USD).unwrap(),
                RateSpec::Fixed { rate: 0.0 },
                end,
            )
            .unwrap(),
        ])
        .unwrap();
        let mut sc = StructuredCredit::new_standard(
            finstack_quant_valuations_structured_credit::structured_credit::DealType::Abs,
            finstack_quant_valuations_structured_credit::structured_credit::StandardDealParams {
                id: "REFERENCE".into(),
                pool,
                tranches,
                closing_date: start,
                maturity: end,
                discount_curve_id: "USD-OIS".into(),
                calendar_id: None,
            },
        )
        .expect("valid structured-credit dates")
        .with_calendar_id("nyse");
        sc.frequency = Tenor::quarterly();
        sc.first_payment_date = date!(2024 - 04 - 02);
        sc.credit_model.prepayment_spec =
            PrepaymentModelSpec::constant_cpr(cpr).expect("valid model");
        sc.credit_model.default_spec = DefaultModelSpec::constant_cdr(cdr).expect("valid model");
        sc.credit_model.recovery_spec = RecoveryModelSpec::with_lag(0.4, 0).expect("valid model");
        let modes = [
            StructuredCreditPricingMode::MonteCarlo {
                num_paths: 4,
                antithetic: true,
            },
            StructuredCreditPricingMode::MonteCarlo {
                num_paths: 8,
                antithetic: false,
            },
        ];
        for mode in modes {
            let result = sc
                .price_stochastic_with_mode(&market, start, mode.clone(), None)
                .unwrap();
            let senior = result
                .tranche_results
                .iter()
                .find(|t| t.tranche_id == "SR")
                .unwrap();
            let equity = result
                .tranche_results
                .iter()
                .find(|t| t.tranche_id == "EQ")
                .unwrap();
            for (label, actual, expected) in [
                ("senior PV", senior.npv.amount(), senior_value),
                ("equity PV", equity.npv.amount(), equity_value),
                ("deal PV", result.npv.amount(), deal_value),
                ("senior loss", senior.expected_loss.amount(), senior_loss),
                ("deal loss", result.expected_loss.amount(), loss),
            ] {
                assert!(
                    (actual - expected).abs() < 1e-6,
                    "{mode:?} CPR={cpr} CDR={cdr} {label}: {actual}, required {expected}"
                );
            }
            assert!(result.pv_std_error < 1e-6);
            assert!(result.unexpected_loss.amount().abs() < 1e-6);
        }
    }
}

/// Stochastic CLO-style deal whose factor draws affect the result, so changing
/// the estimator count changes the computed estimate.
fn stochastic_estimator_count_deal() -> StructuredCredit {
    let mut sc = build_sc("ABS-MC-ESTIMATOR-PIN", 1_000_000.0);
    sc.credit_model.stochastic_prepay_spec = Some(StochasticPrepaySpec::factor_correlated(
        PrepaymentModelSpec::constant_cpr(0.15).expect("valid model"),
        0.25,
        0.15,
    ));
    sc.instrument_pricing_overrides
        .model_config
        .structured_credit_pool_granularity =
        Some(finstack_quant_models::credit::pool::PoolGranularity::PerName);
    sc.credit_model.stochastic_default_spec =
        Some(StochasticDefaultSpec::gaussian_copula(0.03, 0.20));
    sc.credit_model.correlation_structure =
        Some(CorrelationStructure::sectored(0.30, 0.10).expect("correlation"));
    sc
}

/// The default is 5,000 independent antithetic estimators, each comprising two
/// physical paths. An explicit mode must reproduce every default result using
/// the same instrument/date-derived seed; an estimator-count override must
/// affect the stochastic estimate as well as its reported path count.
#[test]
fn default_monte_carlo_matches_explicit_estimator_count_and_honors_override() {
    let sc = stochastic_estimator_count_deal();
    let market = MarketContext::new()
        .insert(discount_curve(closing_date()))
        .expect("insert market curve");

    let result = sc
        .price_stochastic(&market, closing_date(), None, None, None)
        .expect("default stochastic price");
    assert_eq!(
        result.pricing_mode,
        StructuredCreditPricingMode::MonteCarlo {
            num_paths: 5_000,
            antithetic: true
        }
    );
    assert_eq!(result.num_paths, 10_000, "5,000 antithetic estimators");
    assert!(result.pv_std_error.is_finite() && result.pv_std_error > 0.0);

    let explicit_default = sc
        .price_stochastic_with_mode(
            &market,
            closing_date(),
            StructuredCreditPricingMode::MonteCarlo {
                num_paths: 5_000,
                antithetic: true,
            },
            None,
        )
        .expect("explicit default estimator count");
    assert_eq!(explicit_default.num_paths, 10_000);
    assert_eq!(
        serde_json::to_vec(&result).expect("serialize default result"),
        serde_json::to_vec(&explicit_default).expect("serialize explicit default result"),
        "identical seed and estimator count must reproduce every output exactly"
    );

    let reduced = sc
        .price_stochastic_with_mode(
            &market,
            closing_date(),
            StructuredCreditPricingMode::monte_carlo(100).expect("valid estimator count"),
            None,
        )
        .expect("reduced estimator count");
    assert_eq!(
        reduced.pricing_mode,
        StructuredCreditPricingMode::MonteCarlo {
            num_paths: 100,
            antithetic: true,
        }
    );
    assert_eq!(reduced.num_paths, 200);
    assert!(reduced.pv_std_error.is_finite() && reduced.pv_std_error > 0.0);
    assert_ne!(
        reduced.npv.amount().to_bits(),
        result.npv.amount().to_bits(),
        "the estimator-count override must affect pricing, not only metadata"
    );
}

#[test]
fn recovery_only_configuration_is_reported_and_fully_disabled() {
    for recovery in [
        RecoverySpec::constant(0.4).expect("constant recovery"),
        RecoverySpec::market_correlated(0.4, 0.25, 0.4).expect("correlated recovery"),
    ] {
        let mut sc = build_sc("ABS-RECOVERY-ONLY", 1_000_000.0);
        let deterministic_recovery = sc.credit_model.recovery_spec.clone();
        sc.credit_model.stochastic_recovery_spec = Some(recovery);
        assert!(sc.is_stochastic());
        for _ in 0..2 {
            sc.disable_stochastic();
            assert!(!sc.is_stochastic());
            assert!(sc.credit_model.stochastic_prepay_spec.is_none());
            assert!(sc.credit_model.stochastic_default_spec.is_none());
            assert!(sc.credit_model.stochastic_recovery_spec.is_none());
            assert!(sc.credit_model.correlation_structure.is_none());
            assert_eq!(sc.credit_model.recovery_spec, deterministic_recovery);
        }
    }
}
