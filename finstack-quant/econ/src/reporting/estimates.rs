//! Resolve per-field display overrides and dispatch to model-specific reports.
//!
//! Term reordering moves the corresponding design columns with coefficients.
//! Coverage adjustments apply within a table and preserve the distinction
//! between inference for a mean and prediction of future observations.

use super::{
    distribution, forecasts, regressions, render, resampled, series, states, systems, types::*,
};
use finstack_quant_core::{
    Error, Result,
    math::{
        elementary::log,
        special_functions::{norm_cdf, student_t_inv_cdf},
    },
};

pub(super) fn invalid(s: &str) -> Error {
    Error::Validation(format!("Model report: {s}"))
}
pub(super) fn finite(x: f64) -> Result<f64> {
    crate::ensure_finite_computation(x, "Model report exceeds finite numerical range")
}

impl ReportSpec {
    fn resolved(&self) -> ReportOptions {
        let empty = ReportOptions::default();
        let outer = self.options.as_ref().unwrap_or(&empty);
        let inner = self.scope.as_ref().unwrap_or(&empty);
        ReportOptions {
            level: inner.level.or(outer.level),
            terms: inner.terms.as_ref().or(outer.terms.as_ref()).cloned(),
            digits: inner.digits.or(outer.digits),
            simultaneous: inner.simultaneous.or(outer.simultaneous),
            replication: inner.replication.or(outer.replication),
            log: inner.log.or(outer.log),
        }
    }
}

