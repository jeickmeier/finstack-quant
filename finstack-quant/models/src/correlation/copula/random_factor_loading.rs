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
//! dependence coefficient. The separate
//! [`RandomFactorLoadingCopula::stress_correlation_proxy`] is a heuristic
//! diagnostic rather than this asymptotic coefficient.
//!
//! # Impact on Tranches
//!
//! - **Equity tranches**: Less affected (already high-risk)
//! - **Mezzanine tranches**: Moderately affected
//! - **Senior tranches**: Significantly affected (correlation uncertainty matters)
//!
//! # References
//!
//! - Random recovery and random-factor-loading extensions: `docs/REFERENCES.md#andersen-sidenius-2005-rfl`
//!

use super::{Copula, DEFAULT_QUADRATURE_ORDER, select_quadrature};
use finstack_quant_core::math::{
    integration::GaussHermiteQuadrature,
    solver::BrentSolver,
    special_functions::{norm_cdf_unchecked, norm_pdf_unchecked, standard_normal_inv_cdf},
};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering, fence};

/// Minimum loading, giving the exact independent Gaussian limit.
const MIN_LOADING: f64 = 0.0;
/// Maximum loading, giving the exact comonotonic limit.
const MAX_LOADING: f64 = 1.0;
/// CDF argument clipping to prevent overflow.
const CDF_CLIP: f64 = 10.0;

/// Random Factor Loading copula with stochastic correlation.
///
/// The factor loading is drawn from a distribution at each scenario,
/// creating uncertainty in the effective correlation level.
///
/// # Numerical Stability
///
/// - Loading volatility is clamped to [0, 0.5]
/// - Effective loading is clamped to [0, 1], with exact boundary conditionals
/// - The normal location is calibrated to the actual clipped second moment
/// - CDF arguments are clipped to prevent overflow
/// - Quadrature is cached for performance
///
/// # References
///
/// - `docs/REFERENCES.md#andersen-sidenius-2005-rfl`
pub struct RandomFactorLoadingCopula {
    /// Volatility of the factor loading, clamped to [0, 0.5]
    loading_volatility: f64,
    /// Quadrature order for integration
    quadrature_order: u8,
    /// Cached quadrature for outer integration (loading shock η)
    outer_quadrature: GaussHermiteQuadrature,
    /// Cached quadrature for inner integration (market factor Z)
    inner_quadrature: GaussHermiteQuadrature,
    /// Last correlation/location pair, reused across conditional evaluations.
    /// Read lock-free via seqlock to avoid mutex contention in quadrature loops.
    cache_seq: AtomicU64,
    cached_corr_bits: AtomicU64,
    cached_loc_bits: AtomicU64,
    cache_write_lock: Mutex<()>,
}

impl Clone for RandomFactorLoadingCopula {
    fn clone(&self) -> Self {
        let quadrature = select_quadrature(self.quadrature_order);
        let mut cached = None;
        for _ in 0..8 {
            let seq1 = self.cache_seq.load(Ordering::Acquire);
            if (seq1 & 1) == 0 && seq1 != 0 {
                let corr = self.cached_corr_bits.load(Ordering::Relaxed);
                let loc = self.cached_loc_bits.load(Ordering::Relaxed);
                fence(Ordering::Acquire);
                if self.cache_seq.load(Ordering::Relaxed) == seq1 {
                    cached = Some((corr, loc));
                    break;
                }
            }
        }
        let (seq, corr_bits, loc_bits) = match cached {
            Some((c, l)) => (2, c, l),
            None => (0, 0, 0),
        };
        Self {
            loading_volatility: self.loading_volatility,
            quadrature_order: self.quadrature_order,
            outer_quadrature: select_quadrature(self.quadrature_order),
            inner_quadrature: quadrature,
            cache_seq: AtomicU64::new(seq),
            cached_corr_bits: AtomicU64::new(corr_bits),
            cached_loc_bits: AtomicU64::new(loc_bits),
            cache_write_lock: Mutex::new(()),
        }
    }
}

impl std::fmt::Debug for RandomFactorLoadingCopula {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RandomFactorLoadingCopula")
            .field("loading_volatility", &self.loading_volatility)
            .field("quadrature_order", &self.quadrature_order)
            .finish()
    }
}

