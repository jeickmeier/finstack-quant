//! Row-stochastic transition matrix for discrete-state Markov chains.

use finstack_quant_core::{Error, Result, math::summation::neumaier_sum};
use nalgebra::DMatrix;
use serde::{Deserialize, Serialize};

use super::scale::RatingScale;

/// Row-stochastic N×N transition matrix representing migration probabilities
/// over a fixed time horizon.
///
/// Entry (i, j) is the probability of transitioning from state i to state j
/// over the matrix's time horizon. All entries are in \[0, 1\] and each row
/// sums to 1.
///
/// # Construction
///
/// ```
/// use finstack_quant_models::credit::migration::{RatingScale, TransitionMatrix};
///
/// // 2×2 identity (AAA stays AAA, D stays D)
/// let scale = RatingScale::custom(vec!["AAA".to_string(), "D".to_string()], Some("D"))
///     .expect("valid scale");
/// let matrix = TransitionMatrix::new(scale, &[1.0, 0.0, 0.0, 1.0], 1.0)
///     .expect("valid matrix");
/// assert_eq!(matrix.probability("AAA", "D").unwrap(), 0.0);
/// ```
///
/// # References
///
/// - Jarrow, R. A., Lando, D., & Turnbull, S. M. (1997). "A Markov Model for
///   the Term Structure of Credit Risk Spreads." *Review of Financial Studies*,
///   10(2), 481-523. `docs/REFERENCES.md#jarrow-lando-turnbull-1997`
/// - Gupton, G. M., Finger, C. C., & Bhatia, M. (1997). *CreditMetrics —
///   Technical Document*. J.P. Morgan. `docs/REFERENCES.md#creditmetrics-1997`
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(try_from = "TransitionMatrixWire", into = "TransitionMatrixWire")]
pub struct TransitionMatrix {
    pub(crate) data: DMatrix<f64>,
    row_correction: Option<f64>,
    pub(super) sample: Option<MigrationSample>,
    pub(crate) horizon: f64,
    pub(crate) scale: RatingScale,
}

#[derive(Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
struct TransitionMatrixWire {
    rows: Vec<Vec<f64>>,
    horizon: f64,
    scale: RatingScale,
}

impl From<TransitionMatrix> for TransitionMatrixWire {
    fn from(value: TransitionMatrix) -> Self {
        Self {
            rows: value.to_rows(),
            horizon: value.horizon,
            scale: value.scale,
        }
    }
}

pub(super) fn checked_rows(scale: &RatingScale, rows: Vec<Vec<f64>>) -> Result<Vec<f64>> {
    let n = scale.n_states();
    if rows.len() != n || rows.iter().any(|row| row.len() != n) {
        return Err(Error::Validation(
            "migration matrix must be square on its scale".into(),
        ));
    }
    Ok(rows.into_iter().flatten().collect())
}

impl TryFrom<TransitionMatrixWire> for TransitionMatrix {
    type Error = Error;
    fn try_from(wire: TransitionMatrixWire) -> Result<Self> {
        let data = checked_rows(&wire.scale, wire.rows)?;
        TransitionMatrix::new(wire.scale, &data, wire.horizon)
    }
}

/// Counts and replay controls for a simulated conditional transition matrix.
#[derive(Debug, Clone)]
pub struct MigrationSample {
    /// Terminal counts in row-major scale order.
    pub terminal_counts: Vec<Vec<usize>>,
    /// Positive common sample size for each row.
    pub paths_per_state: usize,
    /// PCG64 seed.
    pub seed: u64,
    /// PCG64 stream selector.
    pub stream: u64,
    /// Permitted number of path starts plus attempted holding draws.
    pub work_budget: u64,
}

impl TransitionMatrix {
    /// Sampling evidence, available only on a freshly simulated matrix.
    #[must_use]
    pub fn sample(&self) -> Option<&MigrationSample> {
        self.sample.as_ref()
    }

    /// Terminal counts by origin row and destination column in rating scale order.
    /// Returns `None` for a matrix without sampling evidence.
    #[must_use]
    pub fn get_terminal_counts(&self) -> Option<&[Vec<usize>]> {
        self.sample()
            .map(|sample| sample.terminal_counts.as_slice())
    }

    /// Number of simulated paths for each origin rating.
    /// Returns `None` for a matrix without sampling evidence.
    #[must_use]
    pub fn get_paths_per_state(&self) -> Option<usize> {
        self.sample().map(|sample| sample.paths_per_state)
    }

    /// PCG64 seed used for the terminal sample.
    /// Returns `None` for a matrix without sampling evidence.
    #[must_use]
    pub fn get_seed(&self) -> Option<u64> {
        self.sample().map(|sample| sample.seed)
    }

    /// PCG64 stream selected for the terminal sample.
    /// Returns `None` for a matrix without sampling evidence.
    #[must_use]
    pub fn get_stream(&self) -> Option<u64> {
        self.sample().map(|sample| sample.stream)
    }

