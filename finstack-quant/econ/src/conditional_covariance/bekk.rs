//! Gaussian BEKK(1,1) with scalar or diagonal feedback and full intercept.
//!
//! Each output matrix precedes the innovation that updates it. Initialization
//! and estimation may still use the entire panel. Future updates replace
//! unknown innovation outer products by their conditional expectation.

use crate::{
    check_finite, check_names, check_work, check_workspace,
    correlation::{positive_definite, to_correlation},
    optimize::minimize,
};
use finstack_quant_core::{
    Error, Result,
    math::{
        elementary::{exp, hypot, log},
        linalg::rows_of,
        summation::NeumaierAccumulator,
    },
};
use nalgebra::{DMatrix, DVector};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Restriction on both the innovation and lagged covariance coefficients.
/// The intercept can capture cross-series covariance under either choice.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum BekkModel {
    /// One common loading for each term.
    Scalar,
    /// Separate loading for each series in both terms.
    Diagonal,
}

/// Coefficients of the BEKK(1,1) recursion.
///
/// A scalar model takes one shock and one lag coefficient. A diagonal model
/// uses one pair per series in input order. Each pair's sum of squares must
/// be strictly below one, including when filtering at fixed values.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BekkParameters {
    /// Square lower triangular factor C of the intercept CC', positive diagonal.
    pub factor: Vec<Vec<f64>>,
    /// Signed diagonal entries of A on lagged innovations, one entry for scalar.
    pub shock: Vec<f64>,
    /// Signed diagonal entries of B on lagged covariance, one entry for scalar.
    pub lag: Vec<f64>,
}

/// Input panel for [`crate::bekk()`] in chronological order.
///
/// Supply at least two observations with variation in every column.
/// Estimation also requires more rows than free parameters, counting
/// `k(k+1)/2` intercept terms plus two feedback terms for scalar or `2k`
/// for diagonal feedback, where `k` is the number of series.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BekkSpec {
    /// Two to five distinct nonempty names in column order.
    pub names: Vec<String>,
    /// Consecutive integer ordinals, one per innovation row, leaving room for the forecast horizon.
    pub periods: Vec<i32>,
    /// One row per period with one finite, already mean-adjusted decimal return
    /// per series in `names` order. Each column must vary over time.
    pub innovations: Vec<Vec<f64>>,
    /// Restriction on the two feedback matrices.
    pub model: BekkModel,
    /// Fixed coefficients for filtering. Omit for Gaussian quasi-maximum likelihood.
    pub parameters: Option<BekkParameters>,
    /// Optional covariance before the first innovation, symmetric positive definite
    /// in squared decimal return units. Both axes follow `names`. The default
    /// is the mean outer product of **all** supplied innovation rows, even
    /// with fixed coefficients. Supply a prior matrix for real-time filtering.
    pub initial: Option<Vec<Vec<f64>>>,
    /// Number of future periods, at least one.
    pub horizon: usize,
}

/// Dated scalar or diagonal BEKK fit. Both matrix axes follow name order.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BekkFit {
    /// Series labels in the original innovation column order.
    pub names: Vec<String>,
    /// Observed period ordinals indexing the outer axis of the filtered paths.
    pub periods: Vec<i32>,
    /// Scalar or series-specific feedback applied to shocks and lagged covariances.
    pub model: BekkModel,
    /// Coefficients used for both filtering and forecasting, estimated when omitted.
    pub parameters: BekkParameters,
    /// Maximum of squared shock plus squared lag across assets.
    pub persistence: f64,
    /// Starting covariance, computed from the whole panel unless explicitly supplied.
    pub initial: Vec<Vec<f64>>,
    /// One matrix per observed period, before that row's update, in squared
    /// decimal return units. The default initial state and estimated parameters
    /// both use the full panel, so this history can depend on later innovations.
    pub covariance: Vec<Vec<Vec<f64>>>,
    /// Unit-diagonal correlation matrix for each covariance, in the same period and series order.
    pub correlation: Vec<Vec<Vec<f64>>>,
    /// Innovations whitened by solving with each lower Cholesky factor.
    pub standardized: Vec<Vec<f64>>,
    /// Full Gaussian log likelihood including the first period.
    pub log_likelihood: f64,
    /// BFGS iterations for the selected optimum, zero for fixed coefficients.
    pub iterations: usize,
    /// Consecutive periods immediately following the observations.
    pub forecast_periods: Vec<i32>,
    /// Expected future one-period covariance in squared decimal return units.
    pub forecasts: Vec<Vec<Vec<f64>>>,
}

fn invalid() -> Error {
    Error::Validation("BEKK requires a finite panel, positive definite initialization, lower triangular factor with positive diagonal and stable feedback".into())
}

fn square(x: &[Vec<f64>], k: usize) -> Result<DMatrix<f64>> {
    if x.len() != k || x.iter().any(|v| v.len() != k) {
        return Err(invalid());
    }
    check_finite(x.iter().flatten())?;
    Ok(DMatrix::from_fn(k, k, |i, j| x[i][j]))
}

struct Equation {
    base: DMatrix<f64>,
    shock: DMatrix<f64>,
    lag: DMatrix<f64>,
    persistence: f64,
}

