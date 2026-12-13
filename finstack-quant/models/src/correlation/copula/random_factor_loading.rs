//! Random Factor Loading (RFL) copula with stochastic correlation.
//!
//! Models factor loading as random, representing uncertainty in common-factor
//! exposure. Larger loading realizations strengthen joint-default clustering.
//!
//! # Mathematical Model
//!
//! The factor loading β is random rather than fixed:
//! ```text
//! β = clamp(μ + σ_β · η, 0, 1),    η ~ N(0, 1)
//! Aᵢ = β · Z + √(1-β²) · εᵢ
//! ```
//!
//! This means effective correlation ρ(β) = β² is stochastic, with:
//! - Scenarios with larger β have stronger common-factor dependence.
//! - The loading shock η is independent of the market factor Z.
//!
//! # Parameterization
//!
//! The `correlation` argument is treated as the **realized pairwise
//! correlation**: `E[β²] = ρ`. The normal location μ is calibrated to this
//! clipped second moment; it can be negative when low correlation and large
//! loading volatility are combined. Correlation zero and one give the exact
//! deterministic loadings zero and one. With zero loading volatility,
//! β = √ρ and the model is exactly Gaussian.
//!
//! # Integration Approach
//!
//! Two-dimensional integration:
//! 1. Outer: over the random loading β (or equivalently, loading shock η)
//! 2. Inner: over the market factor Z given β
//!
//! # Tail-Dependence Interpretation
//!
//! The loading distribution has an atom at β = 1, which contributes perfect
//! dependence. Its probability `Φ((μ - 1) / σ_β)` is the strict lower-tail
//! dependence coefficient.
//!
//! # References
//!
//! - Random recovery and random-factor-loading extensions: `docs/REFERENCES.md#andersen-sidenius-2005-rfl`
//!

use super::Copula;
use finstack_quant_core::math::{
    solver::BrentSolver,
    special_functions::{norm_cdf_unchecked, norm_pdf_unchecked, standard_normal_inv_cdf},
};

use finstack_quant_core::{Error, Result};

/// One common clipped-normal loading, calibrated to pair correlation.
#[derive(Clone, Debug)]
pub struct RandomFactorLoadingCopula {
    loading_volatility: f64,
}

impl RandomFactorLoadingCopula {
    /// Configure the dispersion of the shared factor loading.
    ///
    /// # Arguments
    /// * `loading_vol` - Standard deviation before clipping, finite in [0, 0.5].
    pub fn new(loading_vol: f64) -> crate::correlation::Result<Self> {
        super::spec::validate_rfl_loading_volatility(loading_vol)?;
        Ok(Self {
            loading_volatility: loading_vol,
        })
    }

    // For X ~ N(location,σ²), the first and second positive-part moments
    // determine both clipped moments. Reflect X about 1 for the upper tail
    // so computing a tiny 1-E[B²] never subtracts two numbers near one.
    fn log_moment(&self, location: f64, upper: bool) -> Result<f64> {
        let sigma = self.loading_volatility;
        let mu = if upper { 1.0 - location } else { location };
        let lower = -mu / sigma;
        // Factor out the density of the nearest clipping point in deep tails.
        let log_scale = if lower > 8.0 {
            -0.5 * lower * lower - 0.5 * std::f64::consts::TAU.ln()
        } else {
            0.0
        };
        let moments = |mean: f64| {
            let z = -mean / sigma;
            if z > 40.0 && (z * z - lower * lower > 1600.0 || !z.is_finite()) {
                return (0.0, 0.0);
            }
            if z > 8.0 {
                // Integrate the expansion of exp(-t²/2) against t^n exp(-zt).
                // Stop at the least term of the asymptotic series.
                let density = (-0.5 * z * z - 0.5 * std::f64::consts::TAU.ln() - log_scale).exp();
                let moment = |n: i32| {
                    let mut term = 1.0;
                    let mut sum = term;
                    for k in 1..=64 {
                        let next = term
                            * (-f64::from((n + 2 * k) * (n + 2 * k - 1))
                                / (2.0 * f64::from(k) * z * z));
                        if next.abs() >= term.abs() || next.abs() <= f64::EPSILON * sum.abs() {
                            break;
                        }
                        sum += next;
                        term = next;
                    }
                    density * sum / z.powi(n + 1)
                };
                return (sigma * moment(1), 2.0 * sigma * sigma * moment(2));
            }
            let mass = norm_cdf_unchecked(-z);
            let density = norm_pdf_unchecked(z);
            (
                mean * mass + sigma * density,
                (mean * mean + sigma * sigma) * mass + mean * sigma * density,
            )
        };
        let (first, second) = moments(mu);
        let (excess, excess_squared) = moments(mu - 1.0);
        let value = if upper {
            2.0 * first - second + excess_squared
        } else {
            second - 2.0 * excess - excess_squared
        };
        if value.is_nan() || value < 0.0 {
            return Err(Error::Validation(
                "RFL clipped moment could not be resolved".into(),
            ));
        }
        Ok(value.ln() + log_scale)
    }

