//! Regression inputs for constrained least squares.

/// Full-rank exposure panel plus returns/weights for constrained LS.
pub fn constrained_ls_inputs(n_assets: usize, n_factors: usize) -> (Vec<f64>, Vec<f64>, Vec<f64>) {
    let mut exposures = Vec::with_capacity(n_assets * n_factors);
    let mut returns = Vec::with_capacity(n_assets);
    let mut weights = Vec::with_capacity(n_assets);
    let w = 1.0 / n_assets as f64;
    for i in 0..n_assets {
        for j in 0..n_factors {
            let base = if i % n_factors == j { 1.0 } else { 0.05 };
            exposures.push(base + 0.01 * ((i * 17 + j * 13) % 7) as f64);
        }
        returns.push(0.01 + 0.001 * (i % 11) as f64);
        weights.push(w);
    }
    (exposures, returns, weights)
}
