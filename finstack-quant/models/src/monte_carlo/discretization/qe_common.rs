//! Shared building blocks for Andersen's Quadratic-Exponential (QE) schemes.
//!
//! `QeHeston` (variance leg) and `QeCir` both implement the same one-step
//! transition for a square-root mean-reverting diffusion, differing only in
//! which parameter names they surface and whether they also post-process a
//! correlated spot leg. Previously each module carried its own (slightly
//! divergent) copy of the conditional-moment logic, the ψ safeguards, and
//! the Case A / Case B switch. This module holds the single canonical
//! implementation so the two schemes stay in lock-step.
//!
//! Reference: Andersen, L. (2008). "Simple and efficient simulation of the
//! Heston stochastic volatility model." *Journal of Computational Finance*,
//! 11(3), §3.2.

use finstack_quant_core::math::{scaled::ScaledFloat as Scale, special_functions::log_norm_cdf};
use finstack_quant_core::{Error, Result};

/// Validate a user-supplied ψ_c switch threshold.
///
/// Andersen (2008, §3.2.4) requires ψ_c ∈ \[1, 2\]: Case A's
/// `sqrt(2/ψ·(2/ψ − 1))` is real only for ψ ≤ 2, so a larger ψ_c would let
/// ψ ∈ (2, ψ_c\] reach Case A and produce NaN draws.
pub(crate) fn validate_psi_c(psi_c: f64) -> finstack_quant_core::Result<()> {
    if !(1.0..=2.0).contains(&psi_c) {
        return Err(finstack_quant_core::Error::Validation(format!(
            "QE psi_c must lie in [1, 2] (Andersen 2008, §3.2.4), got {psi_c}"
        )));
    }
    Ok(())
}

/// Precomputed step-invariant constants for one CIR/Heston QE interval.
#[derive(Debug, Clone, Copy)]
pub(crate) struct QeStepConstants {
    decay: Scale,
    immigration: Scale,
    integrated_decay: Scale,
    sigma_sq_integrated_decay: Scale,
    valid: bool,
}

impl QeStepConstants {
    #[inline]
    pub(crate) fn new(kappa: f64, theta: f64, sigma: f64, dt: f64) -> Self {
        let kh = kappa * dt;
        // Do not underflow a detached survival probability before multiplying
        // it by a large starting state. Beyond the exponent range leave the
        // component unresolved rather than turning a positive law absorbing.
        let decay = if kh > 700.0 && kh < 1e8 {
            let power = (-kh * std::f64::consts::LOG2_E).round();
            Scale::normalize(
                (-power).mul_add(std::f64::consts::LN_2, -kh).exp(),
                power as i32,
            )
        } else {
            Scale::new((-kh).exp())
        };
        let (increment, integrated_decay) = if kh < f64::MIN_POSITIVE {
            (Scale::new(kappa).mul_scaled(Scale::new(dt)), Scale::new(dt))
        } else {
            let g = Scale::new(-(-kh).exp_m1());
            (g, g.div_scaled(Scale::new(kappa)))
        };
        Self {
            decay,
            immigration: Scale::new(theta).mul_scaled(increment),
            integrated_decay,
            sigma_sq_integrated_decay: Scale::new(sigma)
                .mul_scaled(Scale::new(sigma))
                .mul_scaled(integrated_decay),
            valid: kappa.is_finite()
                && kappa >= 0.0
                && theta.is_finite()
                && theta >= 0.0
                && sigma.is_finite()
                && sigma >= 0.0
                && dt.is_finite()
                && dt > 0.0,
        }
    }
}