/// Produce named, full-precision model tables and escaped presentation formats.
///
/// The fit determines which post-estimation operations are available. New
/// linear rows receive conditional mean confidence bounds. VAR predictions
/// include future innovations. Bayesian forecasts use their original
/// predictive quantiles or retained draws. Explicitly requesting simultaneous
/// coverage applies Bonferroni separately within each table. Presentation
/// options are resolved without mutating either the fit or global state.
///
/// # Arguments
///
/// * `spec` - Build a [`crate::ReportSpec`] around the [`crate::ReportModel`]
///   variant for the estimator. For a fit paired with data, preserve
///   the original row and predictor order, outcome units and any weights.
///   Supply new predictor rows in that same column order. IV, fixed effects,
///   count, censored, categorical, ARDL, SARIMA and state-space models
///   are evaluated from the supplied specifications. IV and fixed-effects
///   reports include structural fitted values on retained rows. Enable
///   replication for IV first-stage diagnostics. Call-local `scope` fields
///   override individual [`crate::ReportOptions`] settings. Coverage is a
///   decimal probability strictly between zero and one. Defaults are the
///   original coverage for linear, IV, fixed effects, bootstrap and SARIMA
///   fits, 90% for other micro models, 80% for Bayesian VAR and 68% otherwise.
///   Stored bootstrap intervals require their original pointwise probability.
///
/// # Returns
///
/// A [`crate::ReportFit`] containing equation-major coefficients,
/// step-major predictions, diagnostics and formatted output. Read
/// `warnings` and both band fields before interpreting missing limits.
/// The two Core table methods retain the numeric values used by the CSV.
///
/// State-space reports count all calendar dates, including gaps. They
/// require fixed measurement loadings and a positive forecast horizon
/// for simultaneous coverage. Regime and PCA reports only give point
/// estimates. A linear state report's fitted signal uses later observations
/// and is unsuitable as a real-time forecast.
///
/// # Examples
///
/// Report the fitted equation and a new conditional mean separately.
///
/// ```
/// use finstack_quant_econ::{Covariance, LinearSpec, ReportModel, ReportSpec, linear, report};
/// # fn main() -> finstack_quant_core::Result<()> {
/// let x = vec![1., 2., 3., 4., 5.];
/// let y = vec![3., 5., 4., 8., 9.];
/// let fit = linear(&x, &y, &LinearSpec {
///     names: vec!["orders".into()], intercept: true,
///     covariance: Covariance::Classical, level: 0.95,
///     weights: None, periods: None, clusters: None, other_clusters: None,
/// })?;
/// let result = report(&ReportSpec {
///     model: ReportModel::Linear {
///         fit: Box::new(fit), x, y, response: "sales".into(),
///         weights: None, predict: Some(vec![6.]),
///     },
///     options: None, scope: None,
/// })?;
/// assert_eq!(result.to_table()?.get_row_count(), 2);
/// assert_eq!(result.to_prediction_table()?.get_row_count(), 1);
/// assert_eq!(result.predictions[0].step, 1);
/// # Ok(())
/// # }
/// ```
///
/// # Errors
///
/// Rejects inconsistent estimation samples, unsupported operations, malformed
/// intervals or permutations, insufficient draws, excessive work or storage
/// and unrepresentable likelihoods, endpoints or exports. Estimator failures
/// preserve the Core error variant. The caller can distinguish invalid inputs
/// from numerical failures even when the report adds model context.
///
/// # References
///
/// Dunn (1961), [Multiple Comparisons among Means](https://doi.org/10.1080/01621459.1961.10482090),
/// discusses simultaneous intervals for prespecified contrasts. The report
/// applies Bonferroni separately to each supported table. For `m` cells
/// its adjusted marginal level is `1 - (1 - level) / m`. The displayed
/// p-values remain marginal.
pub fn report(spec: &ReportSpec) -> Result<ReportFit> {
    let options = spec.resolved();
    let digits = options.digits.unwrap_or(4);
    if digits > 15 {
        return Err(invalid("presentation digits must be between zero and 15"));
    }
    let (name, level) = match &spec.model {
        ReportModel::Linear { fit, .. } => ("linear", fit.level),
        ReportModel::Iv { spec, .. } => ("iv", spec.level),
        ReportModel::FixedEffects { spec, .. } => ("fixed_effects", spec.level),
        ReportModel::Logit { .. } => ("logit", 0.90),
        ReportModel::Count { .. } => ("count", 0.90),
        ReportModel::Censored { .. } => ("censored", 0.90),
        ReportModel::Choice { .. } => ("choice", 0.90),
        ReportModel::Robust { fit, .. } => {
            ("robust", fit.uncertainty.as_ref().map_or(0.90, |b| b.level))
        }
        ReportModel::Quantile { fit, .. } => (
            "quantile",
            fit.uncertainty.as_ref().map_or(0.90, |b| b.level),
        ),
        ReportModel::Ardl { .. } => ("ardl", 0.68),
        ReportModel::Sarima { spec, .. } => ("sarima", spec.level),
        ReportModel::Kalman { .. } => ("kalman", 0.68),
        ReportModel::LinearState { .. } => ("linear_state", 0.68),
        ReportModel::Regime { .. } => ("regime", 0.68),
        ReportModel::Pca { .. } => ("pca", 0.68),
        ReportModel::Arima { .. } => ("arima", 0.68),
        ReportModel::Garch { .. } => ("garch", 0.68),
        ReportModel::Var { .. } => ("var", 0.68),
        ReportModel::Bvar { .. } => ("bvar", 0.80),
    };
    let mut out = ReportFit {
        model: name.into(),
        level: options.level.unwrap_or(level),
        simultaneous: options.simultaneous.unwrap_or(false),
        ..Default::default()
    };
    crate::check_level(out.level)?;
    let details = match &spec.model {
        ReportModel::Linear {
            fit,
            x,
            y,
            response,
            weights,
            predict,
        } => regressions::linear(
            &mut out,
            fit,
            x,
            y,
            response,
            weights.as_deref(),
            predict.as_deref(),
        ),
        ReportModel::Iv {
            spec,
            controls,
            y,
            treatment,
            instruments,
            response,
        } => regressions::iv(
            &mut out,
            spec,
            controls,
            y,
            treatment,
            instruments,
            response,
        ),
        ReportModel::FixedEffects {
            spec,
            x,
            y,
            response,
        } => regressions::fixed_effects(&mut out, spec, x, y, response),
        ReportModel::Logit {
            fit,
            x,
            y,
            response,
            predict,
        } => regressions::logit(&mut out, fit, x, y, response, predict.as_deref()),
        ReportModel::Count {
            spec,
            response,
            robust,
        } => distribution::count(&mut out, spec, response, *robust),
        ReportModel::Censored { spec, response } => {
            distribution::censored(&mut out, spec, response)
        }
        ReportModel::Choice { spec, response } => distribution::choice(&mut out, spec, response),
        ReportModel::Robust {
            fit,
            response,
            predict,
        } => resampled::robust(&mut out, fit, response, predict.as_deref()),
        ReportModel::Quantile {
            fit,
            response,
            predict,
        } => resampled::quantile(&mut out, fit, response, predict.as_deref()),
        ReportModel::Ardl {
            spec,
            x,
            y,
            periods,
            response,
            predict,
        } => series::ardl(&mut out, spec, x, y, periods, response, predict.as_deref()),
        ReportModel::Sarima { spec, response } => series::sarima(&mut out, spec, response),
        ReportModel::Kalman {
            spec,
            y,
            names,
            states,
        } => states::kalman(&mut out, spec, y, names, states),
        ReportModel::LinearState {
            spec,
            names,
            states,
        } => states::linear_state(&mut out, spec, names, states),
        ReportModel::Regime { fit, response } => states::regime(&mut out, fit, response),
        ReportModel::Pca { fit } => states::pca(&mut out, fit),
        ReportModel::Arima { fit, response } => forecasts::arima(&mut out, fit, response),
        ReportModel::Garch {
            fit,
            response,
            forecast,
        } => forecasts::garch(&mut out, fit, response, forecast),
        ReportModel::Var { fit, x, history } => systems::var(&mut out, fit, x, history.as_deref()),
        ReportModel::Bvar { fit } => systems::bayesian(&mut out, fit),
    }
    .map_err(|e| match e {
        Error::Validation(message) => {
            Error::Validation(format!("{name} post-estimation: {message}"))
        }
        Error::Computation(message) => {
            Error::Computation(format!("{name} post-estimation: {message}"))
        }
        other => other,
    })?;
    if let Some(terms) = options.terms {
        reorder(&mut out, terms)?;
    }
    if options.replication.unwrap_or(false) {
        out.replication = Some(format!(
            "finstack-quant-econ {} · {details}",
            env!("CARGO_PKG_VERSION")
        ));
    }
    if options.log.unwrap_or(false) {
        out.log.push(format!(
            "{name} used {} rows and {} terms at level {}",
            out.n_obs,
            out.terms.len(),
            out.level
        ));
        out.log.extend(out.warnings.iter().cloned());
    }
    render::export(&mut out, digits)?;
    Ok(out)
}