    /// Allowed total path starts and attempted holding draws.
    /// Returns `None` for a matrix without sampling evidence.
    #[must_use]
    pub fn get_work_budget(&self) -> Option<u64> {
        self.sample().map(|sample| sample.work_budget)
    }

    /// Construct a transition matrix from row-major data.
    ///
    /// # Arguments
    ///
    /// * `scale` — Rating scale defining states.
    /// * `data` — Row-major probabilities; must have length `n²` where `n = scale.n_states()`.
    /// * `horizon` — Time horizon in years (must be nonnegative).
    ///
    /// # Errors
    ///
    /// Returns a validation error if `data.len() != n²`, any entry is outside
    /// `[0, 1]`, any row does not sum to 1, the default state is not absorbing,
    /// or `horizon < 0`.
    pub fn new(scale: RatingScale, data: &[f64], horizon: f64) -> Result<Self> {
        if !horizon.is_finite() || horizon < 0.0 {
            return Err(Error::Validation(format!(
                "horizon must be nonnegative, got {horizon}"
            )));
        }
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
        validate_transition_matrix(&matrix, &scale)?;
        for v in matrix.iter_mut() {
            if *v == 0.0 {
                *v = 0.0;
            }
        }
        if horizon == 0.0 && !matrix.is_identity(0.0) {
            return Err(Error::Validation("zero horizon requires identity".into()));
        }
        Ok(Self {
            data: matrix,
            horizon: horizon.abs(),
            row_correction: None,
            sample: None,
            scale,
        })
    }

    /// Construct a transition matrix with explicit ordered row and column labels.
    ///
    /// Labels are compared exactly; this method never reorders probabilities.
    ///
    /// # Arguments
    ///
    /// * `row_labels` - Ordered origin-state labels, one per matrix row.
    /// * `column_labels` - Ordered destination-state labels; must equal `row_labels`.
    /// * `data` - Flat row-major transition probabilities, one square entry per
    ///   label pair; entries are decimal probabilities and each row sums to one.
    /// * `horizon` - Finite nonnegative time horizon in years covered by `data`.
    /// * `scale` - Explicit state order and default designation matching both labelled axes.
    ///
    /// # Errors
    ///
    /// Returns a validation error if the label orders differ from the scale
    /// or [`Self::new`] rejects the matrix.
    pub fn from_labeled(
        row_labels: &[String],
        column_labels: &[String],
        data: &[f64],
        horizon: f64,
        scale: RatingScale,
    ) -> Result<Self> {
        if row_labels != column_labels || row_labels != scale.labels() {
            return Err(Error::Validation(
                "scale mismatch: rating scales or ordered labels differ".to_string(),
            ));
        }
        Self::new(scale, data, horizon)
    }

    /// Transition probability P(from → to) looked up by label.
    ///
    /// # Arguments
    ///
    /// * `from` - Exact origin label on this scale.
    /// * `to` - Exact destination label on this scale.
    ///
    /// # Errors
    ///
    /// Returns a not-found error if either label is not in the scale.
    pub fn probability(&self, from: &str, to: &str) -> Result<f64> {
        let i = self.scale.index_of_required(from)?;
        let j = self.scale.index_of_required(to)?;
        Ok(self.data[(i, j)])
    }

    /// Transition probability by row/column index, with bounds checking.
    ///
    /// # Arguments
    ///
    /// * `from` - Zero-based index of the starting state in scale order.
    /// * `to` - Zero-based index of the ending state in scale order.
    ///
    /// # Errors
    ///
    /// Returns a validation error if either index is outside the scale.
    pub fn probability_by_index(&self, from: usize, to: usize) -> Result<f64> {
        let n_states = self.n_states();
        for state in [from, to] {
            if state >= n_states {
                return Err(Error::Validation(format!(
                    "state index {state} is out of range for {n_states} states"
                )));
            }
        }
        Ok(self.data[(from, to)])
    }

    /// Transition probabilities as one row per starting state, in scale order.
    #[must_use]
    pub fn to_rows(&self) -> Vec<Vec<f64>> {
        finstack_quant_core::math::linalg::rows_of(&self.data)
    }

    /// Row of transition probabilities from a given state.
    ///
    /// # Arguments
    ///
    /// * `from` - Exact origin label. Columns follow the order of this scale.
    ///
    /// # Errors
    ///
    /// Returns a not-found error if `from` is not in the scale.
    pub fn row(&self, from: &str) -> Result<Vec<f64>> {
        let i = self.scale.index_of_required(from)?;
        Ok(self.data.row(i).iter().copied().collect())
    }

    /// The underlying `nalgebra` matrix.
    #[must_use]
    pub fn as_matrix(&self) -> &DMatrix<f64> {
        &self.data
    }

