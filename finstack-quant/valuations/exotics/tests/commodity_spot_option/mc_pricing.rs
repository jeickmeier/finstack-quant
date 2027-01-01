//! Monte Carlo pricing tests for commodity options with Schwartz-Smith dynamics.
//!
//! These tests verify that the Schwartz-Smith MC pricer produces reasonable
//! prices and satisfies fundamental pricing relationships.

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::DayCount;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::types::Attributes;
use finstack_quant_core::types::{CurveId, InstrumentId};
use finstack_quant_models::monte_carlo::process::schwartz_smith::SchwartzSmithParams;
use finstack_quant_models::types::{ExerciseStyle, OptionType};
use finstack_quant_valuations_core::instruments::SettlementType;
use finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides;
use finstack_quant_valuations_exotics::commodity::CommodityUnderlyingParams;
use finstack_quant_valuations_exotics::commodity::commodity_spot_option::{
    CommodityMcParams, CommoditySpotOption,
};
use finstack_quant_valuations_test_support::commodity_curves::flat_price_curve;
use finstack_quant_valuations_test_support::date::date;
use finstack_quant_valuations_test_support::discount_forward_curves::flat_discount_with_tenor;
use finstack_quant_valuations_test_support::volatility::flat_vol_surface;

/// Price through the configured registry, retaining the normal lifecycle and diagnostics.
fn price_with_mc_registry(
    option: &CommoditySpotOption,
    params: &CommodityMcParams,
    market: &MarketContext,
    as_of: finstack_quant_core::dates::Date,
) -> Result<
    finstack_quant_valuations_core::results::ValuationResult,
    finstack_quant_valuations_core::pricer::PricingError,
> {
    use finstack_quant_valuations_core::{
        instruments::PricingOptions,
        pricer::{ModelKey, PricerRegistry},
    };
    use finstack_quant_valuations_exotics::commodity::commodity_spot_option::CommoditySpotOptionMcPricer;
    let mut registry = PricerRegistry::new();
    registry.register(CommoditySpotOptionMcPricer::new(params.clone()))?;
    registry.price_with_metrics(
        option,
        ModelKey::MonteCarloSchwartzSmith,
        market,
        as_of,
        &[],
        PricingOptions::default(),
    )
}

/// Helper to build a standard commodity option for MC tests.
fn build_commodity_spot_option(strike: f64, option_type: OptionType) -> CommoditySpotOption {
    let expiry = date(2026, 1, 1);
    CommoditySpotOption::builder()
        .id(InstrumentId::new("CL-MC-TEST"))
        .underlying(CommodityUnderlyingParams::new(
            "Energy",
            "CL",
            "BBL",
            Currency::USD,
        ))
        .strike(strike)
        .option_type(option_type)
        .exercise_style(ExerciseStyle::European)
        .expiry(expiry)
        .spot_id("CL-SPOT".into())
        .quantity(1.0)
        .multiplier(1.0)
        .settlement(SettlementType::Cash)
        .forward_curve_id(CurveId::new("CL-FWD"))
        .discount_curve_id(CurveId::new("USD-OIS"))
        .vol_surface_id(CurveId::new("CL-VOL"))
        .day_count(DayCount::Act365F)
        .instrument_pricing_overrides(InstrumentPricingOverrides::default())
        .attributes(Attributes::new())
        .position(finstack_quant_valuations_core::instruments::Position::Long)
        .build()
        .expect("should build commodity option")
}

