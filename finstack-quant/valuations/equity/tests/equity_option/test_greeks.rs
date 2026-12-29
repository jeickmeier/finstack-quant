//! Tests for option Greeks with market standard validations.
//!
//! Greeks are tested for:
//! - Correct sign and magnitude
//! - Market standard bounds
//! - Relationships between Greeks
//! - Moneyness behavior

use super::helpers::*;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::metrics::MetricId;
use finstack_quant_valuations_test_support::assertions::{assert_non_negative, assert_positive};
use time::macros::date;

// ==================== DELTA TESTS ====================

#[test]
fn test_atm_call_delta_near_fifty() {
    let as_of = date!(2024 - 01 - 01);
    let expiry = date!(2025 - 01 - 01);
    let strike = 100.0;
    let spot = 100.0;

    let call = create_call(as_of, expiry, strike);
    let market = build_standard_market(as_of, spot, 0.25, 0.05, 0.0);

    let result = call
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Delta],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();

    let delta = *result.get_measures().get("delta").unwrap();

    // ATM call delta should be ~0.5-0.65 per share, * 100 contract size = ~50-65
    // Allow wider range due to discounting, time value, and dividend yield effects
    in_range(delta, 40.0, 70.0, "ATM call delta");
}

#[test]
fn test_call_delta_always_positive() {
    let as_of = date!(2024 - 01 - 01);
    let expiry = date!(2025 - 01 - 01);

    let strikes = [80.0, 90.0, 100.0, 110.0, 120.0];
    let spot = 100.0;

    let market = build_standard_market(as_of, spot, 0.25, 0.05, 0.0);

    for strike in strikes {
        let call = create_call(as_of, expiry, strike);
        let result = call
            .price_with_metrics(
                &market,
                as_of,
                &[MetricId::Delta],
                finstack_quant_valuations_core::instruments::PricingOptions::default(),
            )
            .unwrap();

        let delta = *result.get_measures().get("delta").unwrap();
        assert!(
            delta >= 0.0,
            "Call delta should be non-negative at strike {}, got {}",
            strike,
            delta
        );
        assert!(
            delta <= 100.0,
            "Call delta should be <= contract_size (100) at strike {}, got {}",
            strike,
            delta
        );
    }
}

#[test]
fn test_put_delta_always_negative() {
    let as_of = date!(2024 - 01 - 01);
    let expiry = date!(2025 - 01 - 01);

    let strikes = [80.0, 90.0, 100.0, 110.0, 120.0];
    let spot = 100.0;

    let market = build_standard_market(as_of, spot, 0.25, 0.05, 0.0);

    for strike in strikes {
        let put = create_put(as_of, expiry, strike);
        let result = put
            .price_with_metrics(
                &market,
                as_of,
                &[MetricId::Delta],
                finstack_quant_valuations_core::instruments::PricingOptions::default(),
            )
            .unwrap();

        let delta = *result.get_measures().get("delta").unwrap();
        assert!(
            delta <= 0.0,
            "Put delta should be non-positive at strike {}, got {}",
            strike,
            delta
        );
        assert!(
            delta >= -100.0,
            "Put delta should be >= -contract_size (-100) at strike {}, got {}",
            strike,
            delta
        );
    }
}

#[test]
fn test_itm_call_delta_in_contract_units() {
    let as_of = date!(2024 - 01 - 01);
    let expiry = date!(2025 - 01 - 01);
    let strike = 80.0;
    let spot = 100.0;

    let call = create_call(as_of, expiry, strike);
    let market = build_standard_market(as_of, spot, 0.25, 0.05, 0.0);

    let result = call
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Delta],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();

    let delta = *result.get_measures().get("delta").unwrap();
    // QuantLib 1.43 BlackCalculator. Delta in shares per 100-share contract.
    approx_eq(delta, 88.81596322872811, 1e-9, "ITM call delta");
}