/// Distribution regime of one QE variance step (Andersen 2008, §3.2).
///
/// Exposing the regime (rather than only the sampled draw) lets the spot leg
/// compute the exact conditional moment-generating function
/// `M(A) = E[exp(A·v_{t+Δt}) | v_t]` needed for the martingale-exact `K0*`
/// correction (Andersen 2008, §4.2 / Prop. 8).
#[derive(Debug, Clone, Copy)]
pub(crate) enum QeRegime {
    /// A deterministic transition (zero conditional variance).
    Deterministic {
        /// Conditional mean, including the absorbing zero state.
        value: f64,
    },
    /// Case A (ψ ≤ ψ_c): `v_{t+Δt} = (√mean_square + √a·Z)²`.
    Quadratic {
        /// Positive square root of scale `a = m / (1 + b²)`: `σ · sqrt_a_per_sigma`.
        sqrt_a: Scale,
        /// Squared deterministic component `a·b² = m - a`.
        mean_square: Scale,
        /// Square root of the scale divided by vol-of-vol before rounding.
        sqrt_a_per_sigma: f64,
    },
    /// Case B: point mass at zero with an exponential positive component.
    Exponential {
        /// Probability of the positive component, retained even when its complement rounds to one.
        positive_mass: Scale,
        /// Exponential rate of the positive component.
        beta: Scale,
    },
}

/// Stable log(1+x)-x in the centered moment near the origin.
fn log1pmx(x: f64) -> f64 {
    if x.abs() >= 0.001 {
        return x.ln_1p() - x;
    }
    x * x * (-0.5 + x * (1. / 3. + x * (-0.25 + x * (0.2 - x / 6.))))
}

fn log_positive(value: Scale) -> f64 {
    value.significand().ln() + f64::from(value.exponent()) * std::f64::consts::LN_2
}

fn tilt_denominator(g: Scale, regime: &str) -> Result<Scale> {
    if g.significand() > 0.0 && g.exponent() > 0 {
        return Err(Error::Validation(format!(
            "Heston QE-M conditional stock moment does not exist on this interval ({regime})"
        )));
    }
    Ok(Scale::new(1.0).add_scaled(g.neg_scaled()))
}

impl QeRegime {
    /// Sample the law using only the assigned normal, including at the atom.
    #[inline]
    pub(crate) fn sample(&self, z: f64) -> Result<f64> {
        if !z.is_finite() {
            return Err(Error::Validation("QE variance shock must be finite".into()));
        }
        match *self {
            Self::Deterministic { value } => Ok(value),
            Self::Quadratic {
                sqrt_a,
                mean_square,
                ..
            } => {
                // If the rounded innovation cancels the shift, its product
                // residual still distinguishes a nonzero draw from zero.
                let [product, residual] = sqrt_a.mul_exact(Scale::new(z));
                let base = mean_square.sqrt()?.add_scaled(product).add_scaled(residual);
                base.mul_scaled(base).checked_value()
            }
            Self::Exponential {
                positive_mass,
                beta,
            } => {
                let tail = log_norm_cdf(-z)?;
                let threshold = log_positive(positive_mass);
                if tail >= threshold {
                    return Ok(0.0);
                }
                Scale::new(threshold - tail)
                    .div_scaled(beta)
                    .checked_value()
            }
        }
    }

    /// Uncentered log moment of the selected transition, without exponentiation.
    fn log_moment(self, c: Scale) -> Result<f64> {
        if !c.significand().is_finite() {
            return Err(Error::Validation("invalid QE moment coefficient".into()));
        }
        if c.is_zero() {
            return Ok(0.0);
        }
        match self {
            Self::Deterministic { value } => c.mul_scaled(Scale::new(value)).checked_value(),
            Self::Quadratic {
                sqrt_a,
                mean_square,
                ..
            } => {
                let g = c
                    .mul_scaled(sqrt_a)
                    .mul_scaled(sqrt_a)
                    .mul_scaled(Scale::new(2.0));
                let d = tilt_denominator(g, "quadratic")?;
                let log_d = if g.exponent() > 0 {
                    log_positive(d)
                } else {
                    (-g.to_f64()?).ln_1p()
                };
                c.mul_scaled(mean_square)
                    .div_scaled(d)
                    .add_scaled(Scale::new(-0.5 * log_d))
                    .checked_value()
            }
            Self::Exponential {
                positive_mass,
                beta,
            } => {
                let g = c.div_scaled(beta);
                let d = tilt_denominator(g, "mixture")?;
                let ratio = positive_mass.mul_scaled(g).div_scaled(d).checked_value()?;
                if ratio > -0.5 {
                    Ok(ratio.ln_1p())
                } else {
                    let q = positive_mass.checked_value()?;
                    Ok(((1.0 - q) + positive_mass.div_scaled(d).to_f64()?).ln())
                }
            }
        }
    }

