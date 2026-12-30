//! Cointegration tests for complete consecutive levels, with the tested
//! relationship and its estimation sample available for out-of-sample use.
//!
//! Engle & Granger (1987), [error correction](https://doi.org/10.2307/1913236),
//! MacKinnon (1994, 2010), [critical values](https://ageconsearch.umn.edu/record/273723/files/qed_wp_1227.pdf),
//! Johansen (1991), [Gaussian systems](https://doi.org/10.2307/2938278).
//!
//! The two-step test fixes a dependent leg and reports a spread in its units. Johansen
//! estimates a system rank and a basis for a space of spreads. Both use levels on the
//! original common grid and report the smaller sample used by the lagged regression.

use crate::{
    AdfRegression, AdfSpec, check_names, check_workspace,
    checks::map_core_numeric,
    regression::linear::negligible_residual,
    scale::scaled_levels,
    series::adf::{tau_critical_values, tau_probability, tau_statistic},
};
use finstack_quant_core::math::elementary;
use finstack_quant_core::{
    Error, Result,
    math::{
        linalg::{BoundedSvd, SvdOptions},
        stats::LeastSquares,
        summation::neumaier_sum,
    },
};
use nalgebra::DMatrix;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Ordered two-security cointegrating regression and residual test.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct EngleGrangerSpec {
    /// Number of lagged residual changes to include after differencing. Each lag removes one
    /// more observation from the second step. Use zero for the unaugmented test.
    pub lags: usize,
    /// First-step constant or constant and linear trend. Both are excluded
    /// from the second step. The no-intercept specification is rejected because no critical
    /// values are supplied for it.
    pub regression: AdfRegression,
}

/// Left-tailed Engle–Granger test of the null of no cointegration.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct EngleGrangerTest {
    /// Second-step observations after differencing and lagging the residuals.
    pub n_obs: usize,
    /// Number of lagged changes included in the residual regression.
    pub lags: usize,
    /// Deterministic terms of the first step and the reference distribution.
    pub regression: AdfRegression,
    /// First-stage levels intercept in dependent-series units, evaluated at time zero when a
    /// trend is included.
    pub intercept: f64,
    /// Slope on one-based time in dependent units per period, zero without a trend.
    pub trend: f64,
    /// Slope on the second series in units of the first per unit of the second.
    pub hedge_ratio: f64,
    /// Full sample of y minus the fitted intercept, time term and hedged x.
    pub residuals: Vec<f64>,
    /// Lagged-residual coefficient divided by its classical standard error.
    pub statistic: f64,
    /// MacKinnon asymptotic left-tail probability for two integrated series.
    pub p_value: f64,
    /// Reject below this value at 1%, using the first-step sample size minus one.
    pub critical_1pct: f64,
    /// Reject below this value at 5%.
    pub critical_5pct: f64,
    /// Reject below this value at 10%.
    pub critical_10pct: f64,
}

