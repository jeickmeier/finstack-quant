//! Kalman inference with explicit masks, dated loadings and joint disturbance laws.
//! Availability controls the measurement update, never the passage of time.
//! Future loading blocks must be present for every requested forecast date.

use super::{
    diffuse,
    system::{augment, initialize_stationary, regularize, validate},
};
use crate::{
    KalmanFit, KalmanSpec, check_finite, check_work, check_workspace,
    series::state_space::filter_path,
};
use finstack_quant_core::{Error, Result, math::linalg::normalized_covariance};
use nalgebra::{DMatrix, SymmetricEigen};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Prior at the first date, before conditioning on any measurements.
///
/// Explicit, stationary and large-variance starts are proper distributions
/// and count the first observed density. Diffuse initialization integrates
/// unrestricted effects and changes the likelihood normalization.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum StateInitialization {
    /// Use the supplied finite initial mean and covariance.
    Explicit,
    /// Solve for the unconditional mean and covariance under stable dynamics.
    Stationary,
    /// Retain the supplied mean and replace initial covariance by a scaled identity.
    LargeVariance {
        /// Positive finite variance in squared state units on every coordinate.
        variance: f64,
    },
    /// Integrate unknown initial coordinates with respect to flat Lebesgue measure.
    Diffuse {
        /// Nonempty list of unique zero-based initial coordinates with improper priors.
        /// Their prior covariance rows and columns are replaced. All must be identified
        /// by the observed sample.
        states: Vec<usize>,
    },
}

/// Linear state system with separate availability and correlated noises.
///
/// Supply one mask entry per measurement, including fully missing dates.
/// On date t the measurement innovation can inform the transition to t + 1
/// via `cross`. The combined shock covariance must be positive semidefinite
/// before regularization.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct LinearStateSpec {
    /// Row-major equations with k state and m measurement coordinates. At date t,
    /// process shock w enters the transition to t+1 and measurement v enters y at t.
    pub system: KalmanSpec,
    /// Finite measurements in complete date-major blocks of m, including finite placeholders.
    pub y: Vec<f64>,
    /// One flag per cell in the same order as `y`. True includes the measurement
    /// in the update. An all-false date still advances the state by one period.
    pub observed: Vec<bool>,
    /// Initial moments or flat initial effects before the first measurement update.
    pub initialization: StateInitialization,
    /// Row-major k × m covariance of w and v on the same date. Omit for zero.
    pub cross: Option<Vec<f64>>,
    /// Optional date-major m × k row-major loadings replacing the fixed observation
    /// matrix on all in-sample and forecast dates. Supply exactly
    /// `(periods + horizon) * m * k` values or omit for fixed loadings.
    /// Offsets remain fixed.
    pub observation_path: Option<Vec<f64>>,
    /// Nonnegative variance added to each measurement diagonal after validating inputs.
    pub regularization: f64,
}

/// Conditional state paths, Gaussian likelihood and initialization diagnostics.
///
/// State moments and diagnostics retain all calendar dates. Compare
/// `likelihood_terms` with the observed scalar count, especially after
/// integrating flat initial effects. Only full-sample estimates use later
/// measurements at a given date when the model parameters are fixed.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct LinearStateFit {
    /// Predicted, filtered and full-sample state paths and observation forecasts.
    /// During diffuse initialization covariance fields give only the finite part.
    pub states: KalmanFit,
    /// Date-major full-history means of the observation offset plus state signal
    /// on all in-sample dates, including unobserved cells. Excludes measurement shocks.
    pub smoothed_signal: Vec<f64>,
    /// Initialization policy used for the first predicted state.
    pub initialization: StateInitialization,
    /// First-date predicted mean before seeing the data, in state units.
    pub initial_mean: Vec<f64>,
    /// Row-major finite part of the initial covariance, in state product units.
    pub initial_covariance: Vec<f64>,
    /// Count of observed scalar cells less the number of integrated initial effects.
    pub likelihood_terms: usize,
    /// Number of observed measurement coordinates on each in-sample date.
    pub observed_per_date: Vec<usize>,
    /// Increment to the likelihood by date. Flat-prior integration includes the
    /// determinant term as each new initial direction becomes identified.
    pub log_likelihood_by_date: Vec<f64>,
    /// State update gain per date, row-major k × observed count in input order.
    /// Empty on fully absent dates or when the prior still has diffuse directions.
    pub gain: Vec<Vec<f64>>,
    /// Spectral condition number of the observed innovation correlation at each
    /// proper update. Absent on unobserved dates or under a diffuse prior.
    pub innovation_condition: Vec<Option<f64>>,
    /// Rank of the remaining unidentified initial effects after each update.
    pub diffuse_rank: Vec<usize>,
    /// Date-major k × k coefficients of infinite variance before each observation.
    /// Empty when initialized with a proper distribution.
    pub predicted_diffuse: Vec<f64>,
    /// Date-major k × k coefficients of infinite variance after each observation.
    /// Empty when initialized with a proper distribution.
    pub filtered_diffuse: Vec<f64>,
    /// Added variance on each measurement diagonal. Zero means no regularization.
    pub regularization: f64,
}