impl RandomFactorLoadingCopula {
    /// Create a Random Factor Loading copula.
    ///
    /// # Arguments
    /// * `loading_vol` - Volatility of factor loading in `[0.0, 0.5]`.
    ///   Typical values: 0.05-0.20. Higher values increase correlation uncertainty.
    ///
    /// # Returns
    ///
    /// An RFL copula using the default quadrature order.
    ///
    /// # Errors
    ///
    /// Returns [`crate::correlation::Error::InvalidLoadingVolatility`] if `loading_vol` is not finite or outside `[0.0, 0.5]`.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use finstack_quant_models::correlation::{Copula, RandomFactorLoadingCopula};
    /// use finstack_quant_core::math::special_functions::standard_normal_inv_cdf;
    ///
    /// let copula = RandomFactorLoadingCopula::new(0.15).expect("valid loading vol");
    /// let threshold = standard_normal_inv_cdf(0.05).expect("valid probability");
    /// let cond_pd = copula.conditional_default_prob(threshold, &[0.0, 1.0], 0.30);
    ///
    /// assert!(cond_pd > 0.0 && cond_pd < 1.0);
    /// ```
    pub fn new(loading_vol: f64) -> crate::correlation::Result<Self> {
        super::spec::validate_rfl_loading_volatility(loading_vol)?;
        let order = DEFAULT_QUADRATURE_ORDER;
        Ok(Self {
            loading_volatility: loading_vol,
            quadrature_order: order,
            outer_quadrature: select_quadrature(order),
            inner_quadrature: select_quadrature(order),
            cache_seq: AtomicU64::new(0),
            cached_corr_bits: AtomicU64::new(0),
            cached_loc_bits: AtomicU64::new(0),
            cache_write_lock: Mutex::new(()),
        })
    }

    /// Stress-correlation proxy: a heuristic gauge of how much extra
    /// correlation mass appears in the high-loading tail (`η > 2`).
    ///
    /// **This is NOT the strict copula lower-tail-dependence coefficient
    /// `λ_L`.** RFL collapses to a Gaussian copula in the `σ_β → 0` limit
    /// (where `λ_L = 0`); this proxy correctly vanishes there but has no
    /// formal interpretation as a copula tail-dependence limit.
    ///
    /// The strict coefficient is available separately through
    /// [`Copula::tail_dependence`].
    ///
    /// # Arguments
    ///
    /// * `correlation` - Target pairwise latent correlation in `[0, 1]`.
    ///
    /// # Returns
    ///
    /// A non-negative stress-correlation proxy. Vanishes when
    /// `loading_volatility == 0`.
    #[must_use]
    fn stress_proxy(&self, correlation: f64) -> f64 {
        let mean_loading = self.loading_location(correlation);
        if mean_loading.is_nan() {
            return f64::NAN;
        }
        if self.loading_volatility <= 0.0 {
            return 0.0;
        }

        // Stress scenario: β̄ + 2σ_β (η = 2 tail reference).
        let beta_stress = self.effective_loading(mean_loading, 2.0);
        let rho_stress = beta_stress * beta_stress;

        // Extra correlation mass in the stress tail vs mean loading.
        let delta_rho = (rho_stress - correlation).max(0.0);
        // Mass of the loading-shock tail (η > 2).
        let tail_mass = 1.0 - norm_cdf_unchecked(2.0);

        // Vanishes linearly in σ_β so the Gaussian (σ_β = 0) limit is exact.
        tail_mass * delta_rho * self.loading_volatility
    }

    /// Compute effective loading given mean and shock.
    ///
    /// β(η) = β̄ + σ_β · η where η ~ N(0,1)
    ///
    /// Result is clamped to the full admissible interval [0, 1].
    fn effective_loading(&self, mean_loading: f64, loading_shock: f64) -> f64 {
        let beta = mean_loading + self.loading_volatility * loading_shock;
        beta.clamp(MIN_LOADING, MAX_LOADING)
    }

