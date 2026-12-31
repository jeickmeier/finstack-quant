//! Resolve already-fitted HW1F short-rate parameters for valuation.
//!
//! Pricing accepts either a complete explicit `(kappa, sigma)` override, a
//! complete pair supplied by the pricer, or a complete scoped
//! [`SwaptionHullWhiteModel`](finstack_quant_core::market_data::context::SwaptionHullWhiteModel)
//! block written to the market by a prior calibration step. It never reads a
//! volatility surface, performs a fit, or substitutes model defaults.

use crate::instruments::pricing_overrides::ModelConfig;
use finstack_quant_core::Result;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::{
    CapFloorHullWhiteKey, CapFloorHullWhiteVolatility, MarketContext,
};
use finstack_quant_models::rates::hull_white::{HullWhiteCalibrationParams, HullWhiteParams};

/// Resolve one cap/floor strip for analytic pricing, risk or rate-note paths.
/// Explicit instrument settings take precedence over an authored pricer pair
/// and the keyed fitted state. The same schedule drives projection and paths.
///
/// # Arguments
///
/// * `key` - Exact discount, projection and index identifiers of the fitted strip.
/// * `config` - Instrument settings. Supply both mean reversion in inverse years
///   and one absolute annual volatility or model-time schedule, or neither.
/// * `fallback` - Complete scalar pricer choice, in the same units, when no
///   instrument choice is present.
/// * `context` - Instrument or pricing-path label used in validation messages.
/// * `market` - Source of the keyed fitted strip if no authored choice applies.
/// * `as_of` - Valuation date and origin of the ACT/365F pricing clock.
pub fn resolve_cap_floor_hw1f(
    key: &CapFloorHullWhiteKey,
    config: &ModelConfig,
    fallback: Option<HullWhiteCalibrationParams>,
    context: &str,
    market: &MarketContext,
    as_of: Date,
) -> Result<HullWhiteParams> {
    match (
        config.hw1f_mean_reversion,
        config.hw1f_sigma,
        &config.hw1f_sigma_schedule,
    ) {
        (Some(kappa), Some(sigma), None) => {
            if let Ok(model) = market.get_cap_floor_hw1f(key)
                && !matches!(model.volatility, CapFloorHullWhiteVolatility::Scalar(_))
            {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "{context} scalar hw1f_sigma conflicts with the fitted volatility schedule"
                )));
            }
            return HullWhiteParams::constant(kappa, sigma);
        }
        (Some(kappa), None, Some(schedule)) => {
            return HullWhiteParams::new(kappa, schedule.clone());
        }
        (_, Some(_), Some(_)) => {
            return Err(finstack_quant_core::Error::Validation(format!(
                "{context} supplies both hw1f_sigma and hw1f_sigma_schedule"
            )));
        }
        (None, None, None) => {}
        _ => {
            return Err(finstack_quant_core::Error::Validation(format!(
                "{context} requires hw1f_mean_reversion with either hw1f_sigma or hw1f_sigma_schedule"
            )));
        }
    }
    if let Some(params) = fallback {
        return params.try_into();
    }
    let model = market.get_cap_floor_hw1f(key)?;
    if model.base_date > as_of {
        return Err(finstack_quant_core::Error::Validation(format!(
            "{context} HW1F calibration date {} follows valuation {}",
            model.base_date, as_of
        )));
    }
    match &model.volatility {
        CapFloorHullWhiteVolatility::Scalar(sigma) => {
            HullWhiteParams::constant(model.kappa, *sigma)
        }
        CapFloorHullWhiteVolatility::Piecewise(schedule) => {
            if model.base_date != as_of {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "{context} numeric volatility knots require their declared fit origin"
                )));
            }
            HullWhiteParams::new(model.kappa, schedule.clone())
        }
        CapFloorHullWhiteVolatility::Dated { dates, values } => {
            let first = dates.partition_point(|&date| date <= as_of) - 1;
            let mut times = vec![0.0];
            times.extend(
                dates[first + 1..]
                    .iter()
                    .map(|&date| finstack_quant_models::rates::clock::model_time(as_of, date)),
            );
            HullWhiteParams::piecewise(model.kappa, times, values[first..].to_vec())
        }
    }
}

fn override_nonnegative_f64(value: Option<f64>, key: &str) -> Result<Option<f64>> {
    match value {
        None => Ok(None),
        Some(value) if value.is_finite() && value >= 0.0 => Ok(Some(value)),
        Some(value) => Err(finstack_quant_core::Error::Validation(format!(
            "{key} override must be non-negative and finite, got {value}"
        ))),
    }
}

