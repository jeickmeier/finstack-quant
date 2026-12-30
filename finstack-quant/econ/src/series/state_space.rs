//! Fixed-parameter linear Gaussian models. Kalman (1960), Joseph covariance
//! updates and Rauch, Tung & Striebel (1965) fixed-interval smoothing.

use crate::{check_workspace, checks::map_core_numeric};
use finstack_quant_core::{
    Error, Result,
    math::{
        elementary,
        linalg::{
            PivotedCholesky, cholesky_pivoted, cholesky_solve_many, covariance_from_correlation,
            covariance_to_correlation, solve_lower_triangular, validate_covariance_matrix,
        },
        summation::{NeumaierAccumulator, neumaier_sum},
    },
};
use nalgebra::{DMatrix, DVector};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// A time-invariant Gaussian system with independent process and measurement
/// shocks, uncorrelated across dates. The state evolves as `x[t+1] = c + T x[t] + w[t]`.
/// Observations follow `y[t] = d + Z x[t] + v[t]`. All matrices are row-major.
/// A covariance must be symmetric positive semidefinite, in the products of
/// the units of its two coordinates.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct KalmanSpec {
    /// Prior state mean at the first observation date. Its positive length defines k.
    pub initial_mean: Vec<f64>,
    /// Prior k × k covariance at the first observation date, before conditioning.
    pub initial_covariance: Vec<f64>,
    /// k × k matrix T mapping today's state to the next period.
    pub transition: Vec<f64>,
    /// k entries of the per-period drift c, in state units.
    pub state_offset: Vec<f64>,
    /// k × k covariance of one period's state shock w.
    pub process_covariance: Vec<f64>,
    /// m × k matrix Z, one row of state loadings per observed series.
    pub observation: Vec<f64>,
    /// Intercepts d in observation units. The positive length defines m.
    pub observation_offset: Vec<f64>,
    /// m × m covariance of measurement error v, including same-date correlations.
    pub measurement_covariance: Vec<f64>,
    /// Number of future periods to predict. Zero returns empty forecast arrays.
    pub horizon: usize,
}

/// Conditional moments in chronological order. Means use the original units
/// and covariance entries the product of their coordinates' units. Every
/// covariance block is row-major and describes a single date.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct KalmanFit {
    /// In-sample period count, including completely missing dates.
    pub periods: usize,
    /// Number of state coordinates in each conditional mean vector.
    pub states: usize,
    /// Number m of series per date.
    pub series: usize,
    /// Total number of observed scalar measurements in the likelihood.
    pub observed: usize,
    /// Gaussian log likelihood of the observed cells, including normalizing constants.
    pub log_likelihood: f64,
    /// k state means per date given all strictly earlier observations.
    pub predicted_mean: Vec<f64>,
    /// k × k state covariance per date before the measurement update.
    pub predicted_covariance: Vec<f64>,
    /// k state means per date including measurements at that date.
    pub filtered_mean: Vec<f64>,
    /// k × k state covariance per date after the measurement update.
    pub filtered_covariance: Vec<f64>,
    /// k state means per date given the entire sample.
    pub smoothed_mean: Vec<f64>,
    /// k × k state covariance per date given the entire sample.
    pub smoothed_covariance: Vec<f64>,
    /// m observation means per horizon, starting one period past the sample.
    pub forecast_mean: Vec<f64>,
    /// m × m observation covariance per horizon, including measurement noise.
    pub forecast_covariance: Vec<f64>,
}

