//! Stationary fractional Brownian increments. This chronological coupling
//! does not identify the Brownian motion of a Volterra model.
use super::volterra::reserve;
use crate::monte_carlo::simulate::MAX_STORED_VALUES;
use finstack_quant_core::{
    Error, Result,
    math::{
        fractional::{HurstExponent, fbm_increment_covariance_matrix},
        summation::scaled_dot,
    },
};

/// One checked lower factor for a grid of stationary fBM increments.
#[derive(Debug)]
pub struct CholeskyFbm {
    weights: Vec<f64>,
    steps: usize,
    brownian: bool,
}

impl CholeskyFbm {
    /// Prepare independent Brownian widths at exactly half Hurst and a
    /// chronological Cholesky factor otherwise.
    ///
    /// # Arguments
    ///
    /// * `times` - Nonempty, finite strictly increasing nonnegative times
    ///   on a single clock. The first time may be positive.
    /// * `hurst` - Dimensionless exponent in (0,1) for unit-normalized fBM.
    pub fn new(times: &[f64], hurst: HurstExponent) -> Result<Self> {
        if times.is_empty()
            || times.iter().any(|&t| !t.is_finite() || t < 0.)
            || times.windows(2).any(|w| w[0] >= w[1])
        {
            return Err(Error::Validation("invalid fBM time grid".into()));
        }
        let steps = times.len() - 1;
        let brownian = hurst.get_value().to_bits() == 0.5_f64.to_bits();
        if steps > MAX_STORED_VALUES {
            return Err(Error::Validation(
                "fBM increments exceed the workspace limit".into(),
            ));
        }
        let mut weights;
        if brownian || steps == 0 {
            weights = reserve(steps)?;
            weights.extend(times.windows(2).map(|w| (w[1] - w[0]).sqrt()));
        } else {
            if steps
                .checked_mul(steps)
                .is_none_or(|n| n > MAX_STORED_VALUES)
            {
                return Err(Error::Validation(
                    "dense fBM factor exceeds 64 million cells".into(),
                ));
            }
            weights = reserve(steps * (steps + 1) / 2)?;
            let covariance = fbm_increment_covariance_matrix(times, hurst)?;
            let factor = nalgebra::linalg::Cholesky::new(covariance)
                .ok_or_else(|| {
                    Error::Computation("fBM covariance is not positive definite".into())
                })?
                .unpack_dirty();
            for i in 0..steps {
                for j in 0..=i {
                    let v = factor[(i, j)];
                    if !v.is_finite() || (i == j && v <= 0.) {
                        return Err(Error::Computation(format!(
                            "invalid fBM factor at ({i}, {j})"
                        )));
                    }
                    weights.push(v);
                }
            }
        }
        Ok(Self {
            steps,
            weights,
            brownian,
        })
    }

    /// Return one chronological increment per interval, or no path on error.
    ///
    /// # Arguments
    ///
    /// * `normals` - One finite independent unit Gaussian per interval, in time order.
    pub fn generate(&self, normals: &[f64]) -> Result<Vec<f64>> {
        if normals.len() != self.steps {
            return Err(Error::Validation("wrong fBM draw count".into()));
        }
        let mut values = reserve(self.steps)?;
        for i in 0..self.steps {
            let start = if self.brownian { i } else { i * (i + 1) / 2 };
            let draws = if self.brownian {
                &normals[i..=i]
            } else {
                &normals[..=i]
            };
            values.push(scaled_dot(
                &self.weights[start..start + draws.len()],
                draws,
            )?);
        }
        Ok(values)
    }
}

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

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn chronological_factor_and_brownian_limits() -> Result<()> {
        let quarter = HurstExponent::new(0.25)?;
        let sampler = CholeskyFbm::new(&[0., 1., 2., 3.], quarter)?;
        // First column equals the independent unit-grid fGn covariances
        // (record 13). Five ulps for the covariance and factor rounding.
        let values = sampler.generate(&[1., 0., 0.])?;
        assert_eq!(values[0], 1.);
        assert!((values[1] + 0.2928932188134525).abs() < 3e-16);
        assert!((values[2] + 0.04818815858865639).abs() < 4e-17);
        assert!(sampler.generate(&[0., 0.]).is_err());
        assert!(sampler.generate(&[0., f64::NAN, 0.]).is_err());
        let brownian = CholeskyFbm::new(&[1., 1.25, 5.25], HurstExponent::new(0.5)?)?;
        assert_eq!(brownian.generate(&[1., -2.])?, [0.5, -4.]);
        assert!(CholeskyFbm::new(&[2.], quarter)?.generate(&[])?.is_empty());
        assert!(CholeskyFbm::new(&[], quarter).is_err());
        assert!(CholeskyFbm::new(&(0..8002).map(f64::from).collect::<Vec<_>>(), quarter).is_err());
        Ok(())
    }
}