#[test]
fn test_otm_call_delta_approaches_zero() {
    let as_of = date!(2024 - 01 - 01);
    let expiry = date!(2025 - 01 - 01);
    let strike = 130.0;
    let spot = 100.0;

    let call = create_call(as_of, expiry, strike);
    let market = build_standard_market(as_of, spot, 0.25, 0.05, 0.0);

    let result = call
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Delta],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();

    let delta = *result.get_measures().get("delta").unwrap();
    // QuantLib 1.43 BlackCalculator, 366 ACT/365F days.
    approx_eq(delta, 23.496975038245093, 1e-9, "OTM call delta");
}

#[test]
fn test_delta_increases_with_spot() {
    let as_of = date!(2024 - 01 - 01);
    let expiry = date!(2025 - 01 - 01);
    let strike = 100.0;

    let call = create_call(as_of, expiry, strike);

    let spots = [90.0, 95.0, 100.0, 105.0, 110.0];
    let mut prev_delta = 0.0;

    for spot in spots {
        let market = build_standard_market(as_of, spot, 0.25, 0.05, 0.0);
        let result = call
            .price_with_metrics(
                &market,
                as_of,
                &[MetricId::Delta],
                finstack_quant_valuations_core::instruments::PricingOptions::default(),
            )
            .unwrap();

        let delta = *result.get_measures().get("delta").unwrap();

        if spot > 90.0 {
            assert!(
                delta > prev_delta,
                "Call delta should increase with spot: spot={}, delta={}, prev_delta={}",
                spot,
                delta,
                prev_delta
            );
        }
        prev_delta = delta;
    }
}

// ==================== GAMMA TESTS ====================

#[test]
fn test_gamma_always_positive() {
    let as_of = date!(2024 - 01 - 01);
    let expiry = date!(2025 - 01 - 01);

    let strikes = [80.0, 90.0, 100.0, 110.0, 120.0];
    let spot = 100.0;

    let market = build_standard_market(as_of, spot, 0.25, 0.05, 0.0);

    let [itm, _, atm, _, otm] = strikes.map(|strike| {
        let call = create_call(as_of, expiry, strike);
        let result = call
            .price_with_metrics(
                &market,
                as_of,
                &[MetricId::Gamma],
                finstack_quant_valuations_core::instruments::PricingOptions::default(),
            )
            .unwrap();

        let gamma = *result.get_measures().get("gamma").unwrap();
        assert_non_negative(gamma, &format!("Gamma at strike {}", strike));
        gamma
    });

    // Compare only the wide wings because the gamma peak is near strike 108.
    assert!(
        atm > itm,
        "ATM gamma ({atm}) should exceed ITM gamma ({itm})"
    );
    assert!(
        atm > otm,
        "ATM gamma ({atm}) should exceed OTM gamma ({otm})"
    );
}

#[test]
fn test_gamma_same_for_call_and_put() {
    let as_of = date!(2024 - 01 - 01);
    let expiry = date!(2025 - 01 - 01);
    let strike = 100.0;
    let spot = 100.0;

    let call = create_call(as_of, expiry, strike);
    let put = create_put(as_of, expiry, strike);

    let market = build_standard_market(as_of, spot, 0.25, 0.05, 0.0);

    let call_gamma = *call
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Gamma],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap()
        .get_measures()
        .get("gamma")
        .unwrap();

    let put_gamma = *put
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Gamma],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap()
        .get_measures()
        .get("gamma")
        .unwrap();

    approx_eq(call_gamma, put_gamma, LOOSE_TOL, "Gamma parity");
}

// ==================== VEGA TESTS ====================

#[test]
fn test_vega_always_positive() {
    let as_of = date!(2024 - 01 - 01);
    let expiry = date!(2025 - 01 - 01);

    let strikes = [80.0, 90.0, 100.0, 110.0, 120.0];
    let spot = 100.0;

    let market = build_standard_market(as_of, spot, 0.25, 0.05, 0.0);

    let [itm, _, atm, _, otm] = strikes.map(|strike| {
        let call = create_call(as_of, expiry, strike);
        let result = call
            .price_with_metrics(
                &market,
                as_of,
                &[MetricId::Vega],
                finstack_quant_valuations_core::instruments::PricingOptions::default(),
            )
            .unwrap();

        let vega = *result.get_measures().get("vega").unwrap();
        assert_positive(vega, &format!("Vega at strike {}", strike));
        vega
    });

    // Compare only the wide wings because the vega peak is near strike 108.
    assert!(atm > itm, "ATM vega ({atm}) should exceed ITM vega ({itm})");
    assert!(atm > otm, "ATM vega ({atm}) should exceed OTM vega ({otm})");
}

