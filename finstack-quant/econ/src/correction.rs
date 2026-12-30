//! Error correction for a conditional pair or a jointly estimated system.
//! See [Engle and Granger (1987)](https://doi.org/10.2307/1913236) and
//! [Johansen (1991)](https://doi.org/10.2307/2938278).
//!
//! The conditional equation uses a supplied scenario for the hedge. The vector model
//! evolves all legs jointly at a declared rank. In both cases the fitted dynamics remain
//! available when the evidence or stability conditions preclude a forecast.

use crate::{
    AdfRegression, EngleGrangerSpec, EngleGrangerTest, JohansenSpec, JohansenTest, check_workspace,
    engle_granger, johansen,
    series::var::{ROOT_LIMIT, ar_radius, companion_eigenvalues},
};
use finstack_quant_core::{
    Error, InputError, Result,
    math::{
        stats::{DesignOptions, LeastSquares, PreparedDesign},
        summation::{neumaier_sum, scaled_dot, scaled_dot_pairs},
    },
};
use nalgebra::DMatrix;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Two aligned level histories and a conditional future path for the hedge leg.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct EcmSpec {
    /// Dependent levels on consecutive equally spaced dates, oldest first.
    pub y: Vec<f64>,
    /// One finite hedge level per dependent level, in fixed units on the same dates.
    /// Conditional projections assume this leg is weakly exogenous.
    pub x: Vec<f64>,
    /// First-step deterministic terms and residual unit-root test lags.
    pub relation: EngleGrangerSpec,
    /// Number `q` of lagged changes of each series. Supply more than `3q + 4` level pairs to
    /// fit the change equation. Zero retains the current hedge change and previous spread.
    pub lags: usize,
    /// Finite hedge scenario in the same units as `x`, one level per forecast period starting
    /// immediately after training. Leave empty for estimation only.
    pub future_x: Vec<f64>,
}

/// Conditional equation for changes in the first series around its fitted long-run relation.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct EcmFit {
    /// Estimated levels equation, training spreads and residual-based cointegration test.
    pub relation: EngleGrangerTest,
    /// Unrestricted intercept of the change equation in dependent units per period.
    pub intercept: f64,
    /// Loading on the previous period's fitted spread.
    pub adjustment: f64,
    /// Effect per unit of contemporaneous hedge change.
    pub impact: f64,
    /// Change coefficients by increasing lag, dependent then hedge at each lag.
    pub short_run: Vec<f64>,
    /// One-step errors in dependent units, starting after the first lags + 1 observations.
    pub residuals: Vec<f64>,
    /// Largest absolute root of the conditional levels companion, holding the hedge path fixed.
    pub spectral_radius: f64,
    /// Conditional dependent levels, one for each supplied future hedge value if supported.
    pub forecasts: Option<Vec<f64>>,
    /// Reason the forecast is withheld, if any.
    pub unavailable: Option<String>,
}