/// Filter, smooth and forecast a linear Gaussian system at fixed parameters.
///
/// The first prediction uses the supplied prior directly. Each missing date
/// advances the clock and contributes zero to the likelihood. For a partially
/// observed date the update uses the observed subvector and its marginal
/// measurement covariance. A completely missing sample returns prior moments.
/// Cancellation in a projected state is checked before adding independent
/// noise and normalizing the innovation. On the unit-variance scale, pivots
/// at or below the matrix dimension times machine epsilon count as dependent.
/// Measurement updates require full rank, so even an identical repeat of
/// a known exact reading fails. Smoothing uses independent state coordinates.
///
/// # Arguments
///
/// * `y` - One or more complete date blocks of m measurements, flattened by date in
///   the row order of the observation matrix. Supply finite values in measurement
///   units. Mark unobserved cells with `None`, retaining a whole missing block for
///   any skipped date.
/// * `spec` - Supply [`crate::KalmanSpec`] with k initial state means before the
///   first update and m measurement offsets. Both counts must be positive. Use
///   finite row-major system matrices and positive semidefinite covariances in
///   products of coordinate units. A zero horizon skips future predictions.
///
/// # Returns
///
/// A [`crate::KalmanFit`] retaining every calendar period. Predicted states
/// use strictly earlier measurements, filtered states include the current
/// date and smoothed states use the entire sample. Forecast arrays describe
/// future measurements including their noise. For time-varying loadings or
/// correlated disturbances see [`crate::linear_states()`].
///
/// # Examples
///
/// ```
/// use finstack_quant_econ::{KalmanSpec, kalman};
///
/// let model = KalmanSpec {
///     initial_mean: vec![0.], initial_covariance: vec![1.],
///     transition: vec![1.], state_offset: vec![0.], process_covariance: vec![0.25],
///     observation: vec![1.], observation_offset: vec![0.],
///     measurement_covariance: vec![1.], horizon: 2,
/// };
/// let fit = kalman(&[Some(2.), None, Some(3.)], &model)?;
/// assert_eq!(fit.periods, 3);
/// assert_eq!(fit.observed, 2);
/// assert_eq!(fit.forecast_mean.len(), 2);
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
///
/// # Errors
///
/// Returns a validation error for malformed shapes, invalid covariances,
/// nonfinite inputs, singular observed innovations or an excessive workspace.
/// Returns a computation error when intermediate moments cannot be represented.
///
/// # References
///
/// - Kalman (1960),
///   [A New Approach to Linear Filtering and Prediction Problems](https://doi.org/10.1115/1.3662552).
/// - Rauch, Tung and Striebel (1965),
///   [Maximum likelihood estimates of linear dynamic systems](https://doi.org/10.2514/3.3166).
///   The backward pass smooths states using the entire sample.
pub fn kalman(y: &[Option<f64>], spec: &KalmanSpec) -> Result<KalmanFit> {
    Ok(filter(y, spec, None, true)?.states)
}

// Regression coefficients evolve in state space. In that case the single
// measurement row is the known design at each date instead of a constant Z.
pub(crate) struct RegressionPath {
    pub(crate) states: KalmanFit,
    pub(crate) predicted: Vec<f64>,
    pub(crate) variance: Vec<f64>,
}

pub(crate) fn regression_path(
    y: &[Option<f64>],
    spec: &KalmanSpec,
    x: &[f64],
) -> Result<RegressionPath> {
    filter(y, spec, Some(x), true)
}

pub(crate) fn regression_likelihood(
    y: &[Option<f64>],
    spec: &KalmanSpec,
    x: &[f64],
) -> Result<f64> {
    Ok(filter(y, spec, Some(x), false)?.states.log_likelihood)
}

fn filter(
    y: &[Option<f64>],
    spec: &KalmanSpec,
    rows: Option<&[f64]>,
    report: bool,
) -> Result<RegressionPath> {
    if rows.is_some() && (spec.observation_offset.len() != 1 || spec.horizon != 0) {
        return Err(Error::Validation(
            "Kalman regression requires a single response and no forecast horizon".into(),
        ));
    }
    filter_path(y, spec, rows, report, None)
}

/// Retained observation update for sensitivity propagation and diagnostics.
pub(crate) struct Update {
    pub(crate) gain: DMatrix<f64>,
    pub(crate) innovation: DVector<f64>,
    pub(crate) variance: DMatrix<f64>,
    pub(crate) term: f64,
}

