//! Intensity process default model (Cox process).
//!
//! Models default intensity as a mean-reverting stochastic process
//! driven by systematic factors.
//!
//! # Mathematical Model
//!
//! The default intensity λ follows:
//! ```text
//! λ(t) = λ₀ × exp(−β × X(t) − ½β²σ²)
//! ```
//!
//! The `−½β²σ²` term is the lognormal compensator: with `X ~ N(0, 1)` the
//! shock `exp(−βσX − ½β²σ²)` has unit mean, so the simulated mean hazard
//! equals λ₀. `expected_mdr` converts that mean hazard to a monthly rate;
//! this is a mean-hazard approximation when the intensity is stochastic.
//!
//! where X(t) is an Ornstein-Uhlenbeck process:
//! ```text
//! dX = κ(θ - X)dt + σ dW
//! ```
//!
//! # Factor persistence
//!
//! `X(t)` is the engine's SYSTEMATIC FACTOR path, not state held by this type.
//! `intensity()` is deliberately a pure function of the factor realization;
//! the OU dynamics are produced upstream by
//! `StochasticPricer::evolved_factors`, which generates a stationary AR(1)
//! path with autocorrelation `φ^h = e^{−κh/12}`. The scenario-tree config
//! sources `κ` from this spec's `mean_reversion`; κ = 0 holds one systematic
//! draw across the horizon. Applying the exponential intensity to that OU
//! factor realizes the model above.
//! Seasoning adjustments require an explicitly configured seasoning model;
//! this intensity process applies its base hazard from origination.
//!
//! # Sign Convention
//!
//! The systematic factor follows the canonical copula convention: a LOW
//! latent factor realization (`Z < 0`) is the stress state. With a positive
//! factor loading `β`, intensity therefore *rises* as `Z` falls
//! (`exp(−β·σ·Z)`), matching the Gaussian-copula barrier `Φ⁻¹(PD) − √ρ·Z`
//! used by the copula default models and ensuring defaults and
//! market-correlated recoveries co-move negatively across every engine.
//!
//! The conditional default probability over [t, t+dt]:
//! ```text
//! P(default in dt | λ) = 1 - exp(-λ × dt)
//! ```
//!
//! # References
//!
//! - Duffie, D., & Singleton, K. J. (1999). "Modeling Term Structures of Defaultable Bonds." `docs/REFERENCES.md#duffie-singleton-1999`
//! - Lando, D. (1998). "On Cox Processes and Credit Risky Securities." `docs/REFERENCES.md#lando-1998`

use super::traits::StochasticDefault;
use finstack_quant_core::math::elementary;
use finstack_quant_core::math::probability::hazard_to_pd;

/// Intensity process (Cox model) default model.
///
/// Default intensity follows an exponential of an OU process,
/// providing mean-reverting but always positive intensity.
#[derive(Debug, Clone)]
pub(crate) struct IntensityProcessDefault {
    /// Base hazard rate (annual)
    base_hazard: f64,
    /// Factor loading (beta)
    factor_loading: f64,
    /// Volatility of intensity process
    volatility: f64,
    /// Asset correlation for distribution calculation
    correlation: f64,
}

impl IntensityProcessDefault {
    /// Create an intensity process default model.
    ///
    /// # Arguments
    /// * `base_hazard` - Base annual hazard rate (λ₀)
    /// * `factor_loading` - Loading (β) on the systematic factor, clamped to [-1, 1] (typical: 0.3-0.8)
    /// * `volatility` - Intensity volatility (σ)
    pub(crate) fn new(
        base_hazard: f64,
        factor_loading: f64,
        volatility: f64,
    ) -> finstack_quant_core::Result<Self> {
        finstack_quant_core::validation::validate_f64_non_negative(base_hazard, "base_hazard")?;
        Ok(Self {
            base_hazard,
            factor_loading: factor_loading.clamp(-1.0, 1.0),
            volatility: volatility.clamp(0.0, 2.0),
            correlation: 0.20, // Default correlation
        })
    }

    /// Create with specified correlation.
    pub(crate) fn with_correlation(mut self, correlation: f64) -> Self {
        self.correlation = correlation.clamp(0.0, 0.99);
        self
    }

    /// Compensated Gaussian log shock; its exponential has expectation one.
    fn log_shock(&self, factor: f64) -> f64 {
        let loading = self.factor_loading * self.volatility;
        -loading * (factor + 0.5 * loading)
    }
}

impl StochasticDefault for IntensityProcessDefault {
    fn conditional_mdr(
        &self,
        _seasoning: u32,
        factors: &[f64],
    ) -> finstack_quant_core::Result<f64> {
        let z = factors.first().copied().unwrap_or(0.0);

        if self.base_hazard == 0.0 {
            return Ok(0.0);
        }
        let log_shock = self.log_shock(z);
        let integrated = if log_shock == 0.0 {
            self.base_hazard / 12.0
        } else {
            elementary::exp(elementary::log(self.base_hazard) - elementary::log(12.0) + log_shock)
        };
        hazard_to_pd(integrated)
    }