/// Estimate the hedge in y = intercept + trend × time + hedge_ratio × x + residual
/// and test the fitted residuals for a unit root.
///
/// The order matters. Choose the dependent leg before looking at test results.
/// The reference assumes both series are integrated of order one. A small
/// p-value favours cointegration. The MacKinnon finite-sample values extrapolate
/// below 20 first differences.
///
/// # Arguments
///
/// * `y` - Finite levels of the series to explain, oldest first, equally spaced and in one
///   consistent unit. This choice fixes the orientation and units of the fitted residual
///   spread.
/// * `x` - One finite hedge-leg level per observation of `y`, on the same dates and in fixed
///   units. A positive fitted slope means subtracting this leg when forming the spread.
/// * `spec` - [`crate::EngleGrangerSpec`] selects a constant or a constant plus a linear
///   trend in the levels fit. Set the number of lagged residual changes in the second
///   regression independently. Zero gives the unaugmented test. Leave positive residual
///   degrees of freedom in both steps.
///
/// # Returns
///
/// First-stage hedge coefficients and one residual per supplied pair, followed by the
/// residual ADF test, its effective observation count, asymptotic p-value and finite-sample
/// critical values. Use [`crate::ecm()`] to model conditional adjustment.
///
/// # Errors
///
/// Rejects missing or unaligned data, unsupported deterministic terms, rank
/// loss, an exact linear relationship, insufficient observations for the
/// requested lags, excessive work and unrepresentable results.
///
/// # Examples
///
/// ```
/// use finstack_quant_econ::{AdfRegression, EngleGrangerSpec, engle_granger};
///
/// let y = [20., 21., 19., 23., 24., 22., 27., 29., 26., 30., 33., 32.];
/// let x = [10., 11., 9., 12., 13., 11., 14., 15., 13., 16., 18., 17.];
/// let fit = engle_granger(&y, &x, &EngleGrangerSpec {
///     regression: AdfRegression::Constant, lags: 1,
/// })?;
/// assert_eq!(fit.residuals.len(), 12);
/// assert_eq!(fit.n_obs, 10);
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
///
/// # References
///
/// * Engle and Granger (1987). [Co-Integration and Error Correction: Representation,
///   Estimation, and Testing](https://doi.org/10.2307/1913236). Two-stage residual procedure.
/// * MacKinnon (2010). [Critical Values for Cointegration
///   Tests](https://ageconsearch.umn.edu/record/273723/files/qed_wp_1227.pdf). Finite-sample
///   critical values.
pub fn engle_granger(y: &[f64], x: &[f64], spec: &EngleGrangerSpec) -> Result<EngleGrangerTest> {
    let trend = spec.regression == AdfRegression::Trend;
    if spec.regression == AdfRegression::None
        || y.len() != x.len()
        || y.len() <= 2 + usize::from(trend)
    {
        return Err(Error::Validation(
            "Engle–Granger requires matched levels with a constant or linear trend and positive residual degrees of freedom".into(),
        ));
    }
    check_workspace(y.len().saturating_mul(48))?;
    let fit = if trend {
        let design: Vec<_> = x
            .iter()
            .enumerate()
            .flat_map(|(i, &v)| [v, (i + 1) as f64])
            .collect();
        LeastSquares::fit(&design, 2, y, true, None)?
    } else {
        LeastSquares::fit(x, 1, y, true, None)?
    };
    if negligible_residual(fit.residuals(), y, true) {
        return Err(Error::Validation(
            "Engle–Granger needs a spread with resolvable variation".into(),
        ));
    }
    let (n_obs, statistic) = tau_statistic(
        fit.residuals(),
        &AdfSpec {
            lags: spec.lags,
            regression: AdfRegression::None,
        },
    )?;
    // MacKinnon's 1994 tau approximations and 2010 response surfaces,
    // Tables 2 and 3, N=2. The number of lagged changes affects the
    // statistic but does not change the levels-regression sample size.
    let (p_value, rows) = if trend {
        (
            tau_probability(
                statistic,
                -21.15,
                -3.19,
                0.63,
                [3.6646, 1.5419, 0.036448],
                [2.85, 0.5272, -0.36622, -0.051695],
            )?,
            [
                [-4.32762, -15.4387, -35.679, 0.0],
                [-3.78057, -9.5106, -12.074, 0.0],
                [-3.49631, -7.0815, -7.538, 21.892],
            ],
        )
    } else {
        (
            tau_probability(
                statistic,
                -18.86,
                -2.62,
                0.92,
                [2.92, 1.5012, 0.039796],
                [2.1945, 0.64695, -0.29198, -0.042377],
            )?,
            [
                [-3.89644, -10.9519, -33.527, 0.0],
                [-3.33613, -6.1101, -6.823, 0.0],
                [-3.04445, -4.2412, -2.72, 0.0],
            ],
        )
    };
    let [critical_1pct, critical_5pct, critical_10pct] = tau_critical_values(y.len() - 1, rows);
    Ok(EngleGrangerTest {
        n_obs,
        lags: spec.lags,
        regression: spec.regression,
        intercept: fit.coefficients()[0],
        trend: fit.coefficients().get(2).copied().unwrap_or_default(),
        hedge_ratio: fit.coefficients()[1],
        residuals: fit.residuals().to_vec(),
        statistic,
        p_value,
        critical_1pct,
        critical_5pct,
        critical_10pct,
    })
}