impl Equation {
    fn new(p: &BekkParameters, k: usize, d: usize) -> Result<Self> {
        let c = square(&p.factor, k)?;
        if p.shock.len() != d
            || p.lag.len() != d
            || (0..k).any(|i| c[(i, i)] <= 0. || (0..i).any(|j| c[(j, i)] != 0.))
        {
            return Err(invalid());
        }
        check_finite(p.shock.iter().chain(&p.lag))?;
        let product = |v: &[f64]| DMatrix::from_fn(k, k, |i, j| v[i % d] * v[j % d]);
        let shock = product(&p.shock);
        let lag = product(&p.lag);
        let persistence = (0..k)
            .map(|i| shock[(i, i)] + lag[(i, i)])
            .fold(0., f64::max);
        if persistence >= 1. {
            return Err(invalid());
        }
        let base = &c * c.transpose();
        positive_definite(&base)?;
        Ok(Self {
            base,
            shock,
            lag,
            persistence,
        })
    }

    fn filter(
        &self,
        y: &DMatrix<f64>,
        initial: &DMatrix<f64>,
        mut save: impl FnMut(&DMatrix<f64>, &DVector<f64>) -> Result<()>,
    ) -> Result<(f64, DMatrix<f64>)> {
        let mut h = initial.clone();
        let mut cost = NeumaierAccumulator::default();
        for v in y.column_iter() {
            let chol = positive_definite(&h)?;
            let z = chol
                .l_dirty()
                .solve_lower_triangular(&v)
                .ok_or_else(invalid)?;
            cost.add(0.5 * z.norm_squared())?;
            for i in 0..v.len() {
                cost.add(log(chol.l_dirty()[(i, i)]))?;
            }
            save(&h, &z)?;
            h = &self.base
                + self.shock.component_mul(&(v * v.transpose()))
                + self.lag.component_mul(&h);
        }
        positive_definite(&h)?;
        Ok((cost.get_total()?, h))
    }
}

fn estimate(
    y: &DMatrix<f64>,
    initial: &DMatrix<f64>,
    sample: &DMatrix<f64>,
    d: usize,
) -> Result<(BekkParameters, usize)> {
    let k = y.nrows();
    let scales = sample.diagonal().map(f64::sqrt);
    let l = positive_definite(sample)?.l();
    let decode = |x: &[f64]| {
        let mut p = BekkParameters {
            shock: vec![],
            lag: vec![],
            factor: vec![vec![0.; k]; k],
        };
        for pair in x[..2 * d].as_chunks::<2>().0 {
            let scale = hypot(1., hypot(pair[0], pair[1]));
            p.shock.push(pair[0] / scale);
            p.lag.push(pair[1] / scale);
        }
        // The overall signs of A and B are unidentified.
        for coef in [&mut p.shock, &mut p.lag] {
            if coef[0] < 0. {
                for v in coef {
                    *v = -*v;
                }
            }
        }
        let mut at = 2 * d;
        for (i, row) in p.factor.iter_mut().enumerate() {
            for (j, v) in row[..=i].iter_mut().enumerate() {
                *v = scales[i] * if i == j { exp(x[at]) } else { x[at] };
                at += 1;
            }
        }
        p
    };
    let objective = |x: &[f64]| {
        Equation::new(&decode(x), k, d)
            .and_then(|e| e.filter(y, initial, |_, _| Ok(())))
            .map_or(f64::INFINITY, |(v, _)| v / y.ncols() as f64)
    };
    let starts = [(0.2, 0.85), (0.6, 0.25)];
    let fit = starts
        .into_iter()
        .filter_map(|(a, b)| {
            let scale = (1_f64 - a * a - b * b).sqrt();
            let mut x = [a / scale, b / scale].repeat(d);
            for i in 0..k {
                for j in 0..=i {
                    let c = scale * l[(i, j)] / scales[i];
                    x.push(if i == j { log(c) } else { c });
                }
            }
            let fit = minimize(&x, objective).ok()?;
            let p = decode(&fit.point);
            let e = Equation::new(&p, k, d).ok()?;
            (e.persistence < 1. - 1e-7).then_some((p, fit))
        })
        .min_by(|a, b| a.1.value.total_cmp(&b.1.value))
        .ok_or_else(|| Error::Computation("Could not find a stationary BEKK optimum".into()))?;
    Ok((fit.0, fit.1.iterations))
}

