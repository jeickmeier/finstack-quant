//! Gaussian copula sharing global and sector shocks across the pair.

use super::Copula;
use crate::correlation::{CopulaSpec, Result};

/// Gaussian pair with an explicit split of the common variance.
#[derive(Clone, Debug)]
pub struct TwoFactorGaussianCopula {
    sector_share: f64,
}

impl TwoFactorGaussianCopula {
    /// Set the shared sector weight for this pair.
    ///
    /// # Arguments
    /// * `sector_share` - Fraction of common variance assigned to the sector factor in [0, 1].
    pub fn new(sector_share: f64) -> Result<Self> {
        CopulaSpec::two_factor_gaussian(sector_share)?;
        Ok(Self { sector_share })
    }
}

impl Copula for TwoFactorGaussianCopula {
    fn spec(&self) -> CopulaSpec {
        CopulaSpec::TwoFactorGaussian {
            sector_share: self.sector_share,
        }
    }
    fn model_name(&self) -> &'static str {
        "Two-Factor Gaussian Copula"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splitting_subnormal_shared_variance_keeps_both_loadings() {
        let copula = TwoFactorGaussianCopula::new(0.5).unwrap();
        let rho = f64::from_bits(1);
        // Each common loading is sqrt(rho) / sqrt(2), though rho/2
        // cannot be represented. Scale the shock to give a unit shift.
        let z = 6.362424904190393e161;
        for factors in [[z, 0.0], [0.0, z]] {
            let pd = copula.conditional_default_prob(0.5, &factors, rho).unwrap();
            assert!((pd - 0.158_655_253_931_457_05).abs() < 1e-15);
        }
    }

    #[test]
    fn deterministic_split_is_inclusive_and_validates_both_factors() {
        for (share, barrier) in [(0.0, -0.5), (0.4, -0.22918445161232273), (1.0, 0.25)] {
            let copula = TwoFactorGaussianCopula::new(share).unwrap();

            let conditional = |t| {
                copula
                    .spec()
                    .prepare(1.0)
                    .unwrap()
                    .condition(&[-0.5, 0.25])
                    .unwrap()
                    .conditional_probability(t)
                    .unwrap()
            };
            assert_eq!(conditional(barrier), 1.0);
            assert_eq!(conditional(barrier.next_down()), 0.0);
            assert!(copula.conditional_default_prob(0.5, &[0.0], 0.5).is_err());
        }
        for bad in [-0.01, 1.1, f64::NAN] {
            assert!(TwoFactorGaussianCopula::new(bad).is_err());
        }
    }

    #[test]
    fn split_factor_probabilities_match_gaussian_reference() {
        let copula = TwoFactorGaussianCopula::new(0.4).unwrap();
        // NormalDist worksheet with 40% sector share and 30% common variance.
        for (factors, expected) in [
            ([-2.0, -1.0], 0.2953742504049503),
            ([-1.0, 2.0], 0.011099013844354706),
            ([0.0, 0.0], 0.02465068496566722),
            ([2.0, -1.0], 0.005142134188714074),
            ([2.0, 2.0], 6.997973167630223e-5),
        ] {
            let actual = copula
                .conditional_default_prob(0.05, &factors, 0.30)
                .unwrap();
            assert!((actual - expected).abs() < 1e-12);
        }
    }
}
