//! Joint identification via changes in conditional second moments or Lewis instruments.
//!
//! Each driver produces moment matrices in common whitened coordinates.
//! The rotation loss measures how nearly diagonal they become. Pairwise
//! profile distances address whether the resulting directions can be
//! distinguished even when the loss is small.
use super::{
    common::{Matrix, Sample, check_lags, invalid, validate},
    diagonal::joint,
};
use crate::{check_finite, check_work, check_workspace};
use finstack_quant_core::{
    Result,
    math::{
        elementary::log,
        linalg::rows_of,
        special_functions::{chi_squared_survival, logistic},
    },
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Observable or externally filtered drivers of structural variance shifts.
///
/// Choose External for known regime dates or Profiles for probabilistic
/// memberships. Proxy methods estimate an aligned driver first. Lewis uses
/// lagged second moments of the innovations themselves.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum VarianceShiftMethod {
    /// Estimate two-state Gaussian Markov switching on an aligned indicator.
    Markov {
        /// Finite date-aligned proxy for the variance regime, ordered by increasing conditional mean.
        indicator: Vec<f64>,
    },
    /// Use log conditional variance from a fitted univariate GARCH proxy.
    Garch {
        /// Finite aligned proxy observations, in one consistent unit.
        indicator: Vec<f64>,
        /// Variance recursion, conditional density and mean model.
        model: crate::GarchSpec,
    },
    /// Gaussian quasi-likelihood smoothing of a latent AR(1) log variance.
    Stochastic {
        /// Aligned nonzero observations from a zero-mean proxy in fixed units.
        indicator: Vec<f64>,
        /// Stationary AR coefficient strictly inside (−1,1), with long-run log variance zero.
        persistence: f64,
        /// Positive variance of each one-period log variance innovation.
        innovation_variance: f64,
    },
    /// Hard regime membership with a Gaussian test of equal relative variances.
    External {
        /// One zero-based code per date for 2 to 32 contiguous regimes. Each code
        /// must occur at least as many times as there are innovation columns.
        regimes: Vec<usize>,
    },
    /// Logistic weights on a supplied series, with low state first.
    Smooth {
        /// One finite transition value per innovation date.
        transition: Vec<f64>,
        /// Location where both states have weight one half.
        center: f64,
        /// Positive slope in reciprocal transition units.
        slope: f64,
    },
    /// Regime memberships from an external filtering or smoothing step.
    Profiles {
        /// Date rows of 2 to 32 nonnegative regime probabilities summing to one.
        /// Every regime must have positive total weight over the sample.
        weights: Vec<Vec<f64>>,
    },
    /// Co-moments with externally supplied log conditional variance instruments.
    Volatility {
        /// One to 32 finite log variance instruments per date. Supply a rectangular
        /// date-by-instrument matrix, preserving column order across dates.
        paths: Vec<Vec<f64>>,
    },
    /// Lewis identification from lagged autocovariances of second moments.
    Lewis {
        /// Nonempty list of distinct positive lags in observation periods. Each lag
        /// must leave at least two aligned pairs.
        lags: Vec<usize>,
    },
}

/// Joint diagonalization over a full sample of structural VAR innovations.
///
/// Every driver row must refer to the same date as the corresponding
/// innovation row. The tolerance governs the numerical distinction between
/// shock profiles, independently of any statistical test size.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct VarianceShiftSpec {
    /// Unique reduced-form labels in column order.
    pub names: Vec<String>,
    /// Flat row-major fitted innovations, at least eight rows and two to five columns.
    pub innovations: Vec<f64>,
    /// Variance variation used to identify shock directions.
    pub method: VarianceShiftMethod,
    /// Relative separation threshold in (0,1) for declaring two profiles distinct.
    pub tolerance: f64,
}

/// Separation of two diagonal variance profiles.
///
/// The statistic, degrees of freedom and probability are present together
/// only for hard regimes with strictly positive variances in both profiles.
/// The numerical distinctness flag is available for every method.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct VariancePair {
    /// Lower zero-based shock index into the fitted profile rows.
    pub first: usize,
    /// Higher zero-based shock index into the fitted profile rows.
    pub second: usize,
    /// Euclidean profile distance divided by the larger norm or one, whichever is larger.
    pub distance: f64,
    /// Whether the profiles differ by more than the supplied numerical tolerance.
    pub distinct: bool,
    /// Gaussian Wald statistic for a common variance ratio across hard regimes, when defined.
    pub statistic: Option<f64>,
    /// Number of independent log-ratio contrasts under the Wald null.
    pub df: Option<usize>,
    /// Conditional upper-tail chi-square probability, absent when the Wald statistic is undefined.
    pub p_value: Option<f64>,
}

