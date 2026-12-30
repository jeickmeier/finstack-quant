//! Recursive structural quantile models, evaluated in the caller's series order.
//!
//! Solve conditional equations in triangular order before reducing each
//! probability to its own dynamic law. The same probability is held fixed
//! through recursion, so crossings on the training data remain visible.

use crate::{
    QuantileFit, QuantileSpec, VarSpec, check_names, check_work, check_workspace, quantile,
    series::var::{forecast_path, lag_design, responses},
};
use finstack_quant_core::{Error, Result, math::linalg::rows_of};
use nalgebra::DMatrix;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// A recursive system of conditional quantile regressions.
///
/// For K ≥ 2 series and p lags, more than `K × p + K` dates must remain
/// after dropping the initial p rows. Supply at least one probability.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct QuantileVarSpec {
    /// At least two nonblank labels, unique after trimming. Their order
    /// determines which current series may enter each equation.
    pub names: Vec<String>,
    /// Equally spaced observations, oldest first, then series in original units.
    pub values: Vec<Vec<f64>>,
    /// Positive number of lags of every series to include in each equation.
    pub lags: usize,
    /// Strictly increasing probability levels between zero and one.
    pub quantiles: Vec<f64>,
    /// Positive number of forecast periods. Responses also include impact.
    pub horizon: usize,
}

/// Structural shock propagation at a fixed conditional probability level.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct QuantileVarPath {
    /// Common probability for the conditional equations.
    pub quantile: f64,
    /// Reduced coefficients by response then constant and lag-major series.
    pub coefficients: Vec<Vec<f64>>,
    /// Recursive plug-in path by step then response, in original units.
    pub forecasts: Vec<Vec<f64>>,
    /// Flat unit-shock responses from impact through the final horizon,
    /// then by response, with shock varying fastest.
    pub irf: Vec<f64>,
}

/// Quantile estimates and structural propagation in recursive order.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct QuantileVarFit {
    /// Input labels indexing equations and both response and shock dimensions.
    pub names: Vec<String>,
    /// Number of common fitted dates after lagging.
    pub n_obs: usize,
    /// Conditional regressions with lagged terms followed by earlier current series.
    pub equations: Vec<QuantileFit>,
    /// Total training inversions across all conditional equations, excluding numerical ties.
    pub crossings: usize,
    /// Reduced laws, forecasts and structural unit responses in quantile order.
    pub paths: Vec<QuantileVarPath>,
}