/// Fit a two-step conditional error-correction equation and project levels.
///
/// Treat both series as integrated of order one. Regress the dependent change
/// on a constant, the lagged Engle–Granger residual, current hedge change and
/// the requested lagged changes. The hedge path is a scenario, excluded from
/// estimation. Forecasting requires the 5% residual test to reject a unit
/// root and stable conditional dynamics. Coefficients are descriptive
/// estimates. Forecasts exclude parameter and hedge-path uncertainty.
///
/// # Arguments
///
/// * `spec` - [`crate::EcmSpec`] pairs finite consecutive dependent and weakly exogenous
///   hedge levels on the same dates. Set the residual-test lag count in `relation`
///   separately from the short-run change order `lags`. To project conditional levels,
///   supply `future_x` in hedge units beginning immediately after training. Its length sets
///   the forecast horizon.
///
/// # Returns
///
/// The fitted relation, adjustment and short-run coefficients, innovation series and
/// stability diagnostic. Supported forecasts contain one level per scenario row, possibly
/// empty. Otherwise `forecasts` is absent and `unavailable` explains the failed check.
///
/// # Errors
///
/// Rejects invalid histories, nonfinite scenarios, deficient designs,
/// excessive workspace and unrepresentable projections.
///
/// # Examples
///
/// ```
/// use finstack_quant_econ::{AdfRegression, EcmSpec, EngleGrangerSpec, ecm};
///
/// let fit = ecm(&EcmSpec {
///     y: vec![20., 21., 19., 23., 24., 22., 27., 29., 26., 30., 33., 32.],
///     x: vec![10., 11., 9., 12., 13., 11., 14., 15., 13., 16., 18., 17.],
///     relation: EngleGrangerSpec { regression: AdfRegression::Constant, lags: 0 },
///     lags: 1, future_x: vec![18., 19.],
/// })?;
/// assert_eq!(fit.short_run.len(), 2);
/// match fit.forecasts {
///     Some(levels) => assert_eq!(levels.len(), 2),
///     None => assert!(fit.unavailable.is_some()),
/// }
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
///
/// # References
///
/// * Engle and Granger (1987). [Co-Integration and Error Correction: Representation,
///   Estimation, and Testing](https://doi.org/10.2307/1913236). The conditional equation here
///   treats the future hedge path as given.
pub fn ecm(spec: &EcmSpec) -> Result<EcmFit> {
    let n = spec.y.len();
    let q = spec.lags;
    let rows = n.saturating_sub(q).saturating_sub(1);
    if rows <= q.saturating_mul(2).saturating_add(3) || spec.future_x.iter().any(|v| !v.is_finite())
    {
        return Err(Error::Validation(
            "ECM needs finite scenarios and positive residual degrees of freedom".into(),
        ));
    }
    let width = 2 * q + 3;
    let horizon = spec.future_x.len();
    crate::checks::check_work(
        n.saturating_mul(width)
            .saturating_mul(width)
            .saturating_add(horizon.saturating_mul(width)),
        "Error-correction",
    )?;
    check_workspace(
        n.saturating_mul(width)
            .saturating_mul(16)
            .saturating_add(horizon.saturating_mul(4)),
    )?;
    let relation = engle_granger(&spec.y, &spec.x, &spec.relation)?;
    let mut path = spec.y.clone();
    let mut hedge = spec.x.clone();
    hedge.extend_from_slice(&spec.future_x);
    let mut design = Vec::with_capacity(rows * (2 * q + 2));
    let mut target = Vec::with_capacity(rows);
    let append = |row: &mut Vec<f64>, t: usize, y: &[f64], spread: f64| {
        row.extend([spread, hedge[t] - hedge[t - 1]]);
        for i in (t - q..t).rev() {
            row.extend([y[i] - y[i - 1], hedge[i] - hedge[i - 1]]);
        }
    };
    for t in q + 1..n {
        append(&mut design, t, &path, relation.residuals[t - 1]);
        target.push(path[t] - path[t - 1]);
    }
    let fit = LeastSquares::fit(&design, 2 * q + 2, &target, true, None)?;
    let b = fit.coefficients();
    // Convert lagged dependent differences into the level polynomial.
    let mut slopes = vec![0.; q + 1];
    slopes[0] = 1. + b[1];
    for (i, &g) in b[3..].iter().step_by(2).enumerate() {
        slopes[i] += g;
        slopes[i + 1] -= g;
    }
    let spectral_radius = ar_radius(&slopes)?;
    let unavailable = if relation.statistic >= relation.critical_5pct {
        Some("Engle–Granger does not reject no cointegration at 5%".into())
    } else if spectral_radius >= ROOT_LIMIT {
        Some("The conditional adjustment is unstable".into())
    } else {
        None
    };
    let forecasts = if unavailable.is_none() {
        for t in n..hedge.len() {
            let spread = scaled_dot_pairs(
                [
                    (path[t - 1], 1.),
                    (-relation.intercept, 1.),
                    (-relation.trend, t as f64),
                    (-relation.hedge_ratio, hedge[t - 1]),
                ]
                .into_iter(),
            )?;
            design.clear();
            append(&mut design, t, &path, spread);
            path.push(next_level(path[t - 1], b[0], &b[1..], &design, None)?);
        }
        Some(path.split_off(n))
    } else {
        None
    };
    Ok(EcmFit {
        relation,
        intercept: b[0],
        adjustment: b[1],
        impact: b[2],
        short_run: b[3..].to_vec(),
        residuals: fit.residuals().to_vec(),
        spectral_radius,
        forecasts,
        unavailable,
    })
}

