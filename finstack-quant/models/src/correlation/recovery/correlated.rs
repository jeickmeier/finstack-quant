//! Logistic-normal recovery with systematic and independent obligor shocks.
//!
//! The location `m` is the recovery at zero total shock. The local scale
//! `sigma` is not the standard deviation of the bounded recovery distribution.

use super::{Result, validate_correlated_inputs, validate_finite_recovery_input};
use finstack_quant_core::math::{
    integration::adaptive_simpson,
    special_functions::{norm_cdf_unchecked, norm_pdf_unchecked},
};

/// Hard limit on integrand evaluations per recovery expectation.
const RECOVERY_EXPECTATION_MAX_EVALS: usize = 100_000;

/// Bounded logistic-normal recovery with systematic and obligor variation.
///
/// ```text
/// R(z,e) = sigmoid(logit(m) + sigma/[m(1-m)] * (rho*z + sqrt(1-rho²)*e))
/// ```
///
/// `z` and `e` are independent standard normals. Positive `rho` lowers
/// recovery in low-factor credit stress. Conditional recovery is `E_e[R(z,e)]`;
/// unconditional recovery integrates both normals and is independent of `rho`.
/// Locations zero and one, and zero scale, give exact constant distributions.
#[derive(Debug, Clone, Copy)]
pub struct CorrelatedRecovery {
    mean_recovery: f64,
    recovery_volatility: f64,
    factor_correlation: f64,
    unconditional_expected_recovery: f64,
    unconditional_lgd: f64,
    center: f64,
    logit_scale: f64,
    residual_loading: f64,
}

impl CorrelatedRecovery {
    /// Construct the canonical logistic-normal recovery distribution.
    ///
    /// # Arguments
    ///
    /// * `mean` - Zero-total-shock recovery location, finite in [0, 1], in
    ///   decimals. This is not the unconditional expected recovery.
    /// * `vol` - Local shock scale, finite in [0, 0.5], in recovery decimals;
    ///   this is not the realized recovery standard deviation.
    /// * `corr` - Systematic Gaussian loading, finite in [-1, 1]. Positive
    ///   values lower recovery when the systematic credit factor falls.
    ///
    /// # Errors
    ///
    /// Returns a validation error for invalid parameters, or a core computation
    /// error if integration of the unconditional mean fails.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use finstack_quant_models::correlation::CorrelatedRecovery;
    /// let model = CorrelatedRecovery::new(0.4, 0.25, 0.4)?;
    /// assert_eq!(model.sample_recovery(0.0, 0.0)?, 0.4);
    /// assert!(model.conditional_recovery(-2.0)? < model.conditional_recovery(2.0)?);
    /// # Ok::<(), finstack_quant_models::correlation::Error>(())
    /// ```
    pub fn new(mean: f64, vol: f64, corr: f64) -> Result<Self> {
        validate_correlated_inputs(mean, vol, corr)?;
        let mut model = Self {
            mean_recovery: mean,
            recovery_volatility: vol,
            factor_correlation: corr,
            unconditional_expected_recovery: mean,
            unconditional_lgd: 1.0 - mean,
            center: mean.ln() - (-mean).ln_1p(),
            logit_scale: vol / (mean * (1.0 - mean)),
            residual_loading: ((1.0 - corr) * (1.0 + corr)).sqrt(),
        };
        if model.is_stochastic() {
            (
                model.unconditional_expected_recovery,
                model.unconditional_lgd,
            ) = model.gaussian_expectation(0.0, 1.0)?;
        }
        Ok(model)
    }

    fn sample_unchecked(&self, shock: f64) -> f64 {
        if !self.is_stochastic() || shock == 0.0 {
            return self.mean_recovery;
        }
        sigmoid(self.sample_logit(shock))
    }

