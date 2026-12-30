//! Residual unit-root, unknown break and cointegration stability diagnostics.
//!
//! The residual unit-root tests start from no cointegration. Stability diagnostics assume a
//! long-run relation. In the unknown-break model each statistic searches the grid
//! independently, so their minimizing dates may differ.

use super::{
    common::*,
    estimation::{conditional, corrected},
};
use crate::{AdfRegression, AdfSpec, EngleGrangerSpec, HacKernel, series::adf::tau_statistic};
use finstack_quant_core::{
    Result,
    math::{
        random::Pcg64Rng,
        special_functions::chi_squared_survival,
        summation::{neumaier_sum, scaled_dot},
    },
};
use nalgebra::DVector;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Deterministic and slope changes allowed in a Gregory–Hansen search.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum CointShift {
    /// Allow a new intercept from the break row, retaining common slopes and excluding a trend.
    Level,
    /// Intercept shift with a common linear trend.
    LevelTrend,
    /// Shift of the intercept and every long-run slope.
    Regime,
    /// Intercept, trend and every long-run slope can change.
    RegimeTrend,
}

/// Null and test design for the residual relationship.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum CointDiagnostic {
    /// Residual ADF, with no deterministic terms in the auxiliary regression.
    EngleGranger,
    /// Phillips–Ouliaris Z-alpha, Z-t, Pu and Pz tests of no cointegration.
    PhillipsOuliaris,
    /// Residual ADF and Z tests minimized separately over a trimmed break grid.
    GregoryHansen {
        /// Deterministic and slope changes allowed at each candidate.
        shift: CointShift,
        /// Fraction excluded at each end, strictly between zero and one half.
        trim: f64,
    },
    /// Hansen Lc test of stable cointegration using FMOLS scores.
    Hansen,
    /// Park Wald test of the absence of extra polynomial trend terms.
    Park {
        /// Highest time power after augmentation, at most four. Use at least
        /// one with a constant or two with a constant and trend.
        degree: usize,
    },
}

/// Configure [`crate::residual_cointegration()`] for a single long-run relation.
/// Choose the null and any structural changes before selecting the residual
/// augmentation and reference distribution.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ResidualCointSpec {
    /// Complete consecutive response and regressor levels, oldest first. The response fixes the
    /// direction of the fitted spread.
    pub data: CointData,
    /// Diagnostic and any break or polynomial specification.
    pub test: CointDiagnostic,
    /// Deterministic terms. With Gregory–Hansen specify constant and select the trend via shift.
    pub regression: AdfRegression,
    /// Number of lagged residual changes for ADF statistics, zero for the other tests.
    pub lags: usize,
    /// Nonnegative kernel bandwidth, below the number of retained changes.
    pub bandwidth: usize,
    /// HAC kernel for the Z, P and FMOLS corrections.
    pub kernel: HacKernel,
    /// Optional calibration using joint difference blocks under no cointegration or conditional
    /// residual blocks for Hansen. Omit for Park, which uses a chi-squared reference.
    pub bootstrap: Option<CointBootstrap>,
}

/// One candidate shift and all three residual statistics at that split.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CointBreak {
    /// Zero-based first row in the new regime.
    pub row: usize,
    /// ADF, Z-alpha and Z-t in order.
    pub statistics: Vec<f64>,
}

/// Statistic vectors share the same order as the reported names.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ResidualCointFit {
    /// Ordered statistics in the selected diagnostic.
    pub names: Vec<String>,
    /// Raw test statistics, minimized across breaks for Gregory–Hansen.
    pub statistics: Vec<f64>,
    /// True for statistics rejecting in the left tail.
    pub lower_tail: Vec<bool>,
    /// Tail probabilities when calibrated. Absent entries have no supplied reference distribution.
    pub p_values: Vec<Option<f64>>,
    /// Distribution or simulation rule used to compute probabilities.
    pub calibration: String,
    /// Seed and settings when a bootstrap was run.
    pub bootstrap: Option<CointBootstrap>,
    /// Fitted coefficients on levels, before any break in a shift model.
    pub slopes: Vec<f64>,
    /// Fitted residuals. For shift tests the selected ADF split determines the fit.
    pub residuals: Vec<f64>,
    /// First row of the selected new regime for each minimized statistic.
    pub break_rows: Vec<usize>,
    /// Increasing candidate splits. Empty outside a shift search.
    pub profile: Vec<CointBreak>,
}

pub(super) struct Pp {
    pub za: f64,
    pub zt: f64,
    pub denominator: f64,
    pub numerator: f64,
    pub lrv: f64,
}