fn reorder(out: &mut ReportFit, terms: Vec<String>) -> Result<()> {
    let k = out.terms.len();
    crate::check_names(&terms, false)?;
    if terms.len() != k {
        return Err(invalid("term order must include every term once"));
    }
    let order = terms
        .iter()
        .map(|t| {
            out.terms
                .iter()
                .position(|name| name == t)
                .ok_or_else(|| invalid(&format!("unknown term {t}")))
        })
        .collect::<Result<Vec<_>>>()?;
    for block in out.coefficients.chunks_exact_mut(k) {
        let old = block.to_vec();
        for (dst, &j) in block.iter_mut().zip(&order) {
            dst.clone_from(&old[j]);
        }
    }
    if let Some(design) = &mut out.design {
        let mut old = vec![0.; k];
        for row in design.chunks_exact_mut(k) {
            old.copy_from_slice(row);
            for (dst, &j) in row.iter_mut().zip(&order) {
                *dst = old[j];
            }
        }
    }
    out.terms = terms;
    Ok(())
}

impl ReportFit {
    pub(super) fn check_size(&self, predictions: usize) -> Result<()> {
        let m = self.terms.len();
        let k = self.equations.len();
        if m == 0 || k == 0 || self.n_obs == 0 {
            return Err(invalid("empty fit axes"));
        }
        crate::check_names(&self.terms, false)?;
        crate::check_names(&self.equations, false)?;
        let labels = |names: &[String]| names.iter().fold(0usize, |s, v| s.saturating_add(v.len()));
        let count = m.saturating_mul(k).saturating_add(predictions);
        let bytes = labels(&self.terms).saturating_mul(k).saturating_add(
            labels(&self.equations).saturating_mul(m.saturating_add(predictions / k)),
        );
        crate::check_workspace(
            count
                .saturating_mul(1600)
                .saturating_add(bytes.saturating_mul(16))
                .saturating_add(
                    self.n_obs
                        .saturating_mul(m.saturating_add(k.saturating_mul(5)))
                        .saturating_mul(6),
                ),
        )?;
        crate::check_work(
            m.saturating_mul(m).saturating_mul(self.n_obs),
            "Report design",
        )?;
        Ok(())
    }
    pub(super) fn coverage(&self, count: usize) -> Result<f64> {
        let level = if self.simultaneous && count > 1 {
            1. - (1. - self.level) / count as f64
        } else {
            self.level
        };
        crate::check_level(level)?;
        Ok(level)
    }
    pub(super) fn coefficient_level(&self) -> Result<f64> {
        self.coverage(self.terms.len() * self.equations.len())
    }
    pub(super) fn criteria(&mut self, parameters: usize) -> Result<()> {
        if let Some(ll) = self.log_likelihood {
            self.aic = Some(finite(-2. * ll + 2. * parameters as f64)?);
            self.bic = Some(finite(
                -2. * ll + log(self.n_obs as f64) * parameters as f64,
            )?);
        }
        Ok(())
    }
}

pub(super) fn t_critical(level: f64, df: usize) -> Result<f64> {
    Ok(-student_t_inv_cdf((1. - level) * 0.5, df as f64)?)
}
pub(super) fn bounds(value: f64, se: f64, critical: f64) -> Result<(Option<f64>, Option<f64>)> {
    Ok((
        Some(finite(value - critical * se)?),
        Some(finite(value + critical * se)?),
    ))
}
pub(super) fn normal_row(
    equation: &str,
    term: &str,
    estimate: f64,
    se: Option<f64>,
    critical: f64,
) -> Result<ReportedCoefficient> {
    let mut row = ReportedCoefficient {
        equation: equation.into(),
        term: term.into(),
        estimate: finite(estimate)?,
        std_error: se,
        statistic: None,
        p_value: None,
        lower: None,
        upper: None,
    };
    if let Some(s) = se {
        if !s.is_finite() || s <= 0. {
            return Err(invalid("a positive coefficient standard error is required"));
        }
        let z = finite(estimate / s)?;
        row.statistic = Some(z);
        row.p_value = Some(2. * norm_cdf(-z.abs())?);
        (row.lower, row.upper) = bounds(estimate, s, critical)?;
    }
    Ok(row)
}

// Twelve significant digits in published schema examples can perturb
// cancellation residuals. Compare using the scale of the original operands.
pub(super) fn consistent(actual: f64, expected: f64, scale: f64) -> Result<()> {
    if !expected.is_finite()
        || !actual.is_finite()
        || (actual - expected).abs() > 1e-9 * actual.abs().max(expected.abs()).max(scale.abs())
    {
        return Err(invalid("stored fit and supplied estimation rows disagree"));
    }
    Ok(())
}