    /// Normalized leverage of the very same draw. Keep A times sigma
    /// together so the leverage survives arbitrarily small positive sigma.
    #[inline]
    pub(crate) fn sample_and_leverage(
        self,
        z: f64,
        a_times_sigma: Scale,
        sigma: f64,
    ) -> Result<(f64, f64)> {
        let value = self.sample(z)?;
        if !a_times_sigma.significand().is_finite() || !sigma.is_finite() || sigma <= 0.0 {
            return Err(Error::Internal("invalid QE-M leverage scale".into()));
        }
        if a_times_sigma.is_zero() {
            return Ok((value, 0.0));
        }
        let leverage = match self {
            Self::Deterministic { .. } => 0.0,
            Self::Quadratic {
                sqrt_a,
                mean_square,
                sqrt_a_per_sigma,
            } => {
                let scaled = a_times_sigma.mul_scaled(Scale::new(sqrt_a_per_sigma));
                let tilt = scaled.mul_scaled(sqrt_a).mul_scaled(Scale::new(2.0));
                let d = tilt_denominator(tilt, "quadratic")?;
                if tilt.exponent() > 1024 {
                    let c = a_times_sigma.div_scaled(Scale::new(sigma));
                    let normalized = c
                        .mul_scaled(Scale::new(value))
                        .add_scaled(Scale::new(-self.log_moment(c)?));
                    return Ok((value, normalized.checked_value()?));
                }
                let g = tilt.to_f64()?;
                let loading = scaled.mul_scaled(mean_square.sqrt()?);
                let innovation = scaled
                    .mul_scaled(sqrt_a)
                    .mul_scaled(
                        Scale::new(z)
                            .mul_scaled(Scale::new(z))
                            .add_scaled(Scale::new(-1.0)),
                    )
                    .add_scaled(
                        loading
                            .mul_scaled(Scale::new(z))
                            .mul_scaled(Scale::new(2.0)),
                    );
                let centered_moment = loading
                    .mul_scaled(loading)
                    .mul_scaled(Scale::new(2.0))
                    .div_scaled(d)
                    .add_scaled(Scale::new(-0.5 * log1pmx(-g)));
                innovation
                    .add_scaled(centered_moment.neg_scaled())
                    .to_f64()?
            }
            Self::Exponential {
                positive_mass,
                beta,
            } => {
                let c = a_times_sigma.div_scaled(Scale::new(sigma));
                let tilt = c.div_scaled(beta);
                if tilt.exponent() <= -3 || tilt.is_zero() {
                    let g = tilt.to_f64()?;
                    let q = positive_mass.to_f64()?;
                    let correction = q * g * g / (1.0 - g) + log1pmx(q * g / (1.0 - g));
                    g * (beta.mul_scaled(Scale::new(value)).to_f64()? - q) - correction
                } else {
                    c.mul_scaled(Scale::new(value)).to_f64()? - self.log_moment(c)?
                }
            }
        };
        if !leverage.is_finite() {
            return Err(Error::Internal(
                "Heston QE-M normalized leverage is not representable".into(),
            ));
        }
        Ok((value, leverage))
    }
}

