//! Equity-option greeks under a selected (non-native) pricing model.
//!
//! The native provider prices its Black-Scholes model only. When the metric
//! context selected another registered model, these helpers differentiate
//! that model's valuation function through the context's repricing dispatch,
//! holding the model's explicit parameters fixed: a surface bump is not a
//! Heston parameter bump or an implicit recalibration.

use finstack_quant_core::Result;
use finstack_quant_valuations_core::instruments::OptionGreekKind;
use finstack_quant_valuations_core::metrics::{MetricCalculator, MetricContext};

/// Equity's native provider evaluates Black-Scholes. Other registered models
/// must differentiate their selected valuation function, holding their explicit
/// model parameters fixed. In particular, a surface bump is not a Heston
/// parameter bump or an implicit recalibration.
pub(crate) fn selected_equity_greek(
    kind: OptionGreekKind,
    context: &mut MetricContext,
) -> Result<f64> {
    use crate::equity_option::EquityOption;
    use finstack_quant_valuations_core::metrics::sensitivities::fd_greeks::{
        GenericFdDelta, GenericFdGamma, GenericFdVanna, GenericFdVega, GenericFdVolga,
    };

    let option: &EquityOption = context.instrument_as()?;
    if option
        .exercise
        .as_ref()
        .is_some_and(|exercise| exercise.date <= context.as_of)
    {
        let g = crate::equity_option::pricing::compute_greeks(
            option,
            &context.curves,
            context.as_of,
            true,
        )?;
        return Ok(match kind {
            OptionGreekKind::Delta => g.delta,
            OptionGreekKind::Gamma => g.gamma,
            OptionGreekKind::Vega => g.vega,
            OptionGreekKind::Theta => g.theta,
            OptionGreekKind::Rho => g.rho,
            _ => 0.0,
        });
    }
    match kind {
        OptionGreekKind::Delta => GenericFdDelta.calculate(context),
        OptionGreekKind::Gamma => GenericFdGamma.calculate(context),
        OptionGreekKind::Vega => GenericFdVega.calculate(context),
        OptionGreekKind::Vanna => GenericFdVanna.calculate(context),
        OptionGreekKind::Volga => GenericFdVolga.calculate(context),
        OptionGreekKind::Theta => selected_equity_theta(context),
        OptionGreekKind::Rho => finstack_quant_valuations_core::metrics::sensitivities::dv01::UnifiedDv01Calculator::new(
            finstack_quant_valuations_core::metrics::sensitivities::dv01::Dv01CalculatorConfig::parallel_discount_only(),
        )
        .calculate(context),
        OptionGreekKind::ForeignRho => Err(finstack_quant_core::Error::Validation(
            "Foreign rho is not defined for an equity option".into(),
        )),
    }
}

fn selected_equity_theta(context: &MetricContext) -> Result<f64> {
    use std::sync::Arc;
    let option: &crate::equity_option::EquityOption = context.instrument_as()?;
    if context.as_of >= option.expiry
        || option
            .exercise
            .as_ref()
            .is_some_and(|exercise| exercise.date <= context.as_of)
    {
        return Ok(0.0);
    }
    // Equity theta is per reporting day, rather than period-total carry.
    // Estimate one calendar day's selected-model roll in an isolated context
    // and normalize to the same 365/252 reporting basis as the native provider.
    // A separate context also prevents the period-carry component metrics from
    // being cached with the units of this per-day sensitivity.
    let mut overrides = context
        .get_metric_pricing_overrides()
        .cloned()
        .unwrap_or_else(|| option.metric_pricing_overrides.clone());
    let days_per_year = overrides.theta_days_per_year();
    overrides.theta_period = Some(finstack_quant_core::dates::Tenor::daily());
    let mut daily = MetricContext::new(
        Arc::clone(&context.instrument),
        Arc::clone(&context.curves),
        context.as_of,
        context.base_value,
        context.config_arc(),
    );
    daily.set_pricer_dispatch(context.clone_pricer_dispatch());
    daily.set_metric_pricing_overrides(Some(overrides));
    Ok(
        finstack_quant_valuations_core::metrics::sensitivities::theta::GenericThetaAny
            .calculate(&mut daily)?
            * 365.0
            / days_per_year,
    )
}

#[cfg(test)]
mod tests {
    use crate::equity_option::EquityOption;
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::market_data::{
        context::MarketContext, scalars::MarketScalar, surfaces::VolSurface,
        term_structures::DiscountCurve,
    };
    use finstack_quant_models::types::OptionType;
    use finstack_quant_models::volatility::rough_heston::RoughHestonControls;
    use finstack_quant_valuations_core::instruments::PricingOptions;
    use finstack_quant_valuations_core::metrics::MetricId;
    use finstack_quant_valuations_core::pricer::ModelKey;
    use time::macros::date;