/// Variance-based decomposition, conditional on supplied regimes or volatility paths.
///
/// Read `identified` before interpreting individual shock columns. When a
/// pair cannot be separated, the solver still reports a joint rotation
/// and the pair indices locate the ambiguity.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct VarianceShiftFit {
    /// Estimated driver paths by date, if a proxy was fitted. Two smoothed state probabilities
    /// for Markov switching, or one log variance for GARCH or stochastic volatility.
    pub drivers: Option<Vec<Vec<f64>>>,
    /// Number of innovation rows before lag trimming.
    pub n_obs: usize,
    /// One reduced-form series label per row of the impact matrix.
    pub names: Vec<String>,
    /// One sample mean per innovation column, subtracted before whitening.
    pub means: Vec<f64>,
    /// Pooled inverse Cholesky transform, whitened coordinate by variable.
    pub whitening: Vec<Vec<f64>>,
    /// Contemporaneous effects in variable by shock order.
    pub impact: Vec<Vec<f64>>,
    /// Structural innovations with pooled unit variance, date by shock.
    pub shocks: Vec<Vec<f64>>,
    /// Moment labels in profile column order.
    pub moments: Vec<String>,
    /// Shock by moment diagonal entries. Regime profiles are normalized by pooled variances.
    pub profiles: Vec<Vec<f64>>,
    /// One comparison for each distinct pair of shock columns, in lexicographic order.
    pub pairs: Vec<VariancePair>,
    /// True only when every pair has numerically distinct profiles.
    pub identified: bool,
    /// Sum of squared off-diagonal elements across moment matrices.
    pub residual: f64,
    /// Number of Jacobi sweeps over all pairs before joint convergence.
    pub iterations: usize,
}

struct Targets {
    labels: Vec<String>,
    matrices: Vec<Matrix>,
    counts: Option<Vec<usize>>,
}

fn weighted(x: &Matrix, weights: &[f64]) -> Matrix {
    let mut out = Matrix::zeros(x.ncols(), x.ncols());
    for (row, &w) in x.row_iter().zip(weights) {
        let z = row.transpose();
        out.ger(w, &z, &z, 1.);
    }
    out
}

fn check_paths(rows: &[Vec<f64>], n: usize, minimum: usize) -> Result<usize> {
    let count = rows.first().map_or(0, Vec::len);
    if rows.len() != n
        || !(minimum..=32).contains(&count)
        || rows.iter().any(|row| row.len() != count)
    {
        return Err(invalid(
            "variance paths must be date-aligned and rectangular with at most 32 columns",
        ));
    }
    check_finite(rows.iter().flatten())?;
    check_workspace(n.saturating_mul(count))?;
    Ok(count)
}

fn profiles(x: &Matrix, weights: &[Vec<f64>]) -> Result<Targets> {
    let k = x.ncols();
    let count = check_paths(weights, x.nrows(), 2)?;
    if weights
        .iter()
        .any(|row| row.iter().any(|w| *w < 0.) || (row.iter().sum::<f64>() - 1.).abs() > 1e-10)
    {
        return Err(invalid(
            "regime weights must be nonnegative probabilities summing to one",
        ));
    }
    check_work(
        x.nrows().saturating_mul(count * k * k),
        "regime moment matrices",
    )?;
    let mut matrices = Vec::new();
    for r in 0..count {
        let mut w: Vec<f64> = weights.iter().map(|row| row[r]).collect();
        let mass = w.iter().sum::<f64>();
        if mass <= 0. {
            return Err(invalid("every variance regime needs positive weight"));
        }
        w.iter_mut().for_each(|v| *v /= mass);
        matrices.push(weighted(x, &w));
    }
    Ok(Targets {
        labels: (0..count).map(|i| format!("regime_{i}")).collect(),
        matrices,
        counts: None,
    })
}