pub(super) fn pp(u: &[f64], bw: usize, kernel: HacKernel) -> Result<Pp> {
    let n = u.len() - 1;
    let delta = differences(u);
    let lag = &u[..n];
    let denominator = positive(scaled_dot(lag, lag)?)?;
    let raw = scaled_dot(lag, &delta)?;
    let errors: Vec<_> = delta
        .iter()
        .zip(lag)
        .map(|(d, x)| d - (raw / denominator) * x)
        .collect();
    let lrv = variance(&errors, bw, kernel)?;
    let numerator = raw - 0.5 * (n as f64 * lrv - scaled_dot(&errors, &errors)?);
    Ok(Pp {
        za: u.len() as f64 * numerator / denominator,
        zt: numerator / (denominator * lrv).sqrt(),
        denominator,
        numerator,
        lrv,
    })
}

fn phillips(
    data: &CointData,
    terms: usize,
    residuals: &[f64],
    spec: &ResidualCointSpec,
) -> Result<Vec<f64>> {
    let stats = pp(residuals, spec.bandwidth, spec.kernel)?;
    let z = data.levels();
    let n = z.nrows();
    let p = z.ncols();
    let mut regressors = Mat::zeros(n - 1, terms + p);
    let mut d = Mat::zeros(n, terms);
    for t in 0..n {
        for (j, v) in deterministic(t, terms).enumerate() {
            d[(t, j)] = v
        }
    }
    regressors
        .columns_mut(0, terms)
        .copy_from(&d.rows(1, n - 1));
    regressors
        .columns_mut(terms, p)
        .copy_from(&z.rows(0, n - 1));
    let mut errors = Mat::zeros(n - 1, p);
    let mut detrended = Mat::zeros(n, p);
    for j in 0..p {
        let y = z.column(j);
        errors
            .column_mut(j)
            .copy_from_slice(&partial(&regressors, &y.as_slice()[1..])?);
        if terms == 0 {
            detrended.column_mut(j).copy_from(&y.add_scalar(-y[0]));
        } else {
            detrended
                .column_mut(j)
                .copy_from_slice(&partial(&d, y.as_slice())?);
        }
    }
    let omega = hac(&errors, spec.bandwidth, spec.kernel)? * ((n - 1) as f64 / n as f64);
    let (_, conditional) = conditional(&omega)?;
    let pu = conditional * (n as f64 * n as f64) / positive(scaled_dot(residuals, residuals)?)?;
    let pz = (omega * inverse(&(detrended.transpose() * detrended))?).trace() * n as f64 * n as f64;
    Ok(vec![stats.za, stats.zt, pu, pz])
}

fn tau(e: &[f64], lags: usize) -> Result<f64> {
    Ok(tau_statistic(
        e,
        &AdfSpec {
            lags,
            regression: AdfRegression::None,
        },
    )?
    .1)
}

fn shift_profile(
    data: &CointData,
    spec: &ResidualCointSpec,
    shift: CointShift,
    trim: f64,
    result: &mut ResidualCointFit,
) -> Result<()> {
    if !(0. < trim && trim < 0.5) {
        return Err(invalid(
            "Gregory–Hansen trim must be strictly between zero and one half",
        ));
    }
    let n = data.y.len();
    let first = (n as f64 * trim).ceil() as usize;
    let trend = matches!(shift, CointShift::LevelTrend | CointShift::RegimeTrend);
    let terms = 1 + usize::from(trend);
    let base = levels(data, terms);
    let k = data.x[0].len();
    let slope_shift = matches!(shift, CointShift::Regime | CointShift::RegimeTrend);
    let extra = 1 + usize::from(shift == CointShift::RegimeTrend) + usize::from(slope_shift) * k;
    if first < extra || first > n / 2 {
        return Err(invalid(
            "trimmed segments cannot support the requested regime shift",
        ));
    }
    result.names = vec!["adf".into(), "z_alpha".into(), "z_t".into()];
    result.statistics = vec![f64::INFINITY; 3];
    result.break_rows = vec![0; 3];
    for row in first..=n - first {
        let z = Mat::from_fn(n, base.ncols() + extra, |i, j| {
            if j < base.ncols() {
                return base[(i, j)];
            }
            if i < row {
                return 0.;
            }
            base[(i, j - base.ncols())]
        });
        let ls = fit(&z, &data.y)?;
        let resid = ls.residuals();
        check_spread(resid, &data.y, true)?;
        let pp = pp(resid, spec.bandwidth, spec.kernel)?;
        let statistics = vec![tau(resid, spec.lags)?, pp.za, pp.zt];
        if statistics[0] < result.statistics[0] {
            result.slopes = ls.coefficients()[terms..terms + k].to_vec();
            result.residuals = resid.to_vec();
        }
        for (j, value) in statistics.iter().enumerate() {
            if *value < result.statistics[j] {
                result.statistics[j] = *value;
                result.break_rows[j] = row;
            }
        }
        result.profile.push(CointBreak { row, statistics });
    }
    Ok(())
}