#[test]
fn test_vega_same_for_call_and_put() {
    let as_of = date!(2024 - 01 - 01);
    let expiry = date!(2025 - 01 - 01);
    let strike = 100.0;
    let spot = 100.0;

    let call = create_call(as_of, expiry, strike);
    let put = create_put(as_of, expiry, strike);

    let market = build_standard_market(as_of, spot, 0.25, 0.05, 0.0);

    let call_vega = *call
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Vega],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap()
        .get_measures()
        .get("vega")
        .unwrap();

    let put_vega = *put
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Vega],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap()
        .get_measures()
        .get("vega")
        .unwrap();

    approx_eq(call_vega, put_vega, LOOSE_TOL, "Vega parity");
}

#[test]
fn test_vega_increases_with_maturity() {
    let as_of = date!(2024 - 01 - 01);
    let strike = 100.0;
    let spot = 100.0;

    let short_call = create_call(as_of, date!(2024 - 04 - 01), strike); // 3M
    let long_call = create_call(as_of, date!(2025 - 01 - 01), strike); // 1Y

    let market = build_standard_market(as_of, spot, 0.25, 0.05, 0.0);

    let short_vega = *short_call
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Vega],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap()
        .get_measures()
        .get("vega")
        .unwrap();

    let long_vega = *long_call
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Vega],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap()
        .get_measures()
        .get("vega")
        .unwrap();

    assert!(
        long_vega > short_vega,
        "Longer maturity vega ({}) should exceed shorter ({})",
        long_vega,
        short_vega
    );
}

// ==================== THETA TESTS ====================

#[test]
fn test_theta_negative_for_long_options() {
    let as_of = date!(2024 - 01 - 01);
    let expiry = date!(2025 - 01 - 01);
    let strike = 100.0;
    let spot = 100.0;

    let call = create_call(as_of, expiry, strike);
    let market = build_standard_market(as_of, spot, 0.25, 0.05, 0.0);

    let result = call
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Theta],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();

    let theta = *result.get_measures().get("theta").unwrap();

    // Theta represents daily time decay and should be negative for long options
    assert!(
        theta < 0.0,
        "Long option theta should be negative, got {}",
        theta
    );
}

#[test]
fn theta_horizon_follows_theta_period() {
    let as_of = date!(2024 - 01 - 01);
    let expiry = date!(2025 - 01 - 01);
    let market = build_standard_market(as_of, 100.0, 0.25, 0.05, 0.0);
    let metrics = [MetricId::Theta, MetricId::ThetaPeriodDays];
    let options = finstack_quant_valuations_core::instruments::PricingOptions::default;

    let daily_call = create_call(as_of, expiry, 100.0);
    let daily = daily_call
        .price_with_metrics(&market, as_of, &metrics, options())
        .expect("daily theta");
    assert_eq!(daily.metric(MetricId::ThetaPeriodDays), Some(1.0));
    let daily_theta = daily.metric(MetricId::Theta).expect("daily theta");

    let mut weekly_call = daily_call;
    weekly_call.metric_pricing_overrides.theta_period =
        Some(finstack_quant_core::dates::Tenor::weekly());
    let weekly = weekly_call
        .price_with_metrics(&market, as_of, &metrics, options())
        .expect("weekly theta");
    assert_eq!(weekly.metric(MetricId::ThetaPeriodDays), Some(7.0));
    let weekly_theta = weekly.metric(MetricId::Theta).expect("weekly theta");
    // QuantLib 1.43 BlackCalculator. One calendar day of analytic decay
    // and the ACT/365F seven-day held-market roll, USD per contract.
    approx_eq(daily_theta, -1.9844368057267676, 1e-8, "daily theta");
    approx_eq(weekly_theta, -13.940415257714456, 1e-8, "weekly theta");
}