fn lewis(x: &Matrix, lags: &[usize]) -> Result<Targets> {
    let (n, k) = x.shape();
    check_lags(lags, n)?;
    let n_moments = lags.len().saturating_mul(k * (k + 1) / 2);
    check_workspace(n_moments.saturating_mul(8 * k * k))?;
    check_work(
        n.saturating_mul(n_moments).saturating_mul(k * k),
        "Lewis autocovariance moments",
    )?;
    let mut matrices = Vec::new();
    let mut labels = Vec::new();
    for &h in lags {
        // The conditional mean of the current whitened cross-product matrix
        // has common eigenvectors for every lagged variance instrument.
        for i in 0..k {
            for j in i..k {
                let mut w: Vec<f64> = (0..n - h).map(|t| x[(t, i)] * x[(t, j)]).collect();
                let mean = w.iter().sum::<f64>() / w.len() as f64;
                w.iter_mut().for_each(|v| *v = (*v - mean) / (n - h) as f64);
                let mut moment = Matrix::zeros(k, k);
                for (row, weight) in x.row_iter().skip(h).zip(w) {
                    let z = row.transpose();
                    moment.ger(weight, &z, &z, 1.);
                }
                matrices.push(moment);
                labels.push(format!("lag_{h}_product_{i}_{j}"));
            }
        }
    }
    Ok(Targets {
        labels,
        matrices,
        counts: None,
    })
}

fn fitted_driver(n: usize, method: &VarianceShiftMethod) -> Result<Option<Vec<Vec<f64>>>> {
    use VarianceShiftMethod::{Garch, Markov, Stochastic};
    let validate = |series: &[f64]| {
        if series.len() != n {
            return Err(invalid("variance indicator must align with every date"));
        }
        check_finite(series)
    };
    let path = match method {
        Markov { indicator } => {
            validate(indicator)?;
            let fit = crate::regime(&crate::RegimeSpec {
                y: indicator.clone(),
                x: vec![],
                names: vec![],
                lags: 0,
                train_rows: n,
            })?;
            return Ok(Some(fit.smoothed.into_iter().map(|r| r.to_vec()).collect()));
        }
        Garch { model, indicator } => {
            validate(indicator)?;
            crate::garch(indicator, model)?
                .variance
                .into_iter()
                .map(log)
                .collect()
        }
        Stochastic {
            persistence,
            innovation_variance,
            indicator: series,
        } => {
            validate(series)?;
            let (rho, q) = (*persistence, *innovation_variance);
            if !(rho.abs() < 1. && q.is_finite() && q > 0.) || series.contains(&0.) {
                return Err(invalid(
                    "stochastic variance requires nonzero proxies, stationary persistence and positive state noise",
                ));
            }
            // Harvey–Ruiz–Shephard log chi-square(1) measurement moments.
            let observations: Vec<_> = series.iter().map(|v| Some(2. * log(v.abs()))).collect();
            let model = crate::KalmanSpec {
                initial_mean: vec![0.],
                initial_covariance: vec![q / (1. - rho * rho)],
                transition: vec![rho],
                state_offset: vec![0.],
                process_covariance: vec![q],
                observation: vec![1.],
                observation_offset: vec![-1.2703628454614782],
                measurement_covariance: vec![std::f64::consts::PI * std::f64::consts::PI / 2.],
                horizon: 0,
            };
            crate::kalman(&observations, &model)?.smoothed_mean
        }
        _ => return Ok(None),
    };
    Ok(Some(path.into_iter().map(|v| vec![v]).collect()))
}

