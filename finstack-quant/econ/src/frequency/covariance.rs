//! Long-run score covariance with optional VAR(1) prewhitening.
//! Center before the VAR fit and keep the dates of the residual rows. Exact
//! period offsets then define the lag products regardless of the divisor.

use crate::{
    HacKernel, VarSpec, check_finite, check_names, check_work, check_workspace,
    ensure_finite_computation, map_core_numeric,
    scale::{center_scaled, pow2_exponent, scale_pow2, scaled_levels},
    series::{
        correlogram::{long_run, long_run_sum},
        var::{ROOT_LIMIT, reduced_form},
    },
};
use finstack_quant_core::{
    Error, Result,
    math::linalg::{ColumnScaledDesign, RankCutoff, SvdOptions},
};
use nalgebra::DMatrix;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Divisor applied to the complete weighted sum of lag products.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum LongRunDivisor {
    /// Divide by the number of rows entering the lag calculation.
    Rows,
    /// Divide by the effective row count minus one, regardless of lag.
    RowsMinusOne,
    /// Return unnormalized lag sums, for example for linearized coefficient influences.
    Sum,
}

/// Multivariate kernel covariance with explicit centering and scale.
///
/// Dates may have gaps only when using raw scores. The effective sample
/// size is the number of input rows less one for prewhitening. The bandwidth
/// must be below that size, including for the quadratic spectral kernel.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct LongRunSpec {
    /// Unique nonblank score labels in matrix order.
    pub names: Vec<String>,
    /// Finite row-major observations, one column per name, oldest row first.
    pub scores: Vec<f64>,
    /// Optional strictly increasing integer dates. Omit for consecutive rows.
    pub periods: Option<Vec<i32>>,
    /// Remove each column's arithmetic mean before fitting or weighting.
    pub demean: bool,
    /// Fit a stable VAR(1) without an intercept and recolor its residual covariance.
    /// This requires consecutive rows and consumes the first observation. False
    /// applies the lag window directly to the optionally centered scores.
    pub prewhiten: bool,
    /// Integer width from zero to effective rows minus one. Positive widths set kernel scale to width plus one.
    pub bandwidth: usize,
    /// Lag window. Positive-width quadratic spectral uses every observed pair.
    pub kernel: HacKernel,
    /// Common denominator convention for lagged product sums.
    pub divisor: LongRunDivisor,
}

/// Weighted long-run covariance of the original scores, in column order.
///
/// Read the denominator together with the retained date count. Recoloring
/// undoes the fitted short-run dynamics without restoring the date lost to
/// the first lag.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct LongRunFit {
    /// Series labels for rows and columns of both matrices.
    pub names: Vec<String>,
    /// Number of lag-product observations after losing one row if prewhitened.
    pub n_obs: usize,
    /// Retained score dates in chronological order. Omitted dates use the original zero-based row indexes.
    pub periods: Vec<i32>,
    /// Denominator policy applied to every weighted lag product.
    pub divisor: LongRunDivisor,
    /// Denominator applied to the weighted sum, one for unnormalized output.
    pub denominator: f64,
    /// Whether centering was applied before any prewhitening.
    pub demean: bool,
    /// Lag window used for the covariance calculation.
    pub kernel: HacKernel,
    /// Requested bandwidth in observation periods, zero for contemporaneous score products only.
    pub bandwidth: usize,
    /// Score covariance after any recoloring, in product units. No eigenvalue projection.
    pub covariance: Vec<Vec<f64>>,
    /// Fitted VAR(1) slopes by equation then lagged series, absent without prewhitening.
    pub coefficients: Option<Vec<Vec<f64>>>,
    /// Largest modulus of a VAR(1) root, absent without prewhitening.
    pub spectral_radius: Option<f64>,
}

