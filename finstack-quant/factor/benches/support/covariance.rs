//! Factor ids and covariance matrices.

use finstack_quant_factor::FactorId;

/// `F0`, `F1`, … factor identifiers.
pub(crate) fn factor_ids(n: usize) -> Vec<FactorId> {
    (0..n).map(|i| FactorId::new(format!("F{i}"))).collect()
}

/// Positive definite matrix: unit diagonal, off-diagonal `0.3 / (|i−j| + 1)`.
pub(crate) fn psd_matrix(n: usize) -> Vec<f64> {
    (0..n * n)
        .map(|entry| match (entry / n).abs_diff(entry % n) {
            0 => 1.0,
            lag => 0.3 / (lag + 1) as f64,
        })
        .collect()
}