pub(crate) fn filter_path(
    y: &[Option<f64>],
    spec: &KalmanSpec,
    rows: Option<&[f64]>,
    report: bool,
    mut updates: Option<&mut Vec<Option<Update>>>,
) -> Result<RegressionPath> {
    let k = spec.initial_mean.len();
    let m = spec.observation_offset.len();
    if k == 0 || m == 0 || y.is_empty() || !y.len().is_multiple_of(m) {
        return Err(Error::Validation(
            "Kalman requires states, series and complete date blocks".into(),
        ));
    }
    let periods = y.len() / m;
    if let Some(x) = rows
        && (periods
            .checked_add(spec.horizon)
            .and_then(|n| n.checked_mul(m))
            .and_then(|n| n.checked_mul(k))
            != Some(x.len())
            || x.iter().any(|x| !x.is_finite()))
    {
        return Err(Error::Validation(
            "Expected one finite loading matrix per observation and forecast date".into(),
        ));
    }
    // Three state histories and forecasts, plus dense maps, covariance checks,
    // factorizations, gain solves, mask indices and live matrix temporaries.
    let history = |n: usize, d: usize| n.saturating_mul(d).saturating_mul(d.saturating_add(1));
    let width = k.max(m);
    check_workspace(
        history(periods, k)
            .saturating_mul(3)
            .saturating_add(history(spec.horizon, m))
            .saturating_add(history(32, width)),
    )?;
    if y.iter()
        .flatten()
        .chain(&spec.initial_mean)
        .any(|v| !v.is_finite())
    {
        return Err(Error::Validation(
            "Kalman measurements and prior means must be finite".into(),
        ));
    }
    if spec.state_offset.len() != k {
        return Err(Error::Validation(
            "Kalman drift must have one entry per state".into(),
        ));
    }
    let dynamics = Equation::new(
        k,
        &spec.transition,
        &spec.state_offset,
        &spec.process_covariance,
    )?;
    let mut observation = Equation::new(
        k,
        &spec.observation,
        &spec.observation_offset,
        &spec.measurement_covariance,
    )?;
    validate_covariance_matrix(&spec.initial_covariance, k)?;
    let mut state = Moments {
        mean: DVector::from_column_slice(&spec.initial_mean),
        covariance: DMatrix::from_row_slice(k, k, &spec.initial_covariance),
    };
    let saved = if report { periods } else { 0 };
    let regression = rows.is_some() && m == 1 && spec.horizon == 0 && updates.is_none() && report;
    let mut predicted = Vec::with_capacity(if regression { saved } else { 0 });
    let mut variance = Vec::with_capacity(predicted.capacity());
    let mut fit = KalmanFit {
        periods,
        states: k,
        series: m,
        observed: 0,
        log_likelihood: 0.0,
        predicted_mean: Vec::with_capacity(saved * k),
        predicted_covariance: Vec::with_capacity(saved * k * k),
        filtered_mean: Vec::with_capacity(saved * k),
        filtered_covariance: Vec::with_capacity(saved * k * k),
        smoothed_mean: Vec::new(),
        smoothed_covariance: Vec::new(),
        forecast_mean: Vec::with_capacity(spec.horizon * m),
        forecast_covariance: Vec::with_capacity(spec.horizon * m * m),
    };
    let mut likelihood = NeumaierAccumulator::new();
    let mut last_observed = 0;
    for (t, row) in y.chunks_exact(m).enumerate() {
        if t != 0 {
            state = dynamics.project(&state)?.0;
        }
        if report {
            state.append(&mut fit.predicted_mean, &mut fit.predicted_covariance);
        }
        let present: Vec<_> = row
            .iter()
            .enumerate()
            .filter_map(|(i, y)| y.map(|v| (i, v)))
            .collect();
        if present.is_empty()
            && let Some(tape) = updates.as_deref_mut()
        {
            tape.push(None);
        }
        if !present.is_empty() || regression {
            if let Some(x) = rows {
                observation.set_loading(&x[t * m * k..(t + 1) * m * k]);
            }
            let subset;
            let equation = if present.len() == m || regression {
                &observation
            } else {
                subset = observation.restrict(&present);
                &subset
            };
            let (prediction, projection) = equation.project(&state)?;
            if regression {
                predicted.push(prediction.mean[0]);
                variance.push(prediction.covariance[(0, 0)]);
            }
            if !present.is_empty() {
                let values = DVector::from_iterator(present.len(), present.iter().map(|&(_, v)| v));
                let innovation = values - prediction.mean;
                let (gain, term) =
                    gain(&projection.cross, &prediction.covariance, Some(&innovation))?;
                state = equation.condition(
                    &state,
                    &gain,
                    &innovation,
                    &equation.noise,
                    projection.factors,
                )?;
                if let Some(tape) = updates.as_deref_mut() {
                    tape.push(Some(Update {
                        gain,
                        innovation,
                        variance: prediction.covariance,
                        term,
                    }));
                }
                likelihood.add(term)?;
                last_observed = t;
                fit.observed += present.len();
            }
        }
        if report {
            state.append(&mut fit.filtered_mean, &mut fit.filtered_covariance);
        }
    }
    fit.log_likelihood = likelihood.get_total()?;
    if report {
        smooth(&mut fit, &dynamics, last_observed)?;
        for h in 0..spec.horizon {
            state = dynamics.project(&state)?.0;
            if let Some(x) = rows {
                let t = periods + h;
                observation.set_loading(&x[t * m * k..(t + 1) * m * k]);
            }
            observation
                .project(&state)?
                .0
                .append(&mut fit.forecast_mean, &mut fit.forecast_covariance);
        }
    }
    Ok(RegressionPath {
        states: fit,
        predicted,
        variance,
    })
}