    fn sample_logit(&self, shock: f64) -> f64 {
        let scale = self.logit_scale;
        let displacement = if scale.is_finite() {
            scale * shock
        } else {
            // Divide before multiplying: vol*shock can underflow even when
            // the physical shock represents a finite logit displacement.
            (shock / (self.mean_recovery * (1.0 - self.mean_recovery))) * self.recovery_volatility
        };
        self.center + displacement
    }

    // Called with validated simulation draws. Evaluate the complementary
    // sigmoid directly, scaling before a positive tail can underflow.
    pub(in crate::correlation) fn sample_loss_amount(
        &self,
        notional: f64,
        market_factor: f64,
        idiosyncratic_normal: f64,
    ) -> finstack_quant_core::Result<f64> {
        let shock =
            self.factor_correlation * market_factor + self.residual_loading * idiosyncratic_normal;
        if !self.is_stochastic() || shock == 0.0 {
            return super::fixed_loss_amount(notional, 1.0 - self.mean_recovery);
        }
        let logit = self.sample_logit(shock);
        let amount = if logit > -f64::MIN_POSITIVE.ln() {
            // Here 1 + exp(-logit) rounds to one. Split the exponent
            // so neither factor becomes subnormal before scaling.
            let half = (-0.5 * logit).exp();
            (notional * half) * half
        } else {
            notional * sigmoid(-logit)
        };
        if !amount.is_finite() || (notional != 0.0 && amount == 0.0) {
            return Err(crate::invalid_input(
                "positive recovery-model loss cannot be represented",
            ));
        }
        Ok(amount)
    }

    // Evaluate the smaller of E[sigmoid(X)] and E[sigmoid(-X)] directly.
    // Even a representable LGD can be smaller than half an ulp at recovery 1.
    fn gaussian_expectation(&self, shock_mean: f64, shock_std: f64) -> Result<(f64, f64)> {
        if !self.is_stochastic() || (shock_mean == 0.0 && shock_std == 0.0) {
            return Ok((self.mean_recovery, 1.0 - self.mean_recovery));
        }
        let center = self.sample_logit(shock_mean);
        if shock_std == 0.0 {
            return Ok((sigmoid(center), sigmoid(-center)));
        }
        let deviation = self.logit_scale * shock_std;
        let tail = if center == 0.0 {
            0.5
        } else if deviation <= 1.0 {
            // Pair positive and negative normal shocks, scaling the
            // integrand by exp(|center|) to resolve a tiny expectation.
            // exp(c) sigmoid(-c+x) = exp(x) sigmoid(c-x).
            let c = center.abs();
            let integral = adaptive_simpson(
                |x| {
                    let shift = deviation * x;
                    Ok(
                        (shift.exp() * sigmoid(c - shift) + (-shift).exp() * sigmoid(c + shift))
                            * norm_pdf_unchecked(x),
                    )
                },
                0.0,
                10.0,
                1e-12,
                24,
                RECOVERY_EXPECTATION_MAX_EVALS,
            )?;
            (-c).exp() * integral
        } else {
            // Integration by parts against the logistic density resolves
            // arbitrarily steep logits. Standardize before multiplying by
            // the scale, which itself may exceed the floating-point range.
            let distance = (shock_mean / shock_std + self.center / deviation).abs();
            // If c >= d², tilt the Gaussian before integrating:
            // E[S(-c+dZ)] = exp(-c+d²/2) E[S(c-d²+dZ)]. This keeps
            // the dominant mass inside the logistic integration range.
            let (a, scale) = if distance >= deviation && deviation.is_finite() {
                let log_scale = (0.5 * deviation - distance) * deviation;
                (distance - deviation, log_scale.exp())
            } else {
                (-distance, 1.0)
            };
            scale
                * adaptive_simpson(
                    |x| {
                        let tail = (-x).exp();
                        let density = tail / (1.0 + tail).powi(2);
                        Ok(density
                            * (norm_cdf_unchecked(a + x / deviation)
                                + norm_cdf_unchecked(a - x / deviation)))
                    },
                    0.0,
                    36.0,
                    1e-12,
                    24,
                    RECOVERY_EXPECTATION_MAX_EVALS,
                )?
        };
        if !(0.0..=1.0).contains(&tail) {
            return Err(finstack_quant_core::Error::Internal(
                "recovery expectation outside [0, 1]".into(),
            )
            .into());
        }
        Ok(if center > 0.0 {
            (1.0 - tail, tail)
        } else {
            (tail, 1.0 - tail)
        })
    }
}