    fn correlation(&self) -> f64 {
        self.correlation
    }

    fn expected_mdr(&self, _seasoning: u32) -> finstack_quant_core::Result<f64> {
        // Same continuous-compounding conversion as `conditional_mdr`
        // (MDR = 1 − exp(−λ/12)); the shock is compensated to unit mean, so
        // the expected hazard equals the supplied base hazard.
        hazard_to_pd(self.base_hazard / 12.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn production_credit_audit_intensity_has_no_implicit_seasoning() {
        let model = IntensityProcessDefault::new(0.12, 0.0, 0.30).expect("valid intensity");
        let expected = 0.009950166250831947;
        for month in [0, 1, 12, 24, 60] {
            assert!(
                (model.conditional_mdr(month, &[0.0]).unwrap() - expected).abs() < 1e-14,
                "base intensity must apply at month {month}"
            );
            assert!((model.expected_mdr(month).unwrap() - expected).abs() < 1e-14);
        }
    }

    #[test]
    fn test_conditional_mdr_at_zero_factor() {
        let model = IntensityProcessDefault::new(0.02, 0.5, 0.30).expect("valid intensity");
        let mdr = model.conditional_mdr(12, &[0.0]).unwrap();

        // At Z=0 the compensated shock is exp(−½β²σ²), so the intensity is
        // base_hazard × exp(−½β²σ²) (the shock has unit MEAN, not unit mode).
        let expected = 0.0016466644988798551;
        assert!(
            (mdr - expected).abs() < 1e-6,
            "MDR {} should equal expected {}",
            mdr,
            expected
        );
    }

    /// Offline compensated lognormal shocks and monthly survival complements
    /// at six Gauss-Hermite abscissae. Check model outputs before aggregation.
    #[test]
    fn compensated_shocks_match_the_unit_mean_law() {
        let model = IntensityProcessDefault::new(0.05, 0.8, 0.40).unwrap();
        for (z, log_shock, mdr) in [
            (
                -3.3242574335521193,
                1.0125623787366782,
                0.011403833122929474,
            ),
            (
                -1.8891758777537109,
                0.5533362808811875,
                0.007219832933216078,
            ),
            (
                -0.6167065901925942,
                0.14614610886163015,
                0.004810746433722823,
            ),
            (
                0.6167065901925942,
                -0.24854610886163014,
                0.003244449935938139,
            ),
            (
                1.8891758777537109,
                -0.6557362808811875,
                0.0021604118939902634,
            ),
            (
                3.3242574335521193,
                -1.114962378736678,
                0.0013654320137599849,
            ),
        ] {
            assert!((model.log_shock(z) - log_shock).abs() < 1e-14);
            assert!((model.conditional_mdr(0, &[z]).unwrap() - mdr).abs() < 1e-14);
        }
        assert!((model.expected_mdr(0).unwrap() - 0.004157998154890056).abs() < 1e-14);
    }

    #[test]
    fn test_negative_factor_increases_mdr() {
        let model = IntensityProcessDefault::new(0.02, 0.5, 0.30).expect("valid intensity");
        let mdr_neg = model.conditional_mdr(12, &[-2.0]).unwrap();
        let mdr_zero = model.conditional_mdr(12, &[0.0]).unwrap();
        let mdr_pos = model.conditional_mdr(12, &[2.0]).unwrap();

        // Canonical convention: low latent factor = stress.
        // Negative factor increases intensity -> higher MDR
        // Positive factor decreases intensity -> lower MDR
        assert!(mdr_neg > mdr_zero, "Negative factor should increase MDR");
        assert!(mdr_pos < mdr_zero, "Positive factor should decrease MDR");
    }

    #[test]
    fn monthly_hazard_preserves_rare_defaults_and_rejects_invalid_shocks() {
        // At annual intensity 1.2e-19, the monthly probability differs
        // from 1e-20 by less than a binary64 rounding unit.
        let model = IntensityProcessDefault::new(1.2e-19, 0.5, 1.0).unwrap();
        assert!((model.expected_mdr(0).unwrap() - 1e-20).abs() < 2e-36);
        assert!((model.conditional_mdr(0, &[-0.25]).unwrap() - 1e-20).abs() < 2e-36);
        assert!(model.conditional_mdr(0, &[f64::NAN]).is_err());
    }

    #[test]
    fn test_intensity_calculation() {
        let model = IntensityProcessDefault::new(0.02, 1.0, 1.0).expect("valid intensity");

        // At Z=0: intensity = base × exp(−½β²σ²) (compensated shock)
        assert!((model.conditional_mdr(0, &[0.0]).unwrap() - 0.001010373661310927).abs() < 1e-16);
        assert!((model.conditional_mdr(0, &[-1.0]).unwrap() - 0.002744096848790925).abs() < 1e-16);
    }
}
