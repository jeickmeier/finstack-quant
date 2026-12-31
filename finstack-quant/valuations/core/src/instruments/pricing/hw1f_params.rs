//! Resolve already-fitted HW1F short-rate parameters for valuation.
//!
//! Pricing accepts either a complete explicit `(kappa, sigma)` override, a
//! complete pair supplied by the pricer, or a complete pair written to the
//! market by a prior calibration step. It never reads a volatility surface,
//! performs a fit, or substitutes model defaults.

use crate::instruments::pricing_overrides::ModelConfig;
use finstack_quant_core::Result;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::{
    CapFloorHullWhiteKey, CapFloorHullWhiteVolatility, MarketContext,
};
use finstack_quant_core::market_data::scalars::MarketScalar;
use finstack_quant_models::rates::hull_white::{
    HullWhiteCalibrationParams, HullWhiteParams, hw1f_scalar_keys,
};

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

fn scalar_as_unitless_positive_f64(scalar: &MarketScalar, key: &str, context: &str) -> Result<f64> {
    let Some(value) = scalar.get_unitless() else {
        return Err(finstack_quant_core::Error::Validation(format!(
            "{context}: calibrated HW1F scalar '{key}' must be unitless, got Money"
        )));
    };
    if value.is_finite() && value > 0.0 {
        Ok(value)
    } else {
        Err(finstack_quant_core::Error::Validation(format!(
            "{context}: calibrated HW1F scalar '{key}' must be positive and finite, got {value}"
        )))
    }
}

fn override_positive_f64(value: Option<f64>, key: &str) -> Result<Option<f64>> {
    match value {
        None => Ok(None),
        Some(value) if value.is_finite() && value > 0.0 => Ok(Some(value)),
        Some(value) => Err(finstack_quant_core::Error::Validation(format!(
            "{key} override must be positive and finite, got {value}"
        ))),
    }
}

