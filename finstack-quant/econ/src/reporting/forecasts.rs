//! Conditional forecasts and fixed-parameter uncertainty.
//!
//! ARIMA returns observations in level units. GARCH fits and predictions
//! describe variance, so the response label should identify squared units.

use super::{estimates::*, types::*};
use crate::{ArimaFit, GarchFit, VolatilityMean, VolatilitySpec, series::var::ROOT_LIMIT};
use finstack_quant_core::{Result, math::elementary::log};

pub(super) fn arima(out: &mut ReportFit, fit: &ArimaFit, response: &str) -> Result<String> {
    let spec = fit.spec;
    let k = fit.coefficients.len();
    if fit.p > spec.p
        || (!spec.select_p && fit.p != spec.p)
        || spec.d > 2
        || (spec.select_p && spec.q != 0)
        || fit
            .p
            .checked_add(spec.q)
            .and_then(|m| m.checked_add(usize::from(spec.intercept)))
            != Some(k)
        || fit.n_obs <= k
        || fit.innovations.len() != fit.n_obs
        || spec.horizon == 0
        || fit.forecasts.len() != spec.horizon
        || fit.forecast_variance.len() != spec.horizon
        || fit
            .forecast_variance
            .iter()
            .any(|&v| v <= 0. || !v.is_finite())
        || fit
            .forecast_variance
            .windows(2)
            .any(|pair| pair[0] > pair[1])
        || !(0.0..ROOT_LIMIT).contains(&fit.ar_radius)
        || !(0.0..ROOT_LIMIT).contains(&fit.ma_radius)
        || !fit.variance.is_finite()
        || fit.variance <= 0.
        || (spec.select_p && spec.p.checked_add(1) != Some(fit.bic_by_order.len()))
        || (!spec.select_p && !fit.bic_by_order.is_empty())
    {
        return Err(invalid(
            "incompatible ARIMA orders, innovations or forecasts",
        ));
    }
    let start = spec
        .p
        .checked_add(spec.d)
        .ok_or_else(|| invalid("ARIMA start is too large"))?;
    let end = start
        .checked_add(fit.n_obs)
        .ok_or_else(|| invalid("ARIMA rows overflow"))?;
    crate::check_finite(&fit.innovations)?;
    consistent(fit.forecast_variance[0], fit.variance, 0.)?;
    if spec.select_p {
        crate::check_finite(&fit.bic_by_order)?;
        consistent(fit.bic_by_order[fit.p], fit.bic, 0.)?;
    }
    out.n_obs = fit.n_obs;
    out.equations = vec![response.into()];
    out.horizon = spec.horizon;
    out.coefficient_band = ReportBand::Unavailable;
    out.prediction_band = ReportBand::Prediction;
    if spec.intercept {
        out.terms.push("intercept".into());
    }
    out.terms.extend((1..=fit.p).map(|j| format!("ar[{j}]")));
    out.terms.extend((1..=spec.q).map(|j| format!("ma[{j}]")));
    if k == 0 {
        // A zero-mean white noise has only an estimated innovation variance.
        out.terms.push("variance".into());
    }
    out.check_size(out.horizon)?;
    out.rows = (start..end).collect();
    out.residual_df = Some(out.n_obs - k);
    out.residuals = Some(fit.innovations.clone());
    out.spectral_radius = Some(fit.ar_radius);
    out.log_likelihood = Some(finite(
        -0.5 * out.n_obs as f64 * (1. + log(std::f64::consts::TAU) + log(fit.variance)),
    )?);
    out.criteria(k + 1)?;
    if let (Some(aic), Some(bic)) = (out.aic, out.bic) {
        consistent(fit.aic, aic, 0.)?;
        consistent(fit.bic, bic, 0.)?;
    }
    for (j, term) in out.terms.iter().enumerate() {
        let estimate = if k == 0 {
            fit.variance
        } else {
            fit.coefficients[j]
        };
        out.coefficients
            .push(normal_row(response, term, estimate, None, 0.)?);
    }
    let critical = crate::normal_critical(out.coverage(out.horizon)?)?;
    for (i, (&value, &variance)) in fit.forecasts.iter().zip(&fit.forecast_variance).enumerate() {
        let se = variance.sqrt();
        let (lower, upper) = bounds(value, se, critical)?;
        out.predictions.push(ReportedPrediction {
            equation: response.into(),
            step: i + 1,
            estimate: Some(value),
            std_error: Some(se),
            lower,
            upper,
        });
    }
    out.warnings.push("Gaussian level prediction intervals condition on fixed ARIMA parameters. No coefficient covariance is stored.".into());
    Ok(format!(
        "CSS ARIMA({},{},{}), conditioned on {} lags, innovation variance {}, {} iterations",
        fit.p, spec.d, spec.q, spec.p, fit.variance, fit.iterations
    ))
}

pub(super) fn garch(
    out: &mut ReportFit,
    fit: &GarchFit,
    response: &str,
    forecast: &VolatilitySpec,
) -> Result<String> {
    out.equations = vec![response.into()];
    out.n_obs = fit.n_obs;
    out.horizon = forecast.horizon;
    let mut parameters = vec![
        ("omega", fit.omega),
        ("alpha", fit.alpha),
        ("beta", fit.beta),
    ];
    if let Some(gamma) = fit.gamma {
        parameters.push(("gamma", gamma));
    }
    if fit.spec.mean == VolatilityMean::Constant {
        parameters.push(("mean", fit.mean));
    }
    if let Some(nu) = fit.nu {
        parameters.push(("nu", nu));
    }
    if !parameters
        .iter()
        .map(|(name, _)| *name)
        .eq(fit.names.iter().map(String::as_str))
        || fit
            .std_errors
            .as_ref()
            .is_some_and(|v| v.len() != parameters.len())
    {
        return Err(invalid("incompatible GARCH coefficient or error order"));
    }
    out.terms = fit.names.clone();
    out.check_size(out.horizon)?;
    let path = crate::volatility_forecast(fit, forecast)?;
    out.rows = (0..fit.n_obs).collect();
    out.fitted = Some(fit.variance.clone());
    out.log_likelihood = Some(finite(fit.log_likelihood)?);
    out.criteria(parameters.len())?;
    let critical = crate::normal_critical(out.coefficient_level()?)?;
    if fit.std_errors.is_some() {
        out.critical = Some(critical);
    } else {
        out.coefficient_band = ReportBand::Unavailable;
        out.warnings
            .push("Information errors unavailable at this solution.".into());
    }
    for (j, (term, estimate)) in parameters.into_iter().enumerate() {
        out.coefficients.push(normal_row(
            response,
            term,
            estimate,
            fit.std_errors.as_ref().map(|v| v[j]),
            critical,
        )?);
    }
    out.prediction_band = ReportBand::Unavailable;
    out.warnings.push("Fitted and forecast values are conditional variances. Return innovations and variance prediction intervals are omitted.".into());
    for (i, variance) in path.variance.into_iter().enumerate() {
        out.predictions.push(ReportedPrediction {
            equation: response.into(),
            step: i + 1,
            estimate: Some(variance),
            std_error: None,
            lower: None,
            upper: None,
        });
    }
    Ok(format!(
        "{:?}, {:?} shocks, {:?} mean, {} estimation steps, {} simulated paths, seed {}",
        fit.spec.model,
        fit.spec.distribution,
        fit.spec.mean,
        fit.iterations,
        path.paths,
        forecast.seed
    ))
}
