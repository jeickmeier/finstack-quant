//! Measurement equations, state-specific regressions and principal axes.
//!
//! Measurement reports retain dates with gaps and display fixed loadings.
//! State regressions and principal component loadings supply point estimates
//! without a common coefficient covariance for interval construction.

use super::{estimates::*, types::*};
use crate::{KalmanFit, KalmanSpec, LinearStateSpec, PcaFit, RegimeFit};
use finstack_quant_core::Result;

pub(super) fn kalman(
    out: &mut ReportFit,
    spec: &KalmanSpec,
    y: &[Option<f64>],
    names: &[String],
    states: &[String],
) -> Result<String> {
    let fit = crate::kalman(y, spec)?;
    measurements(out, spec, &fit, names, states)?;
    Ok(format!(
        "Kalman filter, {} observed cells, explicit initial moments",
        fit.observed
    ))
}

pub(super) fn linear_state(
    out: &mut ReportFit,
    spec: &LinearStateSpec,
    names: &[String],
    states: &[String],
) -> Result<String> {
    if spec.observation_path.is_some() {
        return Err(invalid(
            "a single measurement table requires fixed observation loadings",
        ));
    }
    let fit = crate::linear_states(spec)?;
    measurements(out, &spec.system, &fit.states, names, states)?;
    out.fitted = Some(fit.smoothed_signal);
    out.warnings.push(
        "Fitted values are full-sample smoothed signals excluding measurement shocks.".into(),
    );
    Ok(format!(
        "Linear states, {:?} initialization, {} likelihood terms, measurement regularization {}",
        fit.initialization, fit.likelihood_terms, spec.regularization
    ))
}

fn measurements(
    out: &mut ReportFit,
    spec: &KalmanSpec,
    fit: &KalmanFit,
    names: &[String],
    states: &[String],
) -> Result<()> {
    if fit.series != names.len() || fit.states != states.len() {
        return Err(invalid("expected one name per measurement and per state"));
    }
    out.equations = names.to_vec();
    out.terms = crate::with_intercept_name(states, true);
    out.n_obs = fit.periods;
    out.horizon = spec.horizon;
    out.check_size(fit.forecast_mean.len())?;
    out.rows = (0..fit.periods).collect();
    out.log_likelihood = Some(finite(fit.log_likelihood)?);
    out.coefficient_band = ReportBand::Unavailable;
    out.warnings.push(format!(
        "Fixed measurement intercepts and loadings. Rows count calendar dates, including gaps ({} observed cells).",
        fit.observed
    ));
    for ((name, offset), row) in names
        .iter()
        .zip(&spec.observation_offset)
        .zip(spec.observation.chunks_exact(fit.states))
    {
        for (term, &value) in out.terms.iter().zip(std::iter::once(offset).chain(row)) {
            out.coefficients
                .push(normal_row(name, term, value, None, 0.)?);
        }
    }
    if out.horizon == 0 {
        return point_only(out);
    }
    out.prediction_band = ReportBand::Prediction;
    let critical = crate::normal_critical(out.coverage(fit.forecast_mean.len())?)?;
    let m = fit.series;
    for (t, means) in fit.forecast_mean.chunks_exact(m).enumerate() {
        for (j, &estimate) in means.iter().enumerate() {
            let se = finite(fit.forecast_covariance[(t * m + j) * m + j].sqrt())?;
            let (lower, upper) = bounds(estimate, se, critical)?;
            out.predictions.push(ReportedPrediction {
                equation: names[j].clone(),
                step: t + 1,
                estimate: Some(estimate),
                std_error: Some(se),
                lower,
                upper,
            });
        }
    }
    Ok(())
}

fn point_only(out: &mut ReportFit) -> Result<()> {
    if out.simultaneous {
        return Err(invalid(
            "simultaneous coverage requires supported intervals",
        ));
    }
    out.coefficient_band = ReportBand::Unavailable;
    out.prediction_band = ReportBand::Unavailable;
    Ok(())
}

