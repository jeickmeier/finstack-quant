//! Regression tests for stochastic structured-credit tranche PV.

use finstack_quant_cashflows::builder::RateSpec;
use finstack_quant_cashflows::builder::{
    DefaultModelSpec, FloatingRateSpec, PrepaymentModelSpec, RecoveryModelSpec,
};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::CurveId;
use finstack_quant_models::credit::pool::StochasticPrepaySpec;
use finstack_quant_models::credit::pool::{CorrelationStructure, StochasticDefaultSpec};
use finstack_quant_valuations::instruments::fixed_income::structured_credit::{
    AssetPool, DealType, PoolAsset, StructuredCredit, Tranche, TrancheStructure,
};
use finstack_quant_valuations::instruments::json_loader::{InstrumentEnvelope, InstrumentJson};
use finstack_quant_valuations::instruments::pricing_overrides::{
    InstrumentPricingOverrides, ScenarioPricingOverrides,
};
use finstack_quant_valuations::metrics::MetricId;
use finstack_quant_valuations::pricer::{parse_boxed_instrument_from_json, price_instrument};
use finstack_quant_valuations::results::structured_credit::{
    StochasticPricingResult, StructuredCreditPricingMode, TrancheSeniority,
};
use finstack_quant_valuations::results::{ValuationDetails, ValuationResult};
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

