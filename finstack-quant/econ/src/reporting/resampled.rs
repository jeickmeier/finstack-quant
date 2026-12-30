//! Reports for fits retaining marginal pairs-bootstrap summaries.
//!
//! Only stored pointwise percentiles can be reproduced from summaries.
//! Cross-term dependence and alternate quantiles cannot be inferred from
//! the reported endpoints.

use super::{estimates::*, types::*};
use crate::{BootstrapFit, QuantileFit, RobustFit};
use finstack_quant_core::Result;

fn intervals(out: &mut ReportFit, summary: Option<&BootstrapFit>) -> Result<()> {
    out.coefficient_band = ReportBand::Unavailable;
    out.prediction_band = ReportBand::Unavailable;
    let Some(b) = summary else {
        return Ok(());
    };
    if b.level.to_bits() != out.level.to_bits() || out.simultaneous {
        return Err(invalid(
            "stored bootstrap percentiles require the original pointwise level",
        ));
    }
    if b.replications < 2
        || b.successful.len() != b.replications
        || b.failed != b.successful.iter().filter(|&&s| !s).count()
        || b.cluster_count.is_some_and(|n| n < 2 || n > out.n_obs)
    {
        return Err(invalid(
            "inconsistent bootstrap draw statuses or cluster count",
        ));
    }
    out.warnings.extend(b.warnings.iter().cloned());
    let suppressed = b.failed > b.replications / 20 || b.replications - b.failed < 2;
    let n = out.coefficients.len();
    match (&b.std_errors, &b.lower, &b.upper) {
        (None, None, None) if suppressed => {}
        (Some(se), Some(lower), Some(upper))
            if !suppressed && se.len() == n && lower.len() == n && upper.len() == n =>
        {
            out.coefficient_band = ReportBand::Percentile;
            for (i, row) in out.coefficients.iter_mut().enumerate() {
                row.std_error = Some(se[i]);
                row.lower = Some(lower[i]);
                row.upper = Some(upper[i]);
            }
        }
        _ => return Err(invalid("inconsistent bootstrap coefficient summary")),
    }
    Ok(())
}

fn slopes<'a>(
    out: &mut ReportFit,
    terms: &'a [String],
    intercept: bool,
    predict: Option<&[f64]>,
) -> Result<&'a [String]> {
    out.terms = terms.to_vec();
    let offset = usize::from(intercept);
    if terms.is_empty() || out.n_obs <= terms.len() || (intercept && terms[0] != "intercept") {
        return Err(invalid("invalid fitted terms or sample size"));
    }
    let names = &terms[offset..];
    let rows = predict.map_or(0, |x| x.len().checked_div(names.len()).unwrap_or(1));
    out.check_size(rows.saturating_mul(out.equations.len()))?;
    out.rows = (0..out.n_obs).collect();
    Ok(names)
}

fn point(equation: &str, i: usize, value: f64) -> ReportedPrediction {
    ReportedPrediction {
        equation: equation.into(),
        step: i + 1,
        estimate: Some(value),
        std_error: None,
        lower: None,
        upper: None,
    }
}

