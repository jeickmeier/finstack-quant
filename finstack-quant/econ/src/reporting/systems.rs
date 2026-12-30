//! Classical and conjugate Bayesian VAR reporting in the estimator's lag-major layout.
//!
//! A classical forecast may replace the conditioning history. Changing
//! Bayesian coverage requires posterior evidence at the requested resolution.

use super::{estimates::*, types::*};
use crate::{
    BvarFit, VarFit, VarSpec,
    bayesian::log_abs_diag,
    series::var::{forecast_path, lag_design, scaled_innovation_covariance},
};
use finstack_quant_core::{
    Result,
    math::{
        elementary::log,
        stats::{DesignOptions, PreparedDesign, quantile_sorted},
        summation::neumaier_sum,
    },
};
use nalgebra::DMatrix;

fn axes(out: &mut ReportFit, spec: &VarSpec, n: usize, radius: f64) -> Result<(usize, usize)> {
    let k = spec.names.len();
    let m = k
        .saturating_mul(spec.lags)
        .saturating_add(usize::from(spec.intercept));
    if k == 0 || n == 0 || spec.lags == 0 || spec.horizon == 0 || !radius.is_finite() || radius < 0.
    {
        return Err(invalid(
            "VAR requires named series, positive rows, lags and horizon and a valid companion root",
        ));
    }
    crate::check_names(&spec.names, false)?;
    let lengths = spec
        .names
        .iter()
        .fold(0usize, |s, name| s.saturating_add(name.len()));
    crate::check_workspace(lengths.saturating_mul(spec.lags))?;
    crate::check_work(
        k.saturating_pow(3).saturating_mul(spec.horizon),
        "Report covariance",
    )?;
    crate::check_workspace(
        m.saturating_pow(2).saturating_mul(12).saturating_add(
            k.saturating_pow(2)
                .saturating_mul(spec.horizon)
                .saturating_mul(4),
        ),
    )?;
    out.n_obs = n;
    out.equations = spec.names.clone();
    out.horizon = spec.horizon;
    out.spectral_radius = Some(radius);
    if spec.intercept {
        out.terms.push("intercept".into());
    }
    for lag in 1..=spec.lags {
        out.terms
            .extend(spec.names.iter().map(|name| format!("L{lag}.{name}")));
    }
    out.check_size(spec.horizon * k)?;
    if radius >= crate::series::var::ROOT_LIMIT {
        out.warnings
            .push("Companion roots do not verify stationarity.".into());
    }
    Ok((k, m))
}

fn likelihood(cov: &[f64], k: usize, n: usize) -> Result<f64> {
    finstack_quant_core::math::linalg::validate_covariance_matrix(cov, k)?;
    let root = DMatrix::from_row_slice(k, k, cov)
        .cholesky()
        .ok_or_else(|| invalid("singular VAR covariance"))?
        .l();
    finite(
        -0.5 * n as f64
            * (k as f64 * (1. + log(std::f64::consts::TAU)) + 2. * log_abs_diag(&root)?),
    )
}
fn null_likelihood(y: &[f64], spec: &VarSpec, n: usize) -> Result<f64> {
    let k = spec.names.len();
    let mut u = y.to_vec();
    let mut scales = vec![0.0_f64; k];
    for (j, scale) in scales.iter_mut().enumerate() {
        let center = if spec.intercept {
            neumaier_sum(y.chunks_exact(k).map(|r| r[j] / n as f64))?
        } else {
            0.
        };
        for row in u.chunks_exact_mut(k) {
            row[j] -= center;
            *scale = scale.max(row[j].abs());
        }
        if *scale == 0. {
            return Err(invalid("singular VAR null model"));
        }
    }
    likelihood(&scaled_innovation_covariance(&u, k, &scales)?, k, n)
}