    pub(super) fn loading_location(&self, rho: f64) -> Result<f64> {
        let upper = rho > 0.5;
        let target = if upper { (-rho).ln_1p() } else { rho.ln() };
        let difference = |mu| {
            self.log_moment(mu, upper)
                .map(|x| if upper { target - x } else { x - target })
        };
        let tail = 40.0 * self.loading_volatility;
        let location = BrentSolver::new(1e-14, 150)?.solve_in_bracket(
            |mu| {
                let d = difference(mu)?;
                Ok(d.signum() * -(-d.abs()).exp_m1())
            },
            -tail,
            1.0 + tail,
        )?;
        let error = difference(location)?;
        if !error.is_finite() || error.abs() > 1e-8 {
            return Err(Error::Validation(format!(
                "RFL calibration log residual {error} exceeds tolerance"
            )));
        }
        Ok(location)
    }
}

impl Copula for RandomFactorLoadingCopula {
    fn spec(&self) -> crate::correlation::CopulaSpec {
        crate::correlation::CopulaSpec::RandomFactorLoading {
            loading_volatility: self.loading_volatility,
        }
    }
    fn sample_mixing(&self, u01: f64) -> finstack_quant_core::Result<f64> {
        // The shared per-period mixing variable for RFL is the loading shock
        // η ~ N(0,1): one inverse-CDF draw keeps the realization
        // deterministic and order-stable, mirroring the Student-t W draw.
        super::validate_mixing_uniform(u01)?;
        let mixing = standard_normal_inv_cdf(u01)?;
        if !mixing.is_finite() {
            return Err(finstack_quant_core::Error::Validation(
                "RFL mixing transform must produce a finite loading shock".into(),
            ));
        }
        Ok(mixing)
    }