/// Resolve a complete constant HW1F parameter block without fitting during pricing.
///
/// Precedence: a complete `(hw1f_mean_reversion, hw1f_sigma)` pair on
/// `config` wins; a partial pair is an error. Otherwise `fallback` (a pair the
/// pricer was constructed with) is used when present; otherwise the scoped
/// [`SwaptionHullWhiteModel`](finstack_quant_core::market_data::context::SwaptionHullWhiteModel)
/// block keyed by `curve_id` in `market`.
///
/// Exact zero `kappa` and `sigma` are admitted where the downstream model
/// kernel supports the deterministic limit.
///
/// # Arguments
///
/// * `curve_id` - Discount curve identifier selecting the scoped fitted HW1F block.
/// * `config` - Instrument model configuration carrying the optional
///   `hw1f_mean_reversion` (κ, inverse years) and `hw1f_sigma` (short-rate
///   absolute volatility, annual decimal) overrides.
/// * `fallback` - Optional complete parameter block supplied by the pricer,
///   consulted only when `config` sets neither override.
/// * `context` - Instrument or pricing-path label included in validation errors.
/// * `market` - Market containing the scoped `SwaptionHullWhiteModel` block.
///
/// # Errors
///
/// Returns a validation error for invalid, partial, or missing parameters, or
/// a volatility schedule supplied to a scalar-only pricing path.
pub fn resolve_hw1f_params(
    curve_id: &str,
    config: &ModelConfig,
    fallback: Option<HullWhiteParams>,
    context: &str,
    market: &MarketContext,
) -> Result<HullWhiteParams> {
    if config.hw1f_sigma_schedule.is_some() {
        return Err(finstack_quant_core::Error::Validation(format!(
            "{context}: this Hull-White pricing path requires scalar volatility; instrument_pricing_overrides.model_config.hw1f_sigma_schedule requires a schedule-capable engine"
        )));
    }
    let override_kappa = override_nonnegative_f64(
        config.hw1f_mean_reversion,
        "instrument_pricing_overrides.model_config.hw1f_mean_reversion",
    )?;
    let override_sigma = override_nonnegative_f64(
        config.hw1f_sigma,
        "instrument_pricing_overrides.model_config.hw1f_sigma",
    )?;
    match (override_kappa, override_sigma) {
        (Some(kappa), Some(sigma)) => return HullWhiteParams::constant(kappa, sigma),
        (None, None) => {}
        (kappa, sigma) => {
            return Err(finstack_quant_core::Error::Validation(format!(
                "{context}: partial HW1F override (instrument_pricing_overrides.model_config.hw1f_mean_reversion={kappa:?}, \
                 instrument_pricing_overrides.model_config.hw1f_sigma={sigma:?}); supply both non-negative finite parameters"
            )));
        }
    }
    if let Some(params) = fallback {
        return Ok(params);
    }

    let model = market.get_swaption_hw1f(curve_id).map_err(|_| {
        finstack_quant_core::Error::Validation(format!(
            "{context}: missing HW1F parameters for curve '{curve_id}'; provide both \
             instrument_pricing_overrides.model_config.hw1f_mean_reversion and \
             instrument_pricing_overrides.model_config.hw1f_sigma or install a \
             SwaptionHullWhiteModel block for '{curve_id}'"
        ))
    })?;
    HullWhiteParams::constant(model.kappa, model.sigma)
}

#[cfg(test)]
mod tests {
    use super::*;
    use finstack_quant_core::dates::DayCount;
    use finstack_quant_core::market_data::context::SwaptionHullWhiteModel;
    use time::macros::date;

