//! Reports from selected distributed lags and seasonal ARIMA filters.
//!
//! Keep original row indices across lag selection and differencing. Recursive
//! driver-conditioned means and innovation-based seasonal forecast intervals
//! have different uncertainty interpretations.

use super::{estimates::*, regressions, types::*};
use crate::{ArdlPredictionSpec, ArdlSpec, SarimaSpec, SarimaTerm, forecast::ardl::select_rows};
use finstack_quant_core::Result;
use std::collections::BTreeMap;

pub(super) fn ardl(
    out: &mut ReportFit,
    spec: &ArdlSpec,
    x: &[f64],
    y: &[Option<f64>],
    periods: &[i32],
    response: &str,
    predict: Option<&ArdlPredictionSpec>,
) -> Result<String> {
    let selected = select_rows(x, y, periods, spec)?;
    let details = regressions::linear(
        out,
        &selected.equation,
        &selected.design,
        &selected.target,
        response,
        None,
        None,
    )?;
    let fit = selected.into_fit();
    // The regression works on a chronological common sample. Reports identify
    // each observation by its original row, even for unsorted fiscal quarters.
    let indices: BTreeMap<_, _> = periods.iter().enumerate().map(|(i, &t)| (t, i)).collect();
    out.rows = fit.residuals.iter().map(|(t, _)| indices[t]).collect();
    out.spectral_radius = Some(fit.spectral_radius);
    out.warnings.push(format!(
        "ARDL inference conditions on the selected lag order ({}, {}). The common estimation sample excludes {} quarters.",
        fit.order.p, fit.order.q, fit.excluded.len()
    ));
    if let Some(request) = predict {
        let path = crate::predict_ardl(&fit, request)?;
        out.horizon = path.mean.len();
        out.check_size(out.horizon)?;
        for (i, value) in path.mean.into_iter().enumerate() {
            out.predictions.push(ReportedPrediction {
                equation: response.into(),
                step: i + 1,
                estimate: Some(value),
                std_error: None,
                lower: None,
                upper: None,
            });
        }
        out.warnings.push(format!(
            "Recursive means for quarters {} through {} condition on the supplied history and driver path. Forecast intervals are unavailable.",
            path.periods[0], request.end
        ));
    }
    Ok(format!(
        "ARDL({}, {}), stable BIC selection over {} candidates, quarterly indicators {}, {details}",
        fit.order.p,
        fit.order.q,
        fit.scores.len(),
        spec.seasonal
    ))
}

pub(super) fn sarima(out: &mut ReportFit, spec: &SarimaSpec, response: &str) -> Result<String> {
    let fit = crate::sarima(spec)?;
    out.n_obs = fit.n_obs;
    out.equations = vec![response.into()];
    out.horizon = spec.horizon;
    out.prediction_band = ReportBand::Prediction;
    let mut parameters = Vec::new();
    match spec.term {
        SarimaTerm::None => {}
        SarimaTerm::Intercept => parameters.push(("intercept".into(), fit.constant, None)),
        SarimaTerm::Drift => parameters.push(("drift".into(), fit.constant, None)),
    }
    for (name, values) in [
        ("ar", &fit.ar),
        ("ma", &fit.ma),
        ("seasonal_ar", &fit.seasonal_ar),
        ("seasonal_ma", &fit.seasonal_ma),
    ] {
        for (i, &value) in values.iter().enumerate() {
            parameters.push((format!("{name}[{}]", i + 1), value, None));
        }
    }
    for (i, &value) in fit.regression.iter().enumerate() {
        parameters.push((
            format!("x[{}]", i + 1),
            value,
            fit.regression_std_errors.get(i).copied(),
        ));
    }
    if parameters.is_empty() {
        parameters.push(("variance".into(), fit.variance, None));
    }
    out.terms = parameters.iter().map(|(name, ..)| name.clone()).collect();
    out.check_size(out.horizon)?;
    if fit.regression_std_errors.is_empty() {
        out.coefficient_band = ReportBand::Unavailable;
    } else {
        out.critical = Some(crate::normal_critical(out.coefficient_level()?)?);
        out.warnings.push("Only level regressor slopes have conditional standard errors, holding the SARIMA dynamics fixed.".into());
    }
    for (term, estimate, se) in parameters {
        out.coefficients.push(normal_row(
            response,
            &term,
            estimate,
            se,
            out.critical.unwrap_or_default(),
        )?);
    }
    out.rows = (fit.start..spec.y.len()).collect();
    out.response = Some(spec.y[fit.start..].to_vec());
    out.fitted = Some(fit.fitted);
    out.residuals = Some(fit.innovations);
    out.spectral_radius = Some(fit.ar_radius);
    out.log_likelihood = Some(fit.log_likelihood);
    out.aic = Some(fit.aic);
    out.bic = Some(fit.bic);

    let level = out.coverage(out.horizon)?;
    let critical = (level.to_bits() != spec.level.to_bits())
        .then(|| crate::normal_critical(level))
        .transpose()?;
    for (i, (&value, &variance)) in fit.forecasts.iter().zip(&fit.forecast_variance).enumerate() {
        let se = variance.sqrt();
        let (lower, upper) = match critical {
            Some(z) => bounds(value, se, z)?,
            None => (Some(fit.lower[i]), Some(fit.upper[i])),
        };
        out.predictions.push(ReportedPrediction {
            equation: response.into(),
            step: i + 1,
            estimate: Some(value),
            std_error: Some(se),
            lower,
            upper,
        });
    }
    if spec.fixed.is_some() {
        out.warnings
            .push("SARIMA filtered the supplied parameters without estimation.".into());
    }
    out.warnings.push("Gaussian prediction intervals condition on the SARIMA parameters and any supplied future regressors.".into());
    let o = fit.order;
    Ok(format!(
        "SARIMA({},{},{}) × ({},{},{})[{}], {:?}, {:?}, {:?} search by {:?}, innovation variance {}, {} iterations",
        o.p,
        o.d,
        o.q,
        o.seasonal_p,
        o.seasonal_d,
        o.seasonal_q,
        fit.period,
        fit.method,
        spec.term,
        spec.search,
        spec.criterion,
        fit.variance,
        fit.iterations
    ))
}