/// Estimate long-run covariance on exact dated pairs, optionally after VAR(1) filtering.
///
/// Prewhitening uses the selected centering policy on the full sample and
/// regresses each series on all first lags without a constant. Weight raw
/// innovations, then solve for both sides of the long-run response with
/// I − A, where A is the fitted lag matrix. The denominator uses the
/// innovation row count. Zero bandwidth keeps only contemporaneous products.
///
/// # Arguments
///
/// * `spec` - Use [`crate::LongRunSpec`] with finite score rows flattened by date,
///   one column per unique label. Optional increasing integer dates set lag
///   distances. Prewhitening requires consecutive dates and consumes one row. Choose
///   a bandwidth from zero through the remaining row count minus one. The divisor
///   controls normalization of every lag sum.
///
/// # Returns
///
/// A [`crate::LongRunFit`] with the square covariance in the original score
/// order. The reported dates and denominator refer to the rows entering
/// the lag products. Only prewhitened fits report slopes and a root radius.
/// No projection onto positive semidefinite matrices is applied.
///
/// # Examples
///
/// ```
/// use finstack_quant_econ::{HacKernel, LongRunDivisor, LongRunSpec, long_run_covariance};
///
/// let fit = long_run_covariance(&LongRunSpec {
///     names: vec!["growth".into(), "surprise".into()],
///     scores: vec![2., 1., 3., -1., 0., 4.],
///     periods: Some(vec![10, 11, 13]), demean: true, prewhiten: false,
///     bandwidth: 1, kernel: HacKernel::Bartlett, divisor: LongRunDivisor::Rows,
/// })?;
/// assert_eq!(fit.periods, [10, 11, 13]);
/// assert!(fit.coefficients.is_none());
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
///
/// # Errors
///
/// Rejects invalid shapes or dates, unsupported bandwidths, unrepresentable
/// products and excessive work or memory. Prewhitening additionally rejects
/// gaps, deficient designs, singular innovations and unstable fitted dynamics.
///
/// # References
///
/// - Andrews (1991),
///   [Heteroskedasticity and Autocorrelation Consistent Covariance Matrix Estimation](https://personal.utdallas.edu/~d.sul/Econo2/andrews91.pdf).
/// - Andrews and Monahan (1992),
///   [An Improved Heteroskedasticity and Autocorrelation Consistent Covariance Matrix Estimator](https://doi.org/10.2307/2951574).
///   Applies when prewhitening is enabled.
pub fn long_run_covariance(spec: &LongRunSpec) -> Result<LongRunFit> {
    let k = spec.names.len();
    if k == 0 || !spec.scores.len().is_multiple_of(k) {
        return Err(Error::Validation(
            "Long-run scores need complete rows and nonempty column names".into(),
        ));
    }
    let n = spec.scores.len() / k;
    let n_obs = n.saturating_sub(usize::from(spec.prewhiten));
    if spec.bandwidth >= n_obs || (spec.divisor == LongRunDivisor::RowsMinusOne && n_obs < 2) {
        return Err(Error::Validation(
            "Invalid long-run bandwidth or insufficient rows for the requested divisor".into(),
        ));
    }
    let cells = k.saturating_mul(k);
    let support = spec.kernel.support(spec.bandwidth, n_obs);
    check_work(
        n.saturating_mul(cells)
            .saturating_mul(support.saturating_add(1))
            .saturating_add(if spec.prewhiten {
                k.saturating_pow(3)
            } else {
                0
            }),
        "Long-run covariance",
    )?;
    check_workspace(
        n.saturating_mul(k)
            .saturating_mul(if spec.prewhiten { 20 } else { 6 })
            .saturating_add(cells.saturating_mul(18)),
    )?;
    check_names(&spec.names, false)?;
    check_finite(&spec.scores)?;
    let dates: Vec<i64> = match &spec.periods {
        Some(dates) => {
            if dates.len() != n
                || dates
                    .windows(2)
                    .any(|w| w[1] <= w[0] || (spec.prewhiten && w[0].checked_add(1) != Some(w[1])))
            {
                return Err(Error::Validation("Long-run covariance requires aligned increasing periods, consecutive for prewhitening".into()));
            }
            dates.iter().map(|&t| i64::from(t)).collect()
        }
        None => (0..n).map(|t| t as i64).collect(),
    };
    let mut fit = LongRunFit {
        names: spec.names.clone(),
        n_obs,
        periods: dates[n - n_obs..].iter().map(|&t| t as i32).collect(),
        divisor: spec.divisor,
        denominator: match spec.divisor {
            LongRunDivisor::Rows => n_obs as f64,
            LongRunDivisor::RowsMinusOne => (n_obs - 1) as f64,
            LongRunDivisor::Sum => 1.,
        },
        demean: spec.demean,
        kernel: spec.kernel,
        bandwidth: spec.bandwidth,
        covariance: Vec::new(),
        coefficients: None,
        spectral_radius: None,
    };
    if spec.prewhiten {
        whiten(spec, &dates, &mut fit)?;
    } else {
        fit.covariance = weighted(spec, &dates, &spec.scores, spec.demean)?;
    }
    Ok(fit)
}