    /// Second moment of `clamp(location + sigma * N(0, 1), 0, 1)`.
    fn clipped_second_moment(&self, location: f64) -> f64 {
        if location == f64::NEG_INFINITY {
            return 0.0;
        }
        if location == f64::INFINITY {
            return 1.0;
        }
        let sigma = self.loading_volatility;
        if sigma == 0.0 {
            return location.clamp(0.0, 1.0).powi(2);
        }
        let lower = -location / sigma;
        let upper = (1.0 - location) / sigma;
        // Subtract survival probabilities in the positive tail rather than
        // two CDF values rounded to one. The final term is the atom at beta=1.
        let interior_mass = if lower >= 0.0 {
            norm_cdf_unchecked(-lower) - norm_cdf_unchecked(-upper)
        } else {
            norm_cdf_unchecked(upper) - norm_cdf_unchecked(lower)
        };
        ((location * location + sigma * sigma) * interior_mass
            + location * sigma * norm_pdf_unchecked(lower)
            - sigma * (location + 1.0) * norm_pdf_unchecked(upper)
            + norm_cdf_unchecked(-upper))
        .clamp(0.0, 1.0)
    }

    /// Calibrate the location to the actual clipped second moment.
    fn loading_location(&self, correlation: f64) -> f64 {
        if !correlation.is_finite() || !(0.0..=1.0).contains(&correlation) {
            return f64::NAN;
        }
        if correlation == 0.0 {
            return f64::NEG_INFINITY;
        }
        if correlation >= 1.0 {
            return f64::INFINITY;
        }
        if self.loading_volatility == 0.0 {
            return correlation.sqrt();
        }
        let corr_bits = correlation.to_bits();
        loop {
            let seq1 = self.cache_seq.load(Ordering::Acquire);
            if (seq1 & 1) != 0 {
                std::hint::spin_loop();
                continue;
            }
            if seq1 == 0 {
                break;
            }
            let cached_corr = self.cached_corr_bits.load(Ordering::Relaxed);
            let cached_loc = self.cached_loc_bits.load(Ordering::Relaxed);
            fence(Ordering::Acquire);
            if self.cache_seq.load(Ordering::Relaxed) == seq1 {
                if cached_corr == corr_bits {
                    return f64::from_bits(cached_loc);
                }
                break;
            }
        }

        // Forty normal standard deviations bracket all representable
        // correlation targets. Brent works in location space, with a bounded
        // scale since the loading standard deviation is at most 0.5.
        let tail = 40.0 * self.loading_volatility;
        let result = BrentSolver::new(1e-13, 100).and_then(|solver| {
            solver.solve_in_bracket(
                |location| Ok(self.clipped_second_moment(location) - correlation),
                -tail,
                1.0 + tail,
            )
        });
        match result {
            Ok(location) => {
                if let Ok(_guard) = self.cache_write_lock.lock() {
                    let seq = self.cache_seq.load(Ordering::Relaxed);
                    self.cache_seq.store(seq + 1, Ordering::Relaxed);
                    fence(Ordering::Release);
                    self.cached_corr_bits.store(corr_bits, Ordering::Relaxed);
                    self.cached_loc_bits
                        .store(location.to_bits(), Ordering::Relaxed);
                    self.cache_seq.store(seq + 2, Ordering::Release);
                }
                location
            }
            Err(error) => {
                tracing::error!(%error, correlation, "RFL clipped-loading calibration failed");
                f64::NAN
            }
        }
    }

    /// Compute idiosyncratic loading given factor loading.
    ///
    /// γ = √(1 - β²) to ensure Var(Aᵢ) = 1
    fn idiosyncratic_loading(&self, factor_loading: f64) -> f64 {
        (1.0 - factor_loading * factor_loading).max(0.0).sqrt()
    }
}

impl Copula for RandomFactorLoadingCopula {
    fn conditional_default_prob(
        &self,
        default_threshold: f64,
        factor_realization: &[f64],
        correlation: f64,
    ) -> f64 {
        // Length mismatch is a programmer error. In debug, fail loudly so
        // integration tests catch it immediately — consistent with
        // GaussianCopula, StudentTCopula, and MultiFactorCopula. In release,
        // fall through with η defaulted to 0.0 (mean-loading scenario) and
        // emit a one-time tracing::warn! so the discrepancy appears in logs.
        debug_assert_eq!(
            factor_realization.len(),
            2,
            "RandomFactorLoadingCopula expects exactly 2 factors [Z, η], got {}",
            factor_realization.len()
        );
        if factor_realization.len() != 2 {
            tracing::warn!(
                expected = 2,
                actual = factor_realization.len(),
                "RandomFactorLoadingCopula: factor_realization length mismatch, defaulting missing to 0.0"
            );
        }
        // factor_realization[0] = Z (market factor)
        // factor_realization[1] = η (loading shock), optional
        let z = factor_realization.first().copied().unwrap_or(0.0);
        let eta = factor_realization.get(1).copied().unwrap_or(0.0);

        let mean_loading = self.loading_location(correlation);
        let beta = self.effective_loading(mean_loading, eta);
        let gamma = self.idiosyncratic_loading(beta);

        if beta >= 1.0 {
            return f64::from(z <= default_threshold);
        }

        // P(default | Z, β) = Φ((threshold - β·Z) / γ)
        let conditional_threshold = (default_threshold - beta * z) / gamma;
        crate::gaussian::norm_cdf_or_nan(conditional_threshold.clamp(-CDF_CLIP, CDF_CLIP))
    }