/// Gaussian vector error-correction system with a common levels order.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct JohansenSpec {
    /// Two through twelve nonblank labels, unique after trimming. Their order indexes both the
    /// series columns and each fitted hedge vector.
    pub names: Vec<String>,
    /// Positive order p of the levels VAR. The test partials out p − 1 lagged changes.
    pub lags: usize,
    /// Unrestricted terms in the change equations. None, a constant alone or
    /// a constant and time trend correspond to Johansen cases I, III and V.
    pub regression: AdfRegression,
}

/// Rank tests using the upper tails of the asymptotic null distributions.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct JohansenRank {
    /// Null rank r, from zero through the number of series minus one.
    pub rank: usize,
    /// Trace statistic testing rank at most r against higher ranks.
    pub trace: f64,
    /// Largest remaining eigenvalue statistic comparing r with r + 1.
    pub max_eigen: f64,
    /// Upper-tail 10% cutoff for testing rank at most `rank` with the trace statistic.
    pub trace_critical_10pct: f64,
    /// Upper-tail 5% cutoff for testing rank at most `rank` with the trace statistic.
    pub trace_critical_5pct: f64,
    /// Upper-tail 1% cutoff for testing rank at most `rank` with the trace statistic.
    pub trace_critical_1pct: f64,
    /// Upper-tail 10% cutoff for the largest remaining eigenvalue test against one additional
    /// relation.
    pub max_eigen_critical_10pct: f64,
    /// Upper-tail 5% cutoff for the largest remaining eigenvalue test against one additional
    /// relation.
    pub max_eigen_critical_5pct: f64,
    /// Upper-tail 1% cutoff for the largest remaining eigenvalue test against one additional
    /// relation.
    pub max_eigen_critical_1pct: f64,
}

/// Estimated hedge directions and sequential Johansen rank tests.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct JohansenTest {
    /// Common rows after excluding the first p observations.
    pub n_obs: usize,
    /// Series order, level lags and deterministic specification.
    pub spec: JohansenSpec,
    /// Squared canonical correlations in descending order.
    pub eigenvalues: Vec<f64>,
    /// One vector per eigenvalue, in original column order. The largest
    /// absolute entry is scaled to +1. Use the leading r rows for rank r.
    pub vectors: Vec<Vec<f64>>,
    /// Tests in increasing order of the null rank.
    pub tests: Vec<JohansenRank>,
    /// First rank retained by the sequential 5% trace tests, or full rank.
    pub trace_rank: usize,
    /// First rank retained by the sequential 5% maximum eigenvalue tests, or full rank.
    pub max_eigen_rank: usize,
}

fn singular() -> Error {
    Error::Validation(
        "Johansen system has a deficient design or singular residual covariance".into(),
    )
}

fn missing_factor() -> Error {
    Error::Internal("Johansen SVD omitted its singular vectors".into())
}

// Thin singular vectors avoid forming the normal matrices, their inverses
// or the T x T residual projection matrix. Require full column rank only
// on the nuisance and residual blocks. Canonical correlations can be zero.
pub(crate) fn decompose(matrix: DMatrix<f64>, full_rank: bool) -> Result<BoundedSvd> {
    let precision = 8.0 * f64::EPSILON * matrix.nrows() as f64;
    let options = SvdOptions {
        compute_u: full_rank,
        eps: precision,
        ..SvdOptions::thin()
    };
    let svd = BoundedSvd::compute(matrix, options)?;
    let s = svd.singular_values();
    if full_rank && s[s.len() - 1] <= precision * s[0] {
        return Err(singular());
    }
    Ok(svd)
}

// Scale columns before factorization so that the choice of basis points
// or decimals does not determine numerical rank.
pub(crate) fn normalize_columns_l2(matrix: &mut DMatrix<f64>) -> Result<Vec<f64>> {
    let mut norms = Vec::with_capacity(matrix.ncols());
    for mut col in matrix.column_iter_mut() {
        let norm = col.norm();
        if norm <= 0.0 || !norm.is_finite() {
            return Err(singular());
        }
        col /= norm;
        norms.push(norm);
    }
    Ok(norms)
}