    fn fixture() -> (EquityOption, MarketContext) {
        let option = EquityOption::european(
            "MODEL-GREEKS",
            "EQ",
            100.0,
            date!(2026 - 01 - 01),
            1.0,
            Currency::USD,
            OptionType::Call,
        )
        .expect("option");
        let curve = DiscountCurve::builder("USD-OIS")
            .base_date(date!(2025 - 01 - 01))
            .knots([(0.0, 1.0), (3.0, 1.0)])
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("discount curve");
        let surface = VolSurface::builder("EQ-VOL")
            .expiry_clock(
                finstack_quant_valuations_test_support::volatility::act365f_clock(date!(
                    2025 - 01 - 01
                )),
            )
            .expiries(&[1.0])
            .secondary_values(&[100.0])
            .secondary_axis(finstack_quant_core::market_data::surfaces::VolSurfaceAxis::Strike)
            .quote_type(finstack_quant_core::market_data::surfaces::VolQuoteType::BlackLognormal)
            .interpolation_mode(
                finstack_quant_core::market_data::surfaces::VolInterpolationMode::Vol,
            )
            .row(&[0.20])
            .build()
            .expect("surface");
        let mut market = MarketContext::new()
            .insert(curve)
            .expect("insert market curve")
            .insert_surface(surface)
            .insert_price(
                "EQ-SPOT",
                MarketScalar::unitless(100.0).expect("valid scalar"),
            )
            .insert_price(
                "EQUITY-DIVYIELD",
                MarketScalar::unitless(0.0).expect("valid scalar"),
            );
        for (name, value) in [
            ("HESTON_KAPPA", 2.0),
            ("HESTON_THETA", 0.04),
            ("HESTON_SIGMA_V", 0.6),
            ("HESTON_RHO", -0.7),
            ("HESTON_V0", 0.04),
        ] {
            market =
                market.insert_price(name, MarketScalar::unitless(value).expect("valid scalar"));
        }
        (option, market)
    }

    fn price(option: &EquityOption, market: &MarketContext, model: ModelKey) -> f64 {
        crate::EQUITY
            .pricers()
            .price_with_metrics(
                option,
                model,
                market,
                date!(2025 - 01 - 01),
                &[],
                PricingOptions::default(),
            )
            .expect("PV")
            .value
            .amount()
    }

    #[test]
    fn selected_heston_greeks_differentiate_selected_price() {
        let (mut option, market) = fixture();
        let model = ModelKey::HestonFourier;
        let base = price(&option, &market, model);
        // Independent smaller spot difference checks convergence, rather than
        // simply reproducing the calculator's chosen bump.
        let up = price(
            &option,
            &market.clone().insert_price(
                "EQ-SPOT",
                MarketScalar::unitless(100.01).expect("valid scalar"),
            ),
            model,
        );
        let down = price(
            &option,
            &market.clone().insert_price(
                "EQ-SPOT",
                MarketScalar::unitless(99.99).expect("valid scalar"),
            ),
            model,
        );
        let delta = (up - down) / 0.02;
        let gamma = (up - 2.0 * base + down) / 0.0001;
        for bump in [0.01, 0.001] {
            option
                .metric_pricing_overrides
                .bump_config
                .spot_bump_decimal = Some(bump);
            for metrics in [
                vec![MetricId::Delta, MetricId::Vega, MetricId::Gamma],
                vec![MetricId::Gamma, MetricId::Vega, MetricId::Delta],
            ] {
                let result = crate::EQUITY
                    .pricers()
                    .price_with_metrics(
                        &option,
                        model,
                        &market,
                        date!(2025 - 01 - 01),
                        &metrics,
                        PricingOptions::default(),
                    )
                    .expect("Heston Greeks");
                assert!((result.measures[&MetricId::Delta] - delta).abs() < 5e-4);
                assert!((result.measures[&MetricId::Gamma] - gamma).abs() < 1e-4);
                assert_eq!(
                    result.measures[&MetricId::Vega],
                    0.0,
                    "fixed Heston parameters do not depend on the auxiliary vol surface"
                );
            }
        }
        let native = crate::EQUITY
            .pricers()
            .price_with_metrics(
                &option,
                ModelKey::Black76,
                &market,
                date!(2025 - 01 - 01),
                &[MetricId::Delta, MetricId::Gamma, MetricId::Vega],
                PricingOptions::default(),
            )
            .expect("native Greeks");
        assert_eq!(
            native.measures[&MetricId::Delta],
            crate::equity_option::pricing::compute_greeks(
                &option,
                &market,
                date!(2025 - 01 - 01),
                true
            )
            .expect("native delta")
            .delta
        );
        assert!((native.measures[&MetricId::Delta] - delta).abs() > 0.05);
    }

