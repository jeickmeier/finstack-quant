//! Continuous-time generator (intensity) matrix for a CTMC.
//!
//! Provides the [`GeneratorMatrix`] type and extraction via matrix logarithm
//! of an annual transition matrix.
//!
//! # Matrix Logarithm Algorithm
//!
//! Generator extraction uses the real Schur decomposition: P = Q T Q^T where
//! T is upper-triangular (all eigenvalues real). The logarithm is then:
//! log(P) = Q · log(T) · Q^T, where log(T) is computed by inverse scaling and
//! squaring with a convergent full matrix series. This also handles repeated
//! and clustered eigenvalues. Optional diagonal adjustment clamps
//! any negative off-diagonal entries to zero and re-normalizes the diagonal.
//!
//! # References
//!
//! - Israel, R., Rosenthal, J., & Wei, J. (2001). "Finding Generators for Markov
//!   Chains via Empirical Transition Matrices." *Mathematical Finance*, 11(2), 245-265. `docs/REFERENCES.md#israel-rosenthal-wei-2001`
//! - Kreinin, A., & Sidenius, J. (2001). "Regularization Algorithms for Transition
//!   Matrices." *Algo Research Quarterly*, 4(1/2), 23-40.
//! - Higham, N. J. (2008). *Functions of Matrices: Theory and Computation*. SIAM.
//!   Chapter 11 (Matrix Logarithm). `docs/REFERENCES.md#higham-accuracy-and-stability`

use finstack_quant_core::{Error, Result, math::summation::neumaier_sum};
use nalgebra::{DMatrix, linalg::Schur};
use serde::{Deserialize, Serialize};

use super::{matrix::TransitionMatrix, projection::project, scale::RatingScale};

/// Continuous-time generator (intensity) matrix for a CTMC.
///
/// Off-diagonal entry `q_ij` (i ≠ j) is the instantaneous rate of transitioning
/// from state i to state j. Diagonal entry `q_ii = -Σ_{j≠i} q_ij` so rows sum
/// to zero.
///
/// # Validation
///
/// - Off-diagonal entries ≥ 0
/// - Diagonal entries ≤ 0
/// - Each diagonal equals the negative compensated off-diagonal sum
/// - If a default state is set, its row must be zero (absorbing)
///
/// # References
///
/// - Lando, D., & Skodeberg, T. M. (2002). "Analyzing Rating Transitions and
///   Rating Drift with Continuous Observations." *Journal of Banking & Finance*,
///   26(2-3), 423-444. `docs/REFERENCES.md#lando-skodeberg-2002`
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(try_from = "GeneratorMatrixWire", into = "GeneratorMatrixWire")]
pub struct GeneratorMatrix {
    pub(crate) data: DMatrix<f64>,
    pub(crate) scale: RatingScale,
    fit: Option<GeneratorFit>,
}

/// Policy for handling off-diagonal defects of the principal logarithm.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FitMode {
    /// Refuse negative intensities and designated default exits.
    StrictPrincipal,
    /// Remove negative intensities and force the designated default row to zero.
    DiagonalAdjustment,
}

impl FitMode {
    /// Canonical policy label used in fit reports.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::StrictPrincipal => "strict_principal",
            Self::DiagonalAdjustment => "diagonal_adjustment",
        }
    }
}

/// In-sample diagnostics for the fit operation. A bare generator has no fit claims.
#[derive(Debug, Clone)]
pub struct GeneratorFit {
    /// Selected policy on off-diagonal defects.
    pub mode: FitMode,
    /// Source horizon in elapsed years.
    pub source_horizon: f64,
    /// Permitted dimensionless infinity norm of the logarithm correction.
    pub max_correction: f64,
    /// Permitted infinity norm of the source-horizon probability residual.
    pub max_residual: f64,
    /// Maximum absolute row sum of the full change from the logarithm to TQ.
    pub correction: f64,
    /// Maximum absolute row sum of the checked projection discrepancy.
    pub residual: f64,
    /// Sum of magnitudes of negative off-diagonals removed from the logarithm.
    pub removed_mass: f64,
    /// Largest row L1 adjustment in the delivered projection.
    pub projection_correction: f64,
}