/// Test cointegration rank and estimate hedge vectors in an ordered basket.
///
/// The test uses lagged levels at t − 1 even at order one. It removes the
/// same unrestricted deterministic terms and lagged differences from both
/// blocks before computing their canonical correlations. Critical values use
/// the MacKinnon–Haug–Michelis response surfaces. A rank of zero gives no
/// evidence for a stationary basket. Full rank is consistent with stationary
/// levels. Individual vectors inside a tied eigenspace are not identified.
///
/// # Arguments
///
/// * `x` - Finite level panel flattened by row in `spec.names` order. Supply consecutive
///   equally spaced observations, oldest first, with fixed units per series. Leave at least
///   twice the series count in residual degrees of freedom after lag trimming and nuisance
///   projection.
/// * `spec` - [`crate::JohansenSpec`] sets the order of two through twelve series and the
///   deterministic terms projected from both blocks. Supply the positive VAR order `p` in
///   levels. Order one includes the lagged levels and no lagged changes.
///
/// # Returns
///
/// Ordered eigenvalues and normalized hedge vectors, a test for each null rank from zero
/// through one less than the series count, and separate sequential 5% decisions for trace
/// and maximum eigenvalue. Use [`crate::vecm()`] for dynamics at a prescribed reduced rank.
///
/// # Errors
///
/// Rejects invalid shapes, unsupported series counts, insufficient periods,
/// singular systems, excessive workspace or work and failed decompositions.
///
/// # Examples
///
/// ```
/// use finstack_quant_econ::{AdfRegression, JohansenSpec, johansen};
///
/// let levels = [
///     20., 10., 21., 11., 19., 9., 23., 12., 24., 13., 22., 11.,
///     27., 14., 29., 15., 26., 13., 30., 16., 33., 18., 32., 17.,
/// ];
/// let fit = johansen(&levels, &JohansenSpec {
///     names: vec!["issuer".into(), "index".into()], lags: 1,
///     regression: AdfRegression::Constant,
/// })?;
/// assert_eq!(fit.tests.len(), 2);
/// assert_eq!(fit.vectors[0].len(), 2);
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
///
/// # References
///
/// * Johansen (1991). [Estimation and Hypothesis Testing of Cointegration Vectors in Gaussian
///   Vector Autoregressive Models](https://doi.org/10.2307/2938278). Reduced-rank likelihood
///   and sequential tests.
pub fn johansen(x: &[f64], spec: &JohansenSpec) -> Result<JohansenTest> {
    let k = spec.names.len();
    if !(2..=12).contains(&k)
        || spec.lags == 0
        || !x.len().is_multiple_of(k)
        || !x.iter().all(|x| x.is_finite())
    {
        return Err(Error::Validation(
            "Johansen requires 2–12 aligned finite series and a positive levels order".into(),
        ));
    }
    check_names(&spec.names, false)?;
    let deterministic = match spec.regression {
        AdfRegression::None => 0,
        AdfRegression::Constant => 1,
        AdfRegression::Trend => 2,
    };
    let n = (x.len() / k).saturating_sub(spec.lags);
    let width = (spec.lags - 1)
        .saturating_mul(k)
        .saturating_add(deterministic);
    if n < width.saturating_add(2 * k) {
        return Err(Error::Validation(
            "Too few rows for the Johansen rank test".into(),
        ));
    }
    crate::check_work(
        n.saturating_mul(width + 2 * k)
            .saturating_mul(width + 2 * k),
        "Johansen lag",
    )?;
    check_workspace(n.saturating_mul((width + 2 * k).saturating_mul(16)))?;

    let mut levels = DMatrix::from_row_slice(n + spec.lags, k, x);
    let mut scales = Vec::with_capacity(k);
    for mut col in levels.column_iter_mut() {
        let (scaled, scale) = scaled_levels(col.as_slice())?;
        // With an unrestricted intercept, translating a column leaves
        // the projection unchanged and preserves small level differences.
        let origin = if deterministic > 0 { scaled[0] } else { 0.0 };
        for (v, s) in col.iter_mut().zip(scaled) {
            *v = s - origin;
        }
        scales.push(scale);
    }
    let changes = DMatrix::from_fn(n + spec.lags - 1, k, |i, j| {
        levels[(i + 1, j)] - levels[(i, j)]
    });
    let mut d = changes.rows(spec.lags - 1, n).into_owned();
    let mut l = levels.rows(spec.lags - 1, n).into_owned();
    normalize_columns_l2(&mut d)?;
    let l_norms = normalize_columns_l2(&mut l)?;
    if width > 0 {
        let mut nuisance = DMatrix::from_fn(n, width, |i, j| {
            if j < deterministic {
                if j == 0 { 1.0 } else { i as f64 }
            } else {
                let col = j - deterministic;
                changes[(i + spec.lags - 2 - col / k, col % k)]
            }
        });
        normalize_columns_l2(&mut nuisance)?;
        let nuisance = decompose(nuisance, true)?;
        let u = nuisance.u().ok_or_else(missing_factor)?;
        for block in [&mut d, &mut l] {
            let scores = u.tr_mul(block);
            *block -= u * scores;
            let correction = u.tr_mul(block);
            *block -= u * correction;
            if block
                .column_iter()
                .any(|c| c.norm() <= 8.0 * f64::EPSILON * n as f64)
            {
                return Err(singular());
            }
        }
    }
    let delta = decompose(d, true)?;
    let lagged = decompose(l, true)?;
    let cross = delta
        .u()
        .ok_or_else(missing_factor)?
        .tr_mul(lagged.u().ok_or_else(missing_factor)?);
    let canonical = decompose(cross, false)?;
    let eigenvalues: Vec<_> = canonical.singular_values().iter().map(|s| s * s).collect();
    if eigenvalues[0] >= 1.0 - 64.0 * f64::EPSILON {
        return Err(singular());
    }
    // The right canonical axes refer to orthonormal level scores. Undo
    // the levels SVD and both scaling operations to recover hedge weights.
    let mut axes = canonical.v_t().ok_or_else(missing_factor)?.clone();
    for (mut col, s) in axes.column_iter_mut().zip(lagged.singular_values()) {
        col /= *s;
    }
    let weights = axes * lagged.v_t().ok_or_else(missing_factor)?;
    let ref_scale = crate::scale::midpoint_power_of_two_scale(&scales)?;
    let mut vectors = Vec::with_capacity(k);
    for row in weights.row_iter() {
        let mut vector: Vec<_> = row
            .iter()
            .enumerate()
            .map(|(j, &v)| v / l_norms[j] / (scales[j] / ref_scale))
            .collect();
        let pivot = vector
            .iter()
            .copied()
            .fold(0.0_f64, |a, b| if a.abs() >= b.abs() { a } else { b });
        for (weight, &raw) in vector.iter_mut().zip(row.iter()) {
            *weight /= pivot;
            if !weight.is_finite() || (*weight == 0.0 && raw != 0.0) {
                return Err(Error::Computation(
                    "Johansen hedge vector is unrepresentable".into(),
                ));
            }
        }
        vectors.push(vector);
    }
    let tests: Vec<_> = (0..k)
        .map(|rank| {
            let (
                [
                    trace_critical_10pct,
                    trace_critical_5pct,
                    trace_critical_1pct,
                ],
                [
                    max_eigen_critical_10pct,
                    max_eigen_critical_5pct,
                    max_eigen_critical_1pct,
                ],
            ) = critical_values(spec.regression, k - rank);
            let max_eigen = -(n as f64) * elementary::log1p(-eigenvalues[rank]);
            let trace = -(n as f64)
                * neumaier_sum(eigenvalues[rank..].iter().map(|&v| elementary::log1p(-v)))
                    .map_err(|err| {
                        map_core_numeric("Johansen trace statistic sum overflowed", err)
                    })?;
            Ok(JohansenRank {
                rank,
                trace,
                max_eigen,
                trace_critical_10pct,
                trace_critical_5pct,
                trace_critical_1pct,
                max_eigen_critical_10pct,
                max_eigen_critical_5pct,
                max_eigen_critical_1pct,
            })
        })
        .collect::<Result<Vec<_>>>()?;
    Ok(JohansenTest {
        n_obs: n,
        spec: spec.clone(),
        eigenvalues,
        vectors,
        trace_rank: tests
            .iter()
            .take_while(|r| r.trace > r.trace_critical_5pct)
            .count(),
        max_eigen_rank: tests
            .iter()
            .take_while(|r| r.max_eigen > r.max_eigen_critical_5pct)
            .count(),
        tests,
    })
}

