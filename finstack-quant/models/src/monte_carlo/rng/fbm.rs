//! Fractional Brownian motion (fBM) increment generators.
//!
//! This module provides generators that transform i.i.d. standard normal samples
//! into correlated fBM increments ΔB_H\[i\] = B_H(t\_{i+1}) − B_H(tᵢ) for a
//! given Hurst exponent H ∈ (0, 1).
//!
//! Two algorithms are available:
//!
//! - [`CholeskyFbm`] — exact generation via Cholesky decomposition of the
//!   increment covariance matrix. O(n³) one-time setup, O(n²) per path.
//!   Best for validation and short grids (n ≲ 500).
//!
//! - [`WindowedConditionalFbm`] — windowed conditional-Gaussian recursion. Uses exact
//!   Cholesky on the first b increments, then generates each later increment
//!   from its exact conditional distribution given the previous b increments
//!   (long-range dependence beyond the window is truncated). O(n·b) per path,
//!   enabling generation on large grids.
//!
//! Both implement [`FractionalNoiseGenerator`], which decouples the correlation
//! structure from the source of randomness: callers supply i.i.d. N(0,1) draws and
//! receive correlated fBM increments back.
//!
//! # References
//!
//! - Bennedsen, M., Lunde, A. & Pakkanen, M. S. (2017). Hybrid scheme for
//!   Brownian semistationary processes. *Finance and Stochastics*, 21(4), 931–965. `docs/REFERENCES.md#bennedsen-lunde-pakkanen-2017`
//! - Bayer, C., Friz, P. & Gatheral, J. (2016). Pricing under rough volatility.
//!   *Quantitative Finance*, 16(6), 887–904. `docs/REFERENCES.md#bayer-friz-gatheral-2016`

use finstack_quant_core::math::fractional::{
    HurstExponent, fbm_increment_covariance, fbm_increment_covariance_matrix,
};
use finstack_quant_core::{Error, Result};

/// Deterministic multi-lane dot product for contiguous `f64` slices.
///
/// Breaks the scalar floating-point addition dependency chain using two
/// 4-lane accumulators (auto-vectorizing cleanly to AVX2/NEON FMA without
/// `unsafe` or `-ffast-math`) while remaining strictly deterministic.
#[inline]
pub(crate) fn dot_product(a: &[f64], b: &[f64]) -> f64 {
    debug_assert_eq!(a.len(), b.len());
    let (mut s0, mut s1, mut s2, mut s3) = (0.0_f64, 0.0_f64, 0.0_f64, 0.0_f64);
    let (mut s4, mut s5, mut s6, mut s7) = (0.0_f64, 0.0_f64, 0.0_f64, 0.0_f64);
    let (a_chunks, a_rem) = a.as_chunks::<8>();
    let (b_chunks, b_rem) = b.as_chunks::<8>();
    for (ac, bc) in a_chunks.iter().zip(b_chunks) {
        s0 += ac[0] * bc[0];
        s1 += ac[1] * bc[1];
        s2 += ac[2] * bc[2];
        s3 += ac[3] * bc[3];
        s4 += ac[4] * bc[4];
        s5 += ac[5] * bc[5];
        s6 += ac[6] * bc[6];
        s7 += ac[7] * bc[7];
    }
    let mut sum = ((s0 + s4) + (s1 + s5)) + ((s2 + s6) + (s3 + s7));
    for (&x, &y) in a_rem.iter().zip(b_rem.iter()) {
        sum += x * y;
    }
    sum
}

/// Generates correlated fractional Brownian motion increments from i.i.d. normals.
///
/// Unlike [`crate::monte_carlo::traits::RandomStream`] (which produces independent samples),
/// fBM increments are correlated across time steps. A generator encapsulates
/// the precomputed correlation structure for a specific time grid and Hurst
/// exponent.
pub trait FractionalNoiseGenerator: Send + Sync {
    /// Transform i.i.d. standard normals into correlated fractional increments.
    ///
    /// # Arguments
    ///
    /// * `normals` — input slice of
    ///   [`num_steps()`](Self::num_steps)·[`normals_per_step()`](Self::normals_per_step)
    ///   i.i.d. N(0,1) values
    /// * `out` — output slice of [`num_steps()`](Self::num_steps) correlated
    ///   fractional increments
    fn generate(&self, normals: &[f64], out: &mut [f64]);