fn weighted(
    spec: &LongRunSpec,
    dates: &[i64],
    data: &[f64],
    demean: bool,
) -> Result<Vec<Vec<f64>>> {
    let k = spec.names.len();
    let columns: Vec<Vec<_>> = (0..k)
        .map(|i| data.chunks_exact(k).map(|row| row[i]).collect())
        .collect();
    let refs: Vec<_> = columns.iter().map(Vec::as_slice).collect();
    if spec.divisor == LongRunDivisor::Sum {
        return long_run_sum(dates, &refs, spec.bandwidth, spec.kernel, demean);
    }
    let mut cov = long_run(dates, &refs, spec.bandwidth, spec.kernel, demean)?;
    if spec.divisor == LongRunDivisor::RowsMinusOne {
        let correction = dates.len() as f64 / (dates.len() - 1) as f64;
        for value in cov.iter_mut().flatten() {
            *value =
                ensure_finite_computation(*value * correction, "Long-run covariance overflowed")?;
        }
    }
    Ok(cov)
}

fn whiten(spec: &LongRunSpec, dates: &[i64], fit: &mut LongRunFit) -> Result<()> {
    let k = spec.names.len();
    // Estimate and solve in power-of-two units. Undo the similarity
    // transform on lag coefficients and the congruence on covariances.
    let mut scaled = vec![0.; spec.scores.len()];
    let mut exponents = Vec::with_capacity(k);
    for j in 0..k {
        let series: Vec<_> = spec.scores.chunks_exact(k).map(|row| row[j]).collect();
        let (values, exponent) = if spec.demean {
            let (values, _, exponent) = center_scaled(&series)?;
            (values, exponent)
        } else {
            let (values, scale) = scaled_levels(&series)?;
            (values, pow2_exponent(scale)?)
        };
        for (row, value) in scaled.chunks_exact_mut(k).zip(values) {
            row[j] = value;
        }
        exponents.push(exponent);
    }
    let model = VarSpec {
        names: spec.names.clone(),
        lags: 1,
        intercept: false,
        horizon: 1,
    };
    let (var, radius) = reduced_form(&scaled, &model, false)?;
    if radius >= ROOT_LIMIT {
        return Err(Error::Validation(
            "Prewhitening requires a stable VAR(1)".into(),
        ));
    }
    let omega = weighted(spec, &dates[1..], &var.innovations, false)?;
    let a = DMatrix::from_row_slice(k, k, &var.coefficients);
    let error = |e| map_core_numeric("Long-run VAR recoloring", e);
    let design = ColumnScaledDesign::new(
        DMatrix::identity(k, k) - &a,
        SvdOptions::thin(),
        RankCutoff::MaxDimEps { factor: 8. },
    )
    .map_err(error)?;
    let left = design
        .solve(&DMatrix::from_fn(k, k, |i, j| omega[i][j]))
        .map_err(error)?;
    let recolored = design.solve(&left.transpose()).map_err(error)?;
    let mut slopes = vec![vec![0.; k]; k];
    let mut result = vec![vec![0.; k]; k];
    for i in 0..k {
        for j in 0..k {
            slopes[i][j] = restore(a[(i, j)], exponents[i] - exponents[j])?;
            if j >= i {
                let value = restore(
                    recolored[(i, j)] * 0.5 + recolored[(j, i)] * 0.5,
                    exponents[i] + exponents[j],
                )?;
                result[i][j] = value;
                result[j][i] = value;
            }
        }
    }
    fit.covariance = result;
    fit.coefficients = Some(slopes);
    fit.spectral_radius = Some(radius);
    Ok(())
}

fn restore(x: f64, exponent: i32) -> Result<f64> {
    let value = scale_pow2(x, exponent);
    if !value.is_finite() || (x != 0. && value == 0.) {
        return Err(Error::Computation(
            "VAR recoloring outside floating-point range".into(),
        ));
    }
    Ok(value)
}