fn next_level(
    last: f64,
    constant: f64,
    coefficients: &[f64],
    row: &[f64],
    trend: Option<(f64, f64)>,
) -> Result<f64> {
    if coefficients.len() != row.len() {
        return Err(InputError::DimensionMismatch.into());
    }
    let terms = coefficients.iter().copied().zip(row.iter().copied());
    scaled_dot_pairs(
        [(last, 1.), (constant, 1.)]
            .into_iter()
            .chain(trend)
            .chain(terms),
    )
}

/// Fixed-rank vector error-correction model for a basket of integrated series.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct VecmSpec {
    /// Consecutive equally spaced levels, one row per date (oldest first) with
    /// one value per series in `system.names` order.
    pub levels: Vec<Vec<f64>>,
    /// [`crate::JohansenSpec`] supplies the column order and unrestricted deterministic terms.
    /// Its positive levels order `p` determines `p − 1` lagged changes per series.
    pub system: JohansenSpec,
    /// Prespecified number of cointegrating relations, strictly between zero and the series count.
    pub rank: usize,
    /// Number of periods to project, zero for estimation only.
    pub horizon: usize,
}

/// Reduced-rank estimates with rank evidence, transitory dynamics and forecasts.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct VecmFit {
    /// Rank tests and directions. The first rank vectors give the rows of beta transpose.
    pub relation: JohansenTest,
    /// Number of relations imposed at estimation.
    pub rank: usize,
    /// Adjustment matrix alpha, flattened by equation then relation.
    pub adjustment: Vec<f64>,
    /// Coefficients on lagged changes by equation, lag 1 through p − 1, then series.
    pub short_run: Vec<f64>,
    /// Intercept per change equation in original units, zero when excluded.
    pub intercept: Vec<f64>,
    /// Linear time coefficient per equation, with time one at the first level observation.
    pub trend: Vec<f64>,
    /// Innovation rows by date then series after dropping p initial observations.
    pub residuals: Vec<f64>,
    /// Maximum-likelihood residual covariance, row-major with divisor n_obs.
    pub covariance: Vec<f64>,
    /// Radius of the spread and lagged-change dynamics excluding the common unit roots.
    pub transitory_radius: f64,
    /// Future levels by horizon then series in original units if supported.
    pub forecasts: Option<Vec<f64>>,
    /// Reason the forecast is withheld, if any.
    pub unavailable: Option<String>,
}

// Stack beta' y_t and p−1 consecutive changes. This removes exactly the
// k−r imposed common trends before testing the transitory companion.
pub(crate) fn transitory_radius(
    beta: &[Vec<f64>],
    rows: &[Vec<f64>],
    scales: &[f64],
) -> Result<f64> {
    let k = rows.len();
    let r = beta.len();
    let width = rows[0].len();
    let mut matrix = DMatrix::zeros(width, width);
    for (i, relation) in beta.iter().enumerate() {
        for j in 0..width {
            let terms = relation.iter().zip(rows).map(|(&w, row)| (w, row[j]));
            matrix[(i, j)] = scaled_dot_pairs(terms.chain([(f64::from(i == j), 1.)]))?;
        }
    }
    for i in r..width {
        if i < r + k {
            for (j, &coefficient) in rows[i - r].iter().enumerate() {
                matrix[(i, j)] = coefficient;
            }
        } else {
            matrix[(i, i - k)] = 1.;
        }
    }
    // A diagonal similarity uses each series' innovation scale and the
    // largest scaled hedge exposure. It leaves the roots unchanged.
    let mut scale: Vec<_> = beta
        .iter()
        .map(|b| {
            b.iter()
                .zip(scales)
                .map(|(w, s)| w.abs() * s)
                .fold(0., f64::max)
        })
        .collect();
    scale.extend(scales.iter().copied().cycle().take(width - r));
    for (i, mut row) in matrix.row_iter_mut().enumerate() {
        for (a, &s) in row.iter_mut().zip(&scale) {
            *a = *a * s / scale[i];
            if !a.is_finite() {
                return Err(Error::Computation(
                    "VECM transition exceeds the finite range".into(),
                ));
            }
        }
    }
    companion_eigenvalues(matrix, width)
}