/// Compute both the sample and moment law from the same interval constants.
#[inline]
pub(crate) fn qe_regime_from_constants(
    v_t: f64,
    sigma: f64,
    dt: f64,
    psi_c: f64,
    c: QeStepConstants,
) -> Result<QeRegime> {
    validate_psi_c(psi_c)?;
    if !c.valid
        || !v_t.is_finite()
        || v_t < 0.0
        || !sigma.is_finite()
        || sigma < 0.0
        || !dt.is_finite()
        || dt <= 0.0
    {
        return Err(Error::Validation(
            "invalid CIR QE state, coefficients or interval".into(),
        ));
    }
    let surviving = Scale::new(v_t).mul_scaled(c.decay);
    let m = surviving.add_scaled(c.immigration);
    if m.is_zero() && v_t > 0.0 {
        return Err(Error::Internal("unresolved positive CIR survival".into()));
    }
    if sigma == 0.0 || m.is_zero() {
        return Ok(QeRegime::Deterministic {
            value: m.checked_value()?,
        });
    }
    let weight = 0.5 + 0.5 * surviving.div_scaled(m).to_f64()?;
    let variance_per_mean = c.sigma_sq_integrated_decay.mul_scaled(Scale::new(weight));
    let psi = variance_per_mean.div_scaled(m);
    if psi.exponent() <= 2 && psi.to_f64()? <= psi_c {
        let root = (1.0 - 0.5 * psi.to_f64()?).sqrt();
        let sqrt_a_per_sigma = c
            .integrated_decay
            .mul_scaled(Scale::new(weight / (2.0 * (1.0 + root))))
            .sqrt()?
            .checked_value()?;
        Ok(QeRegime::Quadratic {
            sqrt_a: Scale::new(sigma).mul_scaled(Scale::new(sqrt_a_per_sigma)),
            mean_square: m.mul_scaled(Scale::new(root)),
            sqrt_a_per_sigma,
        })
    } else {
        let beta = Scale::new(2.0).div_scaled(variance_per_mean.add_scaled(m));
        Ok(QeRegime::Exponential {
            positive_mass: m.mul_scaled(beta),
            beta,
        })
    }
}

/// Test-only helper computing the QE regime directly from raw parameters.
#[cfg(test)]
#[inline]
pub(crate) fn qe_regime(
    v_t: f64,
    kappa: f64,
    theta: f64,
    sigma: f64,
    dt: f64,
    psi_c: f64,
) -> QeRegime {
    qe_regime_from_constants(
        v_t,
        sigma,
        dt,
        psi_c,
        QeStepConstants::new(kappa, theta, sigma, dt),
    )
    .expect("admitted QE inputs")
}

/// One QE step of a CIR-type variance process.
///
/// Given current variance `v_t`, mean-reversion parameters `(κ, θ)`,
/// vol-of-variance `σ`, step size `Δt`, a standard normal shock `z`, and
/// the user-facing ψ threshold `psi_c`, returns a non-negative `v_{t+Δt}`
/// using Andersen (2008)'s moment-preserving Case A / Case B switch.
#[cfg(test)]
pub(crate) fn qe_step_variance(
    v_t: f64,
    kappa: f64,
    theta: f64,
    sigma: f64,
    dt: f64,
    z: f64,
    psi_c: f64,
) -> finstack_quant_core::Result<f64> {
    qe_regime_from_constants(
        v_t,
        sigma,
        dt,
        psi_c,
        QeStepConstants::new(kappa, theta, sigma, dt),
    )?
    .sample(z)
}

#[cfg(test)]
mod tests {
    use super::*;
    // Reference parameters and draws come from the original Andersen (2008)
    // quadratic and atom/exponential expressions. Evaluated outside the tests
    // in Python math with erfc tails and expm1 for tiny decay exponents.

    #[test]
    fn checked_qe_examples_at_the_switch_atom_and_log_moment_pole() {
        // MC-08. With zero reversion, x=sigma=1 and h=1.5 give
        // conditional moments 1 and 1.5 exactly.
        let law = qe_regime(1., 0., 0., 1., 1.5, 1.5);
        assert!(matches!(law, QeRegime::Quadratic { .. }));
        assert!((law.sample(0.).unwrap() - 0.5).abs() < 2e-16);
        assert_eq!(law.sample(-1.).unwrap(), 0.);
        assert!(law.log_moment(Scale::new(1.)).is_err());
        assert_eq!(law.log_moment(Scale::new(0.)).unwrap(), 0.);
        let det = qe_regime(1., 0., 0., 0., 1., 1.5);
        assert_eq!(det.log_moment(Scale::new(1000.)).unwrap(), 1000.);
        let rare = qe_step_variance(0., std::f64::consts::LN_2, 5e-19, 0.2, 1., 8.5, 1.5).unwrap();
        assert!((rare - 0.00935136776).abs() < 1e-11);
        for threshold in [f64::NAN, 0.5, 3.0] {
            assert!(qe_step_variance(0., 1., 0., 0., 1., 0., threshold).is_err());
        }
        assert!(qe_step_variance(-0.01, 1., 0., 0., 1., 0., 1.5).is_err());
        assert!(qe_step_variance(0., 1., 0., 0., 1., f64::NAN, 1.5).is_err());
    }