pub(super) fn var(
    out: &mut ReportFit,
    fit: &VarFit,
    x: &[f64],
    history: Option<&[f64]>,
) -> Result<String> {
    let spec = &fit.spec;
    let n = fit.n_obs;
    let (k, m) = axes(out, spec, n, fit.spectral_radius)?;
    let width = k * spec.lags;
    let size = k * spec.horizon;
    if n < m + k
        || x.len() != n * k + width
        || fit.coefficients.len() != m * k
        || fit.fitted.len() != n * k
        || fit.innovations.len() != n * k
        || fit.forecasts.len() != size
        || fit.forecast_covariance.len() != size * k
        || fit.covariance.len() != k * k
        || history.is_some_and(|v| v.len() != width)
    {
        return Err(invalid(
            "incompatible VAR fit, input rows or forecast origin",
        ));
    }
    crate::check_finite(
        x.iter()
            .chain(&fit.coefficients)
            .chain(&fit.innovations)
            .chain(&fit.forecasts)
            .chain(&fit.forecast_covariance)
            .chain(history.into_iter().flatten()),
    )?;
    let y = &x[width..];
    let lags = lag_design(x, spec, n);
    let design = crate::regression::design(&lags, n, width, spec.intercept)?;
    let prepared = PreparedDesign::new(
        &lags,
        n,
        width,
        None,
        DesignOptions::core_ols(spec.intercept),
    )?;
    let weights = prepared.coefficient_weights()?;
    let critical = crate::normal_critical(out.coefficient_level()?)?;
    out.critical = Some(critical);
    out.rank = Some(m);
    out.residual_df = Some(n - m);
    out.log_likelihood = Some(likelihood(&fit.covariance, k, n)?);
    for (&a, &b) in fit.covariance.iter().zip(&fit.forecast_covariance) {
        consistent(a, b, 0.)?;
    }
    for block in fit.forecast_covariance.chunks_exact(k * k).skip(1) {
        finstack_quant_core::math::linalg::validate_covariance_matrix(block, k)?;
    }
    out.null_log_likelihood = Some(null_likelihood(y, spec, n)?);
    out.criteria(k * m + k * (k + 1) / 2)?;
    for (i, name) in spec.names.iter().enumerate() {
        let beta = &fit.coefficients[i * m..(i + 1) * m];
        let fitted = crate::regression::fitted(&design, beta)?;
        for (t, &value) in fitted.iter().enumerate() {
            let j = t * k + i;
            consistent(value, fit.fitted[j], y[j])?;
            consistent(y[j], value + fit.innovations[j], value)?;
        }
        let variance = fit.covariance[i * k + i] * (n as f64 / (n - m) as f64);
        for (j, term) in out.terms.iter().enumerate() {
            let w = &weights[j * n..(j + 1) * n];
            let se = (variance * neumaier_sum(w.iter().map(|v| v * v))?).sqrt();
            out.coefficients
                .push(normal_row(name, term, beta[j], Some(se), critical)?);
        }
    }
    out.rows = (spec.lags..spec.lags + n).collect();
    out.design = Some(design.into_owned());
    out.fitted = Some(fit.fitted.clone());
    out.residuals = Some(fit.innovations.clone());
    out.response = Some(y.to_vec());
    let means = if let Some(origin) = history {
        forecast_path(origin, &fit.coefficients, spec, spec.horizon, true, &[])?
    } else {
        fit.forecasts.clone()
    };
    out.prediction_band = ReportBand::Prediction;
    let z = crate::normal_critical(out.coverage(size)?)?;
    for (i, &estimate) in means.iter().enumerate() {
        let j = i % k;
        let se = finite(fit.forecast_covariance[i * k + j].sqrt())?;
        let (lower, upper) = bounds(estimate, se, z)?;
        out.predictions.push(ReportedPrediction {
            equation: spec.names[j].clone(),
            step: i / k + 1,
            estimate: Some(estimate),
            std_error: Some(se),
            lower,
            upper,
        });
    }
    Ok(format!(
        "Gaussian VAR({}), intercept {}, normal coefficient reference with residual df {}, fixed-parameter forecasts, replacement history {}",
        spec.lags,
        spec.intercept,
        n - m,
        history.is_some()
    ))
}