fn compute(data: &CointData, spec: &ResidualCointSpec) -> Result<ResidualCointFit> {
    let d = powers(spec.regression);
    let ls = fit(&levels(data, d), &data.y)?;
    check_spread(ls.residuals(), &data.y, d > 0)?;
    let mut result = ResidualCointFit {
        names: vec![],
        statistics: vec![],
        lower_tail: vec![],
        p_values: vec![],
        calibration: "uncalibrated".into(),
        bootstrap: None,
        slopes: ls.coefficients()[d..].to_vec(),
        residuals: ls.residuals().to_vec(),
        break_rows: vec![],
        profile: vec![],
    };
    match spec.test {
        CointDiagnostic::EngleGranger => {
            result.names = vec!["adf".into()];
            if d > 0 && data.x[0].len() == 1 && spec.bootstrap.is_none() {
                let test = crate::engle_granger(
                    &data.y,
                    &data.x.iter().map(|r| r[0]).collect::<Vec<_>>(),
                    &EngleGrangerSpec {
                        lags: spec.lags,
                        regression: spec.regression,
                    },
                )?;
                result.statistics.push(test.statistic);
                result.p_values.push(Some(test.p_value));
                result.calibration = "MacKinnon bivariate asymptotic".into();
            } else {
                result.statistics.push(tau(ls.residuals(), spec.lags)?);
            }
        }
        CointDiagnostic::PhillipsOuliaris => {
            result.names = vec!["z_alpha".into(), "z_t".into(), "p_u".into(), "p_z".into()];
            result.statistics = phillips(data, d, ls.residuals(), spec)?;
            result.lower_tail = vec![true, true, false, false];
        }
        CointDiagnostic::GregoryHansen { shift, trim } => {
            shift_profile(data, spec, shift, trim, &mut result)?
        }
        CointDiagnostic::Hansen => {
            let f = corrected(data, d, spec.bandwidth, spec.kernel, false)?;
            let n = f.design.nrows();
            let errors = f.response - &f.design * &f.coefficients;
            let mut sums = DVector::zeros(f.design.ncols());
            let mut values = Vec::with_capacity(n);
            for i in 0..n {
                sums += f.design.row(i).transpose() * errors[i] - &f.adjustment;
                values.push(sums.dot(&(&f.gram * &sums)));
            }
            result.names = vec!["lc".into()];
            result
                .statistics
                .push(neumaier_sum(values)? / (n as f64 * f.variance));
            result.lower_tail.push(false);
            result.slopes = f.coefficients.as_slice()[d..].to_vec();
            result.residuals = errors.as_slice().to_vec();
        }
        CointDiagnostic::Park { degree } => {
            let p = degree + 1;
            let extra = p - d;
            let f = corrected(data, p, spec.bandwidth, spec.kernel, false)?;
            let cov = f.gram.view((d, d), (extra, extra)) * f.variance;
            let b = f.coefficients.rows(d, extra);
            let statistic = b.dot(&(inverse(&cov)? * b));
            result.names = vec!["added_trends".into()];
            result.statistics.push(statistic);
            result.lower_tail.push(false);
            result
                .p_values
                .push(Some(chi_squared_survival(statistic, extra)?));
            result.calibration = format!("asymptotic chi-square({extra})");
            result.slopes = f.coefficients.as_slice()[p..].to_vec();
            result.residuals = (f.response - &f.design * &f.coefficients)
                .as_slice()
                .to_vec();
        }
    }
    crate::check_finite(
        result
            .statistics
            .iter()
            .chain(&result.residuals)
            .chain(result.profile.iter().flat_map(|b| &b.statistics)),
    )?;
    result.lower_tail.resize(result.statistics.len(), true);
    result.p_values.resize(result.statistics.len(), None);
    Ok(result)
}