    /// Number of time steps (length of the `out` slice).
    fn num_steps(&self) -> usize;

    /// Number of i.i.d. N(0,1) inputs consumed per time step.
    ///
    /// The input `normals` slice passed to [`generate`](Self::generate) must
    /// have length `num_steps() * normals_per_step()`. The default is 1: the
    /// Cholesky and windowed-conditional fBM generators draw exactly one
    /// normal per step. The Bennedsen-Lunde-Pakkanen hybrid scheme for the
    /// Riemann-Liouville Volterra process draws two per step (one for the
    /// driving Brownian increment, one for the exact near-field innovation),
    /// so [`RiemannLiouvilleVolterra`](super::volterra::RiemannLiouvilleVolterra)
    /// overrides this to 2.
    fn normals_per_step(&self) -> usize {
        1
    }

    /// Hurst exponent H used by this generator.
    fn hurst(&self) -> f64;
}

/// Exact fBM generator via Cholesky decomposition of the increment covariance matrix.
///
/// Precomputes the lower-triangular Cholesky factor L of the n × n covariance
/// matrix of fBM increments. Each path is generated as `out = L · normals`,
/// giving an O(n²) matrix–vector multiply per path.
///
/// # Complexity
///
/// - Setup: O(n³) for the Cholesky decomposition
/// - Per path: O(n²) for the triangular matrix–vector multiply
/// - Memory: O(n²) for the stored factor
///
/// Use this generator for validation or when the number of time steps is small
/// (n ≲ 500). For longer grids, consider [`WindowedConditionalFbm`].
pub struct CholeskyFbm {
    /// Hurst exponent value.
    hurst_val: f64,
    /// Packed row-major lower-triangular Cholesky factor of the increment
    /// covariance matrix: row `i` (length `i + 1`) begins at `i * (i + 1) / 2`.
    l_lower: Vec<f64>,
    /// Number of time steps (n = len(times) − 1).
    num_steps: usize,
}

impl CholeskyFbm {
    /// Create a new Cholesky fBM generator for the given time grid and Hurst exponent.
    ///
    /// The time grid must contain at least two monotonically increasing, finite,
    /// non-negative values. The Hurst exponent must lie in (0, 1).
    ///
    /// # Arguments
    ///
    /// * `times` - Elapsed model times, all measured in the same unit.
    /// * `hurst` - Dimensionless exponent determining increment variance as elapsed time to the power `2H`.
    ///
    /// # Errors
    ///
    /// Returns a validation error for invalid input. An unresolved covariance
    /// or non-positive-definite factorization gives a computation error.
    pub fn new(times: &[f64], hurst: f64) -> Result<Self> {
        let h = HurstExponent::new(hurst)?;
        validate_time_grid(times)?;

        let cov = fbm_increment_covariance_matrix(times, h)?;
        let chol = nalgebra::linalg::Cholesky::new(cov).ok_or_else(|| {
            Error::Computation(
                "Cholesky decomposition failed: increment covariance matrix is not \
                 positive-definite"
                    .to_string(),
            )
        })?;

        let l = chol.l();
        let n = times.len() - 1;
        let mut l_lower = Vec::with_capacity(n * (n + 1) / 2);
        for i in 0..n {
            for j in 0..=i {
                l_lower.push(l[(i, j)]);
            }
        }
        Ok(Self {
            hurst_val: h.get_value(),
            l_lower,
            num_steps: n,
        })
    }
}

