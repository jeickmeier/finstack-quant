//! System likelihood and residual diagnostics on one common lag design.
//!
//! The requested order fixes the initial lag loss for every likelihood comparison. The
//! estimation sample and its mapping to input rows remain visible when diagnostics and
//! optional forecast analyses are computed.
use super::{
    VarBootstrap, VarBootstrapSpec, VarConditionalPath, VarConditions, bootstrap, conditions,
};
use crate::{
    LagSelection, VarFit, VarSpec, check_finite, check_work, check_workspace, select_lags,
    series::var::{companion_roots, lag_design},
    var,
};
use finstack_quant_core::{
    Error, Result,
    math::{
        elementary::{hypot, log, powi},
        special_functions::chi_squared_survival,
        summation::neumaier_sum,
    },
};
use nalgebra::DMatrix;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// A consecutive multivariate history and a fixed order to estimate.
///
/// The lag order fixes the estimated equations. Lower-order candidates are evaluated for
/// comparison only. Bootstrap and conditional forecasts can be requested independently.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct VarAnalysisSpec {
    /// Complete equally spaced rows, oldest first, flattened by date then series.
    pub x: Vec<f64>,
    /// Use [`crate::VarSpec`] to set column order, a positive lag count, equation
    /// constants and the forecast horizon in grid periods.
    pub model: VarSpec,
    /// Last portmanteau lag, greater than the fitted lag order and below the innovation count.
    pub diagnostic_lags: usize,
    /// Supply [`crate::VarBootstrapSpec`] for bias-corrected prediction intervals from a
    /// stable system. Omit to skip residual resampling.
    pub bootstrap: Option<VarBootstrapSpec>,
    /// Supply [`crate::VarConditions`] to constrain the joint forecast under fixed
    /// parameters. Omit for unrestricted forecasts only. The restrictions leave the
    /// bootstrap paths unchanged.
    pub conditions: Option<VarConditions>,
}

/// Upper-tail chi-squared diagnostic for the full system.
///
/// Interpret `p_value` under the relevant system null, either no residual
/// autocorrelation through the requested lag or joint normality after Cholesky
/// whitening.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct VarDiagnostic {
    /// Observed nonnegative statistic.
    pub statistic: f64,
    /// Reference degrees of freedom.
    pub df: usize,
    /// Nominal asymptotic upper-tail probability.
    pub p_value: f64,
}

/// Reduced-form analysis in input units. Flat matrices are row-major.
///
/// The fixed-order fit uses maximum-likelihood covariance. Use `corrected_covariance`
/// for a residual degrees-of-freedom divisor. The optional forecast analyses leave the
/// fitted coefficients and baseline forecasts unchanged.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct VarAnalysisFit {
    /// Fixed-order equations, innovations, ML covariance, forecasts, stability and Granger tests.
    pub fit: VarFit,
    /// Common-window information criteria up to the fixed fitted order.
    pub selection: LagSelection,
    /// System Gaussian log likelihoods in `selection.scores` order, evaluated after the
    /// same initial lag loss for every candidate.
    pub candidate_log_likelihoods: Vec<f64>,
    /// Per-equation observations less regressors, including any constant.
    pub residual_df: usize,
    /// Innovation cross-products divided by residual degrees of freedom, in squared series units.
    pub corrected_covariance: Vec<f64>,
    /// Zero-based original observation indices for fitted rows, innovations and design.
    pub retained_rows: Vec<usize>,
    /// Shared regression rows, constant first if included, then lag and series.
    pub design: Vec<f64>,
    /// Companion transition in original units, most recent lag first, without deterministic terms.
    pub companion: Vec<f64>,
    /// Real and imaginary parts of each companion eigenvalue, descending by modulus.
    pub roots: Vec<[f64; 2]>,
    /// Square matrix of cumulative responses in original units. Rows index response
    /// series, columns index reduced-form innovations. Absent for unstable systems.
    pub long_run_multiplier: Option<Vec<f64>>,
    /// Last innovation lag included in the dependence test.
    pub diagnostic_lags: usize,
    /// Adjusted multivariate portmanteau test of no residual autocorrelation.
    pub portmanteau: VarDiagnostic,
    /// Joint Jarque–Bera test of Gaussian shocks in the specified Cholesky order.
    pub normality: VarDiagnostic,
    /// Bias-corrected prediction intervals from residual resampling, absent when no
    /// bootstrap was requested.
    pub bootstrap: Option<VarBootstrap>,
    /// Fixed-parameter Gaussian forecasts under the supplied path restrictions. Absent
    /// when no conditions were supplied.
    pub conditional: Option<VarConditionalPath>,
}