    #[test]
    fn selected_rough_and_mc_models_keep_their_pricing_dispatch() {
        let (mut option, mut market) = fixture();
        let config = &mut option.instrument_pricing_overrides.model_config;
        config.mc_paths = Some(512);
        config.mc_seed_scenario = Some("greeks_crn".into());
        // A tenth of a cent per share and 0.1% of time value for each stencil price.
        config.rough_heston_fourier =
            Some(RoughHestonControls::new(1e-3, 1e-3).expect("valid rough Heston controls"));
        for (name, value) in [
            ("ROUGH_HESTON_KAPPA", 2.0),
            ("ROUGH_HESTON_THETA", 0.04),
            ("ROUGH_HESTON_SIGMA_V", 0.3),
            ("ROUGH_HESTON_RHO", -0.7),
            ("ROUGH_HESTON_V0", 0.04),
            ("ROUGH_HESTON_HURST", 0.1),
            ("ROUGH_BERGOMI_ETA", 0.8),
            ("ROUGH_BERGOMI_HURST", 0.1),
            ("ROUGH_BERGOMI_RHO", -0.7),
        ] {
            market =
                market.insert_price(name, MarketScalar::unitless(value).expect("valid scalar"));
        }
        // This is a dispatch/CRN regression, not a statistical certification
        // of each model: all three stencil prices use the same sampled paths.
        for model in [
            ModelKey::MonteCarloHeston,
            ModelKey::RoughHestonFourier,
            ModelKey::MonteCarloRoughHeston,
            ModelKey::MonteCarloRoughBergomi,
        ] {
            let base = price(&option, &market, model);
            if model == ModelKey::RoughHestonFourier {
                // Independent unit-spot premium from the model's fractional reference.
                assert!((base - 100.0 * 0.075750688498).abs() < 1e-3);
            }
            let up = price(
                &option,
                &market.clone().insert_price(
                    "EQ-SPOT",
                    MarketScalar::unitless(101.0).expect("valid scalar"),
                ),
                model,
            );
            let down = price(
                &option,
                &market.clone().insert_price(
                    "EQ-SPOT",
                    MarketScalar::unitless(99.0).expect("valid scalar"),
                ),
                model,
            );
            let result = crate::EQUITY
                .pricers()
                .price_with_metrics(
                    &option,
                    model,
                    &market,
                    date!(2025 - 01 - 01),
                    &[MetricId::Delta, MetricId::Gamma],
                    PricingOptions::default(),
                )
                .expect("selected model Greeks");
            assert!(
                (result.measures[&MetricId::Delta] - (up - down) / 2.0).abs() < 1e-9,
                "delta lost {model:?} dispatch or common random numbers"
            );
            assert!(
                (result.measures[&MetricId::Gamma] - (up - 2.0 * base + down)).abs() < 1e-9,
                "gamma lost {model:?} dispatch or common random numbers"
            );
        }
    }

    #[test]
    fn selected_heston_theta_preserves_per_day_reporting_basis() {
        let (mut option, market) = fixture();
        let theta = |option: &EquityOption| {
            crate::EQUITY
                .pricers()
                .price_with_metrics(
                    option,
                    ModelKey::HestonFourier,
                    &market,
                    date!(2025 - 01 - 01),
                    &[MetricId::Theta],
                    PricingOptions::default(),
                )
                .expect("Heston theta")
                .measures[&MetricId::Theta]
        };
        let calendar = theta(&option);
        assert!(calendar.abs() > 1e-6);
        option.metric_pricing_overrides.theta_day_basis =
            Some(finstack_quant_valuations_core::instruments::pricing_overrides::ThetaDayBasis::Trading252);
        let trading = theta(&option);
        assert!((trading / calendar - 365.0 / 252.0).abs() < 1e-12);
        // A longer theta period reports the roll-forward PV change over that
        // horizon instead of the analytic per-day rate.
        option.metric_pricing_overrides.theta_period =
            Some(finstack_quant_core::dates::Tenor::weekly());
        let weekly = theta(&option);
        assert!(
            (5.0..9.0).contains(&(weekly / calendar)),
            "weekly theta {weekly} should be about seven calendar days of {calendar}"
        );

        option.expiry = date!(2025 - 01 - 02);
        let last_day = theta(&option);
        assert!(
            last_day.is_finite() && last_day < 0.0,
            "last live day theta must not require a future expiry observation"
        );
    }
}
