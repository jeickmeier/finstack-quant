use super::{estimates::*, types::*};
use crate::{
    LinearDesign, LinearFit, LogitFit,
    regression::{self, report::check_terms},
};
use finstack_quant_core::{
    Result,
    math::{
        elementary::{log, log1p},
        summation::neumaier_sum,
    },
};

fn predictions(data: Option<&[f64]>, p: usize) -> usize {
    data.map_or(0, |x| x.len().checked_div(p).unwrap_or(1))
}
fn gaussian(rss: f64, n: usize, log_weights: f64) -> Result<Option<f64>> {
    if rss == 0. {
        return Ok(None);
    }
    Ok(Some(finite(
        0.5 * (log_weights
            - n as f64 * (1. + log(std::f64::consts::TAU) + log(rss) - log(n as f64))),
    )?))
}
pub(super) fn linear(
    out: &mut ReportFit,
    fit: &LinearFit,
    x: &[f64],
    y: &[f64],
    response: &str,
    weights: Option<&[f64]>,
    predict: Option<&[f64]>,
) -> Result<String> {
    check_terms(fit)?;
    let intercept = match fit.design {
        LinearDesign::WithIntercept if fit.names[0] == "intercept" => true,
        LinearDesign::ThroughOrigin => false,
        _ => {
            return Err(invalid(
                "absorbed and instrumented designs need their own projection and sample information",
            ));
        }
    };
    let (n, k) = (fit.n_obs, fit.names.len());
    let p = k - usize::from(intercept);
    if fit.rank != k
        || fit.residual_df == 0
        || k.checked_add(fit.residual_df) != Some(n)
        || fit.reference_df >= n
        || fit.residuals.len() != n
        || fit.rows.len() != n
        || fit.rows.windows(2).any(|w| w[0] >= w[1])
        || y.len() != n
        || fit.weighted != weights.is_some()
        || weights.is_some_and(|v| v.len() != n || v.iter().any(|&w| !w.is_finite() || w <= 0.))
        || !fit.cutoff.is_finite()
        || fit.cutoff < 0.
        || fit.covariance.len() != k
        || fit.covariance.iter().any(|row| row.len() != k)
    {
        return Err(invalid(
            "incompatible linear design, weights, degrees of freedom or retained rows",
        ));
    }
    out.n_obs = n;
    out.terms = fit.names.clone();
    out.equations = vec![response.into()];
    let future = predictions(predict, p);
    out.check_size(future)?;
    crate::check_finite(y)?;
    crate::check_finite(fit.covariance.iter().flatten())?;
    let design = regression::design(x, n, p, intercept)?;
    let fitted = regression::fitted(&design, &fit.coefficients)?;
    for ((&a, &b), &e) in y.iter().zip(&fitted).zip(&fit.residuals) {
        consistent(a, b + e, b.abs().max(e.abs()))?;
    }
    let w = |i: usize| weights.map_or(1., |v| v[i]);
    if let Some(weights) = weights {
        // A detached fit stores the residuals but only a flag for weights.
        // Compatible analytic weights must yield zero weighted scores.
        for j in 0..k {
            let wx = |i: usize| weights[i] * design[i * k + j];
            let score = neumaier_sum((0..n).map(|i| wx(i) * fit.residuals[i]))?;
            let scale =
                neumaier_sum((0..n).map(|i| wx(i).abs() * y[i].abs().max(fitted[i].abs())))?;
            consistent(score, 0., scale)?;
        }
    }
    let center = if intercept {
        neumaier_sum((0..n).map(|i| w(i) * y[i]))? / neumaier_sum((0..n).map(w))?
    } else {
        0.
    };
    let rss = neumaier_sum((0..n).map(|i| w(i) * fit.residuals[i] * fit.residuals[i]))?;
    consistent(
        fit.rss,
        neumaier_sum(fit.residuals.iter().map(|v| v * v))?,
        0.,
    )?;
    let null = neumaier_sum((0..n).map(|i| w(i) * (y[i] - center) * (y[i] - center)))?;
    let log_weights = neumaier_sum((0..n).map(|i| log(w(i))))?;
    if !fit.negligible_residuals {
        out.log_likelihood = gaussian(rss, n, log_weights)?;
    }
    out.null_log_likelihood = gaussian(null, n, log_weights)?;
    if null > 0. {
        out.r_squared = Some(finite(1. - rss / null)?);
    }
    out.criteria(k + 1)?;
    out.rank = Some(k);
    out.residual_df = Some(fit.residual_df);
    out.reference_df = Some(fit.reference_df);
    out.cutoff = Some(fit.cutoff);
    out.rows = fit.rows.clone();
    out.design = Some(design.into_owned());
    out.weights = weights.map(<[f64]>::to_vec);
    out.response = Some(y.to_vec());
    out.fitted = Some(fitted);
    out.residuals = Some(fit.residuals.clone());
    out.warnings = fit.warnings.clone();
    let level = out.coefficient_level()?;
    let critical = t_critical(level, fit.reference_df)?;
    out.critical = Some(critical);
    for (i, term) in fit.names.iter().enumerate() {
        let estimate = fit.coefficients[i];
        let se = fit.std_errors[i];
        consistent(fit.covariance[i][i].sqrt(), se, 0.)?;
        let (lower, upper) = if fit.lower[i].is_none() || level.to_bits() == fit.level.to_bits() {
            (fit.lower[i], fit.upper[i])
        } else {
            bounds(estimate, se, critical)?
        };
        out.coefficients.push(ReportedCoefficient {
            equation: response.into(),
            term: term.clone(),
            estimate,
            std_error: Some(se),
            statistic: fit.statistics[i],
            p_value: fit.p_values[i],
            lower,
            upper,
        });
    }
    if fit.lower.iter().all(Option::is_none) {
        out.coefficient_band = ReportBand::Unavailable;
    }
    out.prediction_band = ReportBand::Unavailable;
    if let Some(data) = predict {
        let pred = crate::predict(fit, data, &fit.names[k - p..])?;
        let q = t_critical(out.coverage(future)?, fit.reference_df)?;
        out.prediction_band = ReportBand::Confidence;
        for (i, (&value, &se)) in pred.mean.iter().zip(&pred.std_errors).enumerate() {
            let (lower, upper) = bounds(value, se, q)?;
            out.predictions.push(ReportedPrediction {
                equation: response.into(),
                step: i + 1,
                estimate: Some(value),
                std_error: Some(se),
                lower,
                upper,
            });
        }
    }
    Ok(format!(
        "Linear {:?}, {:?} covariance, weighted {}, reference df {}, original level {}",
        fit.design, fit.method, fit.weighted, fit.reference_df, fit.level
    ))
}