/// Test a long-run spread for unit roots, regime shifts or parameter instability.
///
/// Engle–Granger, Phillips–Ouliaris and Gregory–Hansen test no cointegration.
/// Hansen and Park assume a stable cointegrating relation under the null.
/// The bootstrap repeats the complete search at every replication.
///
/// # Arguments
///
/// * `spec` - [`crate::ResidualCointSpec`] fixes the dependent integrated level and aligned
///   regressor columns. Choose the diagnostic for the intended null, then specify
///   deterministic terms, residual lags for ADF-based statistics and the kernel bandwidth in
///   periods. For Gregory–Hansen use a constant and configure trends through the shift
///   model. Optional circular blocks calibrate the selected statistic under its null. Park
///   uses analytic inference only.
///
/// # Returns
///
/// Parallel vectors of labels, statistics, tail directions and optional p-values. The
/// fitted spread uses the ADF-selected break for Gregory–Hansen even if another statistic
/// selects a different split. Uncalibrated statistics remain available.
///
/// # Errors
///
/// Rejects unsupported term combinations, deficient designs or break segments,
/// undefined covariance or lag windows, and invalid bootstrap replications.
///
/// # Examples
///
/// ```
/// use finstack_quant_econ::{
///     AdfRegression, CointData, CointDiagnostic, HacKernel,
///     ResidualCointSpec, residual_cointegration,
/// };
///
/// let fit = residual_cointegration(&ResidualCointSpec {
///     data: CointData {
///         y: vec![1., 3., 2., 2., 5., 7., 6., 8., 6., 5., 7., 9.],
///         x: [3., 2., 4., 2., 3., 6., 7., 7., 6., 4., 5., 8.]
///             .into_iter().map(|v| vec![v]).collect(),
///     },
///     test: CointDiagnostic::EngleGranger, regression: AdfRegression::Constant,
///     lags: 0, bandwidth: 0, kernel: HacKernel::Bartlett, bootstrap: None,
/// })?;
/// assert_eq!(fit.residuals.len(), 12);
/// assert!(fit.p_values[0].is_some()); // This two-series case has a reference distribution.
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
///
/// # References
///
/// * Engle and Granger (1987). [Co-Integration and Error Correction: Representation,
///   Estimation, and Testing](https://doi.org/10.2307/1913236). Regression residual test.
/// * Phillips and Ouliaris (1990). [Asymptotic Properties of Residual Based Tests for
///   Cointegration](https://doi.org/10.2307/2938339). Long-run variance corrections.
/// * Gregory and Hansen (1996). [Residual-Based Tests for Cointegration in Models with Regime
///   Shifts](https://doi.org/10.1016/0304-4076(69)41685-7). Unknown regime shifts.
pub fn residual_cointegration(spec: &ResidualCointSpec) -> Result<ResidualCointFit> {
    let (n, k) = spec.data.validate()?;
    let d = powers(spec.regression);
    let mut width = (k + d + 1).max(spec.lags.saturating_add(1));
    let mut search = 1;
    if spec.lags > 0
        && !matches!(
            spec.test,
            CointDiagnostic::EngleGranger | CointDiagnostic::GregoryHansen { .. }
        )
    {
        return Err(invalid("only ADF-based tests accept residual lags"));
    }
    match spec.test {
        CointDiagnostic::GregoryHansen { shift, .. } => {
            if spec.regression != AdfRegression::Constant {
                return Err(invalid(
                    "specify a constant for Gregory–Hansen and control trends through shift",
                ));
            }
            width = width.max(match shift {
                CointShift::Level => k + 2,
                CointShift::LevelTrend => k + 3,
                CointShift::Regime => 2 * (k + 1),
                CointShift::RegimeTrend => 2 * (k + 2),
            });
            search = n;
        }
        CointDiagnostic::Park { degree } => {
            if d == 0 || degree < d || degree > 4 || spec.bootstrap.is_some() {
                return Err(invalid(
                    "Park requires a constant, added trend powers through at most four and analytic calibration",
                ));
            }
            width = width.max(k + degree + 1);
        }
        _ => {}
    }
    budget(
        n,
        width,
        spec.bandwidth,
        spec.kernel,
        1,
        spec.bootstrap,
        search,
    )?;
    let mut observed = compute(&spec.data, spec)?;
    if let Some(boot) = spec.bootstrap {
        let mut rng = Pcg64Rng::new(u64::from(boot.seed), 0);
        let mut counts = vec![1usize; observed.statistics.len()];
        let pilot = fit(&levels(&spec.data, d), &spec.data.y)?;
        let stable = spec.test == CointDiagnostic::Hansen;
        for _ in 0..boot.replications {
            let data = if stable {
                let ix = draw(n, boot, &mut rng);
                let e = pilot.residuals();
                let y = ix
                    .iter()
                    .enumerate()
                    .map(|(t, &i)| spec.data.y[t] - e[t] + e[i])
                    .collect();
                CointData {
                    y,
                    x: spec.data.x.clone(),
                }
            } else {
                spec.data.resample(&draw(n - 1, boot, &mut rng))?
            };
            let simulated = compute(&data, spec)?;
            for (j, c) in counts.iter_mut().enumerate() {
                let v = simulated.statistics[j];
                let target = observed.statistics[j];
                *c += usize::from(if observed.lower_tail[j] {
                    v <= target
                } else {
                    v >= target
                });
            }
        }
        observed.p_values = counts
            .into_iter()
            .map(|c| Some(c as f64 / (boot.replications + 1) as f64))
            .collect();
        observed.bootstrap = Some(boot);
        observed.calibration = if stable {
            "conditional residual blocks"
        } else {
            "joint difference blocks"
        }
        .into();
    }
    Ok(observed)
}