fn point_estimates(out: &mut ReportFit, estimates: &[Vec<f64>]) -> Result<()> {
    for (name, row) in out.equations.iter().zip(estimates) {
        for (term, &value) in out.terms.iter().zip(row) {
            out.coefficients
                .push(normal_row(name, term, value, None, 0.)?);
        }
    }
    Ok(())
}

pub(super) fn regime(out: &mut ReportFit, fit: &RegimeFit, response: &str) -> Result<String> {
    point_only(out)?;
    // Two regressions (each including an intercept), two variances and two
    // free transition probabilities. The initial probabilities are stationary.
    let parameters = fit.terms.len().saturating_mul(2).saturating_add(4);
    out.n_obs = fit.train_rows.saturating_sub(fit.first);
    if response.trim().is_empty()
        || fit.terms.first().map(String::as_str) != Some("intercept")
        || fit.first >= fit.terms.len()
        || fit.coefficients.iter().any(|b| b.len() != fit.terms.len())
        || out.n_obs < parameters.max(8)
        || fit.filtered.len() < out.n_obs
        || fit.filtered.len() != fit.predicted.len()
        || fit.filtered.len() != fit.smoothed.len()
        || fit.means.iter().any(|v| !v.is_finite())
        || fit.means[0] > fit.means[1]
        || fit.variances.iter().any(|v| !v.is_finite() || *v <= 0.)
    {
        return Err(invalid("inconsistent regime equations or training sample"));
    }
    for &[a, b] in fit
        .transition
        .iter()
        .chain(&fit.predicted)
        .chain(&fit.filtered)
        .chain(&fit.smoothed)
    {
        if !(0.0..=1.0).contains(&a) || !(0.0..=1.0).contains(&b) {
            return Err(invalid("invalid regime probabilities"));
        }
        consistent(a + b, 1., 1.)?;
    }
    out.equations = (1..=2).map(|i| format!("{response} [state {i}]")).collect();
    out.terms = fit.terms.clone();
    out.check_size(0)?;
    out.rows = (fit.first..fit.train_rows).collect();
    out.log_likelihood = Some(finite(fit.log_likelihood)?);
    out.criteria(parameters)?;
    point_estimates(out, &fit.coefficients)?;
    out.warnings.push("State regressions in training-mean order. Coefficient uncertainty unavailable. Likelihood and criteria exclude lag history and holdout dates.".into());
    Ok(format!(
        "Two-state Gaussian regression, {} lag dates, {} likelihood parameters",
        fit.first, parameters
    ))
}

pub(super) fn pca(out: &mut ReportFit, fit: &PcaFit) -> Result<String> {
    point_only(out)?;
    if fit.components > fit.names.len()
        || fit.scores.len() != fit.n_obs
        || fit.scores.iter().any(|row| row.len() != fit.components)
    {
        return Err(invalid("inconsistent PCA score dimensions"));
    }
    out.equations = fit.names.clone();
    out.terms = (1..=fit.components).map(|i| format!("PC{i}")).collect();
    out.n_obs = fit.n_obs;
    out.check_size(0)?;
    // Reconstruction validates the original fit and reverses its frozen
    // centering and scaling. A raw score-loading product is in PCA units.
    let scores = fit.scores.iter().flatten().copied().collect::<Vec<_>>();
    let reconstructed = crate::reconstruct_pca(fit, &scores)?;
    out.rank = Some(fit.components);
    out.rows = (0..fit.n_obs).collect();
    out.design = Some(scores);
    out.fitted = Some(reconstructed.into_iter().flatten().collect());
    out.residuals = Some(fit.residuals.iter().flatten().copied().collect());
    point_estimates(out, &fit.loadings)?;
    let scale = if fit.standardize {
        "standardized"
    } else {
        "centered"
    };
    out.warnings.push(format!("Principal axes of {scale} data, without loading intervals. Design columns are scores. Reconstructions and residuals use original units."));
    Ok(format!(
        "PCA, {scale}, {} retained components of rank {}",
        fit.components, fit.rank
    ))
}