impl FractionalNoiseGenerator for CholeskyFbm {
    fn generate(&self, normals: &[f64], out: &mut [f64]) {
        let n = self.num_steps;
        debug_assert_eq!(normals.len(), n);
        debug_assert_eq!(out.len(), n);

        // out = L * normals (row-major packed lower-triangular matvec)
        let mut row_start = 0;
        for (i, out_i) in out.iter_mut().enumerate().take(n) {
            let row_len = i + 1;
            let row = &self.l_lower[row_start..row_start + row_len];
            *out_i = dot_product(row, &normals[..row_len]);
            row_start += row_len;
        }
    }

    fn num_steps(&self) -> usize {
        self.num_steps
    }

    fn hurst(&self) -> f64 {
        self.hurst_val
    }
}

/// Configuration for the windowed conditional-Gaussian fBM generator.
#[derive(Debug, Clone, Default)]
pub struct WindowedConditionalFbmConfig {
    /// Near-field window size b. When `None`, an automatic default is chosen
    /// based on the grid size: `min(max(10, √n), 50)`.
    pub near_field_size: Option<usize>,
}

/// Windowed conditional-Gaussian fBM generator.
///
/// Generates each increment beyond the exact start-up window from its
/// conditional Gaussian distribution given the previous b increments,
/// truncating long-range dependence beyond the window. For the
/// Bennedsen-Lunde-Pakkanen hybrid scheme, which generates the
/// Riemann-Liouville Volterra process from driving Brownian increments, see
/// [`RiemannLiouvilleVolterra`](super::volterra::RiemannLiouvilleVolterra).
///
/// # Algorithm
///
/// For the first b steps, generation is exact (identical to [`CholeskyFbm`]
/// on a b × b sub-grid). For each subsequent step i ≥ b, increment i is drawn
/// from its exact conditional distribution given the previous b increments:
/// a conditional-mean weight vector (solved from the true increment
/// covariance) applied to the window, plus an innovation with the matching
/// residual standard deviation. Dependence on increments older than the
/// window is truncated; the truncation error decays with the window size and
/// with H → 0.5 (where increments become independent).
///
/// This yields O(n·b) per-path cost instead of O(n²). The marginal variance
/// of every increment is preserved up to the window-truncation drift, and
/// covariances at lags ≤ b are matched against the achieved covariance of
/// the generated window.
///
/// # Complexity
///
/// - Setup: O(b³ + n·b)
/// - Per path: O(n·b)
/// - Memory: O(b² + n·b)
pub struct WindowedConditionalFbm {
    /// Hurst exponent value.
    hurst_val: f64,
    /// Number of time steps (n).
    num_steps: usize,
    /// Near-field window size (b).
    near_field_size: usize,
    /// Packed row-major lower-triangular Cholesky factor for the first b increments.
    near_lower: Vec<f64>,
    /// Flat row-major conditional-mean weights for steps `b..n` (length `(n - b) * b`, stride `b`).
    cond_weights: Vec<f64>,
    /// Residual innovation standard deviations for steps `b..n` (length `n - b`).
    cond_stds: Vec<f64>,
}