/// Filter and smooth a linear Gaussian system and forecast future measurements.
///
/// Same-date state and measurement disturbances may be correlated. The state
/// shock changes the next state, so observing a measurement also informs the
/// next transition. Augmenting the state with the two disturbances preserves
/// that information during Joseph updates, backward smoothing and forecasting.
///
/// # Arguments
///
/// * `spec` - Set the equations and initial law in [`crate::LinearStateSpec`]. For m
///   measurement rows, flatten observations into date blocks of m finite cells. Mark
///   ignored cells false in the matching mask. Omit `cross` for independent
///   disturbances. Dated loadings must cover all observed, missing and forecast
///   dates. Regularization adds variance to the measurement diagonal.
///
/// # Returns
///
/// A [`crate::LinearStateFit`] with one diagnostic row per calendar date,
/// including gaps. On dates with no observed cells or unresolved prior
/// directions the gain row is empty and the innovation condition is absent.
/// The smoothed signal uses all dates, including later observations, and
/// excludes measurement noise. Forecasts include that noise.
///
/// # Examples
///
/// ```
/// use finstack_quant_econ::{KalmanSpec, LinearStateSpec, StateInitialization, linear_states};
///
/// let fit = linear_states(&LinearStateSpec {
///     system: KalmanSpec {
///         initial_mean: vec![0.], initial_covariance: vec![1.],
///         transition: vec![1.], state_offset: vec![0.], process_covariance: vec![0.25],
///         observation: vec![1.], observation_offset: vec![0.],
///         measurement_covariance: vec![3.], horizon: 1,
///     },
///     y: vec![4., 0.], observed: vec![true, false],
///     initialization: StateInitialization::Explicit, cross: None,
///     observation_path: None, regularization: 0.,
/// })?;
/// assert_eq!(fit.observed_per_date, [1, 0]);
/// assert!(fit.gain[1].is_empty());
/// assert_eq!(fit.states.forecast_mean.len(), 1);
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
///
/// # Errors
///
/// Rejects invalid dimensions, indefinite covariances, singular observed
/// innovations, unstable stationary starts, unresolved diffuse coordinates,
/// excessive work or storage and unrepresentable numerical results.
///
/// # References
///
/// - Kalman (1960),
///   [A New Approach to Linear Filtering and Prediction Problems](https://doi.org/10.1115/1.3662552).
/// - Rauch, Tung and Striebel (1965),
///   [Maximum likelihood estimates of linear dynamic systems](https://doi.org/10.2514/3.3166).
///   The backward pass smooths states using the entire sample.
/// - Francke, Koopman and de Vos (2008),
///   [Likelihood Functions for State Space Models with Diffuse Initial Conditions](https://www.econstor.eu/bitstream/10419/86977/1/08-040.pdf).
///   See the treatment of diffuse initial effects and likelihood normalization.
pub fn linear_states(spec: &LinearStateSpec) -> Result<LinearStateFit> {
    run(spec, true)
}