pub(super) fn logit(
    out: &mut ReportFit,
    fit: &LogitFit,
    x: &[f64],
    y: &[f64],
    response: &str,
    predict: Option<&[f64]>,
) -> Result<String> {
    let n = fit.n_obs;
    let k = fit.names.len();
    if k == 0 || y.len() != n || y.iter().any(|&v| v != 0. && v.to_bits() != 1f64.to_bits()) {
        return Err(invalid(
            "logit needs aligned binary outcomes and named coefficients",
        ));
    }
    let offset = usize::from(fit.intercept);
    let names = &fit.names[offset..];
    out.n_obs = n;
    out.terms = fit.names.clone();
    out.equations = vec![response.into()];
    out.check_size(predictions(predict, names.len()))?;
    let design = regression::design(x, n, names.len(), fit.intercept)?;
    let fitted = crate::predict_logit(fit, x, names)?;
    let eta = regression::fitted(&design, &fit.coefficients)?;
    consistent(fit.log_likelihood, -regression::logit::loss(&eta, y)?, 0.)?;
    for (i, &value) in fit.probabilities.iter().enumerate() {
        consistent(value, fitted[if names.is_empty() { 0 } else { i }], 1.)?;
    }
    let count = neumaier_sum(y.iter().copied())?;
    let p = if fit.intercept { count / n as f64 } else { 0.5 };
    if p > 0. && p < 1. {
        out.null_log_likelihood = Some(finite(count * log(p) + (n as f64 - count) * log1p(-p))?);
    }
    out.log_likelihood = Some(fit.log_likelihood);
    let critical = crate::normal_critical(out.coefficient_level()?)?;
    if fit.std_errors.is_some() {
        out.rank = Some(k);
        out.residual_df = Some(n - k);
        out.critical = Some(critical);
        out.criteria(k)?;
    } else {
        out.coefficient_band = ReportBand::Unavailable;
        out.warnings.push(
            "Ridge logit has no stored coefficient inference or effective degrees of freedom."
                .into(),
        );
    }
    out.rows = (0..n).collect();
    out.design = Some(design.into_owned());
    out.response = Some(y.to_vec());
    out.fitted = Some(fit.probabilities.clone());
    out.residuals = Some(
        y.iter()
            .zip(&fit.probabilities)
            .map(|(a, b)| a - b)
            .collect(),
    );
    for (i, term) in fit.names.iter().enumerate() {
        out.coefficients.push(normal_row(
            response,
            term,
            fit.coefficients[i],
            fit.std_errors.as_ref().map(|v| v[i]),
            critical,
        )?);
    }
    out.prediction_band = ReportBand::Unavailable;
    if let Some(data) = predict {
        let predicted = crate::predict_logit(fit, data, names)?;
        out.warnings
            .push("Logit stores no joint coefficient covariance for probability intervals.".into());
        for (i, value) in predicted.into_iter().enumerate() {
            out.predictions.push(ReportedPrediction {
                equation: response.into(),
                step: i + 1,
                estimate: Some(value),
                std_error: None,
                lower: None,
                upper: None,
            });
        }
    }
    Ok(format!(
        "Binary logit, intercept {}, ridge {}, {} Fisher iterations",
        fit.intercept, fit.ridge, fit.iterations
    ))
}