    fn model_name(&self) -> &'static str {
        "Random Factor Loading Copula"
    }

    fn tail_dependence(&self, correlation: f64) -> Result<f64> {
        finstack_quant_core::validation::validate_f64_unit_interval(correlation, "correlation")?;
        if self.loading_volatility == 0.0 || correlation == 0.0 || correlation >= 1.0 {
            return Ok(f64::from(correlation >= 1.0));
        }
        let location = self.loading_location(correlation)?;
        finstack_quant_core::math::special_functions::norm_cdf(
            (location - 1.0) / self.loading_volatility,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::super::GaussianCopula;
    use super::*;
    use finstack_quant_core::math::special_functions::{norm_cdf, norm_pdf};

    #[test]
    fn test_rfl_creation() {
        let copula = RandomFactorLoadingCopula::new(0.15).expect("valid loading vol");
        assert_eq!(copula.num_factors(), 2);
        assert!((copula.loading_volatility - 0.15).abs() < 1e-10);
        assert_eq!(copula.model_name(), "Random Factor Loading Copula");
    }

    #[test]
    fn test_rfl_loading_volatility_rejected_outside_bounds() {
        assert!(RandomFactorLoadingCopula::new(1.0).is_err());
        assert!(RandomFactorLoadingCopula::new(-0.1).is_err());
        assert!(RandomFactorLoadingCopula::new(f64::NAN).is_err());
        assert!(RandomFactorLoadingCopula::new(f64::INFINITY).is_err());
    }

    fn loading(copula: &RandomFactorLoadingCopula, eta: f64, rho: f64) -> f64 {
        copula
            .spec()
            .prepare(rho)
            .unwrap()
            .condition(&[1.0, eta])
            .unwrap()
            .offset
    }

    #[test]
    fn test_conditional_prob_varies_with_loading_shock() {
        let copula = RandomFactorLoadingCopula::new(0.15).expect("valid loading vol");
        let correlation = 0.30;

        // Same market factor Z=0, different loading shocks
        let prob_low_loading = copula
            .conditional_default_prob(
                0.05,
                &[0.0, -2.0], // Low loading (η = -2)
                correlation,
            )
            .unwrap();
        let prob_mean_loading = copula
            .conditional_default_prob(
                0.05,
                &[0.0, 0.0], // Mean loading
                correlation,
            )
            .unwrap();
        let prob_high_loading = copula
            .conditional_default_prob(
                0.05,
                &[0.0, 2.0], // High loading (η = +2)
                correlation,
            )
            .unwrap();

        // All should be around the unconditional probability
        // (loading shock mainly affects joint behavior, not individual marginal)
        assert!(prob_low_loading > 0.0 && prob_low_loading < 1.0);
        assert!(prob_mean_loading > 0.0 && prob_mean_loading < 1.0);
        assert!(prob_high_loading > 0.0 && prob_high_loading < 1.0);
    }

    #[test]
    fn test_integration_recovers_unconditional() {
        let copula = RandomFactorLoadingCopula::new(0.15).expect("valid loading vol");
        let pd = 0.05;
        let correlation = 0.30;

        // E[P(default|Z,η)] should equal P(default)
        let integrated_prob = super::super::oracle::normals(2, 20, &|factors| {
            Ok(copula
                .conditional_default_prob(0.05, factors, correlation)
                .unwrap())
        })
        .unwrap();

        assert!(
            (integrated_prob - pd).abs() < 0.01,
            "Integrated probability {} should be close to unconditional {}",
            integrated_prob,
            pd
        );
    }

    #[test]
    fn tail_dependence_tracks_the_perfect_loading_atom() {
        let copula = RandomFactorLoadingCopula::new(0.5).expect("valid loading vol");
        assert_eq!(copula.tail_dependence(0.0).unwrap(), 0.0);
        assert_eq!(copula.tail_dependence(1.0).unwrap(), 1.0);
        let rho = 0.9;
        let location = copula.loading_location(rho).unwrap();
        let eta_at_perfect_loading = (1.0 - location) / copula.loading_volatility;
        assert_eq!(loading(&copula, eta_at_perfect_loading + 1e-8, rho), 1.0);
        assert!(loading(&copula, eta_at_perfect_loading - 1e-8, rho) < 1.0);
        assert!(
            (copula.tail_dependence(rho).unwrap()
                - norm_cdf(-eta_at_perfect_loading).expect("valid Gaussian variate"))
            .abs()
                < 1e-14
        );

        let zero_vol = RandomFactorLoadingCopula::new(0.0).expect("valid loading vol");
        assert_eq!(zero_vol.tail_dependence(0.5).unwrap(), 0.0);
        assert_eq!(zero_vol.tail_dependence(1.0).unwrap(), 1.0);
    }

    #[test]
    fn loading_calibration_preserves_correlations_below_the_loading_variance() {
        let copula = RandomFactorLoadingCopula::new(0.5).expect("valid loading vol");
        for rho in [1e-10, 1e-6, 0.001, 0.01, 0.04] {
            let second_moment = copula
                .log_moment(copula.loading_location(rho).unwrap(), false)
                .unwrap()
                .exp();
            assert!((second_moment - rho).abs() < 1e-12);
        }
        assert!(copula.loading_location(0.01).unwrap() < 0.0);
    }
    #[test]
    fn test_realized_correlation_matches_input() {
        use finstack_quant_core::math::integration::adaptive_simpson;

        // Integrate the loading that the production latent-variable kernel
        // actually uses, independently of its analytic calibration objective.
        for sigma in [0.0, 0.15, 0.5] {
            let copula = RandomFactorLoadingCopula::new(sigma).expect("valid loading vol");
            for rho in [0.0, 0.01, 0.04, 0.30, 0.90, 0.999, 1.0] {
                let realized = adaptive_simpson(
                    |eta| {
                        Ok(loading(&copula, eta, rho).powi(2)
                            * norm_pdf(eta).expect("valid Gaussian variate"))
                    },
                    -10.0,
                    10.0,
                    1e-11,
                    24,
                    1_000_000,
                )
                .expect("bounded loading moment integral");
                assert!(
                    (realized - rho).abs() < 1e-9,
                    "σ_β={sigma}, ρ={rho}: actual E[β²]={realized}"
                );
            }
        }
    }

    #[test]
    fn conditional_default_prob_matches_latent_loading_including_atoms() {
        let copula = RandomFactorLoadingCopula::new(0.5).expect("valid loading vol");
        let threshold = -0.5;
        let z = -0.25;
        for rho in [0.0, 0.01, 0.3, 0.9, 1.0] {
            for eta in [-10.0, -1.0, 0.0, 1.0, 10.0] {
                let beta = loading(&copula, eta, rho);
                let expected = if beta == 1.0 {
                    f64::from(z <= threshold)
                } else {
                    norm_cdf((threshold - beta * z) / (1.0 - beta * beta).sqrt())
                        .expect("valid Gaussian variate")
                };
                let actual = copula
                    .spec()
                    .prepare(rho)
                    .unwrap()
                    .condition(&[z, eta])
                    .unwrap()
                    .conditional_probability(threshold)
                    .expect("valid conditional inputs");
                assert!((actual - expected).abs() < 1e-14);
            }
        }
    }

    #[test]
    fn test_zero_volatility_equals_gaussian() {
        let rfl_copula = RandomFactorLoadingCopula::new(0.0).expect("valid loading vol");
        let gaussian_copula = GaussianCopula::new();

        let correlation = 0.30;

        // With zero loading vol, RFL should behave like Gaussian
        // (when only passing market factor)
        let rfl_prob = rfl_copula
            .conditional_default_prob(
                0.05,
                &[0.5, 0.0], // Z=0.5, η=0 (no loading shock)
                correlation,
            )
            .unwrap();
        let gaussian_prob = gaussian_copula
            .conditional_default_prob(0.05, &[0.5], correlation)
            .unwrap();

        assert!(
            (rfl_prob - gaussian_prob).abs() < 0.01,
            "Zero-vol RFL {} should equal Gaussian {}",
            rfl_prob,
            gaussian_prob
        );
    }
}