#[derive(Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
struct GeneratorMatrixWire {
    rows: Vec<Vec<f64>>,
    scale: RatingScale,
}

impl From<GeneratorMatrix> for GeneratorMatrixWire {
    fn from(value: GeneratorMatrix) -> Self {
        Self {
            rows: value.to_rows(),
            scale: value.scale,
        }
    }
}

impl TryFrom<GeneratorMatrixWire> for GeneratorMatrix {
    type Error = Error;
    fn try_from(wire: GeneratorMatrixWire) -> Result<Self> {
        let data = super::matrix::checked_rows(&wire.scale, wire.rows)?;
        GeneratorMatrix::new(wire.scale, &data)
    }
}

impl GeneratorMatrix {
    /// Construct a generator matrix directly from row-major data.
    ///
    /// # Arguments
    ///
    /// * `scale` — Rating scale defining states.
    /// * `data` — Row-major entries; must have length `n²`.
    ///
    /// # Errors
    ///
    /// Returns a validation error if `data.len() != n²`, any off-diagonal entry
    /// is negative, any row does not sum to 0, or the default state is not
    /// absorbing.
    pub fn new(scale: RatingScale, data: &[f64]) -> Result<Self> {
        let n = scale.n_states();
        let size = n
            .checked_mul(n)
            .ok_or_else(|| Error::Validation("migration dimension overflow".into()))?;
        if data.len() != size {
            return Err(Error::Validation(format!(
                "matrix dimension {} does not match rating scale size {}",
                data.len(),
                size
            )));
        }
        let mut matrix = DMatrix::from_row_slice(n, n, data);
        validate_generator(&matrix, &scale)?;
        for value in matrix.iter_mut() {
            if *value == 0.0 {
                *value = 0.0;
            }
        }
        Ok(Self {
            data: matrix,
            scale,
            fit: None,
        })
    }

    /// Fit a continuous-time generator to a positive-duration transition matrix.
    ///
    /// # Arguments
    ///
    /// * `p` - Admitted source probabilities over a positive horizon in years.
    /// * `mode` - Reject defects in the principal logarithm or explicitly permit diagonal adjustment.
    /// * `max_correction` - Inclusive finite nonnegative limit for the full dimensionless change from log(P) to TQ in infinity norm.
    /// * `max_residual` - Inclusive limit in `[0, 2]` for the infinity norm of the source-horizon probability discrepancy.
    ///
    /// # Errors
    ///
    /// Fails for unsupported spectra, out-of-range inputs, lost intensities or either budget exceeded.
    pub fn from_transition_matrix(
        p: &TransitionMatrix,
        mode: FitMode,
        max_correction: f64,
        max_residual: f64,
    ) -> Result<Self> {
        if !max_correction.is_finite()
            || max_correction < 0.0
            || !(0.0..=2.0).contains(&max_residual)
        {
            return Err(Error::Validation(
                "fit tolerance requires a finite nonnegative correction and a residual in [0,2]"
                    .into(),
            ));
        }
        let source_horizon = p.horizon();
        if source_horizon == 0.0 {
            return Err(Error::Validation(
                "generator recovery requires a positive horizon".into(),
            ));
        }
        let log = matrix_log(&p.data)?;
        let mut data = DMatrix::zeros(p.n_states(), p.n_states());
        let mut removed = Vec::new();
        for i in 0..p.n_states() {
            for j in 0..p.n_states() {
                if i == j {
                    continue;
                }
                let value = log[(i, j)];
                if value < 0.0 || (p.scale.default_state() == Some(i) && value != 0.0) {
                    if mode == FitMode::StrictPrincipal {
                        return Err(Error::Computation(format!(
                            "strict principal logarithm rejects entry ({i},{j}) = {value}"
                        )));
                    }
                    if value < 0.0 {
                        removed.push(-value);
                    }
                } else if value > 0.0 {
                    let annual = value / source_horizon;
                    if !annual.is_finite() || annual == 0.0 {
                        return Err(Error::Computation(
                            "unrepresentable annual migration intensity".into(),
                        ));
                    }
                    data[(i, j)] = annual;
                }
            }
            let exit = exit_sum(&data, i)?;
            if exit > 0.0 {
                data[(i, i)] = -exit;
            }
        }
        let removed_mass = neumaier_sum(removed)?;
        validate_generator(&data, &p.scale)?;
        let correction = inf_norm_diff(&data.scale(source_horizon), &log)?;
        if correction > max_correction {
            return Err(Error::Computation(format!(
                "generator correction {correction} exceeds tolerance {max_correction}"
            )));
        }
        let mut generator = Self {
            data,
            scale: p.scale.clone(),
            fit: None,
        };
        let projected = project(&generator, source_horizon)?;
        let residual = inf_norm_diff(&projected.data, &p.data)?;
        if residual > max_residual {
            return Err(Error::Computation(format!(
                "projection residual {residual} exceeds tolerance {max_residual}"
            )));
        }
        generator.fit = Some(GeneratorFit {
            mode,
            source_horizon,
            max_correction,
            max_residual,
            correction,
            residual,
            removed_mass,
            projection_correction: projected.row_correction().ok_or_else(|| {
                Error::Computation("projection omitted its measured correction".into())
            })?,
        });
        Ok(generator)
    }