    #[test]
    fn dated_sigma_rolls_on_the_exact_fixing_calendar() {
        use finstack_quant_core::market_data::context::CapFloorHullWhiteModel;
        use finstack_quant_core::math::piecewise::PiecewiseConstantCurve;

        let key = CapFloorHullWhiteKey {
            discount_curve_id: "D".into(),
            forward_curve_id: "P".into(),
            index_id: "USD-SOFR-3M".into(),
        };
        let mut market = MarketContext::new();
        let mut strip = CapFloorHullWhiteModel {
            key: key.clone(),
            base_date: date!(2024 - 01 - 01),
            kappa: 0.02,
            volatility: CapFloorHullWhiteVolatility::Dated {
                dates: vec![
                    date!(2024 - 01 - 01),
                    date!(2024 - 02 - 29),
                    date!(2024 - 03 - 01),
                ],
                values: vec![0.01, 0.02, 0.03],
            },
        };
        market.insert_cap_floor_hw1f_mut(strip.clone()).unwrap();
        let model = |market: &MarketContext, day| {
            resolve_cap_floor_hw1f(&key, &ModelConfig::default(), None, "test", market, day)
        };
        assert!(model(&market, date!(2023 - 12 - 31)).is_err());
        let leap_day = model(&market, date!(2024 - 02 - 29)).unwrap();
        // The next contractual step is exactly one ACT/365F day away.
        assert_eq!(leap_day.get_times(), &[0.0, 0.0027397260273972603]);
        assert_eq!(leap_day.get_values(), &[0.02, 0.03]);
        assert_eq!(
            model(&market, date!(2026 - 01 - 01)).unwrap().get_values(),
            &[0.03]
        );
        strip.volatility = CapFloorHullWhiteVolatility::Dated {
            dates: vec![date!(2024 - 01 - 02)],
            values: vec![0.01],
        };
        assert!(market.insert_cap_floor_hw1f_mut(strip.clone()).is_err());
        assert_eq!(model(&market, date!(2024 - 02 - 29)).unwrap(), leap_day);
        strip.volatility = CapFloorHullWhiteVolatility::Piecewise(
            PiecewiseConstantCurve::new(vec![0.0, 0.123], vec![0.01, 0.02]).unwrap(),
        );
        market.insert_cap_floor_hw1f_mut(strip).unwrap();
        assert!(model(&market, date!(2024 - 01 - 01)).is_ok());
        assert!(model(&market, date!(2024 - 01 - 02)).is_err());
    }

    #[test]
    fn scalar_hw_resolver_does_not_ignore_a_volatility_schedule() {
        let config = ModelConfig {
            hw1f_mean_reversion: Some(0.05),
            hw1f_sigma: Some(0.01),
            hw1f_sigma_schedule: Some(
                finstack_quant_core::math::piecewise::PiecewiseConstantCurve::new(
                    vec![0.0, 1.0],
                    vec![0.01, 0.02],
                )
                .expect("schedule"),
            ),
            ..Default::default()
        };
        assert!(resolve(&config, None, &MarketContext::new()).is_err());
    }

    fn resolve(
        config: &ModelConfig,
        fallback: Option<HullWhiteParams>,
        market: &MarketContext,
    ) -> Result<HullWhiteParams> {
        resolve_hw1f_params("USD-OIS", config, fallback, "test", market)
    }

    #[test]
    fn complete_override_and_exact_zero_limits_are_accepted() {
        let config = ModelConfig {
            hw1f_mean_reversion: Some(0.05),
            hw1f_sigma: Some(0.012),
            ..Default::default()
        };
        let params = resolve(&config, None, &MarketContext::new()).expect("complete override");
        assert_eq!(
            params,
            HullWhiteParams::constant(0.05, 0.012).expect("valid")
        );

        let zero_config = ModelConfig {
            hw1f_mean_reversion: Some(0.0),
            hw1f_sigma: Some(0.0),
            ..Default::default()
        };
        let zero = resolve(&zero_config, None, &MarketContext::new()).expect("exact zero allowed");
        assert_eq!(zero.kappa(), 0.0);
        assert_eq!(zero.get_sigma(0.0).expect("sigma"), 0.0);
    }

    #[test]
    fn missing_parameters_and_partial_overrides_are_rejected() {
        let error = resolve(&ModelConfig::default(), None, &MarketContext::new())
            .expect_err("missing parameters");
        assert!(error.to_string().contains("missing HW1F parameters"));

        let config = ModelConfig {
            hw1f_mean_reversion: Some(0.05),
            ..Default::default()
        };
        let error = resolve(&config, None, &MarketContext::new()).expect_err("partial override");
        assert!(error.to_string().contains("partial HW1F override"));
    }

    #[test]
    fn fallback_and_scoped_market_block_are_used() {
        let fallback = HullWhiteParams::constant(0.02, 0.007).expect("valid");
        let params = resolve(
            &ModelConfig::default(),
            Some(fallback.clone()),
            &MarketContext::new(),
        )
        .expect("fallback pair");
        assert_eq!(params, fallback);

        let market = MarketContext::new()
            .insert_swaption_hw1f(SwaptionHullWhiteModel {
                curve_id: "USD-OIS".into(),
                base_date: date!(2025 - 01 - 01),
                day_count: DayCount::Act365F,
                kappa: 0.04,
                sigma: 0.009,
            })
            .expect("scoped block");
        let resolved = resolve(&ModelConfig::default(), None, &market).expect("scoped market");
        assert_eq!(resolved.kappa(), 0.04);
        assert_eq!(resolved.get_sigma(0.0).expect("sigma"), 0.009);

        // Negative override rejected.
        let bad_config = ModelConfig {
            hw1f_mean_reversion: Some(-0.01),
            hw1f_sigma: Some(0.01),
            ..Default::default()
        };
        assert!(resolve(&bad_config, None, &MarketContext::new()).is_err());
    }
}