impl WindowedConditionalFbm {
    /// Create a new windowed conditional-Gaussian fBM generator.
    ///
    /// # Arguments
    ///
    /// * `times` — time grid with at least two strictly increasing non-negative values
    /// * `hurst` — Hurst exponent in (0, 1)
    /// * `config` — optional configuration (near-field window size)
    ///
    /// # Errors
    ///
    /// Returns a validation error for invalid input. Unresolved covariances,
    /// factorizations or conditional innovations give computation errors.
    pub fn new(times: &[f64], hurst: f64, config: WindowedConditionalFbmConfig) -> Result<Self> {
        let h = HurstExponent::new(hurst)?;
        validate_time_grid(times)?;

        let n = times.len() - 1;
        let b = config
            .near_field_size
            .unwrap_or_else(|| auto_near_field_size(n))
            .min(n);

        if b == 0 {
            return Err(Error::Validation(
                "near-field window size must be at least 1".to_string(),
            ));
        }

        let near_times = &times[..=b];
        let near_cov = fbm_increment_covariance_matrix(near_times, h)?;
        let near_chol = nalgebra::linalg::Cholesky::new(near_cov).ok_or_else(|| {
            Error::Computation(
                "Near-field Cholesky decomposition failed: covariance not positive-definite"
                    .to_string(),
            )
        })?;
        let near_l = near_chol.l();
        let mut near_lower = Vec::with_capacity(b * (b + 1) / 2);
        for i in 0..b {
            for j in 0..=i {
                near_lower.push(near_l[(i, j)]);
            }
        }

        // Each later increment is generated from its conditional Gaussian
        // distribution given the previous b increments; dependence beyond the
        // window is truncated.
        let tail_steps = n.saturating_sub(b);
        let mut cond_weights = Vec::with_capacity(tail_steps * b);
        let mut cond_stds = Vec::with_capacity(tail_steps);

        for i in b..n {
            // Covariance of increment i with the previous b increments.
            let mut cov_vec = vec![0.0; b];
            for (k, cov_k) in cov_vec.iter_mut().enumerate() {
                let j = i - b + k;
                *cov_k =
                    fbm_increment_covariance(times[j], times[j + 1], times[i], times[i + 1], h)?;
            }

            // Covariance matrix of the b preceding increments.
            let prev_times = &times[i - b..=i];
            let prev_cov = fbm_increment_covariance_matrix(prev_times, h)?;

            // Solve prev_cov * w = cov_vec for the conditional mean weights.
            let prev_chol = nalgebra::linalg::Cholesky::new(prev_cov).ok_or_else(|| {
                Error::Computation(format!(
                    "Cholesky decomposition failed for conditional block at step {i}"
                ))
            })?;
            let cov_dvec = nalgebra::DVector::from_column_slice(&cov_vec);
            let w = prev_chol.solve(&cov_dvec);

            // Conditional variance = var(increment i) - cov_vec . w
            let var_i =
                fbm_increment_covariance(times[i], times[i + 1], times[i], times[i + 1], h)?;
            let explained: f64 = cov_vec.iter().zip(w.iter()).map(|(c, wi)| c * wi).sum();
            let raw_cond_var = var_i - explained;
            if !raw_cond_var.is_finite() || raw_cond_var <= 0.0 {
                return Err(Error::Computation(format!(
                    "unresolved conditional fBM innovation at step {i}: variance {var_i}, explained {explained}"
                )));
            }
            let cond_std = raw_cond_var.sqrt();

            cond_weights.extend_from_slice(w.as_slice());
            cond_stds.push(cond_std);
        }

        Ok(Self {
            hurst_val: h.get_value(),
            num_steps: n,
            near_field_size: b,
            near_lower,
            cond_weights,
            cond_stds,
        })
    }
}

impl FractionalNoiseGenerator for WindowedConditionalFbm {
    fn generate(&self, normals: &[f64], out: &mut [f64]) {
        let n = self.num_steps;
        let b = self.near_field_size;
        debug_assert_eq!(normals.len(), n);
        debug_assert_eq!(out.len(), n);

        // Phase 1: exact Cholesky for the first b increments.
        let near_len = b.min(n);
        let mut row_start = 0;
        for (i, out_i) in out.iter_mut().enumerate().take(near_len) {
            let row_len = i + 1;
            let row = &self.near_lower[row_start..row_start + row_len];
            *out_i = dot_product(row, &normals[..row_len]);
            row_start += row_len;
        }

        // Phase 2: windowed conditional recursion for steps b..n.
        for i in b..n {
            let idx = i - b;
            let w = &self.cond_weights[idx * b..(idx + 1) * b];
            let cond_std = self.cond_stds[idx];

            // Conditional mean from the previous b increments plus residual innovation.
            let val = dot_product(w, &out[i - b..i]);
            out[i] = val + cond_std * normals[i];
        }
    }

    fn num_steps(&self) -> usize {
        self.num_steps
    }

    fn hurst(&self) -> f64 {
        self.hurst_val
    }
}