    #[test]
    fn exponential_regime_rejects_nonfinite_shock() {
        let regime = QeRegime::Exponential {
            positive_mass: Scale::new(0.8),
            beta: Scale::new(1.0),
        };
        assert!(regime.sample(f64::NAN).is_err());
    }

    #[test]
    fn rare_exponential_branch_preserves_representable_gaussian_tail() {
        let law = QeRegime::Exponential {
            positive_mass: Scale::new(1e-20),
            beta: Scale::new(4.0),
        };
        // P(Z>10)=7.61985302416047e-24, well inside the positive branch.
        assert!((law.sample(10.).unwrap() - 1.794895822657887).abs() < 1e-13);
    }

    #[test]
    fn small_kappa_dt_converges_to_zero_mean_reversion_limit() {
        for (kappa, expected) in [(1., 0.04001897366474551), (0., 0.0400189736656942)] {
            let observed = qe_step_variance(0.04, kappa, 0.04, 0.3, 1e-7, 1., 1.5).unwrap();
            assert!((observed - expected).abs() < 1e-16);
        }
    }

    #[test]
    fn small_positive_mean_reversion_retains_immigration_variance() {
        // Starting at zero does not make the state absorbing when κθ>0.
        let QeRegime::Exponential {
            positive_mass,
            beta,
        } = qe_regime(0.0, 1e-9, 0.04, 1.0, 1.0, 1.5)
        else {
            panic!("positive immigration with high ψ requires a nondegenerate mixture");
        };
        assert!((positive_mass.checked_value().unwrap() - 1.599999999872e-10).abs() < 1.6e-24);
        assert!((beta.checked_value().unwrap() - 4.00000000168).abs() < 4e-14);
        let draw = qe_step_variance(0., 1e-9, 0.04, 1., 1., 8., 1.5).unwrap();
        assert!((draw - 3.1143974634769087).abs() < 1e-13);
    }

    #[test]
    fn zero_mean_reversion_has_exact_square_root_diffusion_moments() {
        for theta in [0.0, 0.04, 10.0] {
            let QeRegime::Exponential {
                positive_mass,
                beta,
            } = qe_regime(0.03, 0., theta, 0.4, 0.5, 1.5)
            else {
                panic!("exponential mixture")
            };
            assert!((positive_mass.checked_value().unwrap() - 0.5454545454545454).abs() < 2e-16);
            assert!((beta.checked_value().unwrap() - 18.18181818181818).abs() < 1e-14);
        }
        assert_eq!(qe_step_variance(0., 0., 0.04, 1., 1., 1., 1.5).unwrap(), 0.);
    }

    #[test]
    fn zero_shock_mean_revert_toward_theta() {
        let v_high = qe_step_variance(0.08, 2.0, 0.04, 0.3, 0.1, 0.0, 1.5).expect("QE sample");
        assert!((v_high - 0.07078506105022793).abs() < 1e-15);

        let v_low = qe_step_variance(0.02, 2.0, 0.04, 0.3, 0.1, 0.0, 1.5).expect("QE sample");
        assert!((v_low - 0.021830887576426584).abs() < 1e-15);
    }

    #[test]
    fn variance_stays_non_negative_across_shocks() {
        for z in [-5.0, -3.0, -1.0, 0.0, 1.0, 3.0, 5.0] {
            let v = qe_step_variance(0.04, 2.0, 0.04, 0.8, 0.25, z, 1.5).expect("QE sample");
            assert!(
                v >= 0.0,
                "QE scheme produced negative variance at z={z}: {v}"
            );
        }
    }

    #[test]
    fn small_mean_triggers_case_b_without_panicking() {
        let v = qe_step_variance(0.0, 1.0, 0.0, 0.3, 0.01, -3.0, 1.5).expect("QE sample");
        assert_eq!(v, 0.);
    }

    #[test]
    fn extreme_psi_uses_case_b() {
        let v = qe_step_variance(0.001, 0.01, 1e-6, 2.0, 1.0, 4.0, 1.5).expect("QE sample");
        assert!((v - 5.481810132289383).abs() < 1e-12);
    }