/// Round only internally projected covariances onto the representable
/// Cauchy–Schwarz boundary, then require full covariance validation.
/// Caller-supplied covariances must be validated unchanged.
pub(crate) fn checked_projection(covariance: &mut DMatrix<f64>) -> Result<()> {
    if !covariance.is_square() || !covariance.iter().all(|v| v.is_finite()) {
        return Err(Error::Computation("Invalid covariance projection".into()));
    }
    // In a rank-deficient projection, separate dot products can put
    // |cov(i,j)| a few ulps past the Cauchy bound. Only reconcile
    // roundoff in computed moments. Input matrices are checked unchanged.
    let invalid = |error| Error::Computation(format!("Invalid Kalman covariance: {error}"));
    for i in 0..covariance.nrows() {
        for j in 0..i {
            // A product of separately rounded standard deviations can
            // itself be outside the exact bound. Round the boundary
            // inward using the same marginals as downstream validation.
            let limit = covariance_from_correlation(1.0, covariance[(i, i)], covariance[(j, j)])
                .map_err(invalid)?;
            let entry = &mut covariance[(i, j)];
            if limit > 0. && entry.abs() > limit && entry.abs() / limit <= 1. + 8. * f64::EPSILON {
                *entry = limit.copysign(*entry);
            }
        }
    }
    covariance.fill_upper_triangle_with_lower_triangle();
    validate_covariance_matrix(covariance.as_slice(), covariance.nrows()).map_err(invalid)?;
    Ok(())
}

struct Moments {
    mean: DVector<f64>,
    covariance: DMatrix<f64>,
}

impl Moments {
    fn checked(mean: DVector<f64>, mut covariance: DMatrix<f64>) -> Result<Self> {
        if !mean.iter().all(|v| v.is_finite()) {
            return Err(Error::Computation("Kalman moments overflowed".into()));
        }
        checked_projection(&mut covariance)?;
        Ok(Self { mean, covariance })
    }