#[test]
fn test_atm_theta_magnitude_highest() {
    let as_of = date!(2024 - 01 - 01);
    let expiry = date!(2025 - 01 - 01);
    let spot = 100.0;

    let atm_call = create_call(as_of, expiry, 100.0);
    let otm_call = create_call(as_of, expiry, 120.0);

    let market = build_standard_market(as_of, spot, 0.25, 0.05, 0.0);

    let atm_theta = *atm_call
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Theta],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap()
        .get_measures()
        .get("theta")
        .unwrap();

    let otm_theta = *otm_call
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Theta],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap()
        .get_measures()
        .get("theta")
        .unwrap();

    // ATM should have higher theta magnitude (more negative)
    assert!(
        atm_theta.abs() > otm_theta.abs(),
        "ATM theta magnitude ({}) should exceed OTM ({})",
        atm_theta.abs(),
        otm_theta.abs()
    );
}

// ==================== RHO TESTS ====================

#[test]
fn test_call_rho_positive() {
    let as_of = date!(2024 - 01 - 01);
    let expiry = date!(2025 - 01 - 01);
    let strike = 100.0;
    let spot = 100.0;

    let call = create_call(as_of, expiry, strike);
    let market = build_standard_market(as_of, spot, 0.25, 0.05, 0.0);

    let result = call
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Rho],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();

    let rho = *result.get_measures().get("rho").unwrap();

    assert_positive(rho, "Call rho");
}

#[test]
fn test_put_rho_negative() {
    let as_of = date!(2024 - 01 - 01);
    let expiry = date!(2025 - 01 - 01);
    let strike = 100.0;
    let spot = 100.0;

    let put = create_put(as_of, expiry, strike);
    let market = build_standard_market(as_of, spot, 0.25, 0.05, 0.0);

    let result = put
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Rho],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();

    let rho = *result.get_measures().get("rho").unwrap();

    assert!(rho < 0.0, "Put rho should be negative, got {}", rho);
}

#[test]
fn test_rho_increases_with_maturity() {
    let as_of = date!(2024 - 01 - 01);
    let strike = 100.0;
    let spot = 100.0;

    let short_call = create_call(as_of, date!(2024 - 04 - 01), strike); // 3M
    let long_call = create_call(as_of, date!(2025 - 01 - 01), strike); // 1Y

    let market = build_standard_market(as_of, spot, 0.25, 0.05, 0.0);

    let short_rho = *short_call
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Rho],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap()
        .get_measures()
        .get("rho")
        .unwrap();

    let long_rho = *long_call
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Rho],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap()
        .get_measures()
        .get("rho")
        .unwrap();

    assert!(
        long_rho > short_rho,
        "Longer maturity rho ({}) should exceed shorter ({})",
        long_rho,
        short_rho
    );
}

// ==================== COMBINED GREEKS TESTS ====================

