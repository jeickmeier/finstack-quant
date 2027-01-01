//! Return panels for the covariance shrinkage cases.

use finstack_quant_core::math::random::Pcg64Rng;

/// `t` rows of `n` returns from three common factors and specific noise.
pub(crate) fn factor_returns(t: usize, n: usize) -> Vec<f64> {
    let mut rng = Pcg64Rng::new(29, n as u64);
    let mut normal = |sigma: f64| rng.normal(0.0, sigma).expect("normal draw");
    let loadings: Vec<f64> = (0..n * 3).map(|_| normal(0.5)).collect();
    let mut returns = Vec::with_capacity(t * n);
    for _ in 0..t {
        let factors = [normal(0.01), normal(0.008), normal(0.006)];
        for (j, loading) in loadings.as_chunks::<3>().0.iter().enumerate() {
            let specific = normal(0.008 + 0.0004 * j as f64);
            returns.push(
                loading[0] * factors[0]
                    + loading[1] * factors[1]
                    + loading[2] * factors[2]
                    + specific,
            );
        }
    }
    returns
}
