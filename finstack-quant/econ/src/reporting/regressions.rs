//! Recover regression samples and inference in original response units.
//!
//! Linear and binary fits use the supplied estimation rows. Structural IV
//! and absorbed models rebuild the retained sample so any pruned rows stay
//! out of the design and the fitted values include absorbed effects.

use super::{estimates::*, types::*};
use crate::{
    FeSpec, IvSpec, LinearDesign, LinearFit, LogitFit, PanelSummary,
    regression::{self, report::check_terms},
};
use finstack_quant_core::{
    Result,
    math::{
        elementary::{log, log1p},
        stats::mean,
        summation::{ScaledSumOfSquares, neumaier_sum},
    },
};

fn predictions(data: Option<&[f64]>, p: usize) -> usize {
    data.map_or(0, |x| x.len().checked_div(p).unwrap_or(1))
}
fn gaussian(norm: f64, n: usize, log_weights: f64) -> Result<Option<f64>> {
    if norm == 0. {
        return Ok(None);
    }
    Ok(Some(finite(
        0.5 * (log_weights
            - n as f64 * (1. + log(std::f64::consts::TAU) + 2. * log(norm) - log(n as f64))),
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
    // Detached fits carry only a flag for weighting. Verify that the supplied
    // sample gives the same solution, including the original unweighted RSS.
    let solution = regression::linear::solve(x, y, p, intercept, weights)?;
    for (&stored, &value) in fit.coefficients.iter().zip(solution.coefficients()) {
        consistent(stored, value, 0.)?;
    }
    consistent(fit.rss, solution.rss()?, 0.)?;
    out.r_squared = solution.r_squared();

    // Rescaling every analytic weight by a common factor leaves the full
    // Gaussian likelihood unchanged. Use the solver's relative weights.
    let max_weight = weights.map_or(1., crate::max_abs);
    let w = |i: usize| weights.map_or(1., |v| v[i] / max_weight);
    let center = if intercept {
        neumaier_sum((0..n).map(|i| w(i) * y[i]))? / neumaier_sum((0..n).map(w))?
    } else {
        0.
    };
    let residual_norm =
        ScaledSumOfSquares::try_from_iter((0..n).map(|i| w(i).sqrt() * fit.residuals[i]))?
            .norm()?;
    let null_norm =
        ScaledSumOfSquares::try_from_iter((0..n).map(|i| w(i).sqrt() * (y[i] - center)))?.norm()?;
    let log_weights = neumaier_sum((0..n).map(|i| log(w(i))))?;
    gaussian_diagnostics(out, fit, residual_norm, null_norm, log_weights)?;
    out.design = Some(design.into_owned());
    out.weights = weights.map(<[f64]>::to_vec);
    out.response = Some(y.to_vec());
    out.fitted = Some(fitted);
    linear_inference(out, fit, response)?;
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

fn gaussian_diagnostics(
    out: &mut ReportFit,
    fit: &LinearFit,
    residual_norm: f64,
    null_norm: f64,
    log_weights: f64,
) -> Result<()> {
    let n = fit.n_obs;
    if !fit.negligible_residuals {
        out.log_likelihood = gaussian(residual_norm, n, log_weights)?;
    }
    out.null_log_likelihood = gaussian(null_norm, n, log_weights)?;
    out.criteria(fit.rank + 1)
}

fn linear_inference(out: &mut ReportFit, fit: &LinearFit, response: &str) -> Result<()> {
    out.rank = Some(fit.rank);
    out.residual_df = Some(fit.residual_df);
    out.reference_df = Some(fit.reference_df);
    out.cutoff = Some(fit.cutoff);
    out.rows = fit.rows.clone();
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
    Ok(())
}

// IV and absorbed estimates store structural residuals on the retained sample.
// Subtracting these from the original outcome includes absorbed effects and
// avoids replacing the observed treatment with its first-stage projection.
fn structural_sample(
    out: &mut ReportFit,
    fit: &LinearFit,
    y: &[f64],
    response: &str,
) -> Result<Vec<f64>> {
    out.n_obs = fit.n_obs;
    out.terms = fit.names.clone();
    out.equations = vec![response.into()];
    out.check_size(0)?;
    linear_inference(out, fit, response)?;
    let observed: Vec<_> = fit.rows.iter().map(|&i| y[i]).collect();
    out.fitted = Some(
        observed
            .iter()
            .zip(&fit.residuals)
            .map(|(a, e)| finite(a - e))
            .collect::<Result<_>>()?,
    );
    Ok(observed)
}

fn panel_details(panel: &PanelSummary) -> String {
    format!(
        "{} entities, {} periods, time effects {}, absorbed rank {}, {} singleton rows removed",
        panel.entities,
        panel.periods,
        panel.time_effects,
        panel.absorbed_rank,
        panel.singleton_rows.len()
    )
}

pub(super) fn fixed_effects(
    out: &mut ReportFit,
    spec: &FeSpec,
    x: &[f64],
    y: &[f64],
    response: &str,
) -> Result<String> {
    let result = crate::fixed_effects(x, y, spec)?;
    let fit = &result.fit;
    let retained = structural_sample(out, fit, y, response)?;
    let k = fit.names.len();
    out.design = Some(
        fit.rows
            .iter()
            .flat_map(|&i| x[i * k..(i + 1) * k].iter().copied())
            .collect(),
    );
    // The intercept-only comparison and R² refer to the full dummy model.
    let center = mean(&retained)?.ok_or_else(|| invalid("empty retained panel"))?;
    let null_norm =
        ScaledSumOfSquares::try_from_iter(retained.iter().map(|a| a - center))?.norm()?;
    let residual_norm = fit.rss.sqrt();
    if null_norm > 0. {
        let relative = residual_norm / null_norm;
        out.r_squared = Some(finite((1. - relative) * (1. + relative))?);
    }
    gaussian_diagnostics(out, fit, residual_norm, null_norm, 0.)?;
    out.response = Some(retained);
    Ok(format!(
        "Fixed effects, {}, {:?} covariance, overall R² including effects",
        panel_details(&result.panel),
        fit.method
    ))
}

pub(super) fn iv(
    out: &mut ReportFit,
    spec: &IvSpec,
    controls: &[f64],
    y: &[f64],
    treatment: &[f64],
    instruments: &[f64],
    response: &str,
) -> Result<String> {
    let result = crate::iv(controls, y, treatment, instruments, spec)?;
    let fit = &result.fit;
    out.response = Some(structural_sample(out, fit, y, response)?);
    let p = spec.controls.len();
    let mut design = Vec::with_capacity(fit.n_obs * fit.names.len());
    for &i in &fit.rows {
        if spec.intercept {
            design.push(1.);
        }
        design.extend_from_slice(&controls[i * p..(i + 1) * p]);
        design.push(treatment[i]);
    }
    out.design = Some(design);
    let test = result.first_stage;
    let relevance = match (test.statistic, test.p_value) {
        (Some(stat), Some(p)) => match test.denominator_df {
            Some(df) => format!("F({}, {df}) = {stat}, p = {p}", test.df),
            None => format!("Wald chi-square({}) = {stat}, p = {p}", test.df),
        },
        _ => {
            let reason = test
                .unavailable
                .as_deref()
                .unwrap_or("unresolved instrument covariance");
            out.warnings
                .push(format!("First-stage test unavailable: {reason}."));
            "test unavailable".to_owned()
        }
    };
    out.warnings.push("Conventional IV coefficient intervals can be unreliable with weak instruments. Use Anderson–Rubin inference for a proposed treatment effect.".into());
    let sample = result
        .panel
        .as_ref()
        .map_or_else(|| "cross section".into(), panel_details);
    Ok(format!(
        "Two-stage least squares, {sample}, {:?} covariance, {} excluded instruments, first-stage partial R² = {}, {relevance}",
        fit.method,
        spec.instruments.len(),
        result.partial_r_squared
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
