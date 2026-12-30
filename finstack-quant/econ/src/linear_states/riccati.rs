//! Stabilizing prediction covariance by forward discrete Riccati iteration.
//! The fixed point describes the next prediction when every measurement
//! is available. The gain for the current filtered state is a separate map.

use super::{
    inference::condition,
    system::{joint_noise, regularize, validate},
};
use crate::{
    KalmanSpec, check_work,
    series::{
        state_space::{checked_projection, gain, project_covariance},
        var::{ROOT_LIMIT, companion_eigenvalues},
    },
};
use finstack_quant_core::{Error, Result};
use nalgebra::{DMatrix, DVector};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Time-invariant system and convergence settings for steady-state filtering.
///
/// Use this system for a time-invariant measurement pattern. For missing
/// measurements or changing loadings use [`crate::linear_states()`] instead.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RiccatiSpec {
    /// The initial covariance starts iteration. Means, offsets and horizon
    /// have no effect. Use all measurement rows on every date.
    pub system: KalmanSpec,
    /// Optional row-major state by measurement covariance between shocks
    /// driving the next transition and the current measurement. Omit for
    /// independent process and measurement disturbances.
    pub cross: Option<Vec<f64>>,
    /// Finite, nonnegative variance added to each measurement diagonal in squared
    /// measurement units. Zero leaves the measurement covariance unchanged.
    pub regularization: f64,
    /// Positive maximum relative fixed-point residual, strictly below one.
    pub tolerance: f64,
    /// Positive bound on Riccati evaluations including the final check.
    pub max_iterations: usize,
}

/// Verified discrete prediction covariance and stationary innovations gains.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RiccatiFit {
    /// Row-major k × k steady prediction covariance in squared state units.
    pub predicted_covariance: Vec<f64>,
    /// Row-major k × k same-date posterior covariance in squared state units.
    pub filtered_covariance: Vec<f64>,
    /// Row-major m × m covariance of the current measurement residual.
    pub innovation_covariance: Vec<f64>,
    /// Condition number of the innovation correlation matrix in spectral norm.
    pub innovation_condition: f64,
    /// Row-major k × m response of the current filtered state to innovations.
    pub gain: Vec<f64>,
    /// Row-major k × m innovation adjustment for the next predicted state.
    pub prediction_gain: Vec<f64>,
    /// Spectral radius of transition minus prediction gain times observation loading.
    pub spectral_radius: f64,
    /// Maximum absolute residual after scaling each axis by the larger
    /// standard deviation from the covariance and its image.
    pub residual: f64,
    /// Number of Riccati evaluations including the successful residual check.
    pub iterations: usize,
    /// Adjustment added to each measurement variance.
    pub regularization: f64,
}