pub(crate) fn state_likelihood(spec: &LinearStateSpec) -> Result<f64> {
    Ok(run(spec, false)?.states.log_likelihood)
}

fn run(spec: &LinearStateSpec, report: bool) -> Result<LinearStateFit> {
    let (k, m) = validate(&spec.system, spec.cross.as_deref(), spec.regularization)?;
    let n = spec.y.len() / m;
    let dates = n.saturating_add(spec.system.horizon);
    if n == 0
        || !spec.y.len().is_multiple_of(m)
        || spec.y.len() != spec.observed.len()
        || spec
            .observation_path
            .as_ref()
            .is_some_and(|x| dates.checked_mul(m).and_then(|a| a.checked_mul(k)) != Some(x.len()))
    {
        return Err(Error::Validation("expected date blocks, aligned masks and measurement loadings through the last forecast".into()));
    }
    check_finite(&spec.y)?;
    let cross = spec.cross.as_deref().filter(|c| c.iter().any(|&v| v != 0.));
    let width = if cross.is_some() { k + k + m } else { k.max(m) };
    check_work(
        dates.saturating_mul(width.saturating_pow(3)),
        "linear state history",
    )?;
    let flat = match &spec.initialization {
        StateInitialization::Diffuse { states } => {
            if states.is_empty() || states.len() > k {
                return Err(Error::Validation(
                    "expected nonempty diffuse indices within the state dimension".into(),
                ));
            }
            states.as_slice()
        }
        _ => &[],
    };
    let save = report || !flat.is_empty();
    let histories = if save {
        if flat.is_empty() { 8 } else { 16 }
    } else {
        1
    };
    check_workspace(
        dates
            .saturating_mul(
                width
                    .saturating_pow(2)
                    .saturating_mul(histories)
                    .saturating_add(24),
            )
            .saturating_add(width.saturating_pow(2).saturating_mul(48)),
    )?;
    let mut system = spec.system.clone();
    match &spec.initialization {
        StateInitialization::Stationary => initialize_stationary(&mut system)?,
        StateInitialization::LargeVariance { variance } => {
            if !variance.is_finite() || *variance <= 0. {
                return Err(Error::Validation(
                    "large-variance initialization requires positive finite variance".into(),
                ));
            }
            system.initial_covariance.fill(0.);
            for j in 0..k {
                system.initial_covariance[j * k + j] = *variance;
            }
        }
        StateInitialization::Diffuse { states } => {
            let mut seen = vec![false; k];
            for &j in states {
                if j >= k || seen[j] {
                    return Err(Error::Validation(
                        "invalid or repeated diffuse state index".into(),
                    ));
                }
                seen[j] = true;
                // Finite auxiliary variance makes exact observations of a flat
                // coordinate nonsingular. Integration removes its contribution.
                for i in 0..k {
                    system.initial_covariance[j * k + i] = 0.;
                    system.initial_covariance[i * k + j] = 0.;
                }
                system.initial_covariance[j * k + j] = 1.;
            }
        }
        StateInitialization::Explicit => {}
    }
    let initial_mean = system.initial_mean.clone();
    let mut initial_covariance = system.initial_covariance.clone();
    for &j in flat {
        initial_covariance[j * k + j] = 0.;
    }
    regularize(&mut system, spec.regularization)?;
    let mut path = spec.observation_path.clone();
    if let Some(c) = cross {
        augment(&mut system, c, &mut path);
    }
    let y = spec
        .y
        .iter()
        .zip(&spec.observed)
        .map(|(&v, &yes)| yes.then_some(v))
        .collect::<Vec<_>>();
    let mut updates = Vec::new();
    let states = filter_path(
        &y,
        &system,
        path.as_deref(),
        report,
        save.then_some(&mut updates),
    )?
    .states;
    let likelihood_terms = states.observed.checked_sub(flat.len()).ok_or_else(|| {
        Error::Validation("too few measurements for diffuse initial effects".into())
    })?;
    let mut fit = LinearStateFit {
        states,
        smoothed_signal: vec![],
        initial_mean,
        initial_covariance,
        initialization: spec.initialization.clone(),
        likelihood_terms,
        observed_per_date: vec![],
        log_likelihood_by_date: vec![],
        gain: vec![],
        innovation_condition: vec![],
        diffuse_rank: vec![0; if save { n } else { 0 }],
        predicted_diffuse: vec![],
        filtered_diffuse: vec![],
        regularization: spec.regularization,
    };
    if save {
        fit.log_likelihood_by_date = updates
            .iter()
            .map(|u| u.as_ref().map_or(0., |v| v.term))
            .collect();
        if !flat.is_empty() {
            diffuse::integrate(
                &mut fit,
                &system,
                path.as_deref(),
                &updates,
                &spec.observed,
                flat,
                report,
            )?;
        }
        if report {
            for u in &updates {
                fit.observed_per_date
                    .push(u.as_ref().map_or(0, |v| v.innovation.len()));
                // Diffuse gains are reconstructed by the integration pass.
                if !flat.is_empty() {
                    continue;
                }
                if let Some(update) = u {
                    fit.gain
                        .push(update.gain.rows(0, k).transpose().as_slice().to_vec());
                    fit.innovation_condition
                        .push(Some(condition(&update.variance)?));
                } else {
                    fit.gain.push(vec![]);
                    fit.innovation_condition.push(None);
                }
            }
            if fit.states.states != k {
                truncate(&mut fit.states, k);
            }
            fit.smoothed_signal.reserve(spec.y.len());
            for (t, state) in fit.states.smoothed_mean.chunks_exact(k).enumerate() {
                let loadings = spec
                    .observation_path
                    .as_deref()
                    .map_or(spec.system.observation.as_slice(), |path| {
                        &path[t * m * k..(t + 1) * m * k]
                    });
                for (row, &offset) in loadings
                    .chunks_exact(k)
                    .zip(&spec.system.observation_offset)
                {
                    let signal = finstack_quant_core::math::summation::neumaier_sum(
                        row.iter()
                            .zip(state)
                            .flat_map(|(&w, &v)| [w * v, w.mul_add(v, -(w * v))])
                            .chain([offset]),
                    )?;
                    fit.smoothed_signal.push(signal);
                }
            }
        }
    }
    Ok(fit)
}