/// Helper to build a standard market context.
fn build_market(as_of: finstack_quant_core::dates::Date) -> MarketContext {
    let discount_curve = flat_discount_with_tenor("USD-OIS", as_of, 0.03, 2.0);
    let price_curve = flat_price_curve("CL-FWD", as_of, 100.0, DayCount::Act365F);
    let vol_surface = flat_vol_surface(
        "CL-VOL",
        &[0.5, 1.0, 2.0],
        &[80.0, 100.0, 120.0],
        0.20,
        None,
    );

    MarketContext::new()
        .insert_price(
            "CL-SPOT",
            finstack_quant_core::market_data::scalars::MarketScalar::unitless(100.0)
                .expect("valid scalar"),
        )
        .insert(discount_curve)
        .expect("insert market curve")
        .insert(price_curve)
        .expect("insert market curve")
        .insert_surface(vol_surface)
}

/// When Schwartz-Smith parameters approach the GBM limit (kappa -> small,
/// sigma_y -> dominant, sigma_x -> small), MC price should converge to Black-76.
///
/// In the GBM limit: sigma_x -> 0 means no short-term deviation, and with
/// kappa small the long-term component dominates. The total vol approaches
/// sigma_y, and the process becomes approximately lognormal.
#[test]
fn test_schwartz_smith_gbm_limit_converges_to_black76() {
    let as_of = date(2025, 1, 1);
    let market = build_market(as_of);

    let call = build_commodity_spot_option(100.0, OptionType::Call);

    // Black-76 analytical price
    let analytical_pv = {
        use finstack_quant_valuations_core::instruments::Instrument;
        call.value(&market, as_of).expect("analytical price")
    };

    // Schwartz-Smith in GBM limit: tiny sigma_x, small kappa, dominant sigma_y.
    // With sigma_x ~ 0 and mu_y chosen for risk-neutral drift:
    //   S(t) = exp(Y(t)) where dY = mu_y dt + sigma_y dW
    //
    // For E[S_T] = F_0 (forward is a martingale under the forward measure),
    // we need the Ito correction: mu_y = -0.5 * sigma_y^2.
    // This ensures E[exp(Y_T)] = exp(Y_0) = S_0 = F_0.
    let mc_params = CommodityMcParams {
        params: SchwartzSmithParams::new(0.01, 0.001, -0.02, 0.20, 0.0, 0.0).unwrap(),
        initial_short_deviation: 0.0,
        num_paths: 100_000,
        seed: 42,
    };

    let mc_pv = price_with_mc_registry(&call, &mc_params, &market, as_of)
        .expect("MC price")
        .value;

    // QuantLib 1.43 BlackCalculator. USD premium for one unit at
    // F=K=100, 20% volatility and 3% continuous discounting for one year.
    assert!((analytical_pv.amount() - 7.73014935927791).abs() < 1e-10);
    // USD 0.24 is under 5% and allows five MC standard errors.
    assert!((mc_pv.amount() - 7.73014935927791).abs() < 0.24);
}

/// Point estimates remain consistent when the path budget changes.
#[test]
fn test_mc_estimates_consistent_across_path_counts() {
    let as_of = date(2025, 1, 1);
    let market = build_market(as_of);
    let call = build_commodity_spot_option(100.0, OptionType::Call);

    let ss_model = SchwartzSmithParams::new(2.0, 0.30, 0.0, 0.15, -0.5, 0.0).unwrap();

    // Price with 10k paths
    let mc_10k = CommodityMcParams {
        params: ss_model.clone(),
        initial_short_deviation: 0.0,
        num_paths: 10_000,
        seed: 42,
    };
    let pv_10k = price_with_mc_registry(&call, &mc_10k, &market, as_of)
        .expect("10k paths")
        .value;

    // Price with 100k paths
    let mc_100k = CommodityMcParams {
        params: ss_model,
        initial_short_deviation: 0.0,
        num_paths: 100_000,
        seed: 42,
    };
    let pv_100k = price_with_mc_registry(&call, &mc_100k, &market, as_of)
        .expect("100k paths")
        .value;

    // Exact joint-Gaussian Schwartz-Smith terminal log variance with
    // unit-year market forward 100. The 10k and 100k sampling budgets
    // correspond to five standard errors on a discounted USD call.
    assert!((pv_10k.amount() - 6.131239635351257).abs() < 0.51);
    assert!((pv_100k.amount() - 6.131239635351257).abs() < 0.16);
}

