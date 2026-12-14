//! Monte Carlo pricing tests for commodity options with Schwartz-Smith dynamics.
//!
//! These tests verify that the Schwartz-Smith MC pricer produces reasonable
//! prices and satisfies fundamental pricing relationships.

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::DayCount;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::traits::Discounting;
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
        .build()
        .expect("should build commodity option")
}

/// Helper to build a standard market context.
fn build_market(as_of: finstack_quant_core::dates::Date) -> MarketContext {
    let discount_curve = flat_discount_with_tenor("USD-OIS", as_of, 0.03, 2.0);
    let price_curve = flat_price_curve("CL-FWD", as_of, 100.0, 2.0);
    let vol_surface = flat_vol_surface("CL-VOL", &[0.5, 1.0, 2.0], &[80.0, 100.0, 120.0], 0.20);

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
    let sigma_y = 0.20;
    let mc_params = CommodityMcParams {
        params: SchwartzSmithParams {
            kappa: 0.01,                    // Very small mean reversion
            sigma_x: 0.001,                 // Negligible short-term vol
            sigma_y,                        // Dominant long-term vol (matching Black-76 vol)
            rho_xy: 0.0,                    // No correlation
            mu_y: -0.5 * sigma_y * sigma_y, // Ito correction for martingale
            lambda_x: 0.0,                  // No risk premium
        },
        num_paths: 100_000,
        num_steps: 100,
        seed: Some(42),
    };

    let mc_pv = price_with_mc_registry(&call, &mc_params, &market, as_of)
        .expect("MC price")
        .value;

    let analytical_val = analytical_pv.amount();
    let mc_val = mc_pv.amount();

    // With 100k paths, MC should be within ~5% of analytical
    let relative_error = (mc_val - analytical_val).abs() / analytical_val.max(1e-10);
    assert!(
        relative_error < 0.05,
        "MC price ({:.4}) should be within 5% of Black-76 ({:.4}), relative error: {:.4}",
        mc_val,
        analytical_val,
        relative_error,
    );
}

/// Point estimates remain consistent when the path budget changes.
#[test]
fn test_mc_estimates_consistent_across_path_counts() {
    let as_of = date(2025, 1, 1);
    let market = build_market(as_of);
    let call = build_commodity_spot_option(100.0, OptionType::Call);

    let ss_model = SchwartzSmithParams {
        kappa: 2.0,
        sigma_x: 0.30,
        sigma_y: 0.15,
        rho_xy: -0.5,
        mu_y: 0.0,
        lambda_x: 0.0,
    };

    // Price with 10k paths
    let mc_10k = CommodityMcParams {
        params: ss_model.clone(),
        num_paths: 10_000,
        num_steps: 50,
        seed: Some(42),
    };
    let pv_10k = price_with_mc_registry(&call, &mc_10k, &market, as_of)
        .expect("10k paths")
        .value;

    // Price with 100k paths
    let mc_100k = CommodityMcParams {
        params: ss_model,
        num_paths: 100_000,
        num_steps: 50,
        seed: Some(42),
    };
    let pv_100k = price_with_mc_registry(&call, &mc_100k, &market, as_of)
        .expect("100k paths")
        .value;

    // Both should produce positive values for an ATM call
    assert!(
        pv_10k.amount() > 0.0,
        "10k-path MC price should be positive: {}",
        pv_10k.amount()
    );
    assert!(
        pv_100k.amount() > 0.0,
        "100k-path MC price should be positive: {}",
        pv_100k.amount()
    );

    // The prices should be in a reasonable range (not wildly different)
    // Both should be roughly the same value; we just check they're close
    let ratio = pv_10k.amount() / pv_100k.amount();
    assert!(
        (0.80..=1.20).contains(&ratio),
        "10k and 100k path prices should be within 20%: 10k={:.4}, 100k={:.4}, ratio={:.4}",
        pv_10k.amount(),
        pv_100k.amount(),
        ratio,
    );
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
    let sigma_y = 0.20;
    let ss_model = SchwartzSmithParams {
        kappa: 0.01,
        sigma_x: 0.001,
        sigma_y,
        rho_xy: 0.0,
        mu_y: -0.5 * sigma_y * sigma_y,
        lambda_x: 0.0,
    };

    let mc_params = CommodityMcParams {
        params: ss_model,
        num_paths: 100_000,
        num_steps: 100,
        seed: Some(42),
    };

    let call_pv = price_with_mc_registry(&call, &mc_params, &market, as_of)
        .expect("MC call price")
        .value;
    let put_pv = price_with_mc_registry(&put, &mc_params, &market, as_of)
        .expect("MC put price")
        .value;

    // Get forward and discount factor
    let forward = call.forward_price(&market, as_of).expect("forward");
    let disc = market.get_discount("USD-OIS").expect("discount curve");
    let expiry = date(2026, 1, 1);
    let df = disc.df_between_dates(as_of, expiry).expect("df");

    // Put-call parity: C - P = DF * (F - K)
    let lhs = call_pv.amount() - put_pv.amount();
    let rhs = df * (forward - 100.0);

    let error = (lhs - rhs).abs();
    // MC put-call parity: allow ~5% of option price as tolerance
    let tolerance = 0.05 * call_pv.amount().max(1.0);
    assert!(
        error < tolerance,
        "Put-call parity violated: C-P={:.4}, DF*(F-K)={:.4}, error={:.4}, tolerance={:.4}",
        lhs,
        rhs,
        error,
        tolerance,
    );
}