/// Solve and verify a stabilizing discrete Kalman prediction covariance.
///
/// Uses the Joseph form on the joint state and disturbances. Success requires
/// both a small fixed-point residual and a stable closed-loop transition.
///
/// # Arguments
///
/// * `spec` - In [`crate::RiccatiSpec`], supply a constant system and a positive
///   semidefinite starting covariance. Every measurement row enters each update.
///   Omit `cross` for independent shocks and use zero regularization to leave
///   measurement variances unchanged. Set a relative residual tolerance strictly
///   between zero and one and a positive evaluation limit.
///
/// # Returns
///
/// The [`crate::RiccatiFit`] separates the same-date filtered covariance and
/// gain from the one-step prediction covariance and gain. The normalized
/// residual is bounded by `tolerance`. The spectral radius tests stability
/// of the closed-loop prediction error, independent of residual size.
///
/// # Examples
///
/// ```
/// use finstack_quant_econ::{KalmanSpec, RiccatiSpec, riccati};
///
/// let fit = riccati(&RiccatiSpec {
///     system: KalmanSpec {
///         initial_mean: vec![0.], initial_covariance: vec![1.],
///         transition: vec![1.], state_offset: vec![0.], process_covariance: vec![0.25],
///         observation: vec![1.], observation_offset: vec![0.],
///         measurement_covariance: vec![3.], horizon: 0,
///     },
///     cross: None, regularization: 0., tolerance: 1e-13, max_iterations: 100,
/// })?;
/// assert!(fit.residual <= 1e-13);
/// assert!(fit.spectral_radius < 1.);
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
///
/// # Errors
///
/// Rejects inconsistent dimensions, invalid covariances, singular innovations,
/// excessive work, nonconvergence and nonstabilizing fixed points.
///
/// # References
///
/// - Kalman (1960),
///   [A New Approach to Linear Filtering and Prediction Problems](https://doi.org/10.1115/1.3662552).
pub fn riccati(spec: &RiccatiSpec) -> Result<RiccatiFit> {
    let (k, m) = validate(&spec.system, spec.cross.as_deref(), spec.regularization)?;
    if !(0. < spec.tolerance && spec.tolerance < 1.) || spec.max_iterations == 0 {
        return Err(Error::Validation(
            "Riccati requires a tolerance in (0,1) and positive iteration budget".into(),
        ));
    }
    let d = k + k + m;
    check_work(
        d.saturating_pow(3).saturating_mul(spec.max_iterations),
        "Riccati iteration",
    )?;
    let mut system = spec.system.clone();
    regularize(&mut system, spec.regularization)?;
    let t = DMatrix::from_row_slice(k, k, &system.transition);
    let z = DMatrix::from_row_slice(m, k, &system.observation);
    let mut h = DMatrix::zeros(m, d);
    h.view_mut((0, 0), (m, k)).copy_from(&z);
    h.view_mut((0, 2 * k), (m, m)).fill_diagonal(1.);
    let mut next = DMatrix::zeros(k, d);
    next.view_mut((0, 0), (k, k)).copy_from(&t);
    next.view_mut((0, k), (k, k)).fill_diagonal(1.);
    let mut here = DMatrix::zeros(k, d);
    here.view_mut((0, 0), (k, k)).fill_diagonal(1.);
    let mut joint = DMatrix::zeros(d, d);
    let cross = spec.cross.clone().unwrap_or_else(|| vec![0.; k * m]);
    joint
        .view_mut((k, k), (k + m, k + m))
        .copy_from(&joint_noise(&system, &cross));
    let mut prior = DMatrix::from_row_slice(k, k, &system.initial_covariance);
    let zero = DVector::zeros(m);
    for iterations in 1..=spec.max_iterations {
        joint.view_mut((0, 0), (k, k)).copy_from(&prior);
        let projection = project_covariance(&h, &joint)?;
        let mut f = projection.covariance;
        checked_projection(&mut f)?;
        let joint_gain = gain(&projection.cross, &f, Some(&zero))?.0;
        let prediction_gain = &next * &joint_gain;
        let mut image = project_covariance(&(&next - &prediction_gain * &h), &joint)?.covariance;
        checked_projection(&mut image)?;
        // A high-variance coordinate must not hide an unconverged small state.
        let scale = |i: usize| prior[(i, i)].max(image[(i, i)]).sqrt();
        let mut residual = 0_f64;
        for i in 0..k {
            for j in 0..=i {
                let (a, b) = (scale(i), scale(j));
                if a > 0. && b > 0. {
                    let normalized = prior[(i, j)] / a / b - image[(i, j)] / a / b;
                    residual = residual.max(normalized.abs());
                }
            }
        }
        if residual <= spec.tolerance {
            let radius = companion_eigenvalues(&t - &prediction_gain * &z, k)?;
            if radius >= ROOT_LIMIT {
                return Err(Error::Computation(
                    "Riccati fixed point does not stabilize the prediction error".into(),
                ));
            }
            let gain = &here * &joint_gain;
            let mut filtered = project_covariance(&(&here - &gain * &h), &joint)?.covariance;
            checked_projection(&mut filtered)?;
            return Ok(RiccatiFit {
                predicted_covariance: prior.as_slice().to_vec(),
                filtered_covariance: filtered.as_slice().to_vec(),
                innovation_covariance: f.as_slice().to_vec(),
                innovation_condition: condition(&f)?,
                gain: gain.transpose().as_slice().to_vec(),
                prediction_gain: prediction_gain.transpose().as_slice().to_vec(),
                spectral_radius: radius,
                residual,
                iterations,
                regularization: spec.regularization,
            });
        }
        prior = image;
    }
    Err(Error::Computation(
        "Riccati iteration exhausted its budget".into(),
    ))
}