struct ValidatedVecm {
    k: usize,
    p: usize,
    r: usize,
    levels: Vec<f64>,
    relation: JohansenTest,
    width: usize,
    cols: usize,
    constant: bool,
    trend: bool,
}

struct VecmEquations {
    residuals: Vec<f64>,
    covariance: Vec<f64>,
    intercept: Vec<f64>,
    slopes: Vec<f64>,
    equations: Vec<Vec<f64>>,
    scales: Vec<f64>,
}

fn prepare_vecm(spec: &VecmSpec) -> Result<ValidatedVecm> {
    let k = spec.system.names.len();
    let p = spec.system.lags;
    let r = spec.rank;
    if r == 0 || r >= k {
        return Err(Error::Validation(
            "VECM needs a positive, less than full rank".into(),
        ));
    }
    if spec.levels.iter().any(|row| row.len() != k) {
        return Err(Error::Validation(
            "VECM levels need one value per series on every date".into(),
        ));
    }
    let levels = spec.levels.concat();
    let relation = johansen(&levels, &spec.system)?;
    let n = relation.n_obs;
    let width = r + k * (p - 1);
    let trend = spec.system.regression == AdfRegression::Trend;
    let constant = spec.system.regression != AdfRegression::None;
    let cols = width + usize::from(trend);
    let horizon = spec.horizon.saturating_mul(k);
    crate::checks::check_work(
        n.saturating_mul(cols)
            .saturating_mul(cols)
            .saturating_add(horizon.saturating_mul(cols)),
        "Error-correction",
    )?;
    check_workspace(
        n.saturating_mul(cols)
            .saturating_mul(16)
            .saturating_add(horizon.saturating_mul(4)),
    )?;
    if relation.eigenvalues[r - 1] - relation.eigenvalues[r] <= 64. * f64::EPSILON * n as f64 {
        return Err(Error::Validation(
            "VECM rank cuts a tied canonical subspace".into(),
        ));
    }
    Ok(ValidatedVecm {
        k,
        p,
        r,
        levels,
        relation,
        width,
        cols,
        constant,
        trend,
    })
}

fn append_vecm_row(
    row: &mut Vec<f64>,
    t: usize,
    y: &[f64],
    beta: &[Vec<f64>],
    k: usize,
    p: usize,
    trend: bool,
) -> Result<()> {
    let last = &y[(t - 1) * k..t * k];
    for weights in beta {
        row.push(scaled_dot(last, weights)?);
    }
    for lag in 1..p {
        let start = (t - lag) * k;
        for j in start..start + k {
            row.push(y[j] - y[j - k]);
        }
    }
    if trend {
        row.push((t + 1) as f64);
    }
    Ok(())
}

pub(crate) fn vecm_covariance(residuals: &[f64], k: usize) -> Result<(Vec<f64>, Vec<f64>)> {
    let mut residual_scales = vec![0.0_f64; k];
    for (j, scale) in residual_scales.iter_mut().enumerate() {
        *scale = residuals
            .chunks_exact(k)
            .map(|row| row[j].abs())
            .fold(0.0, f64::max);
        if *scale == 0.0 {
            return Err(Error::Validation(
                "VECM residual covariance must be positive definite".into(),
            ));
        }
    }
    let covariance =
        crate::series::var::scaled_innovation_covariance(residuals, k, &residual_scales)?;
    let impact = DMatrix::from_row_slice(k, k, &covariance)
        .cholesky()
        .ok_or_else(|| {
            Error::Validation("VECM residual covariance must be positive definite".into())
        })?
        .l();
    if (0..k).any(|i| {
        impact[(i, i)] <= (16.0 * f64::EPSILON * k as f64).sqrt() * covariance[i * k + i].sqrt()
    }) {
        return Err(Error::Validation(
            "VECM residual covariance must be positive definite".into(),
        ));
    }
    let scales = (0..k).map(|j| covariance[j * k + j].sqrt()).collect();
    Ok((covariance, scales))
}