pub(super) fn robust(
    out: &mut ReportFit,
    fit: &RobustFit,
    response: &str,
    predict: Option<&[f64]>,
) -> Result<String> {
    out.n_obs = fit.n_obs;
    out.equations = vec![response.into()];
    let names = slopes(out, &fit.names, fit.intercept, predict)?;
    if fit.coefficients.len() != fit.names.len()
        || fit.fitted.len() != fit.n_obs
        || fit.residuals.len() != fit.n_obs
        || fit.weights.len() != fit.n_obs
        || fit.weights.iter().any(|&w| !(w > 0. && w <= 1.))
        || !fit.scale.is_finite()
        || fit.scale <= 0.
        || fit.iterations == 0
    {
        return Err(invalid(
            "inconsistent robust regression axes, weights or scale",
        ));
    }
    crate::check_finite(&fit.fitted)?;
    crate::check_finite(&fit.residuals)?;
    out.fitted = Some(fit.fitted.clone());
    out.residuals = Some(fit.residuals.clone());
    out.residual_df = Some(out.n_obs - fit.names.len());
    for (term, &beta) in fit.names.iter().zip(&fit.coefficients) {
        out.coefficients
            .push(normal_row(response, term, beta, None, 0.)?);
    }
    intervals(out, fit.uncertainty.as_ref())?;
    if let Some(x) = predict {
        let values = crate::predict_robust(fit, x, names)?;
        out.predictions = values
            .into_iter()
            .enumerate()
            .map(|(i, y)| point(response, i, y))
            .collect();
    }
    Ok(format!(
        "Huber regression, scale {}, {} iterations, pairs-bootstrap seed {:?}",
        fit.scale,
        fit.iterations,
        fit.uncertainty.as_ref().map(|b| b.seed)
    ))
}

pub(super) fn quantile(
    out: &mut ReportFit,
    fit: &QuantileFit,
    response: &str,
    predict: Option<&[f64]>,
) -> Result<String> {
    let q = fit.quantiles.len();
    if q == 0
        || response.trim().is_empty()
        || fit.quantiles.iter().any(|&v| !(0. < v && v < 1.))
        || fit.quantiles.windows(2).any(|pair| pair[0] >= pair[1])
        || fit.coefficients.len() != q
        || fit
            .coefficients
            .iter()
            .any(|row| row.len() != fit.names.len())
        || fit.fitted.len() != q
        || fit.residuals.len() != q
        || fit
            .fitted
            .iter()
            .chain(&fit.residuals)
            .any(|row| row.len() != fit.n_obs)
    {
        return Err(invalid("inconsistent conditional quantile axes"));
    }
    crate::check_workspace(q.saturating_mul(response.len().saturating_add(32)))?;
    out.n_obs = fit.n_obs;
    out.equations = fit
        .quantiles
        .iter()
        .map(|p| format!("{response} [q={p}]"))
        .collect();
    let names = slopes(out, &fit.names, fit.intercept, predict)?;
    for (equation, values) in out.equations.iter().zip(&fit.coefficients) {
        for (term, &value) in fit.names.iter().zip(values) {
            out.coefficients
                .push(normal_row(equation, term, value, None, 0.)?);
        }
    }
    intervals(out, fit.uncertainty.as_ref())?;
    let mut fitted = Vec::with_capacity(q * fit.n_obs);
    let mut residuals = Vec::with_capacity(q * fit.n_obs);
    for i in 0..fit.n_obs {
        for j in 0..q {
            let yhat = fit.fitted[j][i];
            let e = fit.residuals[j][i];
            consistent(
                yhat + e,
                fit.fitted[0][i] + fit.residuals[0][i],
                yhat.abs().max(e.abs()).max(fit.fitted[0][i].abs()),
            )?;
            fitted.push(yhat);
            residuals.push(e);
        }
    }
    out.fitted = Some(fitted);
    out.residuals = Some(residuals);
    if fit.crossings > 0 {
        out.warnings.push(format!(
            "{} adjacent training quantiles cross.",
            fit.crossings
        ));
    }
    if let Some(x) = predict {
        let pred = crate::predict_quantile(fit, x, names)?;
        if pred.crossings > 0 {
            out.warnings.push(format!(
                "{} adjacent predicted quantiles cross.",
                pred.crossings
            ));
        }
        for (i, _) in pred.predictions[0].iter().enumerate() {
            for (equation, path) in out.equations.iter().zip(&pred.predictions) {
                out.predictions.push(point(equation, i, path[i]));
            }
        }
    }
    Ok(format!(
        "Conditional quantiles {:?}, pairs-bootstrap seed {:?}",
        fit.quantiles,
        fit.uncertainty.as_ref().map(|b| b.seed)
    ))
}