/// Put-call parity should hold approximately for MC prices:
///   C - P ≈ DF × (F - K)
///
/// Since both call and put use the same MC dynamics, their difference
/// should approximate the discounted forward-strike spread.
#[test]
fn test_put_call_parity_mc() {
    let as_of = date(2025, 1, 1);
    let market = build_market(as_of);

    let call = build_commodity_spot_option(100.0, OptionType::Call);
    let put = build_commodity_spot_option(100.0, OptionType::Put);

    // Near-GBM limit with Ito correction for martingale property
    let ss_model = SchwartzSmithParams::new(0.01, 0.001, -0.02, 0.20, 0.0, 0.0).unwrap();

    let mc_params = CommodityMcParams {
        params: ss_model,
        initial_short_deviation: 0.0,
        num_paths: 100_000,
        seed: 42,
    };

    let call_pv = price_with_mc_registry(&call, &mc_params, &market, as_of)
        .expect("MC call price")
        .value;
    let put_pv = price_with_mc_registry(&put, &mc_params, &market, as_of)
        .expect("MC put price")
        .value;

    // QuantLib Black-76 reference for each side, one-year flat forward
    // equal to strike. USD 0.24 covers five sampling errors and the
    // residual 0.001 short-factor volatility.
    assert!((call_pv.amount() - 7.73014935927791).abs() < 0.24);
    assert!((put_pv.amount() - 7.73014935927791).abs() < 0.24);
    assert!((call_pv.amount() - put_pv.amount()).abs() < 0.38);
}

/// Verify that MC Schwartz-Smith produces positive call and put values
/// with typical commodity parameters.
#[test]
fn test_schwartz_smith_positive_option_values() {
    let as_of = date(2025, 1, 1);
    let market = build_market(as_of);

    let mc_params = CommodityMcParams {
        params: SchwartzSmithParams::new(2.0, 0.30, 0.0, 0.15, -0.5, 0.0).unwrap(),
        initial_short_deviation: 0.0,
        num_paths: 50_000,
        seed: 42,
    };

    // ATM call
    let call = build_commodity_spot_option(100.0, OptionType::Call);
    let call_pv = price_with_mc_registry(&call, &mc_params, &market, as_of)
        .expect("MC call")
        .value;
    assert!(
        call_pv.amount() > 0.0,
        "ATM call should have positive value: {}",
        call_pv.amount()
    );

    // ATM put
    let put = build_commodity_spot_option(100.0, OptionType::Put);
    let put_pv = price_with_mc_registry(&put, &mc_params, &market, as_of)
        .expect("MC put")
        .value;
    assert!(
        put_pv.amount() > 0.0,
        "ATM put should have positive value: {}",
        put_pv.amount()
    );

    // Deep OTM call (strike = 150) should still be non-negative
    let otm_call = build_commodity_spot_option(150.0, OptionType::Call);
    let otm_call_pv = price_with_mc_registry(&otm_call, &mc_params, &market, as_of)
        .expect("MC OTM call")
        .value;
    assert!(
        otm_call_pv.amount() >= 0.0,
        "OTM call should be non-negative: {}",
        otm_call_pv.amount()
    );
}

