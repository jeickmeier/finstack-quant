//! Fixed-parameter linear Gaussian models. Kalman (1960), Joseph covariance
//! updates and Rauch, Tung & Striebel (1965) fixed-interval smoothing.

use crate::check_workspace;
use finstack_quant_core::{
    Error, Result,
    math::{
        linalg::{
            cholesky_pivoted, cholesky_solve_many, solve_lower_triangular,
            validate_covariance_matrix,
        },
        summation::NeumaierAccumulator,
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
    /// State dimension k.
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
/// * `y` - One or more complete date blocks of m measurements, in observation
///   units and the order of the rows of Z. Use `None` for a missing cell and
///   include every intervening period. All present values must be finite.
/// * `spec` - Finite initial moments, transition, measurement system and
///   forecast horizon. For a local level set T and Z to one and c and d to zero.
///
/// # Errors
///
/// Returns a validation error for malformed shapes, invalid covariances,
/// nonfinite inputs, singular observed innovations or an excessive workspace.
/// Returns a computation error when intermediate moments cannot be represented.
pub fn kalman(y: &[Option<f64>], spec: &KalmanSpec) -> Result<KalmanFit> {
    let k = spec.initial_mean.len();
    let m = spec.observation_offset.len();
    if k == 0 || m == 0 || y.is_empty() || !y.len().is_multiple_of(m) {
        return Err(Error::Validation(
            "Kalman requires states, series and complete date blocks".into(),
        ));
    }
    let periods = y.len() / m;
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
    let observation = Equation::new(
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
    let mut fit = KalmanFit {
        periods,
        states: k,
        series: m,
        observed: 0,
        log_likelihood: 0.0,
        predicted_mean: Vec::with_capacity(periods * k),
        predicted_covariance: Vec::with_capacity(periods * k * k),
        filtered_mean: Vec::with_capacity(periods * k),
        filtered_covariance: Vec::with_capacity(periods * k * k),
        smoothed_mean: Vec::new(),
        smoothed_covariance: Vec::new(),
        forecast_mean: Vec::with_capacity(spec.horizon * m),
        forecast_covariance: Vec::with_capacity(spec.horizon * m * m),
    };
    let mut likelihood = NeumaierAccumulator::new();
    let mut last_observed = 0;
    for (t, row) in y.chunks_exact(m).enumerate() {
        if t != 0 {
            state = dynamics.project(&state)?;
        }
        state.append(&mut fit.predicted_mean, &mut fit.predicted_covariance);
        let present: Vec<_> = row
            .iter()
            .enumerate()
            .filter_map(|(i, y)| y.map(|v| (i, v)))
            .collect();
        if !present.is_empty() {
            let subset;
            let equation = if present.len() == m {
                &observation
            } else {
                subset = observation.restrict(&present);
                &subset
            };
            let prediction = equation.project(&state)?;
            let values = DVector::from_iterator(present.len(), present.iter().map(|&(_, v)| v));
            let innovation = values - prediction.mean;
            let (gain, term) = equation.gain(&state, &prediction.covariance, Some(&innovation))?;
            state = equation.condition(&state, &gain, &innovation, &equation.noise)?;
            likelihood.add(term)?;
            last_observed = t;
            fit.observed += present.len();
        }
        state.append(&mut fit.filtered_mean, &mut fit.filtered_covariance);
    }
    fit.log_likelihood = likelihood.get_total()?;
    smooth(&mut fit, &dynamics, last_observed)?;
    for _ in 0..spec.horizon {
        state = dynamics.project(&state)?;
        observation
            .project(&state)?
            .append(&mut fit.forecast_mean, &mut fit.forecast_covariance);
    }
    Ok(fit)
}

struct Moments {
    mean: DVector<f64>,
    covariance: DMatrix<f64>,
}

impl Moments {
    fn checked(mean: DVector<f64>, mut covariance: DMatrix<f64>) -> Result<Self> {
        if !mean.iter().chain(covariance.iter()).all(|v| v.is_finite()) {
            return Err(Error::Internal("Kalman moments overflowed".into()));
        }
        // In a rank-deficient projection, separate dot products can put
        // |cov(i,j)| a few ulps past the Cauchy bound. Only reconcile
        // roundoff in computed moments. Input matrices are checked unchanged.
        let sd = covariance.diagonal().map(f64::sqrt);
        for i in 0..mean.len() {
            for j in 0..i {
                let limit = if covariance[(i, i)] == covariance[(j, j)] {
                    covariance[(i, i)]
                } else {
                    sd[i] * sd[j]
                };
                let entry = &mut covariance[(i, j)];
                if limit > 0.
                    && entry.abs() > limit
                    && entry.abs() / limit <= 1. + 8. * f64::EPSILON
                {
                    *entry = limit.copysign(*entry);
                }
            }
        }
        covariance.fill_upper_triangle_with_lower_triangle();
        validate_covariance_matrix(covariance.as_slice(), mean.len())
            .map_err(|error| Error::Internal(format!("Invalid Kalman covariance: {error}")))?;
        Ok(Self { mean, covariance })
    }

    fn append(&self, means: &mut Vec<f64>, covariances: &mut Vec<f64>) {
        means.extend_from_slice(self.mean.as_slice());
        covariances.extend_from_slice(self.covariance.as_slice());
    }
}

// P W' is shared by the covariance projection and its gain. Test for
// cancellation in each W_i P W_i' before tiny diagonal entries can be
// normalized to unit variance. The bound uses each loading's own units.
// Independent noise is projected separately so a small, resolved variance
// is never compared with a larger contribution from a different source.
fn cross_covariance(weights: &DMatrix<f64>, covariance: &DMatrix<f64>) -> DMatrix<f64> {
    let mut cross = covariance * weights.transpose();
    let sd = covariance.diagonal().map(f64::sqrt);
    let tolerance = (4. * weights.ncols() as f64 * f64::EPSILON).sqrt();
    for (row, mut column) in weights.row_iter().zip(cross.column_iter_mut()) {
        let scale = row.iter().zip(&sd).map(|(w, s)| w.abs() * s).sum::<f64>();
        let variance = row.iter().zip(&column).map(|(w, c)| w * c).sum::<f64>();
        if scale.is_finite() && variance.abs().sqrt() <= tolerance * scale {
            column.fill(0.);
        }
    }
    cross
}

fn project_covariance(weights: &DMatrix<f64>, covariance: &DMatrix<f64>) -> DMatrix<f64> {
    let cross = cross_covariance(weights, covariance);
    let mut result = weights * &cross;
    // A deterministic output has zero covariance with all other coordinates,
    // including those computed by a different dot product in the other triangle.
    for (i, column) in cross.column_iter().enumerate() {
        if column.iter().all(|&v| v == 0.) {
            result.row_mut(i).fill(0.);
        }
    }
    result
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

    fn restrict(&self, present: &[(usize, f64)]) -> Self {
        let indices: Vec<_> = present.iter().map(|&(i, _)| i).collect();
        Self {
            loading: self.loading.select_rows(&indices),
            offset: self.offset.select_rows(&indices),
            noise: self.noise.select_rows(&indices).select_columns(&indices),
        }
    }

    fn project(&self, state: &Moments) -> Result<Moments> {
        Moments::checked(
            &self.loading * &state.mean + &self.offset,
            project_covariance(&self.loading, &state.covariance) + &self.noise,
        )
    }

    // Joseph form for both steps. In the reverse recursion the extra term
    // J P[t+1|T] J' accounts for uncertainty about the next smoothed state.
    fn condition(
        &self,
        state: &Moments,
        gain: &DMatrix<f64>,
        innovation: &DVector<f64>,
        noise: &DMatrix<f64>,
    ) -> Result<Moments> {
        let k = state.mean.len();
        // An exact measurement may cancel an identity row to roundoff.
        // Leaving it in the Joseph form squares the error and creates a
        // spurious positive variance even for a scalar constant state.
        let mut retained = DMatrix::identity(k, k) - gain * &self.loading;
        let magnitude = gain.abs() * self.loading.abs();
        let tolerance = 4. * gain.ncols() as f64 * f64::EPSILON;
        for (value, bound) in retained.iter_mut().zip(magnitude.iter()) {
            if bound.is_finite() && value.abs() <= tolerance * bound {
                *value = 0.;
            }
        }
        Moments::checked(
            &state.mean + gain * innovation,
            project_covariance(&retained, &state.covariance) + project_covariance(gain, noise),
        )
    }

    // A measurement requires a nonsingular Gaussian density. The smoother
    // conditions only on independent coordinates of the next state, since
    // deterministic coordinates add no information. Scale each axis first
    // so rank decisions are independent of the measurement units.
    fn gain(
        &self,
        state: &Moments,
        covariance: &DMatrix<f64>,
        innovation: Option<&DVector<f64>>,
    ) -> Result<(DMatrix<f64>, f64)> {
        let n = covariance.nrows();
        let k = state.mean.len();
        let scale = covariance
            .diagonal()
            .map(|v| if v > 0.0 { v.sqrt() } else { 1.0 });
        let mut normalized = DMatrix::from_fn(n, n, |i, j| {
            if i == j && covariance[(i, i)] > 0.0 {
                1.0
            } else {
                covariance[(i, j)] / scale[i] / scale[j]
            }
        });
        normalized.fill_upper_triangle_with_lower_triangle();
        let pivot = cholesky_pivoted(normalized.as_slice(), n)
            .map_err(|err| Error::Internal(format!("Kalman factorization failed: {err}")))?;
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
        let mut cross = cross_covariance(&self.loading.select_rows(order), &state.covariance);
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
        let scaled: Vec<_> = order.iter().map(|&i| residual[i] / scale[i]).collect();
        let mut whitened = vec![0.0; n];
        solve_lower_triangular(&factor, &scaled, &mut whitened)?;
        let mut term = NeumaierAccumulator::new();
        for (i, &value) in whitened.iter().enumerate() {
            term.add(
                -0.5 * (std::f64::consts::TAU.ln() + value * value)
                    - scale[order[i]].ln()
                    - factor[i * n + i].ln(),
            )?;
        }
        Ok((gain, term.get_total()?))
    }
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
        let (gain, _) = dynamics.gain(&filtered, &predicted, None)?;
        let innovation = DVector::from_column_slice(&fit.smoothed_mean[next.clone()])
            - DVector::from_column_slice(&fit.predicted_mean[next]);
        let noise =
            &dynamics.noise + DMatrix::from_row_slice(k, k, &fit.smoothed_covariance[next_block]);
        let smoothed = dynamics.condition(&filtered, &gain, &innovation, &noise)?;
        fit.smoothed_mean[here].copy_from_slice(smoothed.mean.as_slice());
        fit.smoothed_covariance[block].copy_from_slice(smoothed.covariance.as_slice());
    }
    Ok(())
}