    #[test]
    fn high_psi_preserves_both_conditional_moments_and_zero_mass() {
        let (v, kappa, theta, sigma, dt) = (0.0005, 0.5, 0.04, 1.0, 0.5);
        let QeRegime::Exponential {
            positive_mass,
            beta,
        } = qe_regime(v, kappa, theta, sigma, dt, 1.5)
        else {
            panic!("high ψ must use the exponential mixture");
        };
        assert!((positive_mass.checked_value().unwrap() - 0.077054739452206).abs() < 7e-16);
        assert!((beta.checked_value().unwrap() - 8.341632653118737).abs() < 8e-14);
        assert_eq!(
            qe_step_variance(v, kappa, theta, sigma, dt, 1.2, 1.5).expect("QE sample"),
            0.0
        );
    }

    #[test]
    fn tiny_positive_mean_is_not_replaced_by_an_absorbing_state() {
        let regime = qe_regime(1e-12, 1.0, 1e-12, 1e-6, 0.1, 1.5);
        assert!(regime.sample(1.0).expect("QE sample") > 0.0);
        assert_eq!(
            qe_regime(0.04, 2.0, 0.04, 0.0, 1.0, 1.5)
                .sample(3.0)
                .expect("QE sample"),
            0.04
        );
    }

    #[test]
    fn nearly_deterministic_quadratic_regime_has_no_centered_leverage() {
        for (sigma, a_sigma) in [(1e-80, 2e-80), (1e-160, 2e-160)] {
            let regime = qe_regime(0.04, 2.0, 0.04, sigma, 1., 1.5);
            for shock in [-8.0, 0.0, 8.0] {
                let (sampled, leverage) = regime
                    .sample_and_leverage(shock, Scale::new(a_sigma), sigma)
                    .unwrap();
                assert!((sampled - 0.04).abs() < 1e-16);
                assert!(leverage.abs() < 1e-78);
            }
        }
    }

    #[test]
    fn quadratic_regime_preserves_conditional_moments() {
        let QeRegime::Quadratic {
            sqrt_a,
            mean_square,
            ..
        } = qe_regime(0.05, 2.0, 0.04, 0.3, 0.25, 1.5)
        else {
            panic!("fixture must use the quadratic regime");
        };
        assert!((sqrt_a.checked_value().unwrap() - 0.0618831130693355).abs() < 1e-16);
        assert!((mean_square.checked_value().unwrap() - 0.04223578691397417).abs() < 1e-16);
    }

    /// Monte Carlo moment check: averaging many QE draws should recover the
    /// closed-form conditional mean `m = θ + (v₀ − θ) e^{−κΔt}` within a 4σ
    /// tolerance of the theoretical Monte Carlo standard error. This is the
    /// QE scheme's primary calibration guarantee.
    #[test]
    fn mc_mean_matches_conditional_moment() {
        use crate::monte_carlo::rng::philox::PhiloxRng;
        use crate::monte_carlo::traits::RandomStream;

        let v0 = 0.05;
        let kappa = 2.0;
        let theta = 0.04;
        let sigma = 0.3;
        let dt = 0.25;
        let psi_c = 1.5;

        let m_target = 0.046065306597126335;
        let n = 200_000usize;

        let mut rng = PhiloxRng::with_stream(0xC0FF_EE01, 0);
        let mut draws = vec![0.0; n];
        rng.fill_std_normals(&mut draws).expect("normal draws");

        let values: Vec<_> = draws
            .iter()
            .map(|&z| qe_step_variance(v0, kappa, theta, sigma, dt, z, psi_c).unwrap())
            .collect();
        let mean = finstack_quant_core::math::stats::mean(&values)
            .unwrap()
            .unwrap();
        let tol = 0.00023260293227545312; // Four analytic CIR standard errors.
        assert!(
            (mean - m_target).abs() < tol,
            "MC mean {mean:.6} should match conditional mean {m_target:.6} within {tol:.2e}",
        );
    }