fn targets(
    x: &Matrix,
    method: &VarianceShiftMethod,
    drivers: Option<&[Vec<f64>]>,
) -> Result<Targets> {
    let n = x.nrows();
    match method {
        VarianceShiftMethod::External { regimes } => {
            if regimes.len() != n || regimes.iter().any(|&r| r >= 32) {
                return Err(invalid("supply one regime in 0..32 per date"));
            }
            let count = regimes.iter().copied().max().unwrap_or(0) + 1;
            check_workspace(n.saturating_mul(count + 4))?;
            let mut counts = vec![0; count];
            let mut weights = vec![vec![0.; count]; n];
            for (row, &r) in weights.iter_mut().zip(regimes) {
                row[r] = 1.;
                counts[r] += 1;
            }
            if counts.iter().any(|&m| m < x.ncols()) {
                return Err(invalid(
                    "hard regimes need at least one row per variable, with no missing regimes",
                ));
            }
            let mut result = profiles(x, &weights)?;
            result.counts = Some(counts);
            Ok(result)
        }
        VarianceShiftMethod::Smooth {
            transition,
            center,
            slope,
        } => {
            if transition.len() != n || !center.is_finite() || !slope.is_finite() || *slope <= 0. {
                return Err(invalid(
                    "logistic regimes require an aligned series and positive slope",
                ));
            }
            check_finite(transition)?;
            let weights = transition
                .iter()
                .map(|v| {
                    let p = logistic((v - center) * slope)?;
                    Ok(vec![1. - p, p])
                })
                .collect::<Result<Vec<_>>>()?;
            profiles(x, &weights)
        }
        VarianceShiftMethod::Profiles { weights } => profiles(x, weights),
        VarianceShiftMethod::Markov { .. } => {
            profiles(x, drivers.ok_or_else(|| invalid("missing Markov weights"))?)
        }
        VarianceShiftMethod::Volatility { .. }
        | VarianceShiftMethod::Garch { .. }
        | VarianceShiftMethod::Stochastic { .. } => {
            let paths = if let VarianceShiftMethod::Volatility { paths } = method {
                paths.as_slice()
            } else {
                drivers.ok_or_else(|| invalid("missing log variance path"))?
            };
            let count = check_paths(paths, n, 1)?;
            check_work(
                n.saturating_mul(count * x.ncols() * x.ncols()),
                "volatility moments",
            )?;
            let mut matrices = Vec::new();
            for col in 0..count {
                let mean = paths.iter().map(|r| r[col] / n as f64).sum::<f64>();
                let weights: Vec<_> = paths.iter().map(|r| (r[col] - mean) / n as f64).collect();
                matrices.push(weighted(x, &weights));
            }
            Ok(Targets {
                labels: (0..count).map(|j| format!("log_variance_{j}")).collect(),
                matrices,
                counts: None,
            })
        }
        VarianceShiftMethod::Lewis { lags } => lewis(x, lags),
    }
}

fn pairs(profiles: &Matrix, counts: Option<&[usize]>, tol: f64) -> Result<Vec<VariancePair>> {
    let mut pairs = Vec::new();
    for i in 0..profiles.nrows() {
        for j in i + 1..profiles.nrows() {
            let a = profiles.row(i);
            let b = profiles.row(j);
            let distance = (a - b).norm() / a.norm().max(b.norm()).max(1.);
            let mut pair = VariancePair {
                first: i,
                second: j,
                distance,
                distinct: distance > tol,
                statistic: None,
                df: None,
                p_value: None,
            };
            if let Some(counts) = counts
                && a.iter().chain(b.iter()).all(|v| *v > 0.)
            {
                // Var(log s_i^2 - log s_j^2) = 4/n_r for independent
                // Gaussian components, conditional on a common rotation.
                let ratios: Vec<_> = a
                    .iter()
                    .zip(b.iter())
                    .map(|(&x, &y)| log(x) - log(y))
                    .collect();
                let mean = ratios
                    .iter()
                    .zip(counts)
                    .map(|(v, &n)| v * n as f64)
                    .sum::<f64>()
                    / counts.iter().sum::<usize>() as f64;
                let statistic = ratios
                    .iter()
                    .zip(counts)
                    .map(|(v, &n)| (v - mean) * (v - mean) * n as f64 / 4.)
                    .sum();
                let df = counts.len() - 1;
                pair.statistic = Some(statistic);
                pair.df = Some(df);
                pair.p_value = Some(chi_squared_survival(statistic, df)?);
            }
            pairs.push(pair);
        }
    }
    Ok(pairs)
}

struct VarianceMoments {
    sample: Sample,
    drivers: Option<Vec<Vec<f64>>>,
    targets: Targets,
}

fn variance_moments(spec: &VarianceShiftSpec) -> Result<VarianceMoments> {
    let (n_obs, k) = validate(&spec.names, &spec.innovations)?;
    if !(spec.tolerance > 0. && spec.tolerance < 1.) {
        return Err(invalid("profile tolerance must be in (0,1)"));
    }
    let sample = Sample::new(&spec.innovations, k)?;
    let drivers = fitted_driver(n_obs, &spec.method)?;
    let targets = targets(&sample.x, &spec.method, drivers.as_deref())?;
    check_finite(targets.matrices.iter().flat_map(|m| m.iter()))?;
    Ok(VarianceMoments {
        sample,
        drivers,
        targets,
    })
}

