//! Equity-option greeks under a selected (non-native) pricing model.
//!
//! The native provider prices its Black-Scholes model only. When the metric
//! context selected another registered model, these helpers differentiate
//! that model's valuation function, holding the model's explicit parameters
//! fixed: a surface bump is not a Heston parameter bump or an implicit
//! recalibration. The PDE models read their second-order Greeks from solved
//! grids (`pde_grid`); every other sensitivity reprices through the context.

use super::pde_grid::{spot_greeks_cached, volatility_greeks};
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

    const FOREIGN_RHO_ERROR: &str = "Foreign rho is not defined for an equity option";
    if matches!(kind, OptionGreekKind::ForeignRho) {
        return Err(finstack_quant_core::Error::Validation(
            FOREIGN_RHO_ERROR.into(),
        ));
    }

    let option: &EquityOption = context.instrument_as()?;
    if option
        .exercise
        .as_ref()
        .is_some_and(|exercise| exercise.date <= context.as_of)
    {
        let g =
            crate::equity_option::pricing::compute_greeks(option, &context.curves, context.as_of)?;
        return match kind {
            OptionGreekKind::Delta => Ok(g.delta),
            OptionGreekKind::Gamma => Ok(g.gamma),
            OptionGreekKind::Vega => Ok(g.vega),
            OptionGreekKind::Theta => Ok(g.theta),
            OptionGreekKind::Rho => Ok(g.rho),
            OptionGreekKind::Vanna | OptionGreekKind::Volga => Ok(0.0),
            OptionGreekKind::ForeignRho => Err(finstack_quant_core::Error::Validation(
                FOREIGN_RHO_ERROR.into(),
            )),
        };
    }
    match kind {
        OptionGreekKind::Delta | OptionGreekKind::Gamma => {
            let greeks = spot_greeks_cached(context)?;
            match (kind, greeks) {
                (OptionGreekKind::Delta, Some(greeks)) => Ok(greeks.delta),
                (_, Some(greeks)) => Ok(greeks.gamma),
                (OptionGreekKind::Delta, None) => GenericFdDelta.calculate(context),
                (_, None) => GenericFdGamma.calculate(context),
            }
        }
        OptionGreekKind::Vega => GenericFdVega.calculate(context),
        OptionGreekKind::Vanna => match volatility_greeks(context)? {
            Some(greeks) => Ok(greeks.vanna),
            None => GenericFdVanna.calculate(context),
        },
        OptionGreekKind::Volga => match volatility_greeks(context)? {
            Some(greeks) => Ok(greeks.volga),
            None => GenericFdVolga.calculate(context),
        },
        OptionGreekKind::Theta => selected_equity_theta(context),
        OptionGreekKind::Rho => finstack_quant_valuations_core::metrics::sensitivities::dv01::UnifiedDv01Calculator::new(
            finstack_quant_valuations_core::metrics::sensitivities::dv01::Dv01CalculatorConfig::parallel_discount_only(),
        )
        .calculate(context),
        OptionGreekKind::ForeignRho => Err(finstack_quant_core::Error::Validation(
            FOREIGN_RHO_ERROR.into(),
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
        let option = EquityOption::european(crate::equity_option::EquityOptionParams {
            id: "MODEL-GREEKS".into(),
            ticker: "EQ".into(),
            strike: 100.0,
            expiry: date!(2026 - 01 - 01),
            quantity: 1.0,
            currency: Currency::USD,
            option_type: OptionType::Call,
            discount_curve_id: "USD-OIS".into(),
        })
        .expect("option");
        let curve = DiscountCurve::flat(
            "USD-OIS",
            date!(2025 - 01 - 01),
            0.0,
            finstack_quant_core::dates::DayCount::Act365F,
        )
        .expect("discount curve");
        let surface = VolSurface::builder("EQ-VOL")
            .expiry_clock(
                finstack_quant_valuations_test_support::volatility::act365f_clock(date!(
                    2025 - 01 - 01
                )),
            )
            .expiries(&[1.0])
            .secondary_values(&[95.0, 100.0, 105.0])
            .secondary_axis(finstack_quant_core::market_data::surfaces::VolSurfaceAxis::Strike)
            .quote_type(finstack_quant_core::market_data::surfaces::VolQuoteType::BlackLognormal)
            .interpolation_mode(
                finstack_quant_core::market_data::surfaces::VolInterpolationMode::Vol,
            )
            .row(&[0.20; 3])
            .build()
            .expect("surface");
        let market = MarketContext::new()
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
            )
            .insert_stochastic_vol_model(
                finstack_quant_core::market_data::context::StochasticVolModel {
                    underlying: "EQ".into(),
                    base_date: date!(2025 - 01 - 01),
                    day_count: finstack_quant_core::dates::DayCount::Act365F,
                    parameters:
                        finstack_quant_core::market_data::context::StochasticVolParameters::Heston {
                            v0: 0.04,
                            kappa: 2.0,
                            theta: 0.04,
                            vol_of_vol: 0.6,
                            rho: -0.7,
                        },
                },
            )
            .expect("Heston block");
        (option, market)
    }

    #[test]
    fn selected_heston_greeks_differentiate_selected_price() {
        let (mut option, market) = fixture();
        let model = ModelKey::HestonFourier;
        // QuantLib 1.43 AnalyticHestonEngine (192-point Gauss-Laguerre),
        // independently evaluated on the two requested spot grids. Compare
        // the USD/share and USD/share² results at the integration precision.
        for (bump, delta, gamma) in [
            (0.01, 0.6401454491072402, 0.023332853608558857),
            (0.001, 0.6404142253707423, 0.023327042693743746),
        ] {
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
                assert!(
                    (result.value.amount() - 6.961815303708687).abs() < 1e-6,
                    "PV {}",
                    result.value.amount()
                );
                assert!(
                    (result.get_measures()[&MetricId::Delta] - delta).abs() < 1e-6,
                    "delta {:?}",
                    result.get_measures()
                );
                assert!(
                    (result.get_measures()[&MetricId::Gamma] - gamma).abs() < 1e-6,
                    "gamma {:?}",
                    result.get_measures()
                );
                assert_eq!(
                    result.get_measures()[&MetricId::Vega],
                    0.0,
                    "fixed Heston parameters do not depend on the auxiliary vol surface"
                );
            }
        }
        let native = crate::EQUITY
            .pricers()
            .price_with_metrics(
                &option,
                ModelKey::BlackScholes,
                &market,
                date!(2025 - 01 - 01),
                &[MetricId::Delta, MetricId::Gamma, MetricId::Vega],
                PricingOptions::default(),
            )
            .expect("native Greeks");
        // QuantLib BlackCalculator for the auxiliary flat 20% surface.
        assert!((native.get_measures()[&MetricId::Delta] - 0.5398278372770291).abs() < 1e-9);
        assert!((native.get_measures()[&MetricId::Gamma] - 0.01984762737385059).abs() < 1e-9);
        assert!((native.get_measures()[&MetricId::Vega] - 0.3969525474770118).abs() < 1e-9);
    }

    #[test]
    fn selected_rough_and_mc_models_keep_their_pricing_dispatch() {
        let (mut option, mut market) = fixture();
        let config = &mut option.instrument_pricing_overrides.model_config;
        config.mc_paths = Some(512);
        config.rough_steps = Some(100);
        config.rough_history_budget = Some(1_000_000_000);
        config.rough_use_parallel = Some(false);
        config.mc_antithetic = Some(false);
        config.mc_seed_scenario = Some("greeks_crn".into());
        // A tenth of a cent per share and 0.1% of time value per stencil price.
        config.rough_heston_fourier =
            Some(RoughHestonControls::new(1e-3, 1e-3).expect("valid rough Heston controls"));
        market = market
            .insert_stochastic_vol_model(
                finstack_quant_core::market_data::context::StochasticVolModel {
                    underlying: "EQ".into(),
                    base_date: date!(2025 - 01 - 01),
                    day_count: finstack_quant_core::dates::DayCount::Act365F,
                    parameters:
                        finstack_quant_core::market_data::context::StochasticVolParameters::RoughHeston {
                            v0: 0.04,
                            kappa: 2.0,
                            theta: 0.04,
                            vol_of_vol: 0.3,
                            rho: -0.7,
                            hurst: 0.1,
                        },
                },
            )
            .expect("rough Heston block")
            .insert_stochastic_vol_model(
                finstack_quant_core::market_data::context::StochasticVolModel {
                    underlying: "EQ".into(),
                    base_date: date!(2025 - 01 - 01),
                    day_count: finstack_quant_core::dates::DayCount::Act365F,
                    parameters:
                        finstack_quant_core::market_data::context::StochasticVolParameters::RoughBergomi {
                            eta: 0.8,
                            hurst: 0.1,
                            rho: -0.7,
                        },
                },
            )
            .expect("rough Bergomi block");
        // Bergomi uses a NumPy dense kernel matrix, bounded puts and parity
        // at spots 99, 100 and 101. See the rough equity integration tests.
        // Other deterministic regression pins use Philox4x32-10 stream
        // 4803100025750112026 (512 paths, QE-M Heston 252 steps, hybrid
        // Volterra Heston and BLP Bergomi 100 steps) and Lewis Fourier inversion
        // (128 Legendre nodes, 1,024 fractional Adams steps).
        for (model, price, delta, gamma, price_tol, greek_tol) in [
            (
                ModelKey::MonteCarloHeston,
                7.3250337937676715,
                0.6343949059136706,
                0.016213055039647983,
                1e-9,
                1e-9,
            ),
            (
                ModelKey::RoughHestonFourier,
                7.575068903628221,
                0.5976909621602431,
                0.020938842227394616,
                1e-3,
                1e-5,
            ),
            (
                ModelKey::MonteCarloRoughHeston,
                6.810424395753132,
                0.5733233843397114,
                0.02867666871730634,
                1e-9,
                1e-9,
            ),
            (
                ModelKey::MonteCarloRoughBergomi,
                7.422313233859754,
                0.5801924011972446,
                0.022959128681335983,
                1e-9,
                1e-9,
            ),
        ] {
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
            let pv = result.value.amount();
            let actual_delta = result.get_measures()[&MetricId::Delta];
            let actual_gamma = result.get_measures()[&MetricId::Gamma];
            assert!(
                (pv - price).abs() < price_tol,
                "{model:?} PV {pv}, delta {actual_delta}, gamma {actual_gamma}"
            );
            assert!(
                (actual_delta - delta).abs() < greek_tol,
                "{model:?} delta {actual_delta}"
            );
            assert!(
                (actual_gamma - gamma).abs() < greek_tol,
                "{model:?} gamma {actual_gamma}"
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
                .get_measures()[&MetricId::Theta]
        };
        let calendar = theta(&option);
        // QuantLib 1.43 AnalyticHestonEngine rolls over 1 and 7 days,
        // USD per reporting day for daily theta and USD for period theta.
        assert!(
            (calendar - (-0.009357351017865945)).abs() < 1e-6,
            "daily {calendar}"
        );
        option.metric_pricing_overrides.theta_day_basis =
            Some(finstack_quant_valuations_core::instruments::pricing_overrides::ThetaDayBasis::Trading252);
        let trading = theta(&option);
        assert!(
            (trading - (-0.013553306037782023)).abs() < 1e-6,
            "trading {trading}"
        );
        // A longer theta period reports the roll-forward PV change over that
        // horizon instead of the analytic per-day rate.
        option.metric_pricing_overrides.theta_period =
            Some(finstack_quant_core::dates::Tenor::weekly());
        let weekly = theta(&option);
        assert!(
            (weekly - (-0.06571415018686277)).abs() < 1e-6,
            "weekly {weekly}"
        );

        option.expiry = date!(2025 - 01 - 02);
        let last_day = theta(&option);
        assert!(
            (last_day - (-0.41719434477352546)).abs() < 1e-6,
            "last live day {last_day}"
        );
    }

    #[test]
    fn exercised_equity_option_rejects_foreign_rho() {
        use finstack_quant_core::money::Money;
        use finstack_quant_valuations_core::instruments::OptionGreekKind;
        use finstack_quant_valuations_core::metrics::MetricContext;
        use std::sync::Arc;

        let (mut option, market) = fixture();
        let as_of = date!(2025 - 06 - 01);
        option.exercise = Some(crate::equity_option::EquityOptionExercise::new(
            as_of,
            110.0,
            date!(2025 - 06 - 03),
            true,
        ));
        let mut context = MetricContext::new(
            Arc::new(option),
            Arc::new(market),
            as_of,
            Money::new(10.0, Currency::USD).expect("money"),
            MetricContext::default_config(),
        );
        let err = super::selected_equity_greek(OptionGreekKind::ForeignRho, &mut context)
            .expect_err("exercised equity option must reject ForeignRho");
        assert!(
            matches!(
                err,
                finstack_quant_core::Error::Validation(ref msg)
                    if msg == "Foreign rho is not defined for an equity option"
            ),
            "unexpected error: {err:?}"
        );
    }
}