    /// Case B sampling must invert the exact mixture CDF
    /// `Ψ(x) = p + (1−p)(1−e^{−βx})` (Andersen 2008, eqs. (23)–(25)): for
    /// every shock z with `Φ(z) > p`, `Ψ(sample(z)) = Φ(z)`. The previous
    /// implementation used `ln((1−p)/(u−p))/β`, which has the same marginal
    /// law but inverts the z → v coupling (prior fix).
    #[test]
    fn case_b_sample_inverts_exact_mixture_cdf() {
        // Parameters chosen so ψ > ψ_c = 1.5 forces Case B.
        let (v_t, kappa, theta, sigma, dt, psi_c) = (0.0005, 0.5, 0.04, 1.0, 0.5, 1.5);
        let regime = qe_regime(v_t, kappa, theta, sigma, dt, psi_c);
        for (z, expected) in [
            (-1., 0.),
            (0., 0.),
            (0.5, 0.),
            (1., 0.),
            (2., 0.14624776427946107),
            (3.5, 0.6956463251173843),
            (5., 1.4987185010588722),
        ] {
            let draw = regime.sample(z).unwrap();
            assert!((draw - expected).abs() < 1e-12, "z={z}, draw={draw}");
        }
    }

    /// The z → v map must be monotone non-decreasing — larger shocks mean
    /// larger variance draws in both QE branches. The inverted Case B
    /// formula was monotone *decreasing* on the exponential branch.
    #[test]
    fn case_b_sample_is_monotone_in_z() {
        let (v_t, kappa, theta, sigma, dt, psi_c) = (0.0005, 0.5, 0.04, 1.0, 0.5, 1.5);
        let regime = qe_regime(v_t, kappa, theta, sigma, dt, psi_c);
        let mut prev = f64::NEG_INFINITY;
        let mut z = -4.0;
        while z <= 8.5 {
            let v = regime.sample(z).expect("QE sample");
            assert!(
                v >= prev,
                "Case B draw must be non-decreasing in z: v({z})={v} < {prev}"
            );
            assert!(v.is_finite());
            prev = v;
            z += 0.05;
        }
    }

    #[test]
    fn heston_and_cir_variance_paths_agree_exactly() {
        use crate::monte_carlo::discretization::{qe_cir::QeCir, qe_heston::QeHeston};
        use crate::monte_carlo::process::cir::{CirParams, CirProcess};
        use crate::monte_carlo::process::heston::{HestonProcess, HestonProcessParams};
        use crate::monte_carlo::traits::Discretization;

        let theta = 0.04;
        let cir = QeCir::new();
        let heston = QeHeston::new();
        let variance_shocks = [3.1, 0.2, -2.5, -1.0, -0.1, 0.0, 1.3];
        let spot_shocks = [-0.3, 0.75, 0.6, 1.1, 0.4, -0.5, 0.8];
        for (v0, kappa, sigma, dt, quadratic) in
            [(0.05, 1.5, 0.6, 0.1, true), (0.0005, 0.5, 1.0, 0.5, false)]
        {
            let initial = qe_regime(v0, kappa, theta, sigma, dt, 1.5);
            assert!(matches!(
                (initial, quadratic),
                (QeRegime::Quadratic { .. }, true) | (QeRegime::Exponential { .. }, false)
            ));
            let cir_process = CirProcess::new(CirParams::new(kappa, theta, sigma).unwrap());
            let heston_process = HestonProcess::new(
                HestonProcessParams::new(0.03, 0.01, kappa, theta, sigma, -0.7, v0).unwrap(),
            );
            let mut x = [v0];
            let mut spot_and_variance = [100.0, v0];
            for (i, (z_v, z_s)) in variance_shocks.into_iter().zip(spot_shocks).enumerate() {
                let t = i as f64 * dt;
                cir.step(&cir_process, t, dt, &mut x, &[z_v], &mut [])
                    .unwrap();
                heston
                    .step(
                        &heston_process,
                        t,
                        dt,
                        &mut spot_and_variance,
                        &[z_s, z_v],
                        &mut [],
                    )
                    .unwrap();
                assert_eq!(
                    x[0].to_bits(),
                    spot_and_variance[1].to_bits(),
                    "initial regime {initial:?}, step {i}, variance shock {z_v}"
                );
            }
        }
    }
}