/// Resolve a complete HW1F parameter pair without fitting during pricing.
///
/// Precedence: a complete `(hw1f_mean_reversion, hw1f_sigma)` pair on
/// `config` wins; a partial pair is an error. Otherwise `fallback` (a pair the
/// pricer was constructed with) is used when present; otherwise the complete
/// swaption scalar pair selected by `curve_id`.
///
/// # Arguments
///
/// * `curve_id` - Discount curve identifier selecting the fitted swaption scalar keys.
/// * `config` - Instrument model configuration carrying the optional
///   `hw1f_mean_reversion` (κ, inverse years) and `hw1f_sigma` (short-rate
///   absolute volatility, annual decimal) overrides.
/// * `fallback` - Optional complete pair supplied by the pricer, consulted
///   only when `config` sets neither override.
/// * `context` - Instrument or pricing-path label included in validation errors.
/// * `market` - Market containing the swaption scalar pair.
///
/// # Errors
///
/// Returns a validation error for invalid, partial, or missing parameters, or
/// a volatility schedule supplied to a scalar-only pricing path.
pub fn resolve_hw1f_params(
    curve_id: &str,
    config: &ModelConfig,
    fallback: Option<HullWhiteCalibrationParams>,
    context: &str,
    market: &MarketContext,
) -> Result<HullWhiteCalibrationParams> {
    if config.hw1f_sigma_schedule.is_some() {
        return Err(finstack_quant_core::Error::Validation(format!(
            "{context}: this Hull-White pricing path requires scalar volatility; instrument_pricing_overrides.model_config.hw1f_sigma_schedule requires a schedule-capable engine"
        )));
    }
    let override_kappa = override_positive_f64(
        config.hw1f_mean_reversion,
        "instrument_pricing_overrides.model_config.hw1f_mean_reversion",
    )?;
    let override_sigma = override_positive_f64(
        config.hw1f_sigma,
        "instrument_pricing_overrides.model_config.hw1f_sigma",
    )?;
    match (override_kappa, override_sigma) {
        (Some(kappa), Some(sigma)) => return HullWhiteCalibrationParams::new(kappa, sigma),
        (None, None) => {}
        (kappa, sigma) => {
            return Err(finstack_quant_core::Error::Validation(format!(
                "{context}: partial HW1F override (instrument_pricing_overrides.model_config.hw1f_mean_reversion={kappa:?}, \
                 instrument_pricing_overrides.model_config.hw1f_sigma={sigma:?}); supply both positive finite parameters"
            )));
        }
    }
    if let Some(params) = fallback {
        return HullWhiteCalibrationParams::new(params.kappa, params.sigma);
    }

    let (kappa_key, sigma_key) = hw1f_scalar_keys(curve_id);
    let kappa = market
        .get_price(&kappa_key)
        .ok()
        .map(|scalar| scalar_as_unitless_positive_f64(scalar, &kappa_key, context))
        .transpose()?;
    let sigma = market
        .get_price(&sigma_key)
        .ok()
        .map(|scalar| scalar_as_unitless_positive_f64(scalar, &sigma_key, context))
        .transpose()?;
    match (kappa, sigma) {
        (Some(kappa), Some(sigma)) => HullWhiteCalibrationParams::new(kappa, sigma),
        (None, None) => Err(finstack_quant_core::Error::Validation(format!(
            "{context}: missing HW1F parameters for curve '{curve_id}'; provide both \
             instrument_pricing_overrides.model_config.hw1f_mean_reversion and instrument_pricing_overrides.model_config.hw1f_sigma or pre-calibrate market scalars '{kappa_key}' and '{sigma_key}'"
        ))),
        (kappa, sigma) => Err(finstack_quant_core::Error::Validation(format!(
            "{context}: partial calibrated HW1F scalars for curve '{curve_id}' \
             ({kappa_key}={kappa:?}, {sigma_key}={sigma:?}); both must be present"
        ))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dated_sigma_rolls_on_the_exact_fixing_calendar() {
        use finstack_quant_core::market_data::context::CapFloorHullWhiteModel;
        use finstack_quant_core::math::piecewise::PiecewiseConstantCurve;
        use time::macros::date;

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
        fallback: Option<HullWhiteCalibrationParams>,
        market: &MarketContext,
    ) -> Result<HullWhiteCalibrationParams> {
        resolve_hw1f_params("USD-OIS", config, fallback, "test", market)
    }

    #[test]
    fn complete_override_is_used() {
        let config = ModelConfig {
            hw1f_mean_reversion: Some(0.05),
            hw1f_sigma: Some(0.012),
            ..Default::default()
        };
        let params = resolve(&config, None, &MarketContext::new()).expect("complete override");
        assert_eq!(
            params,
            HullWhiteCalibrationParams::new(0.05, 0.012).expect("valid")
        );
    }

    #[test]
    fn missing_parameters_are_rejected() {
        let error = resolve(&ModelConfig::default(), None, &MarketContext::new())
            .expect_err("missing parameters");
        assert!(error.to_string().contains("missing HW1F parameters"));
    }

    #[test]
    fn partial_override_is_rejected() {
        let config = ModelConfig {
            hw1f_mean_reversion: Some(0.05),
            ..Default::default()
        };
        let error = resolve(&config, None, &MarketContext::new()).expect_err("partial override");
        assert!(error.to_string().contains("partial HW1F override"));
    }

    #[test]
    fn fallback_is_used_when_config_is_silent() {
        let fallback = HullWhiteCalibrationParams::new(0.02, 0.007).expect("valid");
        let params = resolve(
            &ModelConfig::default(),
            Some(fallback),
            &MarketContext::new(),
        )
        .expect("fallback pair");
        assert_eq!(params, fallback);
    }

    #[test]
    fn complete_market_pair_is_used() {
        let (kappa_key, sigma_key) = hw1f_scalar_keys("USD-OIS");
        let market = MarketContext::new()
            .insert_price(
                kappa_key,
                MarketScalar::unitless(0.04).expect("valid scalar"),
            )
            .insert_price(
                sigma_key,
                MarketScalar::unitless(0.009).expect("valid scalar"),
            );
        let params = resolve(&ModelConfig::default(), None, &market).expect("complete market pair");
        assert_eq!(
            params,
            HullWhiteCalibrationParams::new(0.04, 0.009).expect("valid")
        );
    }

    #[test]
    fn money_and_non_positive_market_scalars_are_rejected_explicitly() {
        use finstack_quant_core::currency::Currency;
        use finstack_quant_core::money::Money;

        let (kappa_key, sigma_key) = hw1f_scalar_keys("USD-OIS");
        let price_market = MarketContext::new()
            .insert_price(
                &kappa_key,
                MarketScalar::price(Money::from((1_i64, Currency::USD))),
            )
            .insert_price(&sigma_key, MarketScalar::unitless(0.01).expect("valid"));
        let price_err = resolve(&ModelConfig::default(), None, &price_market)
            .expect_err("Money scalar must be rejected");
        assert!(price_err.to_string().contains("must be unitless"));

        for bad in [0.0, -0.01] {
            let mut bad_market = MarketContext::new()
                .insert_price(&kappa_key, MarketScalar::unitless(0.03).expect("valid"));
            bad_market = bad_market.insert_price(
                &sigma_key,
                MarketScalar::unitless(bad).expect("finite unitless scalar"),
            );
            let err = resolve(&ModelConfig::default(), None, &bad_market)
                .expect_err("non-positive scalar must fail explicitly");
            assert!(err.to_string().contains("must be positive and finite"));
        }

        let bad_fallback = HullWhiteCalibrationParams {
            kappa: -0.05,
            sigma: 0.01,
        };
        let fallback_err = resolve(
            &ModelConfig::default(),
            Some(bad_fallback),
            &MarketContext::new(),
        )
        .expect_err("invalid fallback pair must fail");
        assert!(!fallback_err.to_string().is_empty());
    }
}