// MacKinnon, Haug and Michelis, Journal of Applied Econometrics (1999),
// Numerical distribution functions of likelihood ratio tests for cointegration.
// Asymptotic 90%, 95%, 99% quantiles for trace and maximum eigenvalue,
// indexed by the number of stochastic trends under the null. Cross-checked
// against statsmodels 0.15.0 c_sjt and c_sja at orders -1, 0 and 1.
pub(crate) fn critical_values(regression: AdfRegression, trends: usize) -> ([f64; 3], [f64; 3]) {
    let table = match regression {
        AdfRegression::None => [
            [2.9762, 4.1296, 6.9406, 2.9762, 4.1296, 6.9406],
            [10.4741, 12.3212, 16.3640, 9.4748, 11.2246, 15.0923],
            [21.7781, 24.2761, 29.5147, 15.7175, 17.7961, 22.2519],
            [37.0339, 40.1749, 46.5716, 21.8370, 24.1592, 29.0609],
            [56.2839, 60.0627, 67.6367, 27.9160, 30.4428, 35.7359],
            [79.5329, 83.9383, 92.7136, 33.9271, 36.6301, 42.2333],
            [106.7351, 111.7797, 121.7375, 39.9085, 42.7679, 48.6606],
            [137.9954, 143.6691, 154.7977, 45.8930, 48.8795, 55.0335],
            [173.2292, 179.5199, 191.8122, 51.8528, 54.9629, 61.3449],
            [212.4721, 219.4051, 232.8291, 57.7954, 61.0404, 67.6415],
            [255.6732, 263.2603, 277.9962, 63.7248, 67.0756, 73.8856],
            [302.9054, 311.1288, 326.9716, 69.6513, 73.0946, 80.0937],
        ],
        AdfRegression::Constant => [
            [2.7055, 3.8415, 6.6349, 2.7055, 3.8415, 6.6349],
            [13.4294, 15.4943, 19.9349, 12.2971, 14.2639, 18.5200],
            [27.0669, 29.7961, 35.4628, 18.8928, 21.1314, 25.8650],
            [44.4929, 47.8545, 54.6815, 25.1236, 27.5858, 32.7172],
            [65.8202, 69.8189, 77.8202, 31.2379, 33.8777, 39.3693],
            [91.1090, 95.7542, 104.9637, 37.2786, 40.0763, 45.8662],
            [120.3673, 125.6185, 135.9825, 43.2947, 46.2299, 52.3069],
            [153.6341, 159.5290, 171.0905, 49.2855, 52.3622, 58.6634],
            [190.8714, 197.3772, 210.0366, 55.2412, 58.4332, 64.9960],
            [232.1030, 239.2468, 253.2526, 61.2041, 64.5040, 71.2525],
            [277.3740, 285.1402, 300.2821, 67.1307, 70.5392, 77.4877],
            [326.5354, 334.9795, 351.2150, 73.0563, 76.5734, 83.7105],
        ],
        AdfRegression::Trend => [
            [2.7055, 3.8415, 6.6349, 2.7055, 3.8415, 6.6349],
            [16.1619, 18.3985, 23.1485, 15.0006, 17.1481, 21.7465],
            [32.0645, 35.0116, 41.0815, 21.8731, 24.2522, 29.2631],
            [51.6492, 55.2459, 62.5202, 28.2398, 30.8151, 36.1930],
            [75.1027, 79.3422, 87.7748, 34.4202, 37.1646, 42.8612],
            [102.4674, 107.3429, 116.9829, 40.5244, 43.4183, 49.4095],
            [133.7852, 139.2780, 150.0778, 46.5583, 49.5875, 55.8171],
            [169.0618, 175.1584, 187.1891, 52.5858, 55.7302, 62.1741],
            [208.3582, 215.1268, 228.2226, 58.5316, 61.8051, 68.5030],
            [251.6293, 259.0267, 273.3838, 64.5292, 67.9040, 74.7434],
            [298.8836, 306.8988, 322.4264, 70.4630, 73.9355, 81.0678],
            [350.1125, 358.7190, 375.3203, 76.4081, 79.9878, 87.2395],
        ],
    };
    let [a, b, c, d, e, f] = table[trends - 1];
    ([a, b, c], [d, e, f])
}
