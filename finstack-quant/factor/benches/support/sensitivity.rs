//! Sensitivity matrices of the batch cases.

use super::covariance::factor_ids;
use finstack_quant_factor::SensitivityMatrix;

/// Zero matrix with `P{i}` positions and `F{i}` factors.
pub(crate) fn zero_sensitivity_matrix(n_positions: usize, n_factors: usize) -> SensitivityMatrix {
    SensitivityMatrix::zeros(
        (0..n_positions).map(|i| format!("P{i}")).collect(),
        factor_ids(n_factors),
    )
    .expect("valid sensitivity axes")
}