fn estimate_vecm_equations(
    state: &ValidatedVecm,
    path: &[f64],
    design: &mut Vec<f64>,
) -> Result<VecmEquations> {
    let n = state.relation.n_obs;
    let beta = &state.relation.vectors[..state.r];
    for t in state.p..n + state.p {
        append_vecm_row(design, t, path, beta, state.k, state.p, state.trend)?;
    }
    let prepared = PreparedDesign::new(
        design,
        n,
        state.cols,
        None,
        DesignOptions::core_ols(state.constant),
    )?;
    let mut residuals = vec![0.; n * state.k];
    let mut intercept = vec![0.; state.k];
    let mut slopes = vec![0.; state.k];
    let mut equations = Vec::with_capacity(state.k);
    for j in 0..state.k {
        let y: Vec<f64> = (state.p..n + state.p)
            .map(|t| path[t * state.k + j] - path[(t - 1) * state.k + j])
            .collect();
        let fit = prepared.solve(&y)?;
        for (row, e) in residuals.chunks_exact_mut(state.k).zip(fit.residuals()) {
            row[j] = *e;
        }
        let b = fit.coefficients();
        if state.constant {
            intercept[j] = b[0];
        }
        if state.trend {
            slopes[j] = b[state.cols];
        }
        equations.push(
            b[usize::from(state.constant)..usize::from(state.constant) + state.width].to_vec(),
        );
    }
    let (covariance, scales) = vecm_covariance(&residuals, state.k)?;
    Ok(VecmEquations {
        residuals,
        covariance,
        intercept,
        slopes,
        equations,
        scales,
    })
}

fn forecast_vecm(
    state: &ValidatedVecm,
    est: &VecmEquations,
    path: &mut Vec<f64>,
    design: &mut Vec<f64>,
    origin: &[f64],
    horizon: usize,
) -> Result<Vec<f64>> {
    let n = state.relation.n_obs;
    let beta = &state.relation.vectors[..state.r];
    for t in n + state.p..n + state.p + horizon {
        design.clear();
        append_vecm_row(design, t, path, beta, state.k, state.p, state.trend)?;
        // The trend is the optional final design column. Its slope is
        // stored separately from the adjustment and lag coefficients.
        let (inputs, time) = design.split_at(state.width);
        for (j, row) in est.equations.iter().enumerate() {
            path.push(next_level(
                path[(t - 1) * state.k + j],
                est.intercept[j],
                row,
                inputs,
                time.first().map(|&date| (est.slopes[j], date)),
            )?);
        }
    }
    let mut values = path.split_off(state.levels.len());
    for row in values.chunks_exact_mut(state.k) {
        for (value, start) in row.iter_mut().zip(origin) {
            *value = neumaier_sum([*value, *start])?;
        }
    }
    Ok(values)
}

fn adjust_vecm_intercepts(
    intercept: &mut [f64],
    equations: &[Vec<f64>],
    beta: &[Vec<f64>],
    origin: &[f64],
) -> Result<()> {
    let offsets = beta
        .iter()
        .map(|b| scaled_dot(b, origin))
        .collect::<Result<Vec<_>>>()?;
    for (c, row) in intercept.iter_mut().zip(equations) {
        // Only the cointegrating relations shift with the origin.
        let adjustments = row[..offsets.len()]
            .iter()
            .zip(&offsets)
            .map(|(&a, &z)| (-a, z));
        *c = scaled_dot_pairs(std::iter::once((*c, 1.)).chain(adjustments))?;
    }
    Ok(())
}