    /// Transition intensity q_ij looked up by state labels.
    ///
    /// # Arguments
    ///
    /// * `from` - Exact origin label on this scale.
    /// * `to` - Exact destination label. Equal labels return the negative annual exit rate.
    ///
    /// # Errors
    ///
    /// Returns a not-found error if either label is not in the scale.
    pub fn intensity(&self, from: &str, to: &str) -> Result<f64> {
        let i = self.scale.index_of_required(from)?;
        let j = self.scale.index_of_required(to)?;
        Ok(self.data[(i, j)])
    }

    /// Total exit rate from a state: `-q_ii`.
    ///
    /// # Arguments
    ///
    /// * `state` - Exact state label for the requested annual rate.
    ///
    /// # Errors
    ///
    /// Returns a not-found error if `state` is not in the scale.
    pub fn exit_rate(&self, state: &str) -> Result<f64> {
        let i = self.scale.index_of_required(state)?;
        Ok(-self.data[(i, i)])
    }

    /// Transition intensities as one row per starting state, in scale order.
    #[must_use]
    pub fn to_rows(&self) -> Vec<Vec<f64>> {
        finstack_quant_core::math::linalg::rows_of(self.as_matrix())
    }

    /// The underlying `nalgebra` matrix.
    #[must_use]
    pub fn as_matrix(&self) -> &DMatrix<f64> {
        &self.data
    }

    /// The rating scale.
    #[must_use]
    pub fn scale(&self) -> &RatingScale {
        &self.scale
    }

    /// Number of states.
    #[must_use]
    pub fn n_states(&self) -> usize {
        self.scale.n_states()
    }

    /// In-sample diagnostics for this fit, absent on direct construction and bare wire restore.
    #[must_use]
    pub fn fit(&self) -> Option<&GeneratorFit> {
        self.fit.as_ref()
    }

    /// Policy applied to off-diagonal defects during fitting.
    /// Returns `None` without a fit report.
    #[must_use]
    pub fn get_mode(&self) -> Option<FitMode> {
        self.fit().map(|fit| fit.mode)
    }

    /// Elapsed years of the transition matrix used to fit the generator.
    /// Returns `None` without a fit report.
    #[must_use]
    pub fn get_source_horizon(&self) -> Option<f64> {
        self.fit().map(|fit| fit.source_horizon)
    }

    /// Allowed infinity norm of the dimensionless logarithm correction.
    /// Returns `None` without a fit report.
    #[must_use]
    pub fn get_max_correction(&self) -> Option<f64> {
        self.fit().map(|fit| fit.max_correction)
    }

    /// Allowed infinity norm of the source-horizon probability residual.
    /// Returns `None` without a fit report.
    #[must_use]
    pub fn get_max_residual(&self) -> Option<f64> {
        self.fit().map(|fit| fit.max_residual)
    }

    /// Measured maximum absolute row sum of the logarithm correction.
    /// Returns `None` without a fit report.
    #[must_use]
    pub fn get_correction(&self) -> Option<f64> {
        self.fit().map(|fit| fit.correction)
    }

    /// Measured maximum absolute row sum of the projection discrepancy.
    /// Returns `None` without a fit report.
    #[must_use]
    pub fn get_residual(&self) -> Option<f64> {
        self.fit().map(|fit| fit.residual)
    }

