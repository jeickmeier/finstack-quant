//! Time-varying exposures as random-walk states with dated measurement rows.

use crate::{
    KalmanFit, KalmanSpec, check_names, check_workspace,
    optimize::minimize,
    series::state_space::{regression_likelihood, regression_path},
};
use finstack_quant_core::{
    Error, Result,
    math::{linalg::cholesky_pivoted, summation::neumaier_sum},
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Random-walk regression with independent state innovations.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DynamicRegressionSpec {
    /// One response per consecutive period, oldest first. Missing responses skip updating.
    pub y: Vec<Option<f64>>,
    /// One unique name per exposure. Supply a constant column explicitly for an intercept.
    pub names: Vec<String>,
    /// Finite known predictors by row, including dates with missing responses.
    pub x: Vec<f64>,
    /// Prior coefficient means immediately before the first measurement.
    pub initial_mean: Vec<f64>,
    /// Row-major positive semidefinite covariance of the prior coefficients.
    pub initial_covariance: Vec<f64>,
    /// Nonnegative coefficient innovation variances per period. Zeros fix the
    /// corresponding coefficient through time. Positive values initialize ML if requested. Estimated innovations may settle at zero.
    pub process_variance: Vec<f64>,
    /// Positive measurement variance in squared response units or its ML starting value.
    pub measurement_variance: f64,
    /// If supplied, estimate variances by prediction-error likelihood on
    /// this many leading dates and keep them fixed afterwards. Otherwise use given values.
    #[serde(default)]
    pub train_rows: Option<usize>,
}

/// State estimates and dated one-step predictions for a random-walk regression.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DynamicRegressionFit {
    /// State names in the same order as predictors.
    pub names: Vec<String>,
    /// Number of initial dates used to estimate variances, absent for fixed parameters.
    pub train_rows: Option<usize>,
    /// Final variance of each exposure innovation per observation period.
    pub process_variance: Vec<f64>,
    /// Final observation variance in squared response units.
    pub measurement_variance: f64,
    /// One conditional response mean per date, before observing that response.
    pub predicted: Vec<f64>,
    /// Predicted response variance per date including measurement noise.
    pub variance: Vec<f64>,
    /// Predicted, filtered and retrospective coefficient paths with their covariances.
    pub states: KalmanFit,
    /// Likelihood optimizer iterations, absent for fixed variances.
    pub iterations: Option<usize>,
}

fn system(spec: &DynamicRegressionSpec) -> KalmanSpec {
    let p = spec.names.len();
    let mut model = KalmanSpec {
        initial_mean: spec.initial_mean.clone(),
        initial_covariance: spec.initial_covariance.clone(),
        transition: vec![0.; p * p],
        state_offset: vec![0.; p],
        process_covariance: vec![0.; p * p],
        observation: spec.x[..p].to_vec(),
        observation_offset: vec![0.],
        measurement_covariance: vec![spec.measurement_variance],
        horizon: 0,
    };
    for (i, &v) in spec.process_variance.iter().enumerate() {
        model.transition[i * p + i] = 1.;
        model.process_covariance[i * p + i] = v;
    }
    model
}

// Each fitted variance must contribute a distinct direction to the covariance
// of observed responses. The derivative for process j is
// min(s,t) x[s,j] x[t,j]. Sum its Gram products over suffixes using
// min(s,t)^2 = sum_{u=1..min(s,t)} (2u - 1), avoiding an N by N allocation.
fn check_identification(spec: &DynamicRegressionSpec, rows: usize, free: &[usize]) -> Result<()> {
    let k = free.len() + 1;
    let mut gram = vec![0.; k * k];
    let mut suffix = vec![0.; k * k];
    for t in (0..rows).rev() {
        if spec.y[t].is_some() {
            gram[0] += 1.;
            let x = &spec.x[t * spec.names.len()..];
            for (a, &j) in free.iter().enumerate() {
                gram[a + 1] += t as f64 * x[j] * x[j];
                gram[(a + 1) * k] = gram[a + 1];
                for (b, &l) in free.iter().enumerate() {
                    let ix = (a + 1) * k + (b + 1);
                    suffix[ix] += x[j] * x[l];
                }
            }
        }
        if t > 0 {
            for (entry, &v) in gram.iter_mut().zip(&suffix) {
                *entry += (2 * t - 1) as f64 * v * v;
            }
        }
    }
    let scale: Vec<_> = (0..k).map(|i| gram[i * k + i].sqrt()).collect();
    for (i, v) in gram.iter_mut().enumerate() {
        *v = *v / scale[i / k] / scale[i % k];
    }
    if scale.iter().any(|&v| v == 0. || !v.is_finite())
        || !cholesky_pivoted(&gram, k).is_ok_and(|c| c.rank == k)
    {
        return Err(Error::Validation(
            "Training observations cannot distinguish the dynamic regression variance components"
                .into(),
        ));
    }
    Ok(())
}