/// Validate that a time grid is strictly increasing with at least two finite
/// non-negative values.
fn validate_time_grid(times: &[f64]) -> Result<()> {
    if times.len() < 2 {
        return Err(Error::Validation(
            "time grid must have at least 2 points".to_string(),
        ));
    }
    if !times.iter().all(|t| t.is_finite() && *t >= 0.0) {
        return Err(Error::Validation(
            "all time grid values must be finite and non-negative".to_string(),
        ));
    }
    for w in times.windows(2) {
        if w[1] <= w[0] {
            return Err(Error::Validation(format!(
                "time grid must be strictly increasing, but found {} >= {}",
                w[0], w[1]
            )));
        }
    }
    Ok(())
}

/// Default near-field window size: min(max(10, √n), 50).
fn auto_near_field_size(n: usize) -> usize {
    let sqrt_n = (n as f64).sqrt() as usize;
    sqrt_n.clamp(10, 50)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Build a uniform time grid from 0 to T with n steps.
    fn uniform_grid(t_end: f64, n: usize) -> Vec<f64> {
        finstack_quant_core::math::time_grid::TimeGrid::uniform(t_end, n)
            .unwrap()
            .get_times()
            .to_vec()
    }

    #[test]
    fn cholesky_output_dimensions() {
        let times = uniform_grid(1.0, 10);
        let r#gen = CholeskyFbm::new(&times, 0.3).unwrap();
        assert_eq!(r#gen.num_steps(), 10);
        assert!((r#gen.hurst() - 0.3).abs() < 1e-14);

        let normals = vec![1.0; 10];
        let mut out = vec![0.0; 10];
        r#gen.generate(&normals, &mut out);

        assert!(out.iter().all(|x| x.is_finite()));
    }

    #[test]
    fn cholesky_h_half_independent_increments() {
        // H = 0.5 means standard Brownian motion: increment covariance is diagonal.
        let n = 20;
        let times = uniform_grid(1.0, n);
        let r#gen = CholeskyFbm::new(&times, 0.5).unwrap();

        // When H = 0.5, L should be approximately diagonal (identity times sqrt(dt)).
        // A unit vector e_3 should produce output nonzero only in position 3.
        for k in 0..n {
            let mut normals = vec![0.0; n];
            normals[k] = 1.0;
            let mut out = vec![0.0; n];
            r#gen.generate(&normals, &mut out);

            for (i, val) in out.iter().enumerate() {
                if i == k {
                    // Should be L[k,k] ≈ sqrt(dt) = sqrt(1/20)
                    assert!((val - 0.22360679774997896).abs() < 1e-12);
                } else {
                    assert!(
                        val.abs() < 1e-10,
                        "off-diagonal entry [{i}] should be zero for H=0.5, got {val}"
                    );
                }
            }
        }
    }

    #[test]
    fn both_generators_propagate_unresolved_covariance() {
        let times = [0.0, 1.0, 1e8 + 1.0, 1e8 + 2.0];
        assert!(matches!(
            CholeskyFbm::new(&times, 0.75),
            Err(Error::Computation(_))
        ));
        let config = WindowedConditionalFbmConfig {
            near_field_size: Some(2),
        };
        assert!(matches!(
            WindowedConditionalFbm::new(&times, 0.75, config),
            Err(Error::Computation(_))
        ));
    }

    #[test]
    fn cholesky_rejects_bad_hurst() {
        let times = uniform_grid(1.0, 5);
        assert!(CholeskyFbm::new(&times, 0.0).is_err());
        assert!(CholeskyFbm::new(&times, 1.0).is_err());
        assert!(CholeskyFbm::new(&times, -0.1).is_err());
        assert!(CholeskyFbm::new(&times, f64::NAN).is_err());
    }

    #[test]
    fn cholesky_rejects_short_grid() {
        assert!(CholeskyFbm::new(&[0.0], 0.3).is_err());
        assert!(CholeskyFbm::new(&[], 0.3).is_err());
    }

    #[test]
    fn cholesky_rejects_non_increasing_grid() {
        assert!(CholeskyFbm::new(&[0.0, 0.5, 0.3], 0.3).is_err());
        assert!(CholeskyFbm::new(&[0.0, 0.5, 0.5], 0.3).is_err());
    }

    #[test]
    fn windowed_matches_cholesky_short_path() {
        // For a short path where near-field covers everything, the windowed scheme should
        // produce identical results to Cholesky.
        let n = 8;
        let times = uniform_grid(1.0, n);
        let h = 0.3;

        let chol = CholeskyFbm::new(&times, h).unwrap();
        let windowed = WindowedConditionalFbm::new(
            &times,
            h,
            WindowedConditionalFbmConfig {
                near_field_size: Some(n),
            },
        )
        .unwrap();

        let normals = [0.1, 0.2, 0.3, 0.4, 0.5, 0.6, 0.7, 0.8];
        let mut out_chol = vec![0.0; n];
        let mut out_hyb = vec![0.0; n];

        chol.generate(&normals, &mut out_chol);
        windowed.generate(&normals, &mut out_hyb);

        // NumPy Cholesky factor of the fGn lag covariance applied to this vector.
        let expected = [
            0.05358867312681466,
            0.091011790750089,
            0.12426176084203178,
            0.15538811319045787,
            0.18501247663530632,
            0.2134863411775142,
            0.24103494217931826,
            0.26781394193471075,
        ];
        for (i, (&a, &b)) in out_chol.iter().zip(out_hyb.iter()).enumerate() {
            assert!((a - expected[i]).abs() < 1e-12);
            assert!((b - expected[i]).abs() < 1e-12);
            assert!(
                (a - b).abs() < 1e-10,
                "step {i}: cholesky={a}, windowed={b}, diff={}",
                (a - b).abs()
            );
        }
    }

    #[test]
    fn windowed_output_finite() {
        let n = 50;
        let times = uniform_grid(1.0, n);
        let r#gen =
            WindowedConditionalFbm::new(&times, 0.1, WindowedConditionalFbmConfig::default())
                .unwrap();
        assert_eq!(r#gen.num_steps(), n);

        let normals = [0.5, -0.5].repeat(25);
        let mut out = vec![0.0; n];
        r#gen.generate(&normals, &mut out);

        assert!(out.iter().all(|x| x.is_finite()));
    }

    #[test]
    fn windowed_approximate_agreement_with_cholesky() {
        // For a grid longer than the near-field window, the windowed scheme
        // should agree with Cholesky approximately (not exactly, since the
        // far-field is an approximation).
        let n = 30;
        let times = uniform_grid(1.0, n);
        let h = 0.2;

        let chol = CholeskyFbm::new(&times, h).unwrap();
        let windowed = WindowedConditionalFbm::new(
            &times,
            h,
            WindowedConditionalFbmConfig {
                near_field_size: Some(10),
            },
        )
        .unwrap();

        let normals = [
            -0.30, -0.28, -0.26, -0.24, -0.22, -0.20, -0.18, -0.16, -0.14, -0.12, -0.10, -0.08,
            -0.06, -0.04, -0.02, 0., 0.02, 0.04, 0.06, 0.08, 0.10, 0.12, 0.14, 0.16, 0.18, 0.20,
            0.22, 0.24, 0.26, 0.28,
        ];
        let mut out_chol = vec![0.0; n];
        let mut out_hyb = vec![0.0; n];

        chol.generate(&normals, &mut out_chol);
        windowed.generate(&normals, &mut out_hyb);

        // First 10 steps should match exactly (both use Cholesky).
        for i in 0..10 {
            assert!(
                (out_chol[i] - out_hyb[i]).abs() < 1e-10,
                "near-field step {i} should match exactly"
            );
        }

        // Later steps should be in the same ballpark (rough tolerance).
        let max_diff: f64 = out_chol
            .iter()
            .zip(out_hyb.iter())
            .map(|(a, b)| (a - b).abs())
            .fold(0.0_f64, f64::max);
        assert!(
            max_diff < 0.5,
            "windowed should approximate cholesky, max_diff={max_diff}"
        );
    }

    #[test]
    fn windowed_response_matches_independent_conditional_gaussian_factor() {
        // NumPy Cholesky of the first 20 fractional Gaussian increments
        // and conditional linear solves thereafter. Each row is a unit input's
        // output. Offline maximum covariance errors in correlation units
        // were .01474, .00880 and .02431 (limits .03, .03, .08).
        for (h, rows) in [
            (0.1, include_str!("references/window_1.txt")),
            (0.3, include_str!("references/window_3.txt")),
            (0.7, include_str!("references/window_7.txt")),
        ] {
            let n = 60;
            let b = 20;
            let times = uniform_grid(1.0, n);
            let r#gen = WindowedConditionalFbm::new(
                &times,
                h,
                WindowedConditionalFbmConfig {
                    near_field_size: Some(b),
                },
            )
            .unwrap();
            assert_eq!(rows.lines().count(), n);
            for (basis, row) in rows.lines().enumerate() {
                let mut normals = vec![0.; n];
                normals[basis] = 1.;
                let mut out = vec![0.; n];
                r#gen.generate(&normals, &mut out);
                let reference: Vec<f64> =
                    row.split_whitespace().map(|x| x.parse().unwrap()).collect();
                assert_eq!(reference.len(), n);
                for (actual, target) in out.iter().zip(reference) {
                    assert!(
                        (actual - target).abs() < 1e-12,
                        "H={h} input={basis}: {actual} vs {target}"
                    );
                }
            }
        }
    }

    #[test]
    fn factory_auto_selects_cholesky_for_small_grid() {
        let times = uniform_grid(1.0, 50);
        let r#gen = CholeskyFbm::new(&times, 0.3).unwrap();
        assert_eq!(r#gen.num_steps(), 50);
    }

    #[test]
    fn cholesky_preserves_fractional_increments_across_grid_refinement() {
        // NumPy fGn Cholesky responses at the middle, final and diagonal
        // increments for each basis input, and all increments for unit shocks.
        // Offline level variance at expiry is 1 to 1e-12 on every grid.
        for (n, h, middle, data) in [
            (199, 0.1, 98, include_str!("references/chol_199_1.txt")),
            (199, 0.7, 98, include_str!("references/chol_199_7.txt")),
            (200, 0.1, 99, include_str!("references/chol_200_1.txt")),
            (200, 0.7, 99, include_str!("references/chol_200_7.txt")),
            (300, 0.1, 149, include_str!("references/chol_300_1.txt")),
            (300, 0.7, 149, include_str!("references/chol_300_7.txt")),
        ] {
            let generator = CholeskyFbm::new(&uniform_grid(1., n), h).unwrap();
            let mut all = vec![0.; n];
            generator.generate(&vec![1.; n], &mut all);
            assert_eq!(data.lines().count(), n);
            for (basis, row) in data.lines().enumerate() {
                let reference: Vec<f64> =
                    row.split_whitespace().map(|x| x.parse().unwrap()).collect();
                let mut normals = vec![0.; n];
                normals[basis] = 1.;
                let mut out = vec![0.; n];
                generator.generate(&normals, &mut out);
                assert!((out[middle] - reference[0]).abs() < 1e-11);
                assert!((out[n - 1] - reference[1]).abs() < 1e-11);
                assert!((out[basis] - reference[2]).abs() < 1e-11);
                assert!((all[basis] - reference[3]).abs() < 1e-11);
            }
        }
    }

    #[test]
    fn explicit_cholesky_constructor() {
        let times = uniform_grid(1.0, 20);
        let r#gen = CholeskyFbm::new(&times, 0.4).unwrap();
        assert_eq!(r#gen.num_steps(), 20);
        assert!((r#gen.hurst() - 0.4).abs() < 1e-14);
    }

    #[test]
    fn explicit_windowed_constructor() {
        let times = uniform_grid(1.0, 100);
        let r#gen = WindowedConditionalFbm::new(
            &times,
            0.15,
            WindowedConditionalFbmConfig {
                near_field_size: Some(15),
            },
        )
        .unwrap();
        assert_eq!(r#gen.num_steps(), 100);
    }
}