    fn append(&self, means: &mut Vec<f64>, covariances: &mut Vec<f64>) {
        means.extend_from_slice(self.mean.as_slice());
        covariances.extend_from_slice(self.covariance.as_slice());
    }
}

// Every update uses one state-observation cross moment and its matching
// observation covariance. Keep a square root when direct projection loses
// precision, so the Joseph update can form L - K (Z L) before squaring.
pub(crate) struct Projection {
    pub(crate) cross: DMatrix<f64>,
    pub(crate) covariance: DMatrix<f64>,
    factors: Option<(DMatrix<f64>, DMatrix<f64>)>,
}

pub(crate) fn project_covariance(
    weights: &DMatrix<f64>,
    covariance: &DMatrix<f64>,
) -> Result<Projection> {
    let cross = covariance * weights.transpose();
    let projected = weights * &cross;
    let k = weights.ncols();
    let sd = covariance.diagonal().map(f64::sqrt);
    let mut cancellation = false;
    for (i, row) in weights.row_iter().enumerate() {
        let scale = neumaier_sum(row.iter().zip(&sd).map(|(w, s)| w.abs() * s))
            .map_err(|err| map_core_numeric("Kalman projection scale sum overflowed", err))?;
        if scale > 0. && projected[(i, i)] <= f64::EPSILON.sqrt() * k as f64 * scale * scale {
            cancellation = true;
            break;
        }
    }
    if !cancellation {
        return Ok(Projection {
            cross,
            covariance: projected,
            factors: None,
        });
    }
    // Normalize before factoring, preserving small independent coordinates.
    // Test cancellation on ZL in standard deviation units, not on ZPZ'.
    let pivot = covariance_pivot(covariance)?;
    let rank = pivot.pivots[..pivot.rank]
        .iter()
        .take_while(|&&v| v > k as f64 * f64::EPSILON)
        .count();
    let mut root = DMatrix::zeros(k, rank);
    for (i, &index) in pivot.order.iter().enumerate() {
        for j in 0..rank {
            root[(index, j)] = sd[index] * pivot.factor[i * k + j];
        }
    }
    // When the factor reproduces the supplied matrix exactly, even one
    // surviving unit in opposing large loadings is meaningful. Only a
    // rounded factor can introduce spurious variation in a known direction.
    let exact = &root * root.transpose() == *covariance;
    let mut image = DMatrix::zeros(weights.nrows(), rank);
    for (i, row) in weights.row_iter().enumerate() {
        for (j, col) in root.column_iter().enumerate() {
            let mut sum = NeumaierAccumulator::new();
            let mut magnitude = 0.;
            for (&w, &v) in row.iter().zip(col.iter()) {
                let term = w * v;
                magnitude += term.abs();
                sum.add(term)?;
                sum.add(w.mul_add(v, -term))?;
            }
            let value = sum.get_total()?;
            if !magnitude.is_finite() {
                return Err(Error::Computation("Unresolved Kalman projection".into()));
            }
            if exact || value.abs() > 4. * k as f64 * f64::EPSILON * magnitude {
                image[(i, j)] = value;
            }
        }
    }
    Ok(Projection {
        cross: &root * image.transpose(),
        covariance: &image * image.transpose(),
        factors: Some((root, image)),
    })
}

// Both the transition and observation are affine maps with independent noise.
struct Equation {
    loading: DMatrix<f64>,
    offset: DVector<f64>,
    noise: DMatrix<f64>,
}

impl Equation {
    fn new(k: usize, loading: &[f64], offset: &[f64], noise: &[f64]) -> Result<Self> {
        let n = offset.len();
        if n.checked_mul(k) != Some(loading.len())
            || !loading.iter().chain(offset).all(|v| v.is_finite())
        {
            return Err(Error::Validation(
                "Kalman equations require finite offsets and one loading per state and output"
                    .into(),
            ));
        }
        validate_covariance_matrix(noise, n)?;
        Ok(Self {
            loading: DMatrix::from_row_slice(n, k, loading),
            offset: DVector::from_column_slice(offset),
            noise: DMatrix::from_row_slice(n, n, noise),
        })
    }