// Work in training residual RMS units. Scaling each predictor by its
// observed maximum rescales that coefficient and its entire prior row/column.
fn estimate(
    spec: &DynamicRegressionSpec,
    model: &mut KalmanSpec,
    rows: usize,
    free: &[usize],
) -> Result<usize> {
    let p = spec.names.len();
    let mut x = spec.x[..rows * p].to_vec();
    let mut y = spec.y[..rows].to_vec();
    let mut units = vec![0_f64; p];
    let mut errors = Vec::new();
    for (row, response) in x.chunks_exact(p).zip(&y) {
        if let Some(v) = response {
            let residual = neumaier_sum(
                std::iter::once(*v).chain(row.iter().zip(&model.initial_mean).map(|(a, b)| -a * b)),
            )?;
            errors.push(residual);
            for (s, value) in units.iter_mut().zip(row) {
                *s = s.max(value.abs());
            }
        }
    }
    let n = errors.len() as f64;
    let max = errors.iter().copied().map(f64::abs).fold(0., f64::max);
    if max == 0. {
        return Err(Error::Validation(
            "No residual variation to estimate dynamic regression variances".into(),
        ));
    }
    let scale = max * (neumaier_sum(errors.iter().map(|e| (e / max).powi(2)))? / n).sqrt();
    for s in &mut units {
        if *s == 0. {
            *s = 1.;
        }
    }
    for (row, value) in x.chunks_exact_mut(p).zip(&mut y) {
        if let Some(v) = value {
            *v /= scale;
            for (entry, s) in row.iter_mut().zip(&units) {
                *entry /= s;
            }
        } else {
            row.fill(0.);
        }
    }
    let mut scaled = model.clone();
    scaled.observation.copy_from_slice(&x[..p]);
    for (i, v) in scaled.initial_mean.iter_mut().enumerate() {
        *v = *v * units[i] / scale;
    }
    for (i, v) in scaled.initial_covariance.iter_mut().enumerate() {
        *v = (*v * units[i / p] / scale) * units[i % p] / scale;
    }
    let objective = |z: &[f64]| {
        let mut candidate = scaled.clone();
        let r = libm::exp(z[0]);
        if !r.is_normal() {
            return f64::INFINITY;
        }
        candidate.measurement_covariance[0] = r;
        for (&j, &q) in free.iter().zip(&z[1..]) {
            candidate.process_covariance[j * p + j] = q * q;
        }
        regression_likelihood(&y, &candidate, &x).map_or(f64::INFINITY, |ll| -ll / n)
    };
    // Keep one residual-based start independent of the caller. The other
    // respects the supplied variance ratio on a bounded training scale.
    let mut start = vec![1. / n.sqrt(); free.len() + 1];
    start[0] = 0.;
    let mut alternate = vec![libm::log(
        (spec.measurement_variance / scale / scale).clamp(0.1, 10.),
    )];
    alternate.extend(
        free.iter()
            .map(|&j| (spec.process_variance[j].sqrt() * units[j] / scale).clamp(0.01, 1.)),
    );
    let mut best = None;
    let mut minimum = f64::INFINITY;
    for initial in [start, alternate] {
        let Ok(mut candidate) = minimize(&initial, objective) else {
            continue;
        };
        let z = &mut candidate.point;
        // A zero process variance is an admissible constant exposure.
        // A zero observation variance would violate the density contract.
        for q in &mut z[1..] {
            if q.abs() < 1e-6 {
                *q = 0.;
            }
        }
        let cost = objective(z);
        if cost >= minimum || !cost.is_finite() || !certified(z, cost, &objective) {
            continue;
        }
        best = Some(candidate);
        minimum = cost;
    }
    let optimum = best.ok_or_else(|| {
        Error::Internal("Dynamic regression has no resolved variance optimum".into())
    })?;
    let r = libm::exp(optimum.point[0]) * scale * scale;
    if !r.is_normal() {
        return Err(Error::Internal(
            "Unrepresentable observation variance".into(),
        ));
    }
    model.measurement_covariance[0] = r;
    for (&j, &q) in free.iter().zip(&optimum.point[1..]) {
        let variance = (q * scale / units[j]).powi(2);
        if q != 0. && !variance.is_normal() {
            return Err(Error::Internal("Unrepresentable process variance".into()));
        }
        model.process_covariance[j * p + j] = variance;
    }
    Ok(optimum.iterations)
}