fn sigmoid(value: f64) -> f64 {
    if value >= 0.0 {
        1.0 / (1.0 + (-value).exp())
    } else {
        let numerator = value.exp();
        numerator / (1.0 + numerator)
    }
}

impl CorrelatedRecovery {
    /// Expected (unconditional) recovery rate in decimal form.
    pub fn expected_recovery(&self) -> f64 {
        self.unconditional_expected_recovery
    }

    /// Expected recovery rate conditional on the systematic market factor.
    ///
    /// # Arguments
    ///
    /// * `market_factor` - Finite systematic standard-normal realization; low
    ///   values represent credit stress.
    ///
    /// # Errors
    ///
    /// Returns a validation error for a non-finite factor, or a core computation
    /// error if conditional integration fails.
    pub fn conditional_recovery(&self, market_factor: f64) -> Result<f64> {
        validate_finite_recovery_input("market_factor", market_factor)?;
        if self.factor_correlation == 0.0 {
            return Ok(self.unconditional_expected_recovery);
        }
        self.gaussian_expectation(
            self.factor_correlation * market_factor,
            self.residual_loading,
        )
        .map(|(recovery, _)| recovery)
    }

    /// Sample bounded recovery from the canonical logistic-normal law for one obligor.
    ///
    /// # Arguments
    ///
    /// * `market_factor` - Finite systematic standard-normal realization; low
    ///   values represent credit stress.
    /// * `idiosyncratic_normal` - Finite independent obligor standard-normal
    ///   realization (ignored when `|rho| = 1` or the distribution is degenerate).
    ///
    /// # Errors
    ///
    /// Returns a validation error if either factor is non-finite.
    pub fn sample_recovery(&self, market_factor: f64, idiosyncratic_normal: f64) -> Result<f64> {
        validate_finite_recovery_input("market_factor", market_factor)?;
        validate_finite_recovery_input("idiosyncratic_normal", idiosyncratic_normal)?;
        Ok(self.sample_unchecked(
            self.factor_correlation * market_factor + self.residual_loading * idiosyncratic_normal,
        ))
    }

    pub(in crate::correlation) fn uses_systematic_factor(&self) -> bool {
        self.is_stochastic() && self.factor_correlation != 0.0
    }

    /// Whether sampling needs an independent obligor recovery draw.
    pub fn has_idiosyncratic_dispersion(&self) -> bool {
        self.is_stochastic() && self.factor_correlation.abs() < 1.0
    }

    /// Unconditional loss given default (`1 - expected_recovery`).
    pub fn lgd(&self) -> f64 {
        self.unconditional_lgd
    }

    /// Conditional LGD given the systematic market factor.
    ///
    /// # Arguments
    ///
    /// * `market_factor` - Finite systematic standard-normal realization.
    ///
    /// # Errors
    ///
    /// Propagates validation and computation errors from [`Self::conditional_recovery`].
    pub fn conditional_lgd(&self, market_factor: f64) -> Result<f64> {
        validate_finite_recovery_input("market_factor", market_factor)?;
        if self.factor_correlation == 0.0 {
            return Ok(self.unconditional_lgd);
        }
        self.gaussian_expectation(
            self.factor_correlation * market_factor,
            self.residual_loading,
        )
        .map(|(_, lgd)| lgd)
    }

    /// Whether the recovery distribution is nonconstant.
    pub fn is_stochastic(&self) -> bool {
        self.recovery_volatility > 0.0 && self.mean_recovery > 0.0 && self.mean_recovery < 1.0
    }