    fn set_loading(&mut self, row_major: &[f64]) {
        let k = self.loading.ncols();
        if self.loading.nrows() == 1 {
            self.loading.copy_from_slice(row_major);
        } else {
            for (mut row, values) in self.loading.row_iter_mut().zip(row_major.chunks_exact(k)) {
                row.copy_from_slice(values);
            }
        }
    }

    fn restrict(&self, present: &[(usize, f64)]) -> Self {
        let indices: Vec<_> = present.iter().map(|&(i, _)| i).collect();
        Self {
            loading: self.loading.select_rows(&indices),
            offset: self.offset.select_rows(&indices),
            noise: self.noise.select_rows(&indices).select_columns(&indices),
        }
    }

    fn project(&self, state: &Moments) -> Result<(Moments, Projection)> {
        let projection = project_covariance(&self.loading, &state.covariance)?;
        let mut mean = &self.loading * &state.mean + &self.offset;
        if projection.factors.is_some() {
            for (i, row) in self.loading.row_iter().enumerate() {
                mean[i] = neumaier_sum(
                    row.iter()
                        .zip(&state.mean)
                        .flat_map(|(&w, &v)| [w * v, w.mul_add(v, -(w * v))])
                        .chain([self.offset[i]]),
                )?;
            }
        }
        let moments = Moments::checked(mean, &projection.covariance + &self.noise)?;
        Ok((moments, projection))
    }

    // Joseph form for both steps. In the reverse recursion the extra term
    // J P[t+1|T] J' accounts for uncertainty about the next smoothed state.
    fn condition(
        &self,
        state: &Moments,
        gain: &DMatrix<f64>,
        innovation: &DVector<f64>,
        noise: &DMatrix<f64>,
        factors: Option<(DMatrix<f64>, DMatrix<f64>)>,
    ) -> Result<Moments> {
        let k = state.mean.len();
        // An exact measurement may cancel an identity row to roundoff.
        // Leaving it in the Joseph form squares the error and creates a
        // spurious positive variance even for a scalar constant state.
        let remaining = if let Some((root, image)) = factors {
            let retained = root - gain * image;
            &retained * retained.transpose()
        } else {
            let mut retained = DMatrix::identity(k, k) - gain * &self.loading;
            let magnitude = gain.abs() * self.loading.abs();
            let tolerance = 4. * gain.ncols() as f64 * f64::EPSILON;
            for (value, bound) in retained.iter_mut().zip(magnitude.iter()) {
                if bound.is_finite() && value.abs() <= tolerance * bound {
                    *value = 0.;
                }
            }
            project_covariance(&retained, &state.covariance)?.covariance
        };
        Moments::checked(
            &state.mean + gain * innovation,
            remaining + project_covariance(gain, noise)?.covariance,
        )
    }
}

// The pivoted solve checks positive semidefiniteness and needs the factor
// itself. Use Core's pairwise normalization here to avoid factoring twice.
// A deterministic coordinate contributes a zero row and column.
fn covariance_pivot(covariance: &DMatrix<f64>) -> Result<PivotedCholesky> {
    let n = covariance.nrows();
    let correlation = covariance_to_correlation(covariance.as_slice(), n)?
        .into_iter()
        .map(Option::unwrap_or_default)
        .collect::<Vec<_>>();
    cholesky_pivoted(&correlation, n)
        .map_err(|err| Error::Computation(format!("Kalman factorization failed: {err}")))
}