// Check the unscaled per-observation objective, independently of the BFGS
// starting value. At zero process noise test an inward variance perturbation.
fn certified(z: &[f64], cost: f64, objective: &impl Fn(&[f64]) -> f64) -> bool {
    let mut trial = z.to_vec();
    for (i, &v) in z.iter().enumerate() {
        let h = 1e-4 * v.abs().max(1.);
        trial[i] = v + h;
        let above = objective(&trial);
        trial[i] = v - h;
        let below = objective(&trial);
        trial[i] = v;
        if !above.is_finite()
            || !below.is_finite()
            || above.min(below) < cost - 1e-10
            || (above - below).abs() > 2. * h * 2e-6
        {
            return false;
        }
    }
    true
}

/// Filter time-varying regression coefficients using known observation-date predictors.
///
/// Coefficients follow independent random walks. The first observation uses the
/// initial prior directly. With zero state innovations this reduces to recursive
/// Gaussian linear regression under that prior. Only the filtered and predicted
/// states after parameter training are suitable for point-in-time research.
///
/// # Arguments
///
/// * `spec` - Time-ordered response, labelled row-major design and prior moments.
///   Supply measurement and process variances directly or fit positive components
///   on a prefix. Future prediction rows have known predictors and null outcomes.
///
/// # Errors
///
/// Rejects inconsistent dimensions, nonfinite measurements, invalid priors or
/// variances, inadequate estimation support, nonconvergence and excessive work.
pub fn dynamic_regression(spec: &DynamicRegressionSpec) -> Result<DynamicRegressionFit> {
    let n = spec.y.len();
    let p = spec.names.len();
    check_names(&spec.names, false)?;
    if n == 0
        || p == 0
        || n.checked_mul(p) != Some(spec.x.len())
        || spec.initial_mean.len() != p
        || p.checked_mul(p) != Some(spec.initial_covariance.len())
        || spec.process_variance.len() != p
        || !spec.measurement_variance.is_finite()
        || spec.measurement_variance <= 0.
        || spec
            .process_variance
            .iter()
            .any(|v| !v.is_finite() || *v < 0.)
    {
        return Err(Error::Validation("Dynamic regression needs a rectangular design, matched priors, nonnegative process and positive measurement variances".into()));
    }
    check_workspace(
        n.saturating_add(32)
            .saturating_mul(p)
            .saturating_mul(p)
            .saturating_mul(8),
    )?;
    let mut model = system(spec);
    let mut iterations = None;
    if let Some(rows) = spec.train_rows {
        let free: Vec<_> = spec
            .process_variance
            .iter()
            .enumerate()
            .filter_map(|(i, v)| (*v > 0.).then_some(i))
            .collect();
        if rows > n
            || spec.y[..rows].iter().flatten().count() <= p + free.len() + 1
            || free.len() > 31
        {
            return Err(Error::Validation("Variance estimation requires more training observations than coefficients and variance parameters, with at most 31 changing terms".into()));
        }
        check_identification(spec, rows, &free)?;
        iterations = Some(estimate(spec, &mut model, rows, &free)?);
    }
    let path = regression_path(&spec.y, &model, &spec.x)?;
    let measurement_variance = model.measurement_covariance[0];
    if path.variance.iter().any(|&v| !v.is_finite() || v <= 0.) {
        return Err(Error::Internal(
            "Invalid dynamic regression forecast variance".into(),
        ));
    }
    Ok(DynamicRegressionFit {
        names: spec.names.clone(),
        train_rows: spec.train_rows,
        process_variance: (0..p)
            .map(|i| model.process_covariance[i * p + i])
            .collect(),
        measurement_variance,
        predicted: path.predicted,
        variance: path.variance,
        states: path.states,
        iterations,
    })
}

pub(crate) fn dynamic_regression_example() -> DynamicRegressionSpec {
    DynamicRegressionSpec {
        y: vec![Some(1.), Some(4.), None],
        names: vec!["market".into()],
        x: vec![1., 2., 3.],
        initial_mean: vec![0.],
        initial_covariance: vec![1.],
        process_variance: vec![0.5],
        measurement_variance: 1.,
        train_rows: None,
    }
}

pub(crate) fn fitted_regression_example() -> DynamicRegressionSpec {
    DynamicRegressionSpec {
        train_rows: Some(10),
        x: vec![-2., 2., 1., 0., -1., -2., 2., 1., 0., -1., -2., 2.],
        y: [-2., 6., -5., 4., -6., 4., -5., 6., -2., -3., 3., 3.]
            .into_iter()
            .map(Some)
            .collect(),
        ..dynamic_regression_example()
    }
}