    /// Magnitude of the negative off-diagonal mass removed from the logarithm.
    /// Returns `None` without a fit report.
    #[must_use]
    pub fn get_removed_mass(&self) -> Option<f64> {
        self.fit().map(|fit| fit.removed_mass)
    }

    /// Largest row L1 adjustment in the delivered projection.
    /// Returns `None` without a fit report.
    #[must_use]
    pub fn get_projection_correction(&self) -> Option<f64> {
        self.fit().map(|fit| fit.projection_correction)
    }
}

// Matrix logarithm via real Schur decomposition and inverse scaling and squaring.

/// Compute log(M) for a matrix with all real positive eigenvalues.
///
/// Uses the real Schur decomposition M = Q T Q^T, then computes log(T) with
/// triangular square roots and a full matrix series near the identity.
///
/// Returns `Err` if:
/// - The Schur form has complex eigenvalues (2×2 blocks remain after decomposition).
/// - Any eigenvalue is ≤ 0 (logarithm undefined).
pub(crate) fn matrix_log(m: &DMatrix<f64>) -> Result<DMatrix<f64>> {
    if m.is_identity(0.0) {
        return Ok(DMatrix::zeros(m.nrows(), m.ncols()));
    }
    let limit = m
        .len()
        .checked_mul(64)
        .ok_or_else(|| Error::Computation("Schur work bound overflow".into()))?;
    let schur = Schur::try_new(m.clone(), f64::EPSILON, limit)
        .ok_or_else(|| Error::Computation("Schur iteration limit exhausted".into()))?;

    // `eigenvalues()` returns Some only when all eigenvalues are real.
    let eigenvalues = schur.eigenvalues().ok_or_else(|| {
        Error::Internal(
            "generator extraction failed: matrix has complex eigenvalues (no real Schur form)"
                .to_string(),
        )
    })?;

    for (idx, &ev) in eigenvalues.iter().enumerate() {
        if !ev.is_finite() || ev <= 0.0 {
            return Err(Error::Internal(format!(
                "generator extraction failed: eigenvalue {idx} = {ev} is non-positive"
            )));
        }
    }

    let (q, t) = schur.unpack();

    let log_t = upper_triangular_log(&t)?;

    // log(M) = Q * log(T) * Q^T
    let result = q.clone() * log_t * q.transpose();
    if !result.iter().all(|v| v.is_finite()) {
        return Err(Error::Computation("nonfinite matrix logarithm".into()));
    }
    Ok(result)
}

/// Inverse scaling and squaring for an upper-triangular matrix with a positive diagonal.
///
/// Repeated square roots bring `T` close to the identity, where
/// `log(I + X) = X - X²/2 + X³/3 - ...` converges in matrix norm. Keeping
/// whole matrix powers retains the nilpotent terms of repeated eigenvalues;
/// no divided difference of nearly equal eigenvalues is needed.
///
/// Reference: Higham (2008), Chapter 11, inverse scaling and squaring.
fn upper_triangular_log(t: &DMatrix<f64>) -> Result<DMatrix<f64>> {
    let n = t.nrows();
    let identity = DMatrix::identity(n, n);
    let mut reduced = t.clone();
    let mut multiplier = 1.0;
    let mut delta = &reduced - &identity;
    let mut delta_norm = infinity_norm(&delta);
    for _ in 0..64 {
        if delta_norm <= 0.25 {
            break;
        }
        reduced = upper_triangular_sqrt(&reduced);
        multiplier *= 2.0;
        delta = &reduced - &identity;
        delta_norm = infinity_norm(&delta);
    }
    if !delta_norm.is_finite() || delta_norm > 0.25 {
        return Err(Error::Internal(
            "matrix logarithm failed to converge within numerical limits".to_string(),
        ));
    }

    let mut logarithm = DMatrix::zeros(n, n);
    let mut power = delta.clone();
    for order in 1..=64 {
        let coefficient = if order % 2 == 1 { 1.0 } else { -1.0 } / f64::from(order);
        logarithm += power.scale(coefficient);
        power = &power * &delta;
        // Bound the entire uncomputed tail using submultiplicativity:
        // sum_{j=k+1}∞ ||X^j||/j <= ||X^(k+1)|| / ((k+1)(1-||X||)).
        let tail_bound = infinity_norm(&power) / (f64::from(order + 1) * (1.0 - delta_norm));
        let norm = infinity_norm(&logarithm);
        if !norm.is_finite() || !tail_bound.is_finite() {
            return Err(Error::Computation(
                "nonfinite matrix logarithm series".into(),
            ));
        }
        if tail_bound <= f64::EPSILON * norm {
            logarithm *= multiplier;
            // Avoid accumulated diagonal rounding from repeated square roots.
            for i in 0..n {
                logarithm[(i, i)] = t[(i, i)].ln();
            }
            return Ok(logarithm);
        }
    }
    Err(Error::Internal(
        "matrix logarithm failed to converge within numerical limits".to_string(),
    ))
}