    fn conditional_default_prob_given_systematic_and_mixing(
        &self,
        default_threshold: f64,
        systematic: f64,
        mixing: f64,
        correlation: f64,
    ) -> f64 {
        // For RFL the mixing variable is the shared loading shock η (drawn
        // via `sample_mixing`). The (Z, η) conditional is exactly the
        // 2-factor conditional: P(default | Z, η) = Φ((c − β(η)·Z)/√(1−β(η)²)).
        self.conditional_default_prob(default_threshold, &[systematic, mixing], correlation)
    }

    fn integrate_fn(
        &self,
        f: &dyn Fn(&[f64]) -> finstack_quant_core::Result<f64>,
    ) -> finstack_quant_core::Result<f64> {
        // Double integral: outer over loading shock η, inner over market Z
        self.outer_quadrature
            .integrate(|eta| self.inner_quadrature.integrate(|z| f(&[z, eta])))
    }

    fn latent_variable(
        &self,
        systematic: f64,
        idiosyncratic: f64,
        mixing: f64,
        correlation: f64,
    ) -> f64 {
        // Andersen-Sidenius RFL latent variable, the sampling counterpart of
        // `conditional_default_prob`:
        //   β(η) = clamp(β̄ + σ_β·η),  Aᵢ = β(η)·Z + √(1−β(η)²)·εᵢ
        // with the loading shock η (= `mixing`) drawn ONCE per period via
        // `sample_mixing` and shared across the pool. Without this override
        // the trait-default Gaussian construction √ρ·Z + √(1−ρ)·εᵢ silently
        // degenerates the finite-pool MC to a plain Gaussian copula —
        // dropping the stochastic-correlation channel the quadrature engine
        // prices.
        let mean_loading = self.loading_location(correlation);
        let beta = self.effective_loading(mean_loading, mixing);
        let gamma = self.idiosyncratic_loading(beta);
        beta * systematic + gamma * idiosyncratic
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

    fn num_factors(&self) -> usize {
        2 // Market factor Z and loading shock η
    }

    fn model_name(&self) -> &'static str {
        "Random Factor Loading Copula"
    }

    fn stress_correlation_proxy(&self, correlation: f64) -> finstack_quant_core::Result<f64> {
        let proxy = self.stress_proxy(correlation);
        if proxy.is_finite() {
            Ok(proxy)
        } else {
            Err(finstack_quant_core::Error::Validation(
                "RFL stress correlation requires a finite correlation in [0, 1] and a converged loading calibration".into(),
            ))
        }
    }

    fn tail_dependence(&self, correlation: f64) -> f64 {
        let location = self.loading_location(correlation);
        if self.loading_volatility == 0.0 {
            return if location.is_nan() {
                f64::NAN
            } else {
                f64::from(correlation >= 1.0)
            };
        }
        // For every beta < 1 the conditional Gaussian copula has zero
        // tail dependence. The atom at beta=1 contributes its entire mass.
        crate::gaussian::norm_cdf_or_nan((location - 1.0) / self.loading_volatility)
    }
}

#[cfg(test)]
mod tests {
    use super::super::GaussianCopula;
    use super::*;
    use finstack_quant_core::math::special_functions::standard_normal_inv_cdf;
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

