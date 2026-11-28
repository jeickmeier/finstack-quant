//! Row-stochastic transition matrix for discrete-state Markov chains.

use nalgebra::DMatrix;
use serde::{Deserialize, Serialize};

use super::{error::MigrationError, scale::RatingScale};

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
/// let scale = RatingScale::custom(vec!["AAA".to_string(), "D".to_string()], None)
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
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(try_from = "TransitionMatrixWire")]
pub struct TransitionMatrix {
    #[cfg_attr(feature = "json-schema", schemars(with = "(Vec<f64>, usize, usize)"))]
    pub(crate) data: DMatrix<f64>,
    pub(crate) horizon: f64,
    pub(crate) scale: RatingScale,
}

#[derive(Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
struct TransitionMatrixWire {
    #[cfg_attr(feature = "json-schema", schemars(with = "(Vec<f64>, usize, usize)"))]
    data: DMatrix<f64>,
    horizon: f64,
    scale: RatingScale,
}

impl TryFrom<TransitionMatrixWire> for TransitionMatrix {
    type Error = MigrationError;

    fn try_from(wire: TransitionMatrixWire) -> Result<Self, Self::Error> {
        let mut data = Vec::with_capacity(wire.data.len());
        for row in 0..wire.data.nrows() {
            for col in 0..wire.data.ncols() {
                data.push(wire.data[(row, col)]);
            }
        }
        TransitionMatrix::new(wire.scale, &data, wire.horizon)
    }
}

impl TransitionMatrix {
    /// Construct a transition matrix from row-major data.
    ///
    /// # Arguments
    ///
    /// * `scale` — Rating scale defining states.
    /// * `data` — Row-major probabilities; must have length `n²` where `n = scale.n_states()`.
    /// * `horizon` — Time horizon in years (must be positive).
    ///
    /// # Errors
    ///
    /// - [`MigrationError::DimensionMismatch`] if `data.len() != n²`.
    /// - [`MigrationError::EntryOutOfRange`] if any entry is outside \[0, 1\].
    /// - [`MigrationError::RowSumViolation`] if any row does not sum to 1.
    /// - [`MigrationError::NonAbsorbingDefault`] if the default state is not absorbing.
    /// - [`MigrationError::InvalidHorizon`] if `horizon <= 0`.
    pub fn new(scale: RatingScale, data: &[f64], horizon: f64) -> Result<Self, MigrationError> {
        if !horizon.is_finite() || horizon <= 0.0 {
            return Err(MigrationError::InvalidHorizon(horizon));
        }
        let n = scale.n_states();
        if data.len() != n * n {
            return Err(MigrationError::DimensionMismatch {
                expected: n * n,
                actual: data.len(),
            });
        }
        let mut matrix = DMatrix::from_row_slice(n, n, data);
        validate_transition_matrix(&matrix, &scale)?;
        for v in matrix.iter_mut() {
            *v = v.clamp(0.0, 1.0);
        }
        Ok(Self {
            data: matrix,
            horizon,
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
    /// * `horizon` - Positive finite time horizon in years covered by `data`.
    /// * `scale` - Optional canonical state ordering. When supplied, its labels
    ///   must equal both label vectors in order. When absent, constructs a custom
    ///   scale from `row_labels` with the last state absorbing.
    ///
    /// # Errors
    ///
    /// Returns [`MigrationError::ScaleMismatch`] if the label orders differ,
    /// a custom-scale validation error for invalid inferred labels, or the
    /// probability, dimension, horizon and absorbing-state errors of [`Self::new`].
    pub fn from_labeled(
        row_labels: &[String],
        column_labels: &[String],
        data: &[f64],
        horizon: f64,
        scale: Option<RatingScale>,
    ) -> Result<Self, MigrationError> {
        if row_labels != column_labels {
            return Err(MigrationError::ScaleMismatch);
        }
        let scale = match scale {
            Some(scale) => {
                if row_labels != scale.labels() {
                    return Err(MigrationError::ScaleMismatch);
                }
                scale
            }
            None => RatingScale::custom(row_labels.to_vec(), None)?,
        };
        Self::new(scale, data, horizon)
    }

    /// Transition probability P(from → to) looked up by label.
    ///
    /// # Errors
    ///
    /// Returns [`MigrationError::UnknownState`] if either label is not in the scale.
    pub fn probability(&self, from: &str, to: &str) -> Result<f64, MigrationError> {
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
    /// Returns [`MigrationError::InvalidState`] if either index is outside the
    /// scale.
    pub fn probability_by_index(&self, from: usize, to: usize) -> Result<f64, MigrationError> {
        let n_states = self.n_states();
        for state in [from, to] {
            if state >= n_states {
                return Err(MigrationError::InvalidState { state, n_states });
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
    /// # Errors
    ///
    /// Returns [`MigrationError::UnknownState`] if `from` is not in the scale.
    pub fn row(&self, from: &str) -> Result<Vec<f64>, MigrationError> {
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
    /// # Errors
    ///
    /// Returns [`MigrationError::ScaleMismatch`] if the scales differ.
    pub fn compose(&self, other: &TransitionMatrix) -> Result<TransitionMatrix, MigrationError> {
        if self.scale != other.scale {
            return Err(MigrationError::ScaleMismatch);
        }
        let composed = &self.data * &other.data;
        let mut data = Vec::with_capacity(composed.len());
        for row in 0..composed.nrows() {
            for col in 0..composed.ncols() {
                data.push(composed[(row, col)]);
            }
        }
        TransitionMatrix::new(self.scale.clone(), &data, self.horizon + other.horizon)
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

pub(crate) fn validate_transition_matrix(
    m: &DMatrix<f64>,
    scale: &RatingScale,
) -> Result<(), MigrationError> {
    let n = scale.n_states();
    if m.nrows() != n || m.ncols() != n {
        return Err(MigrationError::DimensionMismatch {
            expected: n,
            actual: m.nrows(),
        });
    }

    const ROW_SUM_TOL: f64 = 1e-8;

    for i in 0..n {
        let mut row_sum = 0.0;
        for j in 0..n {
            let v = m[(i, j)];
            if !v.is_finite() {
                return Err(MigrationError::EntryOutOfRange {
                    row: i,
                    col: j,
                    value: v,
                    min: 0.0,
                    max: 1.0,
                });
            }
            if !(-1e-12..=1.0 + 1e-12).contains(&v) {
                return Err(MigrationError::EntryOutOfRange {
                    row: i,
                    col: j,
                    value: v,
                    min: 0.0,
                    max: 1.0,
                });
            }
            row_sum += v;
        }
        if (row_sum - 1.0).abs() > ROW_SUM_TOL {
            return Err(MigrationError::RowSumViolation {
                row: i,
                sum: row_sum,
                expected: 1.0,
                tol: ROW_SUM_TOL,
            });
        }
    }

    // If a default (absorbing) state is defined, its row must be exactly absorbing.
    if let Some(d) = scale.default_state() {
        for j in 0..n {
            if j != d && m[(d, j)] > 1e-8 {
                return Err(MigrationError::NonAbsorbingDefault { state: d });
            }
        }
    }

    Ok(())
}