/// Fit a triangular quantile VAR and propagate one-unit structural shocks.
///
/// Each equation conditions on an intercept, every lag and earlier current
/// series in input order. For each probability solve the unit lower triangular
/// system before iterating its reduced law. These are fixed-quantile scenarios.
/// In general iterated conditional quantiles differ from marginal forecast
/// quantiles. The fit preserves crossing quantiles and reports their count.
///
/// # Arguments
///
/// * `spec` - [`crate::QuantileVarSpec`] gives one finite row per equally spaced
///   date, oldest first, with at least two series in recursive order. Earlier
///   columns enter later equations contemporaneously. Choose a common positive
///   lag count, a nonempty strictly increasing list of probabilities in (0, 1)
///   and a positive horizon in observation periods. Each shock equals one unit
///   of its structural equation.
///
/// # Returns
///
/// Conditional fits in series order and one reduced path per requested
/// probability. Forecast rows cover steps one through the horizon. Unit-shock
/// responses also include impact. Training crossings are counted without
/// reordering the fitted quantiles.
///
/// # Errors
///
/// Rejects malformed series, insufficient samples, rank loss, invalid
/// probabilities, failed quantile optimizations and unrepresentable paths.
///
/// # References
///
/// - Koenker and Bassett (1978). [Regression
///   Quantiles](https://people.eecs.berkeley.edu/~jordan/sail/readings/koenker-bassett.pdf).
///   This supplies the conditional regression criterion. The triangular ordering
///   and fixed-probability recursion define the scenarios here.
///
/// # Examples
///
/// ```
/// use finstack_quant_econ::{QuantileVarSpec, quantile_var};
///
/// let fit = quantile_var(&QuantileVarSpec {
///     names: vec!["growth".into(), "inflation".into()],
///     values: vec![
///         vec![-5., 0.], vec![-1., 5.], vec![4., -3.], vec![-5., 3.], vec![0., 4.],
///         vec![5., 2.], vec![3., 4.], vec![6., 4.], vec![-3., -4.], vec![0., 6.],
///     ],
///     lags: 1, quantiles: vec![0.5], horizon: 3,
/// })?;
/// assert_eq!(fit.paths[0].forecasts.len(), 3);
/// // Impact and three future horizons, each with two responses to two shocks.
/// assert_eq!(fit.paths[0].irf.len(), 16);
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
pub fn quantile_var(spec: &QuantileVarSpec) -> Result<QuantileVarFit> {
    let k = spec.names.len();
    let n = spec.values.len();
    let p = spec.lags;
    let width = k.saturating_mul(p);
    let count = spec.quantiles.len();
    if k < 2
        || p == 0
        || p >= n
        || n - p <= width.saturating_add(k)
        || spec.horizon == 0
        || count == 0
        || spec
            .values
            .iter()
            .any(|row| row.len() != k || row.iter().any(|v| !v.is_finite()))
    {
        return Err(Error::Validation("quantile VAR requires finite aligned series, positive lags, horizons, probabilities and residual degrees of freedom".into()));
    }
    check_names(&spec.names, false)?;
    let outputs = spec
        .horizon
        .saturating_add(1)
        .saturating_mul(k)
        .saturating_mul(k)
        .saturating_mul(count);
    check_workspace(
        outputs.saturating_mul(4).saturating_add(
            n.saturating_mul(width)
                .saturating_mul(count)
                .saturating_mul(16),
        ),
    )?;
    check_work(
        outputs.saturating_mul(width).saturating_add(
            n.saturating_mul(width)
                .saturating_mul(width)
                .saturating_mul(k)
                .saturating_mul(count),
        ),
        "recursive quantile VAR",
    )?;
    let var = VarSpec {
        names: spec.names.clone(),
        lags: p,
        intercept: true,
        horizon: spec.horizon,
    };
    let n_obs = n - p;
    let flat: Vec<_> = spec.values.iter().flatten().copied().collect();
    let lags = lag_design(&flat, &var, n_obs);
    let mut names: Vec<_> = (1..=p)
        .flat_map(|l| {
            spec.names
                .iter()
                .map(move |name| format!("lag_{l}::{name}"))
        })
        .collect();
    let mut equations = Vec::new();
    for i in 0..k {
        let mut x = Vec::with_capacity(n_obs * (width + i));
        let mut y = Vec::with_capacity(n_obs);
        for (lag, row) in lags.chunks_exact(width).zip(&spec.values[p..]) {
            x.extend_from_slice(lag);
            x.extend_from_slice(&row[..i]);
            y.push(row[i]);
        }
        let cfg = QuantileSpec {
            names: names.clone(),
            intercept: true,
            quantiles: spec.quantiles.clone(),
            bootstrap: None,
        };
        equations.push(quantile(&x, &y, &cfg)?);
        names.push(format!("current::{}", spec.names[i]));
    }
    let mut paths = Vec::new();
    for (q, &prob) in spec.quantiles.iter().enumerate() {
        let mut a = DMatrix::identity(k, k);
        let mut beta = DMatrix::zeros(k, width + 1);
        for (i, eq) in equations.iter().enumerate() {
            let b = &eq.coefficients[q];
            for j in 0..i {
                a[(i, j)] = -b[width + 1 + j];
            }
            beta.row_mut(i).copy_from_slice(&b[..=width]);
        }
        let failure = || Error::Computation("singular structural quantile system".into());
        let impact = a
            .solve_lower_triangular(&DMatrix::identity(k, k))
            .ok_or_else(failure)?;
        let reduced = a.solve_lower_triangular(&beta).ok_or_else(failure)?;
        if reduced.iter().chain(impact.iter()).any(|v| !v.is_finite()) {
            return Err(failure());
        }
        let coefficients = rows_of(&reduced);
        let slopes: Vec<_> = coefficients.iter().flatten().copied().collect();
        let forecast = forecast_path(
            &flat[flat.len() - width..],
            &slopes,
            &var,
            var.horizon,
            true,
            &[],
        )?;
        let forecasts = forecast.chunks_exact(k).map(<[f64]>::to_vec).collect();
        let irf = responses(&slopes, &impact, &var)?;
        paths.push(QuantileVarPath {
            quantile: prob,
            coefficients,
            forecasts,
            irf,
        });
    }
    let crossings = equations.iter().map(|eq| eq.crossings).sum();
    Ok(QuantileVarFit {
        names: spec.names.clone(),
        n_obs,
        equations,
        crossings,
        paths,
    })
}