fn discount_curve(base_date: Date) -> DiscountCurve {
    DiscountCurve::builder("USD-OIS")
        .base_date(base_date)
        .knots(vec![(0.0, 1.0), (5.0, 0.90)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("discount curve")
}

fn fixed_market() -> MarketContext {
    MarketContext::new()
        .insert(discount_curve(as_of()))
        .expect("insert market curve")
}

fn pool(balance: f64) -> AssetPool {
    let mut pool = AssetPool::new("POOL", DealType::Abs, Currency::USD);
    pool.assets.push(PoolAsset::fixed_rate_bond(
        "A1",
        Money::new(balance, Currency::USD).expect("valid money fixture"),
        0.06,
        legal_maturity(),
        DayCount::Thirty360,
    ));
    pool
}

fn two_tranches(floating_senior: bool) -> TrancheStructure {
    let senior_coupon = if floating_senior {
        RateSpec::Floating(FloatingRateSpec {
            index_id: "SOFR-3M".into(),
            forward_curve_id: Some(CurveId::new("SOFR-3M")),
            spread_bp: rust_decimal_macros::dec!(150),
            gearing: rust_decimal_macros::dec!(1),
            gearing_includes_spread: true,
            index_floor_bp: None,
            all_in_floor_bp: None,
            all_in_cap_bp: None,
            index_cap_bp: None,
            overnight_index_constraints: None,
            reset_lag_days: 2,
            fixing_calendar_id: None,
            compounding: finstack_quant_cashflows::builder::FloatingLegCompounding::Simple,
            overnight_basis: None,
            index_day_count: None,
        })
    } else {
        RateSpec::Fixed {
            rate: rust_decimal::Decimal::new(5, 2),
        }
    };

    TrancheStructure::new(vec![
        Tranche::new(
            "SR",
            0.0,
            80.0,
            TrancheSeniority::Senior,
            Money::new(800_000.0, Currency::USD).expect("valid money fixture"),
            senior_coupon,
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

fn structured_credit(floating_senior: bool) -> StructuredCredit {
    let mut sc = StructuredCredit::new_standard(finstack_quant_valuations::instruments::fixed_income::structured_credit::DealType::Abs, finstack_quant_valuations::instruments::fixed_income::structured_credit::StandardDealParams { id: "ABS-STOCH-PV".into(), pool: pool(1_000_000.0), tranches: two_tranches(floating_senior), closing_date: closing_date(), maturity: legal_maturity(), discount_curve_id: "USD-OIS".into(), calendar_id: None })
    .expect("valid structured-credit dates")
    .with_calendar_id("nyse");
    sc.credit_model.prepayment_spec = PrepaymentModelSpec::constant_cpr(0.0).expect("valid model");
    sc.credit_model.default_spec = DefaultModelSpec::constant_cdr(0.0).expect("valid model");
    sc.credit_model.recovery_spec = RecoveryModelSpec::constant(0.40, 0).expect("valid model");
    sc.credit_model.stochastic_prepay_spec = Some(StochasticPrepaySpec::Deterministic(
        sc.credit_model.prepayment_spec.clone(),
    ));
    sc.credit_model.stochastic_default_spec = Some(StochasticDefaultSpec::Deterministic(
        sc.credit_model.default_spec.clone(),
    ));
    sc.instrument_pricing_overrides = InstrumentPricingOverrides::default();
    sc.instrument_pricing_overrides.model_config.mc_paths = Some(2);
    sc
}

fn stochastic_two_estimators(sc: &StructuredCredit, market: &MarketContext) -> ValuationResult {
    let json = serde_json::to_string(&InstrumentEnvelope::new(InstrumentJson::StructuredCredit(
        Box::new(sc.clone()),
    )))
    .expect("instrument envelope JSON");
    let instrument = parse_boxed_instrument_from_json(&json, None, None).expect("parse envelope");
    price_instrument(
        &instrument,
        market,
        "2024-01-01",
        "structured_credit_stochastic",
        &[],
        finstack_quant_valuations::instruments::PricingOptions::default(),
    )
    .expect("stochastic json pricing")
}

fn stochastic_details(result: &ValuationResult) -> StochasticPricingResult {
    let Some(ValuationDetails::StructuredCreditStochastic(details)) = &result.details else {
        panic!("expected structured-credit stochastic details");
    };
    details.clone()
}

#[test]
fn deterministic_specs_stochastic_pv_matches_deterministic_tranche_pv() {
    let sc = structured_credit(false);
    let market = fixed_market();

    let result = stochastic_two_estimators(&sc, &market);
    let details = stochastic_details(&result);

    for tranche in &details.tranche_results {
        let deterministic = sc
            .value_tranche(&tranche.tranche_id, &market, as_of())
            .expect("deterministic tranche pv");
        assert!(
            (tranche.npv.amount() - deterministic.amount()).abs() < 1.0,
            "{} stochastic PV {} should match deterministic PV {}",
            tranche.tranche_id,
            tranche.npv.amount(),
            deterministic.amount()
        );
    }
}

/// A pool mixing a row originated at closing with a two-year seasoned row
/// under PSA prepayment and SDA default curves. The deterministic engine
/// reads each curve at the row's own age; both deterministic-spec stochastic
/// estimators must run the same per-row rates (the pool-level shock only
/// scales them), so their mean tranche PVs match the deterministic ones.
#[test]
fn deterministic_specs_stochastic_pv_matches_deterministic_for_a_dated_psa_sda_pool() {
    let mut sc = structured_credit(false);
    sc.pool.assets[0].origination_date = Some(closing_date());
    let mut seasoned = PoolAsset::fixed_rate_bond(
        "A2",
        Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
        0.06,
        legal_maturity(),
        DayCount::Thirty360,
    );
    seasoned.origination_date = Some(Date::from_calendar_date(2022, Month::January, 1).unwrap());
    sc.pool.assets.push(seasoned);
    sc.tranches.tranches[0].original_balance =
        Money::new(1_600_000.0, Currency::USD).expect("valid money fixture");
    sc.tranches.tranches[0].current_balance = sc.tranches.tranches[0].original_balance;
    sc.tranches.tranches[1].original_balance =
        Money::new(400_000.0, Currency::USD).expect("valid money fixture");
    sc.tranches.tranches[1].current_balance = sc.tranches.tranches[1].original_balance;
    sc.credit_model.prepayment_spec = PrepaymentModelSpec::psa(2.0).expect("valid model");
    sc.credit_model.default_spec = DefaultModelSpec::sda_age(2.0).expect("valid model");
    sc.credit_model.stochastic_prepay_spec = Some(StochasticPrepaySpec::Deterministic(
        sc.credit_model.prepayment_spec.clone(),
    ));
    sc.credit_model.stochastic_default_spec = Some(StochasticDefaultSpec::Deterministic(
        sc.credit_model.default_spec.clone(),
    ));
    let market = fixed_market();

    let details = stochastic_details(&stochastic_two_estimators(&sc, &market));
    for tranche in &details.tranche_results {
        let deterministic = sc
            .value_tranche(&tranche.tranche_id, &market, as_of())
            .expect("deterministic tranche pv");
        assert!(
            (tranche.npv.amount() - deterministic.amount()).abs() < 1.0,
            "{} stochastic PV {} should match deterministic PV {}",
            tranche.tranche_id,
            tranche.npv.amount(),
            deterministic.amount()
        );
    }
}

#[test]
fn stochastic_json_result_contains_full_tranche_details() {
    let sc = structured_credit(false);
    let market = fixed_market();

    let result = stochastic_two_estimators(&sc, &market);
    let details = stochastic_details(&result);

    assert_eq!(details.tranche_results.len(), sc.tranches.tranches.len());
    assert_eq!(result.value, details.npv);
    assert!(
        result
            .get_measures()
            .contains_key(&MetricId::custom("expected_loss"))
    );
    assert!(
        result
            .get_measures()
            .contains_key(&MetricId::custom("tranche_npv::SR"))
    );
    assert!(
        result
            .get_measures()
            .contains_key(&MetricId::custom("tranche_expected_loss::EQ"))
    );
}

#[test]
fn registry_scenario_shock_reaches_stochastic_details_and_measures_once() {
    let market = fixed_market();
    let baseline = structured_credit(false);
    let mut shocked = baseline.clone();
    shocked.scenario_pricing_overrides =
        ScenarioPricingOverrides::default().with_scenario_price_shock_decimal(-0.10);

    let base_result = stochastic_two_estimators(&baseline, &market);
    let base = stochastic_details(&base_result);
    let result = stochastic_two_estimators(&shocked, &market);
    let details = stochastic_details(&result);

    // NYSE payment dates; regression pin for discounting 24
    // monthly USD 5k pool coupons and USD 1M redemption against 0.90
    // at 5 years, ACT/365F. The senior earns 5% ACT/360 on USD 800k.
    // Prices are per 100. Deterministic collateral has zero sampling error.
    assert!((base.npv.amount() - 1_076_018.841_828_336_7).abs() < 1e-8);
    assert!((result.value.amount() - 968_416.957_645_503_1).abs() < 1e-8);
    assert_eq!(result.value, details.npv);
    assert_eq!(base.clean_price, None);
    assert!((base.dirty_price.expect("base dirty price") - 107.601_884_182_833_67).abs() < 1e-10);
    assert_eq!(details.clean_price, None);
    assert!(
        (details.dirty_price.expect("shocked dirty price") - 96.841_695_764_550_31).abs() < 1e-10
    );
    assert_eq!(base.pv_std_error, 0.0);
    assert_eq!(details.pv_std_error, 0.0);
    assert_eq!(
        result.get_measures()[&MetricId::custom("pv_std_error")],
        details.pv_std_error
    );
    for (id, unshocked, shocked) in [
        ("SR", 846_356.056_198_355_7, 761_720.450_578_520_2),
        ("EQ", 229_662.785_629_981_05, 206_696.507_066_982_94),
    ] {
        let before = base
            .tranche_results
            .iter()
            .find(|row| row.tranche_id == id)
            .expect("base tranche");
        let tranche = details
            .tranche_results
            .iter()
            .find(|row| row.tranche_id == id)
            .expect("shocked tranche");
        assert!((before.npv.amount() - unshocked).abs() < 1e-8);
        assert!((tranche.npv.amount() - shocked).abs() < 1e-8);
        let key = MetricId::custom(format!("tranche_npv::{id}"));
        assert_eq!(result.get_measures()[&key], tranche.npv.amount());
    }
}

#[test]
fn registry_scenario_shock_scales_nonzero_pv_std_error_once() {
    let market = fixed_market();
    let mut baseline = structured_credit(false);
    baseline.credit_model.default_spec = DefaultModelSpec::constant_cdr(0.25).expect("valid model");
    baseline.credit_model.stochastic_default_spec = Some(StochasticDefaultSpec::factor_correlated(
        baseline.credit_model.default_spec.clone(),
        1.0,
        0.5,
    ));
    baseline.credit_model.correlation_structure =
        Some(CorrelationStructure::flat(0.64).expect("valid correlation"));
    baseline.instrument_pricing_overrides.model_config.mc_paths = Some(32);

    let mut shocked = baseline.clone();
    shocked.scenario_pricing_overrides =
        ScenarioPricingOverrides::default().with_scenario_price_shock_decimal(-0.10);

    let base_result = stochastic_two_estimators(&baseline, &market);
    let base = stochastic_details(&base_result);
    let result = stochastic_two_estimators(&shocked, &market);
    let details = stochastic_details(&result);

    assert!(
        base.pv_std_error > 1.0,
        "stochastic default volatility must produce non-zero pv_std_error, got {}",
        base.pv_std_error
    );
    assert!(
        (details.pv_std_error - 0.90 * base.pv_std_error).abs() <= 1e-9 * base.pv_std_error,
        "scenario shock must scale pv_std_error by 0.90 once: base={}, shocked={}",
        base.pv_std_error,
        details.pv_std_error
    );
    assert_eq!(
        result.get_measures()[&MetricId::custom("pv_std_error")],
        details.pv_std_error
    );
    assert!(
        (details.npv.amount() - 0.90 * base.npv.amount()).abs() <= 1e-8,
        "deal NPV must scale by 0.90 once: base={}, shocked={}",
        base.npv.amount(),
        details.npv.amount()
    );
    for id in ["SR", "EQ"] {
        let before = base
            .tranche_results
            .iter()
            .find(|row| row.tranche_id == id)
            .expect("base tranche");
        let after = details
            .tranche_results
            .iter()
            .find(|row| row.tranche_id == id)
            .expect("shocked tranche");
        assert!(
            (after.npv.amount() - 0.90 * before.npv.amount()).abs() <= 1e-8,
            "tranche {id} NPV must scale by 0.90 once: base={}, shocked={}",
            before.npv.amount(),
            after.npv.amount()
        );
        let key = MetricId::custom(format!("tranche_npv::{id}"));
        assert_eq!(result.get_measures()[&key], after.npv.amount());
    }
}

#[test]
fn invalid_attachment_detachment_errors_locally() {
    let mut sc = structured_credit(false);
    sc.tranches.tranches[1].attach_pct = Some(75.0);
    let market = fixed_market();

    let err = sc
        .price_stochastic_with_mode(
            &market,
            as_of(),
            StructuredCreditPricingMode::MonteCarlo {
                num_paths: 2,
                antithetic: false,
            },
            None,
        )
        .expect_err("overlapping tranches should fail");

    assert!(
        err.to_string().contains("tranche"),
        "error should identify tranche validation, got {err}"
    );
}

#[test]
fn floating_coupon_market_data_error_propagates() {
    let sc = structured_credit(true);
    let market_without_forward = fixed_market();

    let err = sc
        .price_stochastic_with_mode(
            &market_without_forward,
            as_of(),
            StructuredCreditPricingMode::MonteCarlo {
                num_paths: 2,
                antithetic: false,
            },
            None,
        )
        .expect_err("missing forward curve should fail");

    assert!(
        err.to_string().contains("SOFR-3M"),
        "missing curve should be propagated, got {err}"
    );
}

#[test]
fn junior_expected_loss_comes_from_writedowns() {
    let mut sc = structured_credit(false);
    sc.credit_model.default_spec = DefaultModelSpec::constant_cdr(0.95).expect("valid model");
    sc.credit_model.stochastic_default_spec = Some(StochasticDefaultSpec::Deterministic(
        sc.credit_model.default_spec.clone(),
    ));
    let market = fixed_market();

    let result = sc
        .price_stochastic_with_mode(
            &market,
            as_of(),
            StructuredCreditPricingMode::MonteCarlo {
                num_paths: 2,
                antithetic: false,
            },
            None,
        )
        .expect("stochastic pricing");

    let senior = result
        .tranche_results
        .iter()
        .find(|tranche| tranche.tranche_id == "SR")
        .expect("senior tranche");
    let equity = result
        .tranche_results
        .iter()
        .find(|tranche| tranche.tranche_id == "EQ")
        .expect("equity tranche");

    assert!(equity.expected_loss.amount() > 0.0);
    assert!(equity.npv.amount() < senior.npv.amount());
}

#[test]
fn stochastic_default_volatility_changes_loss_dispersion() {
    let market = fixed_market();
    let pricing_mode = StructuredCreditPricingMode::MonteCarlo {
        num_paths: 128,
        antithetic: false,
    };

    let mut low_vol = structured_credit(false);
    low_vol.credit_model.default_spec = DefaultModelSpec::constant_cdr(0.25).expect("valid model");
    low_vol.credit_model.stochastic_default_spec = Some(StochasticDefaultSpec::factor_correlated(
        low_vol.credit_model.default_spec.clone(),
        0.0,
        0.5,
    ));
    low_vol.credit_model.correlation_structure =
        Some(CorrelationStructure::flat(0.64).expect("valid correlation"));

    let mut high_vol = low_vol.clone();
    high_vol.credit_model.stochastic_default_spec = Some(StochasticDefaultSpec::factor_correlated(
        high_vol.credit_model.default_spec.clone(),
        1.0,
        0.5,
    ));

    let low = low_vol
        .price_stochastic_with_mode(&market, as_of(), pricing_mode.clone(), None)
        .expect("low-vol stochastic pricing");
    let high = high_vol
        .price_stochastic_with_mode(&market, as_of(), pricing_mode, None)
        .expect("high-vol stochastic pricing");

    assert!(
        high.unexpected_loss.amount() > low.unexpected_loss.amount() + 1.0,
        "default volatility should affect loss dispersion: low={}, high={}",
        low.unexpected_loss.amount(),
        high.unexpected_loss.amount()
    );
}

#[test]
fn non_pik_deferred_interest_cannot_consume_principal() {
    let market = MarketContext::new()
        .insert(
            DiscountCurve::builder("USD-OIS")
                .base_date(as_of())
                .knots([(0.0, 1.0), (5.0, 1.0)])
                .day_count(finstack_quant_core::dates::DayCount::Act365F)
                .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
                .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                .build()
                .unwrap(),
        )
        .expect("insert market curve");
    let mut sc = structured_credit(false);
    sc.credit_model.prepayment_spec = PrepaymentModelSpec::constant_cpr(0.0).expect("valid model");
    sc.credit_model.default_spec = DefaultModelSpec::constant_cdr(0.0).expect("valid model");
    sc.credit_model.stochastic_prepay_spec = Some(StochasticPrepaySpec::Deterministic(
        sc.credit_model.prepayment_spec.clone(),
    ));
    sc.credit_model.stochastic_default_spec = Some(StochasticDefaultSpec::Deterministic(
        sc.credit_model.default_spec.clone(),
    ));

    sc.tranches.tranches[0].coupon = RateSpec::Fixed {
        rate: rust_decimal::Decimal::new(20, 2),
    };
    sc.tranches.tranches[0].pik_enabled = false;
    sc.pool.assets[0].rate = 0.01;

    let result = sc
        .price_stochastic_with_mode(
            &market,
            as_of(),
            StructuredCreditPricingMode::MonteCarlo {
                num_paths: 2,
                antithetic: false,
            },
            None,
        )
        .expect("stochastic pricing");

    let senior = result
        .tranche_results
        .iter()
        .find(|tranche| tranche.tranche_id == "SR")
        .expect("senior tranche");

    // With no losses or prepayments, senior receives 800,000 principal and
    // exactly the pool's 1% interest for two 30/360 years. The 20% unpaid
    // coupon claim cannot consume the equity holder's 200,000 principal.
    let expected = 820_000.0;
    assert!(
        (senior.npv.amount() - expected).abs() < 1e-6,
        "senior cash {}, required {expected}",
        senior.npv.amount()
    );
}

/// Market-correlated recoveries move with the same factor as defaults, so
/// the equity value under a dispersed recovery differs from the constant
/// recovery at the same mean.
#[test]
fn market_correlated_recovery_moves_equity_pv() {
    let mut constant = structured_credit(false);
    constant.credit_model.default_spec = DefaultModelSpec::constant_cdr(0.20).expect("valid model");
    constant.credit_model.recovery_spec =
        RecoveryModelSpec::constant(0.40, 0).expect("valid model");
    constant
        .instrument_pricing_overrides
        .model_config
        .structured_credit_pool_granularity =
        Some(finstack_quant_models::credit::pool::PoolGranularity::PerName);
    constant.credit_model.stochastic_prepay_spec = Some(StochasticPrepaySpec::factor_correlated(
        constant.credit_model.prepayment_spec.clone(),
        0.045,
    ));
    constant.credit_model.stochastic_default_spec =
        Some(StochasticDefaultSpec::gaussian_copula(0.20, 0.10));
    constant.credit_model.correlation_structure =
        Some(CorrelationStructure::flat(0.08).expect("valid correlation"));
    let mut dispersed = constant.clone();
    dispersed.credit_model.stochastic_recovery_spec = Some(
        finstack_quant_models::correlation::RecoverySpec::logistic_normal(0.4, 1.25, 0.80)
            .expect("recovery spec"),
    );
    let market = fixed_market();
    let mode = StructuredCreditPricingMode::MonteCarlo {
        num_paths: 32,
        antithetic: true,
    };
    let price = |deal: &StructuredCredit| {
        deal.price_stochastic_with_mode(&market, as_of(), mode.clone(), None)
            .expect("stochastic pricing")
            .tranche_results
            .into_iter()
            .find(|t| t.tranche_id == "EQ")
            .expect("equity")
    };
    let constant_equity = price(&constant);
    let dispersed_equity = price(&dispersed);
    assert!(
        (constant_equity.npv.amount() - dispersed_equity.npv.amount()).abs() > 1.0,
        "dispersed recovery must change the equity PV: {} vs {}",
        constant_equity.npv.amount(),
        dispersed_equity.npv.amount()
    );
}

/// The average life averages over the paths that returned principal: a
/// class wiped out on every path reports no WAL and no such path, and a
/// class repaid on every path reports every path.
#[test]
fn average_life_counts_only_paths_that_return_principal() {
    let mut sc = structured_credit(false);
    sc.credit_model.default_spec = DefaultModelSpec::constant_cdr(0.95).expect("valid model");
    sc.credit_model.recovery_spec = RecoveryModelSpec::constant(0.0, 0).expect("valid model");
    sc.credit_model.stochastic_default_spec = Some(StochasticDefaultSpec::Deterministic(
        sc.credit_model.default_spec.clone(),
    ));
    let result = sc
        .price_stochastic_with_mode(
            &fixed_market(),
            as_of(),
            StructuredCreditPricingMode::MonteCarlo {
                num_paths: 4,
                antithetic: false,
            },
            None,
        )
        .expect("stochastic pricing");
    let by_id = |id: &str| {
        result
            .tranche_results
            .iter()
            .find(|t| t.tranche_id == id)
            .expect("tranche")
    };
    let senior = by_id("SR");
    let equity = by_id("EQ");
    assert_eq!(senior.paths_with_principal, 4);
    assert_eq!(senior.principal_path_fraction, 1.0);
    assert!(senior.wal.expect("positive repayments") > 0.0);
    assert_eq!(
        equity.paths_with_principal, 0,
        "the equity is wiped out on every path"
    );
    assert_eq!(equity.wal, None);
    assert_eq!(equity.principal_path_fraction, 0.0);
}