#[test]
fn mc_result_reports_scaled_uncertainty_and_replay_metadata() {
    use finstack_quant_valuations_core::results::{MonteCarloValuationDetails, ValuationDetails};
    let as_of = date(2025, 1, 1);
    let market = build_market(as_of);
    let mut call = build_commodity_spot_option(100.0, OptionType::Call);
    let params = CommodityMcParams {
        params: SchwartzSmithParams::new(2.0, 0.3, 0.0, 0.15, -0.5, 0.0).unwrap(),
        initial_short_deviation: 0.0,
        num_paths: 2000,
        seed: 123,
    };
    let unit = price_with_mc_registry(&call, &params, &market, as_of).unwrap();
    let details = |result: &finstack_quant_valuations_core::results::ValuationResult| -> MonteCarloValuationDetails {
        match &result.details {
            Some(ValuationDetails::MonteCarlo(details)) => details.clone(),
            _ => panic!("missing MC diagnostics"),
        }
    };
    let base = details(&unit);
    // Exact single-step terminal Gaussian transition on [0.0, 1.0].
    // Analytic closed-form call at F=K=100, r=3%, T=1 is 6.131239635351257.
    let se = base.standard_error.expect("sampling error");
    assert!(se > 0.0 && se.is_finite());
    assert!((unit.value.amount() - 6.131239635351257).abs() < 4.0 * se);
    assert_eq!(
        (base.estimator_paths, base.simulated_paths, base.seed),
        (2000, 2000, 123)
    );
    assert_eq!(base.time_grid, vec![0.0, 1.0]);
    assert_eq!(
        base.sampling,
        finstack_quant_models::monte_carlo::results::Sampling::Independent
    );
    let replay = price_with_mc_registry(&call, &params, &market, as_of).unwrap();
    assert_eq!(unit.value, replay.value);
    assert_eq!(se, details(&replay).standard_error.expect("sampling error"));
    call.quantity = 10.0;
    call.multiplier = 100.0;
    let scaled = price_with_mc_registry(&call, &params, &market, as_of).unwrap();
    assert!((scaled.value.amount() - unit.value.amount() * 1000.0).abs() < 1e-8);
    assert!((details(&scaled).standard_error.expect("sampling error") - se * 1000.0).abs() < 1e-9);
    call.instrument_pricing_overrides.model_config.mc_paths = Some(8000);
    let larger = price_with_mc_registry(&call, &params, &market, as_of).unwrap();
    assert_eq!(details(&larger).estimator_paths, 8000);
    let larger_se = details(&larger).standard_error.expect("sampling error");
    assert!((larger.value.amount() - 6_131.239635351257).abs() < 4.0 * larger_se);
    let wire = serde_json::to_value(&larger).unwrap();
    assert_eq!(wire["details"]["type"], "monte_carlo");
    assert_eq!(wire["details"]["data"]["estimator_paths"], 8000);

    call.scenario_pricing_overrides.scenario_price_shock_decimal = Some(0.1);
    let shocked = price_with_mc_registry(&call, &params, &market, as_of).unwrap();
    assert!((shocked.value.amount() - larger.value.amount() * 1.1).abs() < 1e-8);
    assert!(shocked.provenance.is_some());
    assert_eq!(details(&shocked).estimator_paths, 8000);

    call.scenario_pricing_overrides.scenario_price_shock_decimal = None;
    call.exercise = Some(finstack_quant_valuations_exotics::commodity::commodity_spot_option::CommoditySpotOptionExercise {
        date: call.expiry,
        spot: 110.0,
        settlement_date: call.expiry,
        exercised: true,
    });
    let settled =
        price_with_mc_registry(&call, &params, &MarketContext::new(), date(2026, 1, 2)).unwrap();
    assert_eq!(settled.value.amount(), 0.0);
    assert!(settled.details.is_none());
}