/// Estimate a vector error-correction system at a declared cointegration rank.
///
/// Fit all changes to the same lagged Johansen relations and lagged changes.
/// Deterministic terms are unrestricted in the change equations. Report
/// estimates at the supplied rank even if the sequential 5% trace decision
/// differs. Forecasts require trace support and stable transitory roots.
///
/// # Arguments
///
/// * `spec` - [`crate::VecmSpec`] supplies a rectangular matrix of finite level rows in
///   chronological order, with columns matching `system.names`. Choose a positive levels VAR
///   order `p` for `p − 1` lagged changes and impose a rank strictly between zero and the
///   number of series. `horizon` counts future observation periods, with zero requesting
///   estimation alone.
///
/// # Returns
///
/// Estimates at the imposed rank, including the Johansen tests and a row-major innovation
/// covariance. A supported forecast contains `horizon` rows flattened in series order. When
/// rank or stability checks fail, the fit retains the estimates and gives a reason in
/// `unavailable`.
///
/// # Errors
///
/// Rejects invalid systems, zero or full rank, ties across the rank boundary,
/// singular innovation covariance, excessive work and numerical failure.
///
/// # Examples
///
/// ```
/// use finstack_quant_econ::{AdfRegression, JohansenSpec, VecmSpec, vecm};
///
/// let levels = [
///     [20., 10.], [21., 11.], [19., 9.], [23., 12.], [24., 13.], [22., 11.],
///     [27., 14.], [29., 15.], [26., 13.], [30., 16.], [33., 18.], [32., 17.],
/// ];
/// let fit = vecm(&VecmSpec {
///     levels: levels.into_iter().map(Vec::from).collect(),
///     system: JohansenSpec {
///         names: vec!["issuer".into(), "index".into()],
///         lags: 1, regression: AdfRegression::Constant,
///     },
///     rank: 1, horizon: 2,
/// })?;
/// assert_eq!(fit.adjustment.len(), 2);
/// assert_eq!(fit.covariance.len(), 4);
/// assert!(fit.short_run.is_empty()); // A levels VAR of order one has no lagged changes.
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
///
/// # References
///
/// * Johansen (1991). [Estimation and Hypothesis Testing of Cointegration Vectors in Gaussian
///   Vector Autoregressive Models](https://doi.org/10.2307/2938278). The imposed rank fixes the
///   dimension of the error-correction space.
pub fn vecm(spec: &VecmSpec) -> Result<VecmFit> {
    let state = prepare_vecm(spec)?;
    let beta = &state.relation.vectors[..state.r];
    let mut design = Vec::with_capacity(state.relation.n_obs * state.cols);
    // With an intercept, translate before multiplying by beta. Otherwise
    // a large common base can destroy variation in fitted spreads.
    let origin = if state.constant {
        &state.levels[..state.k]
    } else {
        &[]
    };
    let mut path: Vec<_> = state
        .levels
        .iter()
        .enumerate()
        .map(|(i, &v)| v - origin.get(i % state.k).copied().unwrap_or_default())
        .collect();
    let mut est = estimate_vecm_equations(&state, &path, &mut design)?;
    let transitory_radius = transitory_radius(beta, &est.equations, &est.scales)?;
    let unavailable = if state.relation.trace_rank != state.r {
        Some("Imposed rank differs from sequential 5% trace rank".into())
    } else if transitory_radius >= ROOT_LIMIT {
        Some("Unstable transitory component".into())
    } else {
        None
    };
    let forecasts = if unavailable.is_none() {
        Some(forecast_vecm(
            &state,
            &est,
            &mut path,
            &mut design,
            origin,
            spec.horizon,
        )?)
    } else {
        None
    };
    if state.constant {
        adjust_vecm_intercepts(&mut est.intercept, &est.equations, beta, origin)?;
    }
    let r = state.r;
    Ok(VecmFit {
        relation: state.relation,
        rank: r,
        adjustment: est
            .equations
            .iter()
            .flat_map(|row| row[..r].iter().copied())
            .collect(),
        short_run: est
            .equations
            .iter()
            .flat_map(|row| row[r..].iter().copied())
            .collect(),
        intercept: est.intercept,
        trend: est.slopes,
        residuals: est.residuals,
        covariance: est.covariance,
        transitory_radius,
        forecasts,
        unavailable,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::series::{ecm_example, vecm_example};

    // Inputs and independently computed values from tests/reference/correction.R.
    // Reference vectors and loadings are in the native normalization,
    // largest absolute vector entry equal to positive one.
    fn close(actual: f64, expected: f64) {
        assert!(
            (actual - expected).abs() <= 1e-10 * expected.abs().max(1.),
            "{actual} != {expected}"
        );
    }

    fn check_slice(actual: &[f64], expected: &[f64]) {
        assert_eq!(actual.len(), expected.len());
        for (&a, &b) in actual.iter().zip(expected) {
            close(a, b);
        }
    }

    #[test]
    fn level_update_combines_trend_and_changes_before_rounding() -> Result<()> {
        // Opposite products at twice binary64's maximum cancel exactly.
        assert_eq!(
            next_level(5., 2., &[-2.], &[f64::MAX], Some((f64::MAX, 2.)))?,
            7.
        );
        assert!(next_level(5., 2., &[-2.], &[f64::MAX], None).is_err());
        assert!(matches!(
            next_level(5., 2., &[-2.], &[], None),
            Err(Error::Input(InputError::DimensionMismatch))
        ));
        Ok(())
    }

    #[test]
    fn conditional_forecast_matches_two_r_regressions() -> Result<()> {
        let mut spec = ecm_example();
        let fit = ecm(&spec)?;
        assert_eq!(fit.residuals.len(), 46);
        close(fit.intercept, 0.2437257414283909);
        close(fit.adjustment, -0.8350100568562744);
        close(fit.impact, 1.9563535771679894);
        check_slice(&fit.short_run, &[0.2660949927817188, -0.5096446142101936]);
        check_slice(
            fit.forecasts.as_deref().unwrap(),
            &[820.6647291672917, 826.7644566539368, 823.758681284213],
        );
        spec.relation.regression = AdfRegression::Trend;
        let trend = ecm(&spec)?;
        check_slice(
            trend.forecasts.as_deref().unwrap(),
            &[820.7866769744529, 826.8312266730944, 823.7724980517357],
        );
        spec.future_x[1] += 5.;
        let changed = ecm(&spec)?;
        assert_eq!(trend.relation, changed.relation);
        assert_eq!(trend.residuals, changed.residuals);
        let baseline = trend.forecasts.unwrap();
        let revised = changed.forecasts.unwrap();
        close(baseline[0], revised[0]);
        close(revised[1], 836.5754228229375);
        Ok(())
    }

    #[test]
    fn joint_forecast_matches_urca_and_statsmodels() -> Result<()> {
        // statsmodels 0.15.0 VECM(data,k_ar_diff=1,coint_rank=1,
        // deterministic="co").fit().predict(steps=3) agrees with urca.
        let fit = vecm(&vecm_example())?;
        assert_eq!(fit.relation.trace_rank, 1);
        assert_eq!(fit.residuals.len(), 92);
        check_slice(&fit.relation.vectors[0], &[-0.5108394804033773, 1.]);
        check_slice(&fit.adjustment, &[3.8189087306241483, 1.1243365854331018]);
        check_slice(&fit.intercept, &[91.912_883_542_864_2, 28.866853062758455]);
        check_slice(
            &fit.short_run,
            &[
                0.9104600621464256,
                -1.4034860261224318,
                0.329016382377963,
                -0.462280295611731,
            ],
        );
        check_slice(
            &fit.covariance,
            &[
                3442.3283283907,
                1707.9889398571174,
                1707.9889398571174,
                876.3647277455791,
            ],
        );
        check_slice(
            fit.forecasts.as_deref().unwrap(),
            &[
                822.3475560300717,
                399.3936860412375,
                839.587955738641,
                407.0792520193799,
                853.0998406969771,
                413.5377150586538,
            ],
        );
        Ok(())
    }

    #[test]
    fn first_order_and_higher_order_transitory_roots() -> Result<()> {
        // Statsmodels VAR representation has one unit root. The next largest
        // modulus is the radius of the reduced state used for stability.
        let mut spec = vecm_example();
        for (lags, expected) in [
            (1, 0.3472295690490985),
            (2, 0.5320271701469208),
            (3, 0.6722044897638644),
        ] {
            spec.system.lags = lags;
            let fit = vecm(&spec)?;
            assert_eq!(fit.short_run.len(), 4 * (lags - 1));
            close(fit.transitory_radius, expected);
        }
        spec.system.regression = AdfRegression::Trend;
        let fit = vecm(&spec)?;
        close(fit.transitory_radius, 0.6649288475594713);
        spec.system.regression = AdfRegression::None;
        let fit = vecm(&spec)?;
        close(fit.transitory_radius, 0.7067473930127337);
        Ok(())
    }

    #[test]
    fn measurement_units_and_large_origins_leave_transitory_roots_unchanged() -> Result<()> {
        let mut spec = vecm_example();
        let fit = vecm(&spec)?;
        for row in &mut spec.levels {
            row[0] += 1e14;
            row[1] /= 8192.;
        }
        let transformed = vecm(&spec)?;
        close(fit.transitory_radius, 0.5320271701469208);
        close(transformed.transitory_radius, 0.5320271701469208);
        let projected = transformed.forecasts.unwrap();
        assert_eq!(projected.len(), 6);
        // One ULP at the translated origin is 0.015625.
        for (row, [issuer, index]) in projected.as_chunks::<2>().0.iter().zip([
            [100000000000822.34, 0.04875411206558075],
            [100000000000839.6, 0.04969229150627196],
            [100000000000853.1, 0.05048067810774583],
        ]) {
            assert!((row[0] - issuer).abs() <= 0.016);
            assert!((row[1] - index).abs() <= 6e-12);
        }
        Ok(())
    }

    #[test]
    fn random_walk_false_positives_and_stationary_spread_recovery() -> Result<()> {
        use finstack_quant_core::math::random::{Pcg64Rng, path_stream};
        const SAMPLES: usize = 400;
        let mut rejected = [0; 2];
        for stream in 0..SAMPLES {
            let mut rng = Pcg64Rng::new(73201, path_stream(stream as u64));
            let mut spec = ecm_example();
            spec.lags = 0;
            spec.relation.lags = 0;
            spec.x.clear();
            spec.y.clear();
            spec.future_x.clear();
            let (mut x, mut y) = (0., 0.);
            let mut pair = Vec::new();
            for _ in 0..200 {
                x += rng.normal(0., 1.)?;
                y += rng.normal(0., 1.)?;
                spec.x.push(x);
                spec.y.push(y);
                pair.push(2. * x + rng.normal(0., 1.)?);
            }
            rejected[0] += usize::from(ecm(&spec)?.unavailable.is_none());
            spec.y = pair;
            rejected[1] += usize::from(ecm(&spec)?.unavailable.is_none());
        }
        // 5% null rejection frequency ± four binomial standard deviations,
        // and at least 95% recovery for the strong stationary-spread design.
        let frequency = rejected[0] as f64 / SAMPLES as f64;
        assert!((frequency - 0.05).abs() < 4. * (0.05 * 0.95 / SAMPLES as f64).sqrt());
        assert!(rejected[1] >= 380);
        Ok(())
    }

    #[test]
    fn disputed_relations_keep_estimates_but_withhold_projections() -> Result<()> {
        let mut spec = ecm_example();
        spec.y.truncate(24);
        spec.x.truncate(24);
        let fit = ecm(&spec)?;
        assert!(fit.adjustment.is_finite() && fit.forecasts.is_none() && fit.unavailable.is_some());
        let mut system = vecm_example();
        system.levels.truncate(24);
        let joint = vecm(&system)?;
        assert_eq!(joint.relation.trace_rank, 2);
        assert!(joint.forecasts.is_none() && joint.unavailable.is_some());
        Ok(())
    }

    #[test]
    fn reject_invalid_ranks_horizons_and_scenarios() {
        for rank in [0, 2, usize::MAX] {
            assert!(
                vecm(&VecmSpec {
                    rank,
                    ..vecm_example()
                })
                .is_err()
            );
        }
        assert!(
            vecm(&VecmSpec {
                horizon: usize::MAX,
                ..vecm_example()
            })
            .is_err()
        );
        assert!(
            ecm(&EcmSpec {
                lags: usize::MAX,
                ..ecm_example()
            })
            .is_err()
        );
        assert!(
            ecm(&EcmSpec {
                future_x: vec![f64::NAN],
                ..ecm_example()
            })
            .is_err()
        );
    }
}