// A measurement requires a nonsingular Gaussian density. The smoother
// conditions only on independent coordinates of the next state, since
// deterministic coordinates add no information. Scale each axis first
// so rank decisions are independent of the measurement units.
pub(crate) fn gain(
    projected_cross: &DMatrix<f64>,
    covariance: &DMatrix<f64>,
    innovation: Option<&DVector<f64>>,
) -> Result<(DMatrix<f64>, f64)> {
    let n = covariance.nrows();
    let k = projected_cross.nrows();
    let scale = covariance
        .diagonal()
        .map(|v| if v > 0.0 { v.sqrt() } else { 1.0 });
    let pivot = covariance_pivot(covariance)?;
    // E.g. standardizing two exact copies with variance two can leave
    // an apparent second pivot of one ulp after the square roots.
    let tolerance = n as f64 * f64::EPSILON;
    let r = pivot.pivots[..pivot.rank]
        .iter()
        .take_while(|&&value| value > tolerance)
        .count();
    if innovation.is_some() && r < n {
        return Err(Error::Validation(
            "Kalman innovation covariance is singular".into(),
        ));
    }
    if r == 0 {
        return Ok((DMatrix::zeros(k, n), 0.0));
    }
    let order = &pivot.order[..r];
    let factor: Vec<_> = pivot
        .factor
        .chunks_exact(n)
        .take(r)
        .flat_map(|row| &row[..r])
        .copied()
        .collect();
    // Column-major k × r is already row-major r × k for the k right-hand sides.
    let mut cross = projected_cross.select_columns(order);
    let mut gain = DMatrix::zeros(k, n);
    if let &[index] = order {
        // A scalar solve divides by the variance directly. Dividing by
        // its rounded square root twice can move an exact unit gain,
        // making a repeat look surprising under tiny measurement noise.
        for i in 0..k {
            gain[(i, index)] = cross[(i, 0)] / covariance[(index, index)];
        }
    } else {
        for (j, &index) in order.iter().enumerate() {
            cross.column_mut(j).unscale_mut(scale[index]);
        }
        let solved = cholesky_solve_many(&factor, r, cross.as_slice())?;
        for (j, &index) in order.iter().enumerate() {
            for i in 0..k {
                gain[(i, index)] = solved[j * k + i] / scale[index];
            }
        }
        // In K F = P Z', a redundant noisy sensor can acquire a
        // roundoff-sized gain when another sensor determines a state
        // exactly. Check cancellation against the terms of that solve,
        // preserving small gains on independently scaled measurements.
        let magnitude = gain.abs() * covariance.abs();
        for &j in order {
            for i in 0..k {
                let bound = magnitude[(i, j)];
                if bound.is_finite()
                    && gain[(i, j)].abs() * covariance[(j, j)] <= 4. * tolerance * bound
                {
                    gain[(i, j)] = 0.;
                }
            }
        }
    }
    let Some(residual) = innovation else {
        return Ok((gain, 0.0));
    };
    let likelihood = innovation_log_likelihood(&factor, order, scale.as_slice(), residual)?;
    Ok((gain, likelihood))
}

fn innovation_log_likelihood(
    factor: &[f64],
    order: &[usize],
    scale: &[f64],
    residual: &DVector<f64>,
) -> Result<f64> {
    let r = order.len();
    let scaled: Vec<_> = order.iter().map(|&i| residual[i] / scale[i]).collect();
    let mut whitened = vec![0.0; r];
    solve_lower_triangular(factor, &scaled, &mut whitened)?;
    let mut term = NeumaierAccumulator::new();
    for (i, &value) in whitened.iter().enumerate() {
        term.add(
            -0.5 * (elementary::log(std::f64::consts::TAU) + value * value)
                - elementary::log(scale[order[i]])
                - elementary::log(factor[i * r + i]),
        )?;
    }
    term.get_total()
}