fn diagnostic(statistic: f64, df: usize) -> Result<VarDiagnostic> {
    Ok(VarDiagnostic {
        statistic,
        df,
        p_value: chi_squared_survival(statistic, df)?,
    })
}

fn diagnostics(fit: &VarFit, lags: usize) -> Result<(VarDiagnostic, VarDiagnostic)> {
    let k = fit.spec.names.len();
    let n = fit.n_obs;
    // Whitened cross-products give tr(C_j' C_0^-1 C_j C_0^-1).
    // Use the model's zero innovation mean even when there is no intercept.
    let q = neumaier_sum((1..=lags).map(|lag| {
        let mut norm = 0.;
        for i in 0..k {
            for j in 0..k {
                let cross = (lag..n)
                    .map(|t| fit.shocks[t * k + i] * fit.shocks[(t - lag) * k + j])
                    .sum::<f64>();
                norm += cross * cross;
            }
        }
        norm / (n - lag) as f64
    }))?;
    let jb = neumaier_sum((0..k).map(|i| {
        let moment = |p| {
            fit.shocks
                .chunks_exact(k)
                .map(|s| powi(s[i], p))
                .sum::<f64>()
                / n as f64
        };
        n as f64 * (powi(moment(3), 2) / 6. + powi(moment(4) - 3., 2) / 24.)
    }))?;
    Ok((
        diagnostic(q, (lags - fit.spec.lags) * k * k)?,
        diagnostic(jb, 2 * k)?,
    ))
}

fn multiplier(fit: &VarFit) -> Result<Option<Vec<f64>>> {
    if !fit.stable {
        return Ok(None);
    }
    let k = fit.spec.names.len();
    let first = usize::from(fit.spec.intercept);
    let mut matrix = DMatrix::<f64>::identity(k, k);
    for (i, row) in fit
        .coefficients
        .chunks_exact(k * fit.spec.lags + first)
        .enumerate()
    {
        for lag in row[first..].chunks_exact(k) {
            for (j, &value) in lag.iter().enumerate() {
                matrix[(i, j)] -= value;
            }
        }
    }
    let inverse = matrix
        .try_inverse()
        .ok_or_else(|| Error::Computation("singular VAR long-run response".into()))?;
    check_finite(inverse.iter())?;
    Ok(Some(inverse.transpose().as_slice().to_vec()))
}