/// Verify that MC Schwartz-Smith produces positive call and put values
/// with typical commodity parameters.
#[test]
fn test_schwartz_smith_positive_option_values() {
    let as_of = date(2025, 1, 1);
    let market = build_market(as_of);

    let mc_params = CommodityMcParams {
        params: SchwartzSmithParams {
            kappa: 2.0,
            sigma_x: 0.30,
            sigma_y: 0.15,
            rho_xy: -0.5,
            mu_y: 0.0,
            lambda_x: 0.0,
        },
        num_paths: 50_000,
        num_steps: 50,
        seed: Some(42),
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
        params: SchwartzSmithParams {
            kappa: 2.0,
            sigma_x: 0.3,
            sigma_y: 0.15,
            rho_xy: -0.5,
            mu_y: 0.0,
            lambda_x: 0.0,
        },
        num_paths: 2000,
        num_steps: 12,
        seed: Some(123),
    };
    let unit = price_with_mc_registry(&call, &params, &market, as_of).unwrap();
    let details = |result: &finstack_quant_valuations_core::results::ValuationResult| -> MonteCarloValuationDetails {
        match &result.details {
            Some(ValuationDetails::MonteCarlo(details)) => details.clone(),
            _ => panic!("missing MC diagnostics"),
        }
    };
    let base = details(&unit);
    assert!(base.standard_error.expect("sampling error") > 0.0);
    assert_eq!(
        (base.estimator_paths, base.simulated_paths, base.seed),
        (2000, 2000, 123)
    );
    assert_eq!(base.time_grid.len(), 13);
    assert_eq!(base.time_grid[0], 0.0);
    assert_eq!(*base.time_grid.last().unwrap(), 1.0);
    assert_eq!(
        base.sampling,
        finstack_quant_models::monte_carlo::results::Sampling::Independent
    );
    let replay = price_with_mc_registry(&call, &params, &market, as_of).unwrap();
    assert_eq!(unit.value, replay.value);
    assert_eq!(
        base.standard_error.expect("sampling error"),
        details(&replay).standard_error.expect("sampling error")
    );
    call.quantity = 10.0;
    call.multiplier = 100.0;
    let scaled = price_with_mc_registry(&call, &params, &market, as_of).unwrap();
    assert!((scaled.value.amount() - 1000.0 * unit.value.amount()).abs() < 1e-8);
    assert_eq!(
        details(&scaled).standard_error.expect("sampling error"),
        1000.0 * base.standard_error.expect("sampling error")
    );
    call.instrument_pricing_overrides.model_config.mc_paths = Some(8000);
    let larger = price_with_mc_registry(&call, &params, &market, as_of).unwrap();
    assert_eq!(details(&larger).estimator_paths, 8000);
    let ratio = details(&larger).standard_error.expect("sampling error")
        / details(&scaled).standard_error.expect("sampling error");
    assert!(
        (0.4..0.6).contains(&ratio),
        "SE scales with inverse sqrt(paths): {ratio}"
    );
    let wire = serde_json::to_value(&larger).unwrap();
    assert_eq!(wire["details"]["type"], "monte_carlo");
    assert_eq!(wire["details"]["data"]["estimator_paths"], 8000);

    call.scenario_pricing_overrides.scenario_price_shock_decimal = Some(0.1);
    let shocked = price_with_mc_registry(&call, &params, &market, as_of).unwrap();
    assert!((shocked.value.amount() - 1.1 * larger.value.amount()).abs() < 1e-8);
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
fn commodity_mc_params_use_num_paths_and_num_steps() {
    // schema-rejection-test: `n_paths` / `n_steps`
    let params = r#"{"kappa": 2.0, "sigma_x": 0.3, "sigma_y": 0.15, "rho_xy": -0.5, "mu_y": 0.0, "lambda_x": 0.0}"#;
    for retired in [
        format!(r#"{{"params": {params}, "n_paths": 100, "num_steps": 10}}"#),
        format!(r#"{{"params": {params}, "num_paths": 100, "n_steps": 10}}"#),
    ] {
        let err = serde_json::from_str::<CommodityMcParams>(&retired)
            .expect_err("retired CommodityMcParams key must be rejected");
        assert!(err.to_string().contains("unknown field"), "{err}");
    }
    let params: CommodityMcParams = serde_json::from_str(&format!(
        r#"{{"params": {params}, "num_paths": 100, "num_steps": 10}}"#
    ))
    .expect("canonical CommodityMcParams parse");
    assert_eq!((params.num_paths, params.num_steps), (100, 10));
}