    /// Local recovery shock scale in decimal form.
    pub fn recovery_volatility(&self) -> f64 {
        self.recovery_volatility
    }

    /// Model name for diagnostics.
    pub fn model_name(&self) -> &'static str {
        "Market-Correlated Stochastic Recovery"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Independent composite Simpson rule evaluating the law directly, with
    // neither the production expectation transform nor its sampling helper.
    fn dense_mean(mean: f64, vol: f64, rho: f64, z: f64) -> f64 {
        let steps = 40_000;
        let h = 20.0 / f64::from(steps);
        let law = |e: f64| {
            let center = (mean / (1.0 - mean)).ln();
            let shock = rho * z + (1.0 - rho * rho).sqrt() * e;
            let recovery = 1.0 / (1.0 + (-center - vol / (mean * (1.0 - mean)) * shock).exp());
            recovery * (-e * e / 2.0).exp() / (2.0 * std::f64::consts::PI).sqrt()
        };
        let sum: f64 = (1..steps)
            .map(|i| law(-10.0 + f64::from(i) * h) * if i % 2 == 0 { 2.0 } else { 4.0 })
            .sum();
        h / 3.0 * (law(-10.0) + sum + law(10.0))
    }

    #[test]
    fn conditional_and_unconditional_means_match_independent_quadrature() {
        for mean in [0.01, 0.4, 0.5, 0.99] {
            for vol in [0.01, 0.25, 0.5] {
                for rho in [-1.0, -0.4, 0.0, 0.4, 1.0] {
                    let model = CorrelatedRecovery::new(mean, vol, rho).expect("valid parameters");
                    let unconditional = dense_mean(mean, vol, 0.0, 0.0);
                    assert!((model.expected_recovery() - unconditional).abs() < 1e-10);
                    for z in [-2.0, 0.0, 2.0] {
                        let actual = model.conditional_recovery(z).expect("conditional mean");
                        let expected = dense_mean(mean, vol, rho, z);
                        assert!(
                            (actual - expected).abs() < 1e-10,
                            "{mean}/{vol}/{rho}/{z}: {actual} vs {expected}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn conditional_lgd_preserves_the_logistic_tail() {
        // The logit has center 40 and variance scale²(1-rho²). The difference
        // between sigmoid(-x) and exp(-x) is bounded by exp(-2x), so the
        // lognormal moment is a relative oracle to better than 1e-15 here.
        for (scale, rho) in [(1.0_f64, 1.0_f64), (1.0, 0.5), (2.0, 0.5)] {
            let z = 40.0 / (rho * scale);
            let reference = (-40.0 + 0.5 * scale * scale * (1.0 - rho * rho)).exp();
            let model = CorrelatedRecovery::new(0.5, 0.25 * scale, rho).unwrap();
            let spec = RecoverySpec::market_correlated(0.5, 0.25 * scale, rho).unwrap();
            for value in [
                model.conditional_lgd(z).unwrap(),
                model.conditional_recovery(-z).unwrap(),
                spec.build().unwrap().conditional_lgd(z).unwrap(),
            ] {
                assert!((value / reference - 1.0).abs() < 1e-11, "{value}");
            }
        }
    }

    #[test]
    fn loss_scales_the_complementary_tail_before_rounding() {
        let model = CorrelatedRecovery::new(0.5, 0.25, 1.0).unwrap();
        assert_eq!(model.sample_recovery(40.0, 0.0).unwrap(), 1.0);
        let loss = model.sample_loss_amount(1e20, 40.0, 0.0).unwrap();
        assert!((loss - 424.8354255291589).abs() < 1e-11);
        let loss = model.sample_loss_amount(1e300, 800.0, 0.0).unwrap();
        assert!((loss / 3.667874584177687e-48 - 1.0).abs() < 1e-13);
        assert!(model.sample_loss_amount(1.0, 800.0, 0.0).is_err());
        assert_eq!(model.sample_loss_amount(0.0, 800.0, 0.0).unwrap(), 0.0);
    }

    #[test]
    fn samples_use_both_shocks_and_location_is_not_conditional_mean() {
        let model = CorrelatedRecovery::new(0.4, 0.25, 0.4).expect("model");
        assert_eq!(model.sample_recovery(0.0, 0.0).expect("sample"), 0.4);
        assert!((model.conditional_recovery(0.0).expect("mean") - 0.4).abs() > 1e-3);
        for (z, e) in [(-2.0, 1.0), (0.0, -1.0), (2.0, -0.5)] {
            let shock = 0.4 * z + (1.0_f64 - 0.16).sqrt() * e;
            let expected = 1.0 / (1.0 + (-(0.4_f64 / 0.6).ln() - 0.25 / 0.24 * shock).exp());
            assert!((model.sample_recovery(z, e).expect("sample") - expected).abs() < 1e-14);
        }
        let independent = CorrelatedRecovery::new(0.4, 0.25, 0.0).expect("model");
        assert!(independent.has_idiosyncratic_dispersion());
        assert_ne!(
            independent.sample_recovery(0.0, -1.0).expect("sample"),
            independent.sample_recovery(0.0, 1.0).expect("sample")
        );
        assert_eq!(
            independent.conditional_recovery(4.0).expect("mean"),
            independent.expected_recovery()
        );
    }

    #[test]
    fn constant_and_perfect_systematic_cases_are_exact() {
        for (mean, vol) in [(0.0, 0.5), (1.0, 0.5), (0.4, 0.0)] {
            let model = CorrelatedRecovery::new(mean, vol, 0.4).expect("model");
            assert!(!model.is_stochastic());
            assert!(!model.has_idiosyncratic_dispersion());
            assert_eq!(model.expected_recovery(), mean);
            for z in [-100.0, 0.0, 100.0] {
                assert_eq!(model.conditional_recovery(z).expect("mean"), mean);
                assert_eq!(model.sample_recovery(z, -z).expect("sample"), mean);
            }
        }
        for rho in [-1.0, 1.0] {
            let model = CorrelatedRecovery::new(0.4, 0.25, rho).expect("model");
            assert!(!model.has_idiosyncratic_dispersion());
            for z in [-2.0, 0.0, 2.0] {
                assert_eq!(
                    model.conditional_recovery(z).expect("mean"),
                    model.sample_recovery(z, 7.0).expect("sample")
                );
            }
        }
    }

    #[test]
    fn tiny_locations_and_scales_do_not_overflow_or_erase_shocks() {
        for mean in [f64::from_bits(1), f64::MIN_POSITIVE, 0.01, 0.99] {
            let model = CorrelatedRecovery::new(mean, 0.5, 0.4).expect("model");
            assert!(model.expected_recovery().is_finite());
            for z in [-100.0, 0.0, 100.0] {
                assert!((0.0..=1.0).contains(&model.conditional_recovery(z).expect("mean")));
            }
            assert_eq!(model.sample_recovery(0.0, 0.0).expect("sample"), mean);
        }
        let model = CorrelatedRecovery::new(f64::from_bits(1), 0.5, 1.0).expect("model");
        let tiny = f64::from_bits(1);
        let actual = model.sample_recovery(tiny, 0.0).expect("sample");
        assert!(actual >= tiny && actual.is_finite());
    }

    #[test]
    fn nonfinite_factors_are_errors_for_every_model() {
        for model in [
            RecoverySpec::constant(0.4)
                .expect("spec")
                .build()
                .expect("model"),
            RecoverySpec::market_correlated(0.4, 0.25, 0.4)
                .expect("spec")
                .build()
                .expect("model"),
        ] {
            for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
                assert!(model.conditional_recovery(bad).is_err());
                assert!(model.conditional_lgd(bad).is_err());
                assert!(model.sample_recovery(bad, 0.0).is_err());
                assert!(model.sample_recovery(0.0, bad).is_err());
            }
        }
    }

    use crate::correlation::RecoverySpec;
}
