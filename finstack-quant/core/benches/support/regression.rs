//! Regression samples for the least-squares cases.

use finstack_quant_core::math::random::Pcg64Rng;

/// Row-major Gaussian regressors and a linear response with small noise.
pub(crate) fn regression_sample(n_obs: usize, n_features: usize) -> (Vec<f64>, Vec<f64>) {
    let mut rng = Pcg64Rng::new(1111, n_obs as u64);
    let mut x = Vec::with_capacity(n_obs * n_features);
    let mut y = Vec::with_capacity(n_obs);
    for _ in 0..n_obs {
        let mut response = 0.25;
        for j in 0..n_features {
            let value = rng.normal(0.0, 1.0).expect("normal draw");
            x.push(value);
            response += (0.5 + 0.15 * j as f64) * value;
        }
        y.push(response + rng.normal(0.0, 0.01).expect("normal draw"));
    }
    (x, y)
}