#[test]
fn schwartz_smith_exact_terminal_transition_matches_doc_benchmark_with_authored_x0() {
    use finstack_quant_core::market_data::scalars::MarketScalar;
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_valuations_core::instruments::Position;

    // COMMODITY-SPOT-OPTION independent calculation:
    // S0=88, X0=0.17, kappa=0.6, lambda_x=0.025, sigma_x=0.38, sigma_y=0.16,
    // rho=-0.40, T=0.8 (292/365), F=92, K=90, payment DF=0.967, scale=500.
    // Closed form / direct Gaussian integration:
    //   Call = USD 4,923.18823307, Put = USD 3,956.18823307.
    let as_of = date(2025, 1, 1);
    let expiry = as_of + time::Duration::days(292);
    let payment_date = expiry + time::Duration::days(5);
    let t_pay = 297.0 / 365.0;
    let disc = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .day_count(DayCount::Act365F)
        .knots([(0.0, 1.0), (t_pay, 0.967), (2.0, 0.90)])
        .interp(finstack_quant_core::math::interp::InterpStyle::Linear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("disc");
    let market = MarketContext::new()
        .insert_price("CL-SPOT", MarketScalar::unitless(88.0).expect("spot"))
        .insert(disc)
        .expect("insert disc");

    let mc_params = CommodityMcParams {
        params: SchwartzSmithParams::new(0.6, 0.38, 0.0, 0.16, -0.40, 0.025).expect("ss"),
        initial_short_deviation: 0.17,
        num_paths: 100_000,
        seed: 2026,
    };

    let mut call = build_commodity_spot_option(90.0, OptionType::Call);
    call.expiry = expiry;
    call.payment_date = Some(payment_date);
    call.quoted_forward = Some(92.0);
    call.quantity = 500.0;
    call.multiplier = 1.0;

    let call_res = price_with_mc_registry(&call, &mc_params, &market, as_of).expect("call");
    let call_se = call_res.get_measures()["mc_stderr"];
    assert!(
        (call_res.value.amount() - 4_923.188_233_07).abs() < 4.0 * call_se,
        "call={} vs 4923.18823307 (SE={call_se})",
        call_res.value.amount()
    );

    let mut put = call.clone();
    put.option_type = OptionType::Put;
    let put_res = price_with_mc_registry(&put, &mc_params, &market, as_of).expect("put");
    let put_se = put_res.get_measures()["mc_stderr"];
    assert!(
        (put_res.value.amount() - 3_956.188_233_07).abs() < 4.0 * put_se,
        "put={} vs 3956.18823307 (SE={put_se})",
        put_res.value.amount()
    );

    // Short position flips sign cleanly.
    let mut short_call = call;
    short_call.position = Position::Short;
    let short_res = price_with_mc_registry(&short_call, &mc_params, &market, as_of).expect("short");
    assert!((short_res.value.amount() + call_res.value.amount()).abs() < 1e-8);
}

#[test]
fn commodity_mc_params_require_explicit_factor_split_and_seed_and_reject_retired_keys() {
    // schema-rejection-test: `n_paths` / `n_steps` / `num_steps` / omitted `seed` or `initial_short_deviation`
    let params = r#"{"kappa": 2.0, "sigma_x": 0.3, "sigma_y": 0.15, "rho_xy": -0.5, "mu_y": 0.0, "lambda_x": 0.0}"#;
    for retired in [
        format!(
            r#"{{"params": {params}, "initial_short_deviation": 0.0, "n_paths": 100, "seed": "7"}}"#
        ),
        format!(
            r#"{{"params": {params}, "initial_short_deviation": 0.0, "num_paths": 100, "num_steps": 10, "seed": "7"}}"#
        ),
        format!(r#"{{"params": {params}, "num_paths": 100, "seed": "7"}}"#),
        format!(r#"{{"params": {params}, "initial_short_deviation": 0.0, "num_paths": 100}}"#),
    ] {
        assert!(
            serde_json::from_str::<CommodityMcParams>(&retired).is_err(),
            "invalid CommodityMcParams must be rejected: {retired}"
        );
    }
    let parsed: CommodityMcParams = serde_json::from_str(&format!(
        r#"{{"params": {params}, "initial_short_deviation": 0.17, "num_paths": 100, "seed": "7"}}"#
    ))
    .expect("canonical CommodityMcParams parse");
    assert_eq!((parsed.num_paths, parsed.seed), (100, 7));
    assert_eq!(parsed.initial_short_deviation, 0.17);
}