fn smooth(fit: &mut KalmanFit, dynamics: &Equation, last_observed: usize) -> Result<()> {
    let k = fit.states;
    let indices = |t: usize, width: usize| t * width..(t + 1) * width;
    fit.smoothed_mean.clone_from(&fit.filtered_mean);
    fit.smoothed_covariance.clone_from(&fit.filtered_covariance);
    for t in (0..last_observed).rev() {
        let here = indices(t, k);
        let block = indices(t, k * k);
        let next = indices(t + 1, k);
        let next_block = indices(t + 1, k * k);
        let filtered = Moments {
            mean: DVector::from_column_slice(&fit.filtered_mean[here.clone()]),
            covariance: DMatrix::from_row_slice(k, k, &fit.filtered_covariance[block.clone()]),
        };
        let predicted =
            DMatrix::from_row_slice(k, k, &fit.predicted_covariance[next_block.clone()]);
        let projection = project_covariance(&dynamics.loading, &filtered.covariance)?;
        let (gain, _) = gain(&projection.cross, &predicted, None)?;
        let innovation = DVector::from_column_slice(&fit.smoothed_mean[next.clone()])
            - DVector::from_column_slice(&fit.predicted_mean[next]);
        let noise =
            &dynamics.noise + DMatrix::from_row_slice(k, k, &fit.smoothed_covariance[next_block]);
        let smoothed =
            dynamics.condition(&filtered, &gain, &innovation, &noise, projection.factors)?;
        fit.smoothed_mean[here].copy_from_slice(smoothed.mean.as_slice());
        fit.smoothed_covariance[block].copy_from_slice(smoothed.covariance.as_slice());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn likelihood_trials_do_not_save_histories() -> Result<()> {
        let mut spec = KalmanSpec {
            initial_mean: vec![0.],
            initial_covariance: vec![1.],
            transition: vec![1.],
            state_offset: vec![0.],
            process_covariance: vec![0.],
            observation: vec![1.],
            observation_offset: vec![0.],
            measurement_covariance: vec![1.],
            horizon: 0,
        };
        let x = [1., 2., 3.];
        for y in [
            [Some(1.), Some(4.), Some(2.)],
            [None, Some(4.), None],
            [None; 3],
        ] {
            for rows in [None, Some(x.as_slice())] {
                let summary = filter(&y, &spec, rows, false)?;
                let full = filter(&y, &spec, rows, true)?;
                assert_eq!(summary.states.log_likelihood, full.states.log_likelihood);
                assert_eq!(summary.states.observed, full.states.observed);
                assert_eq!(summary.states.predicted_covariance.capacity(), 0);
                assert_eq!(summary.states.filtered_mean.capacity(), 0);
                assert_eq!(summary.states.smoothed_covariance.capacity(), 0);
                assert_eq!(summary.predicted.capacity(), 0);
            }
        }
        spec.measurement_covariance[0] = 0.;
        for report in [false, true] {
            assert!(filter(&[Some(1.), None, Some(3.)], &spec, Some(&x), report).is_err());
        }
        Ok(())
    }

    #[test]
    fn innovation_log_likelihood_uses_rank_stride_when_r_differs_from_n() -> Result<()> {
        // n = 3, r = 2, pivoted order [2, 0], L = [[1.0, 0.0], [0.6, 0.8]].
        // scaled = [4.0 / 4.0, 1.6 / 2.0] = [1.0, 0.8] -> whitened = [1.0, 0.25].
        // Exact total: -ln(2*pi) - 0.5 * (1.0 + 0.0625) - ln(4.0 * 1.0 * 2.0 * 0.8).
        let factor = [1.0, 0.0, 0.6, 0.8];
        let order = [2, 0];
        let scale = [2.0, 10.0, 4.0];
        let residual = DVector::from_vec(vec![1.6, 999.0, 4.0]);
        let ll = innovation_log_likelihood(&factor, &order, &scale, &residual)?;
        assert!((ll - (-4.225425056774972)).abs() < 1e-14, "got {ll}");
        Ok(())
    }
}