#[test]
fn test_all_greeks_computed_together() {
    let as_of = date!(2024 - 01 - 01);
    let expiry = date!(2025 - 01 - 01);
    let strike = 100.0;
    let spot = 100.0;

    let call = create_call(as_of, expiry, strike);
    let market = build_standard_market(as_of, spot, 0.25, 0.05, 0.0);

    let metrics = vec![
        MetricId::Delta,
        MetricId::Gamma,
        MetricId::Vega,
        MetricId::Theta,
        MetricId::Rho,
    ];

    let result = call
        .price_with_metrics(
            &market,
            as_of,
            &metrics,
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();

    // QuantLib 1.43 BlackCalculator on 100 shares. Vega is per volatility
    // point, theta per calendar day and rho per basis point.
    for (id, expected) in [
        (MetricId::Delta, 62.75778113235049),
        (MetricId::Gamma, 1.5113913436633768),
        (MetricId::Vega, 37.888303546629864),
        (MetricId::Theta, -1.9844368057267674),
        (MetricId::Rho, 0.5054001531262484),
    ] {
        approx_eq(result.get_measures()[&id], expected, 1e-8, id.as_str());
    }
}

/// The native `OptionGreeksProvider` rho reports currency per 1bp, the same unit as the `rho`
/// metric, for every exercise style.
///
/// Reference: the QuantLib `spx_atm_call_1y` golden (AnalyticEuropeanEngine,
/// rho rescaled to per 1bp). Both sides use the same Black-Scholes-Merton
/// closed form, so the golden's own 1e-7 absolute tolerance applies.
#[test]
fn equity_option_native_rho_is_per_bp() {
    use finstack_quant_models::types::ExerciseStyle;
    use finstack_quant_valuations_equity::equity_option::EquityOption;

    let fixture: serde_json::Value = serde_json::from_str(include_str!(
        "../../../tests/golden/data/pricing/quantlib/equity_option/spx_atm_call_1y_quantlib.json"
    ))
    .expect("golden fixture parses");
    let option: EquityOption =
        serde_json::from_value(fixture["instrument"]["instrument"]["spec"].clone())
            .expect("equity option spec");
    let market: finstack_quant_core::market_data::context::MarketContext =
        serde_json::from_value(fixture["market"]["data"].clone()).expect("market snapshot");
    let as_of = date!(2026 - 04 - 30);
    let quantlib_rho = fixture["expected"]["rho"].as_f64().expect("expected rho");

    let rho = crate::support::greeks::direct_equity_greek(
        &option,
        &market,
        as_of,
        finstack_quant_valuations_core::instruments::OptionGreekKind::Rho,
    )
    .expect("native rho");
    assert!(
        (rho - quantlib_rho).abs() < 1e-7,
        "Native rho must be per 1bp: got {rho}, QuantLib {quantlib_rho}"
    );

    // The native provider and the metric share one unit for every exercise style.
    for style in [ExerciseStyle::European, ExerciseStyle::American] {
        let mut styled = option.clone();
        styled.exercise_style = style;
        let native = crate::support::greeks::direct_equity_greek(
            &styled,
            &market,
            as_of,
            finstack_quant_valuations_core::instruments::OptionGreekKind::Rho,
        )
        .expect("native rho");
        let metric = *styled
            .price_with_metrics(
                &market,
                as_of,
                &[MetricId::Rho],
                finstack_quant_valuations_core::instruments::PricingOptions::default(),
            )
            .expect("rho metric")
            .get_measures()
            .get("rho")
            .expect("rho measure");
        assert_eq!(
            native.to_bits(),
            metric.to_bits(),
            "{style:?}: native provider {native} and metric {metric} must agree"
        );
    }
}

/// Delta is `dPV/dS`: currency per one unit move of the equity underlying's
/// price, which is numerically the position's underlying-equivalent quantity.
/// The result must say which denominator the currency amount is per, as an
/// equity future's quote already does, so a reader does not take a delta of
/// `-521.88` for a cash amount. Gamma and vega keep their documented
/// conventions: gamma is not a per-unit amount and vega is per vol point.
#[test]
fn delta_is_declared_per_unit_of_the_equity_underlying() {
    use finstack_quant_valuations_core::metrics::{
        MetricConvention, MetricDenominator, MetricNormalization, MetricUnit,
    };
    let as_of = date!(2024 - 01 - 01);
    let put = create_put(as_of, date!(2025 - 01 - 01), 100.0);
    let market = build_standard_market(as_of, 100.0, 0.25, 0.05, 0.0);
    let result = put
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Delta, MetricId::Gamma, MetricId::Vega],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();

    assert_eq!(
        result.get_metric_conventions().get(&MetricId::Delta),
        Some(&MetricConvention {
            unit: MetricUnit::Currency,
            normalization: Some(MetricNormalization::PerUnit),
            denominator: Some(MetricDenominator::EquityUnderlying),
        })
    );
    assert_eq!(result.metric_units()["delta"], MetricUnit::Currency);
    assert_eq!(result.get_metric_conventions().get(&MetricId::Gamma), None);
    assert_eq!(
        result.get_metric_conventions().get(&MetricId::Vega),
        Some(&MetricConvention {
            unit: MetricUnit::Currency,
            normalization: Some(MetricNormalization::PerVolPoint),
            denominator: Some(MetricDenominator::MarketVolatility),
        })
    );
}