/// Jointly diagonalize innovation second moments across variance drivers.
///
/// # Arguments
///
/// * `spec` - [`crate::VarianceShiftSpec`] contains at least eight complete dates
///   of reduced-form innovations for two to five named series. Flatten by
///   date then series in original units, with nonsingular pooled covariance.
///   Align each supplied regime, proxy or instrument row with the matching
///   innovation date. For Lewis identification, supply positive lags in
///   observation periods instead. Choose `tolerance` strictly between zero
///   and one as the relative distance required to distinguish two profiles.
///   It is independent of the conditional Wald test.
///
/// # Returns
///
/// [`crate::VarianceShiftFit`] reports the impact and date-by-shock history
/// in the selected orientation, plus one profile per shock. A successful
/// fit with `identified == false` has at least one unresolved pair.
///
/// # References
///
/// - Rigobon (2003), [Identification Through Heteroskedasticity](https://ideas.repec.org/a/tpr/restat/v85y2003i4p777-792.html),
///   for identification through distinct relative variance changes.
/// - Lewis (2021), [Identifying Shocks via Time-Varying Volatility](https://doi.org/10.1093/restud/rdab009),
///   for identification from lagged second moments without supplied regimes.
///
/// # Examples
///
/// Compare the variance profiles of two components across known regimes.
///
/// ```
/// use finstack_quant_econ::{VarianceShiftMethod, VarianceShiftSpec, variance_shifts};
///
/// let fit = variance_shifts(&VarianceShiftSpec {
///     names: vec!["output".into(), "rate".into()],
///     innovations: vec![
///         -1., -2., -1., 2., 1., -2., 1., 2., -2., -1., -2., 1., 2., -1., 2., 1.,
///     ],
///     method: VarianceShiftMethod::External { regimes: vec![0, 0, 0, 0, 1, 1, 1, 1] },
///     tolerance: 1e-6,
/// })?;
/// assert_eq!(fit.pairs.len(), 1);
/// assert!(fit.pairs[0].p_value.is_some());
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
///
/// # Errors
///
/// Rejects singular covariance, malformed regimes or instruments, invalid lag lists,
/// work-limit violations and unconverged rotations.
pub fn variance_shifts(spec: &VarianceShiftSpec) -> Result<VarianceShiftFit> {
    let VarianceMoments {
        sample,
        drivers,
        targets,
    } = variance_moments(spec)?;
    let (n_obs, k) = sample.x.shape();
    let rotation = joint(&targets.matrices, &Matrix::identity(k, k))?;
    let (impact, _, shocks) = sample.decompose(&rotation.c)?;
    let mut profiles = Matrix::zeros(k, targets.matrices.len());
    for (j, a) in targets.matrices.iter().enumerate() {
        profiles.set_column(j, &(rotation.c.tr_mul(a) * &rotation.c).diagonal());
    }
    check_finite(profiles.iter().chain([&rotation.objective]))?;
    let pairs = pairs(&profiles, targets.counts.as_deref(), spec.tolerance)?;
    Ok(VarianceShiftFit {
        drivers,
        n_obs,
        names: spec.names.clone(),
        means: sample.mean,
        whitening: rows_of(&sample.whitening),
        impact: rows_of(&impact),
        shocks: rows_of(&shocks),
        moments: targets.labels,
        profiles: rows_of(&profiles),
        identified: pairs.iter().all(|p| p.distinct),
        pairs,
        residual: rotation.objective,
        iterations: rotation.iterations,
    })
}

#[cfg(test)]
mod tests {
    use super::{VarianceShiftMethod, VarianceShiftSpec, variance_moments};

    #[test]
    fn latent_driver_weights_the_pre_rotation_covariance() {
        // Dense Gaussian conditioning in tests/reference/separation.R.
        let spec = VarianceShiftSpec {
            names: vec!["x".into(), "y".into()],
            innovations: vec![
                -1., -2., -1., 2., 1., -2., 1., 2., -2., -1., -2., 1., 2., -1., 2., 1.,
            ],
            method: VarianceShiftMethod::Stochastic {
                indicator: vec![-1., 1., -1., 1., -2., 2., -2., 2.],
                persistence: 0.7,
                innovation_variance: 0.4,
            },
            tolerance: 1e-6,
        };
        let fit = variance_moments(&spec).unwrap();
        let covariance = &fit.targets.matrices[0];
        assert!((covariance[(0, 0)] - 0.08229601882824018).abs() <= 1e-9);
        assert!((covariance[(0, 1)] - (-0.01657621197133685)).abs() <= 1e-9);
    }
}