/// Estimate or filter BEKK(1,1) and predict future conditional covariances.
///
/// For a historical decision, use only innovations known at the forecast origin.
/// Either refit on successive available prefixes and use their forecasts, or
/// supply coefficients and an initial covariance known before the first row.
/// Fixing coefficients alone leaves the default full-panel initialization in place.
///
/// # Arguments
///
/// * `spec` - [`crate::BekkSpec`] with one finite row of zero-mean decimal
///   return shocks per consecutive period and two to five named columns.
///   Choose scalar feedback for a common shock and lag pair or diagonal
///   feedback for one pair per column. Supply `parameters` to filter, or
///   omit them to fit on all rows. Supply a positive definite `initial`
///   matrix in column order to override full-panel second moments. Set
///   `horizon` to the positive number of future periods to predict.
///
/// # Returns
///
/// A covariance and a correlation matrix for each observation, then one
/// expected covariance per future period. Forecasts start immediately after
/// the final innovation. Each matrix has one row and column per series.
///
/// # Errors
///
/// Rejects malformed panels, constant columns, unstable parameters, singular
/// covariances, excessive work or failure to converge to a stationary estimate.
///
/// # Examples
///
/// Filter two dated innovations with an explicit prior covariance.
///
/// ```
/// use finstack_quant_econ::{BekkModel, BekkParameters, BekkSpec, bekk};
///
/// let fit = bekk(&BekkSpec {
///     names: vec!["equity".into(), "bonds".into()],
///     periods: vec![10, 11],
///     innovations: vec![vec![0.012, 0.004], vec![-0.008, 0.001]],
///     model: BekkModel::Scalar,
///     parameters: Some(BekkParameters {
///         factor: vec![vec![0.003, 0.0], vec![0.001, 0.002]],
///         shock: vec![0.2],
///         lag: vec![0.9],
///     }),
///     initial: Some(vec![vec![0.0001, 0.0], vec![0.0, 0.000025]]),
///     horizon: 2,
/// })?;
/// assert_eq!(fit.forecast_periods, [12, 13]);
/// assert_eq!(fit.forecasts.len(), 2);
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
///
/// # References
///
/// * Engle and Kroner (1995), [Multivariate Simultaneous Generalized ARCH](https://doi.org/10.1017/S0266466600009063).
///   This implementation restricts both feedback matrices to scalar or diagonal form.
pub fn bekk(spec: &BekkSpec) -> Result<BekkFit> {
    let k = spec.names.len();
    let n = spec.periods.len();
    let d = match spec.model {
        BekkModel::Scalar => 1,
        BekkModel::Diagonal => k,
    };
    if !(2..=5).contains(&k)
        || n < 2
        || n != spec.innovations.len()
        || spec.horizon == 0
        || spec
            .periods
            .windows(2)
            .any(|w| w[0].checked_add(1) != Some(w[1]))
        || spec.innovations.iter().any(|r| r.len() != k)
        || spec.periods[n - 1]
            .checked_add(i32::try_from(spec.horizon).map_err(|_| invalid())?)
            .is_none()
    {
        return Err(invalid());
    }
    check_names(&spec.names, false)?;
    let count = 2 * d + k * (k + 1) / 2;
    let estimate_work = if spec.parameters.is_some() {
        1
    } else {
        if n <= count {
            return Err(invalid());
        }
        count * 100
    };
    check_work(
        n.saturating_mul(estimate_work)
            .saturating_add(spec.horizon)
            .saturating_mul(k * k * k),
        "BEKK",
    )?;
    check_workspace(n.saturating_add(spec.horizon).saturating_mul(8 * k * k))?;
    check_finite(spec.innovations.iter().flatten())?;
    let y = DMatrix::from_fn(k, n, |i, j| spec.innovations[j][i]);
    if y.row_iter()
        .any(|r| r.iter().all(|v| (*v - r[0]).abs() == 0.))
    {
        return Err(invalid());
    }
    let sample = (&y * y.transpose()) / n as f64;
    let initial = match &spec.initial {
        Some(m) => square(m, k)?,
        None => sample.clone(),
    };
    if initial != initial.transpose() {
        return Err(invalid());
    }
    positive_definite(&initial)?;
    let (parameters, iterations, eq) = match &spec.parameters {
        Some(p) => {
            let eq = Equation::new(p, k, d)?;
            (p.clone(), 0, eq)
        }
        None => {
            let (p, iterations) = estimate(&y, &initial, &sample, d)?;
            let eq = Equation::new(&p, k, d)?;
            (p, iterations, eq)
        }
    };
    let mut covariance = Vec::with_capacity(n);
    let mut correlation = Vec::with_capacity(n);
    let mut standardized = Vec::with_capacity(n);
    let (cost, mut h) = eq.filter(&y, &initial, |h, z| {
        covariance.push(rows_of(h));
        correlation.push(rows_of(&to_correlation(h)?));
        standardized.push(z.as_slice().to_vec());
        Ok(())
    })?;
    let mut forecasts = Vec::with_capacity(spec.horizon);
    let feedback = &eq.shock + &eq.lag;
    for step in 0..spec.horizon {
        if step > 0 {
            h = &eq.base + feedback.component_mul(&h);
            positive_definite(&h)?;
        }
        forecasts.push(rows_of(&h));
    }
    Ok(BekkFit {
        periods: spec.periods.clone(),
        model: spec.model,
        names: spec.names.clone(),
        parameters,
        iterations,
        persistence: eq.persistence,
        initial: rows_of(&initial),
        covariance,
        correlation,
        standardized,
        log_likelihood: -cost - 0.5 * (n * k) as f64 * log(std::f64::consts::TAU),
        forecast_periods: (1..=spec.horizon)
            .map(|h| spec.periods[n - 1] + h as i32)
            .collect(),
        forecasts,
    })
}