/// Principal triangular square root, solving `R² = T` by superdiagonals.
fn upper_triangular_sqrt(t: &DMatrix<f64>) -> DMatrix<f64> {
    let n = t.nrows();
    let mut root = DMatrix::zeros(n, n);
    for i in 0..n {
        root[(i, i)] = t[(i, i)].sqrt();
    }
    for offset in 1..n {
        for i in 0..n - offset {
            let j = i + offset;
            let mut cross = 0.0;
            for k in i + 1..j {
                cross += root[(i, k)] * root[(k, j)];
            }
            root[(i, j)] = (t[(i, j)] - cross) / (root[(i, i)] + root[(j, j)]);
        }
    }
    root
}

fn infinity_norm(m: &DMatrix<f64>) -> f64 {
    m.row_iter()
        .map(|row| row.iter().map(|value| value.abs()).sum::<f64>())
        .fold(0.0, |norm, row_sum| {
            if row_sum.is_finite() {
                norm.max(row_sum)
            } else {
                f64::INFINITY
            }
        })
}

fn exit_sum(q: &DMatrix<f64>, i: usize) -> Result<f64> {
    neumaier_sum((0..q.ncols()).filter(|&j| j != i).map(|j| q[(i, j)]))
}

pub(crate) fn validate_generator(m: &DMatrix<f64>, scale: &RatingScale) -> Result<()> {
    let n = scale.n_states();
    if m.nrows() != n || m.ncols() != n {
        return Err(Error::Validation(format!(
            "matrix dimension {} does not match rating scale size {n}",
            m.nrows()
        )));
    }

    for i in 0..n {
        for j in 0..n {
            let v = m[(i, j)];
            if !v.is_finite() {
                let (min, max) = if i == j {
                    (f64::NEG_INFINITY, 0.0)
                } else {
                    (0.0, f64::INFINITY)
                };
                return Err(Error::Validation(format!(
                    "entry ({i},{j}) = {v} is outside [{min},{max}]"
                )));
            }
            if j != i && v < 0.0 {
                return Err(Error::Validation(format!(
                    "entry ({i},{j}) = {v} is outside [0,inf]"
                )));
            }
            if j == i && v > 0.0 {
                return Err(Error::Validation(format!(
                    "entry ({i},{j}) = {v} is outside [-inf,0]"
                )));
            }
        }
        let exit = exit_sum(m, i)?;
        if m[(i, i)].partial_cmp(&-exit) != Some(std::cmp::Ordering::Equal) {
            return Err(Error::Validation(format!(
                "row {i} off-diagonal intensity sums to {exit}, expected negative diagonal"
            )));
        }
    }

    // Default state row must be all zero.
    if let Some(d) = scale.default_state() {
        for j in 0..n {
            if m[(d, j)] != 0.0 {
                return Err(Error::Validation(format!(
                    "absorbing state {d} has non-zero off-diagonal entries"
                )));
            }
        }
    }

    Ok(())
}

/// Infinity norm of (A - B), i.e., max row-sum of absolute differences.
fn inf_norm_diff(a: &DMatrix<f64>, b: &DMatrix<f64>) -> Result<f64> {
    let mut norm = 0.0_f64;
    for i in 0..a.nrows() {
        let row = neumaier_sum((0..a.ncols()).map(|j| (a[(i, j)] - b[(i, j)]).abs()))?;
        norm = norm.max(row);
    }
    Ok(norm)
}