/// Estimate a fixed-order VAR, report diagnostics, and optionally simulate future paths.
///
/// # Arguments
///
/// * `spec` - In [`crate::VarAnalysisSpec`], flatten complete equally spaced observations by
///   date then series, oldest first, matching the model’s labels. The positive lag order
///   also bounds the common-window order comparison. Set a positive forecast horizon and a
///   diagnostic lag above the fitted order but below the innovation count. Choose optional
///   bootstrap intervals, fixed-parameter forecast restrictions or both.
///
/// # Returns
///
/// A [`crate::VarAnalysisFit`] with the requested lag order, common-window candidate
/// scores, retained row indices, stability roots and system diagnostics. The long-run
/// multiplier requires stability. Bootstrap predictions and conditional forecasts are
/// reported separately when requested.
///
/// # Errors
///
/// Rejects inconsistent or singular samples, invalid diagnostic lags, infeasible
/// restrictions, unstable bootstrap inputs and excessive work or memory.
///
/// # References
///
/// * Lütkepohl (2005), [New Introduction to Multiple Time Series
///   Analysis](https://doi.org/10.1007/978-3-540-27752-1). Reduced-form dynamics and
///   multivariate residual diagnostics.
/// * Kilian (1998), [Small-Sample Confidence Intervals for Impulse Response
///   Functions](https://doi.org/10.1162/003465398557465). The bootstrap adapts the stability
///   adjustment to predictive paths and reuses a common pilot bias estimate.
/// * Waggoner and Zha (1999), [Conditional Forecasts in Dynamic Multivariate
///   Models](https://doi.org/10.1162/003465399558508). Conditional paths here hold fitted
///   coefficients fixed.
///
/// # Examples
///
/// ```
/// use finstack_quant_econ::{VarAnalysisSpec, VarSpec, var_analysis};
///
/// let result = var_analysis(&VarAnalysisSpec {
///     x: vec![1., 1., 0., 0., 1.],
///     model: VarSpec { names: vec!["y".into()], lags: 1, intercept: false, horizon: 2 },
///     diagnostic_lags: 2, bootstrap: None, conditions: None,
/// })?;
/// assert_eq!(result.retained_rows, [1, 2, 3, 4]);
/// assert_eq!(result.diagnostic_lags, 2);
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
pub fn var_analysis(spec: &VarAnalysisSpec) -> Result<VarAnalysisFit> {
    let model = &spec.model;
    let k = model.names.len();
    let p = model.lags;
    let h = spec.diagnostic_lags;
    if k == 0 || p == 0 || h <= p || h >= (spec.x.len() / k).saturating_sub(p) {
        return Err(Error::Validation(
            "VAR residual test lag must exceed the model order and be below the innovation count"
                .into(),
        ));
    }
    let n = spec.x.len() / k - p;
    let width = k * p;
    let first = usize::from(model.intercept);
    let cost = n
        .saturating_mul(width)
        .saturating_mul(width)
        .saturating_mul(p)
        .saturating_add(n.saturating_mul(h).saturating_mul(k).saturating_mul(k))
        .saturating_add(
            model
                .horizon
                .saturating_mul(width)
                .saturating_mul(k)
                .saturating_mul(k),
        );
    check_work(cost, "VAR analysis")?;
    check_workspace(
        n.saturating_mul(width + first)
            .saturating_mul(16)
            .saturating_add(width.saturating_mul(width).saturating_mul(8))
            .saturating_add(
                model
                    .horizon
                    .saturating_add(n)
                    .saturating_mul(k)
                    .saturating_mul(k)
                    .saturating_mul(6),
            ),
    )?;
    let fit = var(&spec.x, model)?;
    let selection = select_lags(&spec.x, model)?;
    let candidate_log_likelihoods: Vec<_> = selection
        .scores
        .iter()
        .map(|score| {
            let log_det = score.aic - 2. * (k * (k * score.lags + first)) as f64 / n as f64;
            -0.5 * n as f64 * (k as f64 * (1. + log(std::f64::consts::TAU)) + log_det)
        })
        .collect();
    let residual_df = n - width - first;
    let corrected_covariance: Vec<_> = fit
        .covariance
        .iter()
        .map(|v| v * (n as f64 / residual_df as f64))
        .collect();
    check_finite(
        corrected_covariance
            .iter()
            .chain(&candidate_log_likelihoods),
    )?;
    let lags = lag_design(&spec.x, model, n);
    let mut design = Vec::with_capacity(n * (width + first));
    for row in lags.chunks_exact(width) {
        if model.intercept {
            design.push(1.);
        }
        design.extend_from_slice(row);
    }
    let mut companion = vec![0.; width * width];
    for (r, row) in fit.coefficients.chunks_exact(width + first).enumerate() {
        companion[r * width..(r + 1) * width].copy_from_slice(&row[first..]);
    }
    for j in k..width {
        companion[j * width + j - k] = 1.;
    }
    let mut roots: Vec<_> = companion_roots(&fit.coefficients, &fit.covariance, model)?
        .iter()
        .map(|z| [z.re, z.im])
        .collect();
    roots.sort_by(|[ar, ai], [br, bi]| {
        hypot(*br, *bi)
            .total_cmp(&hypot(*ar, *ai))
            .then_with(|| bi.total_cmp(ai))
    });
    let long_run_multiplier = multiplier(&fit)?;
    let (portmanteau, normality) = diagnostics(&fit, h)?;
    let conditional = spec
        .conditions
        .as_ref()
        .map(|s| conditions::condition(&fit, s))
        .transpose()?;
    let bootstrap = spec
        .bootstrap
        .as_ref()
        .map(|s| bootstrap::predict(&spec.x, &fit, s))
        .transpose()?;
    Ok(VarAnalysisFit {
        fit,
        selection,
        candidate_log_likelihoods,
        residual_df,
        corrected_covariance,
        retained_rows: (p..p + n).collect(),
        design,
        companion,
        roots,
        long_run_multiplier,
        diagnostic_lags: h,
        portmanteau,
        normality,
        bootstrap,
        conditional,
    })
}