fn truncate(fit: &mut KalmanFit, k: usize) {
    let d = fit.states;
    for means in [
        &mut fit.predicted_mean,
        &mut fit.filtered_mean,
        &mut fit.smoothed_mean,
    ] {
        *means = means
            .chunks_exact(d)
            .flat_map(|v| v[..k].iter().copied())
            .collect();
    }
    for covs in [
        &mut fit.predicted_covariance,
        &mut fit.filtered_covariance,
        &mut fit.smoothed_covariance,
    ] {
        *covs = covs
            .chunks_exact(d * d)
            .flat_map(|block| {
                block
                    .chunks_exact(d)
                    .take(k)
                    .flat_map(|v| v[..k].iter().copied())
            })
            .collect();
    }
    fit.states = k;
}

pub(super) fn condition(f: &DMatrix<f64>) -> Result<f64> {
    let n = f.nrows();
    if n == 1 && f[(0, 0)] > 0. && f[(0, 0)].is_finite() {
        return Ok(1.);
    }
    // A symmetric covariance has identical row- and column-major storage.
    // Core retains zero axes. An innovation must also have strictly positive
    // eigenvalues, even when the smoother could work on a smaller subspace.
    let values = normalized_covariance(f.as_slice(), n)?;
    let correlation = DMatrix::from_vec(n, n, values);
    let eigen = SymmetricEigen::try_new(correlation, f64::EPSILON, 1000 * n)
        .ok_or_else(|| Error::Computation("innovation condition eigensolve failed".into()))?
        .eigenvalues;
    let value = eigen.max() / eigen.min();
    if !value.is_finite() || eigen.min() <= 0. {
        return Err(Error::Computation("unresolved innovation condition".into()));
    }
    Ok(value)
}