    /// Time horizon in years.
    #[must_use]
    pub fn horizon(&self) -> f64 {
        self.horizon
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

    /// Compose two transition matrices: P(s+t) = P(s) × P(t).
    ///
    /// Both matrices must share the same rating scale.
    ///
    /// # Arguments
    ///
    /// * `other` - Subsequent transition on the same ordered scale, including default designation. The elapsed years of both kernels are added.
    ///
    /// # Errors
    ///
    /// Returns a validation error if the scales differ.
    pub fn compose(&self, other: &TransitionMatrix) -> Result<TransitionMatrix> {
        if self.scale != other.scale {
            return Err(Error::Validation(
                "scale mismatch: rating scales or ordered labels differ".to_string(),
            ));
        }
        let horizon = self.horizon + other.horizon;
        if !horizon.is_finite()
            || (self.horizon > 0.0
                && other.horizon > 0.0
                && horizon <= self.horizon.max(other.horizon))
        {
            return Err(Error::Computation(
                "cannot represent composed migration horizon".into(),
            ));
        }
        Self::computed(
            self.scale.clone(),
            &self.data * &other.data,
            horizon,
            |_| false,
        )
    }

    pub(super) fn computed(
        scale: RatingScale,
        mut data: DMatrix<f64>,
        horizon: f64,
        absorbing: impl Fn(usize) -> bool,
    ) -> Result<Self> {
        let n = scale.n_states();
        let mut correction = 0.0_f64;
        for i in 0..n {
            let raw = data.row(i).iter().copied().collect::<Vec<_>>();
            if !raw.iter().all(|v| v.is_finite()) {
                return Err(Error::Computation(
                    "nonfinite computed migration row".into(),
                ));
            }
            if absorbing(i) || scale.default_state() == Some(i) {
                for j in 0..n {
                    data[(i, j)] = if i == j { 1.0 } else { 0.0 };
                }
            } else if raw.iter().any(|v| !(0.0..=1.0).contains(v))
                || neumaier_sum(raw.iter().copied())?.to_bits() != 1.0f64.to_bits()
            {
                // Round the normalized row as a unit. Keep the largest quotient
                // for last so rounding smaller cells cannot erase a rare event.
                // Its numerator is the remaining exact mass after accounting for
                // the delivered smaller probabilities. No admitted row is changed.
                use finstack_quant_core::math::stats::exact::{rational, rational_to_f64, sum};
                let clipped = raw.iter().map(|v| v.max(0.0)).collect::<Vec<_>>();
                let pivot = (0..n)
                    .max_by(|&a, &b| clipped[a].total_cmp(&clipped[b]))
                    .filter(|&j| clipped[j] > 0.0)
                    .ok_or_else(|| {
                        Error::Computation("computed migration row has no positive mass".into())
                    })?;
                let mass = sum(&clipped)?;
                let mut remainder = rational(1.0)?;
                for j in 0..n {
                    if j != pivot {
                        let value = rational_to_f64(&(rational(clipped[j])? / &mass))?;
                        data[(i, j)] = value;
                        remainder -= rational(value)?;
                    }
                }
                data[(i, pivot)] = rational_to_f64(&remainder)?;
            }
            let change = neumaier_sum((0..n).map(|j| (raw[j] - data[(i, j)]).abs()))?;
            correction = correction.max(change);
            if change > 1e-12 {
                return Err(Error::Computation(format!(
                    "migration row {i} correction {change} exceeds 1e-12"
                )));
            }
        }
        validate_transition_matrix(&data, &scale).map_err(|e| Error::Computation(e.to_string()))?;
        Ok(Self {
            data,
            horizon,
            scale,
            row_correction: Some(correction),
            sample: None,
        })
    }

    /// Largest row L1 change made by the producing operation, absent for supplied rows.
    #[must_use]
    pub fn row_correction(&self) -> Option<f64> {
        self.row_correction
    }

    /// Default probability vector: probability of reaching the default state from each row.
    ///
    /// Returns `None` if no default state is defined on the scale.
    #[must_use]
    pub fn default_probabilities(&self) -> Option<Vec<f64>> {
        let d = self.scale.default_state()?;
        Some(self.data.column(d).iter().copied().collect())
    }
}

pub(crate) fn validate_transition_matrix(m: &DMatrix<f64>, scale: &RatingScale) -> Result<()> {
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
            if !v.is_finite() || !(0.0..=1.0).contains(&v) {
                return Err(Error::Validation(format!(
                    "entry ({i},{j}) = {v} is outside [0,1]"
                )));
            }
        }
        let row_sum = neumaier_sum(m.row(i).iter().copied())?;
        if row_sum.to_bits() != 1.0f64.to_bits() {
            return Err(Error::Validation(format!(
                "row {i} sums to {row_sum}, expected 1"
            )));
        }
    }

    // If a default (absorbing) state is defined, its row must be exactly absorbing.
    if let Some(d) = scale.default_state() {
        for j in 0..n {
            if j != d && m[(d, j)] != 0.0 {
                return Err(Error::Validation(format!(
                    "absorbing state {d} has non-zero off-diagonal entries"
                )));
            }
        }
    }

    Ok(())
}