    #[test]
    fn test_effective_loading_bounds() {
        let copula = RandomFactorLoadingCopula::new(0.15).expect("valid loading vol");

        // Even with extreme shocks, loading should stay bounded
        let loading_extreme_neg = copula.effective_loading(0.5, -10.0);
        let loading_extreme_pos = copula.effective_loading(0.5, 10.0);

        assert_eq!(loading_extreme_neg, 0.0);
        assert_eq!(loading_extreme_pos, 1.0);
    }

    #[test]
    fn test_conditional_prob_varies_with_loading_shock() {
        let copula = RandomFactorLoadingCopula::new(0.15).expect("valid loading vol");
        let threshold = standard_normal_inv_cdf(0.05).expect("valid probability");
        let correlation = 0.30;

        // Same market factor Z=0, different loading shocks
        let prob_low_loading = copula.conditional_default_prob(
            threshold,
            &[0.0, -2.0], // Low loading (η = -2)
            correlation,
        );
        let prob_mean_loading = copula.conditional_default_prob(
            threshold,
            &[0.0, 0.0], // Mean loading
            correlation,
        );
        let prob_high_loading = copula.conditional_default_prob(
            threshold,
            &[0.0, 2.0], // High loading (η = +2)
            correlation,
        );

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
        let threshold = standard_normal_inv_cdf(pd).expect("valid probability");
        let correlation = 0.30;

        // E[P(default|Z,η)] should equal P(default)
        let integrated_prob = copula
            .integrate_fn(&|factors| {
                Ok(copula.conditional_default_prob(threshold, factors, correlation))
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
    fn test_stress_proxy_small_but_positive() {
        let copula = RandomFactorLoadingCopula::new(0.15).expect("valid loading vol");
        let lambda = copula
            .stress_correlation_proxy(0.5)
            .expect("valid correlation");

        // RFL stress proxy is small and non-negative.
        assert!(lambda >= 0.0);
        assert!(lambda < 0.1);
    }

    #[test]
    fn test_stress_proxy_zero_loading_vol_is_gaussian_limit() {
        let copula = RandomFactorLoadingCopula::new(0.0).expect("valid loading vol");
        assert_eq!(
            copula
                .stress_correlation_proxy(0.0)
                .expect("valid correlation"),
            0.0
        );
        assert_eq!(
            copula
                .stress_correlation_proxy(0.5)
                .expect("valid correlation"),
            0.0
        );
        assert_eq!(
            copula
                .stress_correlation_proxy(0.99)
                .expect("valid correlation"),
            0.0
        );
    }

    #[test]
    fn stress_proxy_rejects_invalid_correlations_through_the_public_trait() {
        let copula = RandomFactorLoadingCopula::new(0.15).expect("valid loading vol");
        for correlation in [f64::NAN, f64::INFINITY, -0.01, 1.01] {
            assert!(copula.stress_correlation_proxy(correlation).is_err());
        }
        for correlation in [0.0, 0.5, 1.0] {
            assert!(
                copula
                    .stress_correlation_proxy(correlation)
                    .expect("valid correlation")
                    .is_finite()
            );
        }
    }

    #[test]
    fn tail_dependence_tracks_the_perfect_loading_atom() {
        let copula = RandomFactorLoadingCopula::new(0.5).expect("valid loading vol");
        assert_eq!(copula.tail_dependence(0.0), 0.0);
        assert_eq!(copula.tail_dependence(1.0), 1.0);
        let rho = 0.9;
        let location = copula.loading_location(rho);
        let eta_at_perfect_loading = (1.0 - location) / copula.loading_volatility;
        assert_eq!(
            copula.latent_variable(1.0, 0.0, eta_at_perfect_loading + 1e-8, rho),
            1.0
        );
        assert!(copula.latent_variable(1.0, 0.0, eta_at_perfect_loading - 1e-8, rho) < 1.0);
        assert!(
            (copula.tail_dependence(rho)
                - norm_cdf(-eta_at_perfect_loading).expect("valid Gaussian variate"))
            .abs()
                < 1e-14
        );

        let zero_vol = RandomFactorLoadingCopula::new(0.0).expect("valid loading vol");
        assert_eq!(zero_vol.tail_dependence(0.5), 0.0);
        assert_eq!(zero_vol.tail_dependence(1.0), 1.0);
    }

    #[test]
    fn loading_calibration_preserves_correlations_below_the_loading_variance() {
        let copula = RandomFactorLoadingCopula::new(0.5).expect("valid loading vol");
        for rho in [1e-10, 1e-6, 0.001, 0.01, 0.04] {
            let second_moment = copula.clipped_second_moment(copula.loading_location(rho));
            assert!((second_moment - rho).abs() < 1e-12);
        }
        assert!(copula.loading_location(0.01) < 0.0);
    }

    /// W-49: `RandomFactorLoadingCopula` must panic in debug builds (via
    /// `debug_assert_eq!`) when the caller passes a factor vector of the wrong
    /// length, consistent with `GaussianCopula`, `StudentTCopula`, and
    /// `MultiFactorCopula`.  Before this fix, only a `tracing::warn!` was
    /// emitted and `η` silently defaulted to `0.0`, providing no test-time signal.
    #[test]
    fn test_factor_length_mismatch_panics_in_debug() {
        let copula = RandomFactorLoadingCopula::new(0.15).expect("valid loading vol");
        let threshold = standard_normal_inv_cdf(0.05).expect("valid probability");
        let correlation = 0.30;

        let assert_contract = |factors: &[f64]| {
            if cfg!(debug_assertions) {
                let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    copula.conditional_default_prob(threshold, factors, correlation)
                }));
                assert!(
                    outcome.is_err(),
                    "debug build should panic on factor length mismatch for {:?}",
                    factors
                );
            }
            // Release build: no panic contract tested here (warn-only).
        };

        // A 1-element vector is the most likely caller mistake (Z passed
        // without η, analogous to passing a Gaussian factor to the RFL copula).
        assert_contract(&[0.0]);
        // Empty vector also exercises the guard.
        assert_contract(&[]);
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
                        Ok(copula.latent_variable(1.0, 0.0, eta, rho).powi(2)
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
                let second_moment = copula.clipped_second_moment(copula.loading_location(rho));
                assert!((second_moment - realized).abs() < 1e-9);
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
                let beta = copula.latent_variable(1.0, 0.0, eta, rho);
                let expected = if beta == 1.0 {
                    f64::from(z <= threshold)
                } else {
                    norm_cdf((threshold - beta * z) / (1.0 - beta * beta).sqrt())
                        .expect("valid Gaussian variate")
                };
                let actual = copula
                    .conditional_default_prob_checked(threshold, &[z, eta], rho)
                    .expect("valid conditional inputs");
                assert!((actual - expected).abs() < 1e-14);
            }
        }
    }

    #[test]
    fn test_zero_volatility_equals_gaussian() {
        let rfl_copula = RandomFactorLoadingCopula::new(0.0).expect("valid loading vol");
        let gaussian_copula = GaussianCopula::new();

        let threshold = standard_normal_inv_cdf(0.05).expect("valid probability");
        let correlation = 0.30;

        // With zero loading vol, RFL should behave like Gaussian
        // (when only passing market factor)
        let rfl_prob = rfl_copula.conditional_default_prob(
            threshold,
            &[0.5, 0.0], // Z=0.5, η=0 (no loading shock)
            correlation,
        );
        let gaussian_prob =
            gaussian_copula.conditional_default_prob(threshold, &[0.5], correlation);

        assert!(
            (rfl_prob - gaussian_prob).abs() < 0.01,
            "Zero-vol RFL {} should equal Gaussian {}",
            rfl_prob,
            gaussian_prob
        );
    }

    #[test]
    fn concurrent_seqlock_reads_match_single_threaded_bits() {
        let copula =
            std::sync::Arc::new(RandomFactorLoadingCopula::new(0.25).expect("valid loading vol"));
        let threshold = -1.2;
        let factors = [0.4, -0.3];
        let expected_a = copula
            .conditional_default_prob(threshold, &factors, 0.25)
            .to_bits();
        let expected_b = copula
            .conditional_default_prob(threshold, &factors, 0.65)
            .to_bits();

        std::thread::scope(|scope| {
            for worker in 0..4 {
                let shared = std::sync::Arc::clone(&copula);
                scope.spawn(move || {
                    for iter in 0..200 {
                        let (rho, expected) = if (worker + iter) % 2 == 0 {
                            (0.25, expected_a)
                        } else {
                            (0.65, expected_b)
                        };
                        let actual = shared
                            .conditional_default_prob(threshold, &factors, rho)
                            .to_bits();
                        assert_eq!(actual, expected);
                    }
                });
            }
        });
    }
}