pub(super) fn bayesian(out: &mut ReportFit, fit: &BvarFit) -> Result<String> {
    let spec = &fit.model;
    let (k, m) = axes(out, spec, fit.nobs, fit.spectral_radius)?;
    let size = spec.horizon * k;
    if fit.nobs.checked_add(k + 2) != Some(fit.df)
        || !fit.tightness.is_finite()
        || fit.tightness <= 0.
        || fit.coefficients.len() != k * m
        || fit.covariance.len() != k * k
        || fit.term_covariance.len() != m * m
        || fit.p10.len() != size
        || fit.p50.len() != size
        || fit.p90.len() != size
        || fit.forecasts.len() != size
        || fit.forecast_unavailable.len() != spec.horizon
        || (0..size).any(|i| fit.p10[i] > fit.p50[i] || fit.p50[i] > fit.p90[i])
        || fit.draws.iter().any(|d| d.forecasts.len() != size)
    {
        return Err(invalid(
            "incompatible Bayesian VAR coefficients, moments or draws",
        ));
    }
    crate::check_finite(
        fit.coefficients
            .iter()
            .chain(&fit.p10)
            .chain(&fit.p50)
            .chain(&fit.p90)
            .chain(fit.forecasts.iter().flatten()),
    )?;
    for (cov, dim) in [(&fit.covariance, k), (&fit.term_covariance, m)] {
        finstack_quant_core::math::linalg::validate_covariance_matrix(cov, dim)?;
    }
    let df = fit.df - k + 1;
    let critical = t_critical(out.coefficient_level()?, df)?;
    out.reference_df = Some(df);
    out.critical = Some(critical);
    out.coefficient_band = ReportBand::Credible;
    out.prediction_band = ReportBand::Prediction;
    for (i, name) in spec.names.iter().enumerate() {
        for (j, term) in out.terms.iter().enumerate() {
            let estimate = fit.coefficients[i * m + j];
            let sd = finite((fit.covariance[i * k + i] * fit.term_covariance[j * m + j]).sqrt())?;
            if sd <= 0. {
                return Err(invalid("Bayesian term variance must be positive"));
            }
            // Marginal t scale differs from its posterior standard deviation.
            let (lower, upper) = bounds(
                estimate,
                sd * ((df - 2) as f64 / df as f64).sqrt(),
                critical,
            )?;
            out.coefficients.push(ReportedCoefficient {
                equation: name.clone(),
                term: term.clone(),
                estimate,
                std_error: Some(sd),
                statistic: None,
                p_value: None,
                lower,
                upper,
            });
        }
    }
    let level = out.coverage(size)?;
    let stored = level.to_bits() == 0.8_f64.to_bits();
    if !stored && fit.draws.len() < 2 {
        return Err(invalid(
            "changing Bayesian forecast coverage requires retained posterior predictive draws",
        ));
    }
    crate::check_workspace(fit.draws.len())?;
    crate::check_work(
        fit.draws
            .len()
            .saturating_mul(size)
            .saturating_mul(fit.draws.len().max(1).ilog2() as usize + 1),
        "Predictive quantiles",
    )?;
    let tail = 0.5 * (1. - level);
    for (i, &estimate) in fit.forecasts.iter().enumerate() {
        let (lower, upper) = if stored {
            (Some(fit.p10[i]), Some(fit.p90[i]))
        } else {
            let mut values = fit.draws.iter().map(|d| d.forecasts[i]).collect::<Vec<_>>();
            crate::check_finite(&values)?;
            values.sort_unstable_by(f64::total_cmp);
            (
                quantile_sorted(&values, tail)?,
                quantile_sorted(&values, 1. - tail)?,
            )
        };
        if lower > upper {
            return Err(invalid("reversed predictive bounds"));
        }
        out.predictions.push(ReportedPrediction {
            equation: spec.names[i % k].clone(),
            step: i / k + 1,
            estimate,
            std_error: None,
            lower,
            upper,
        });
    }
    out.warnings
        .extend(fit.forecast_unavailable.iter().flatten().cloned());
    Ok(format!(
        "Bayesian VAR({}), intercept {}, inverse Wishart df {}, tightness {}, retained draws {}",
        spec.lags,
        spec.intercept,
        fit.df,
        fit.tightness,
        fit.draws.len()
    ))
}
