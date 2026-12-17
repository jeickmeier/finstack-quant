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

use finstack_quant_core::math::special_functions::log_norm_cdf;
#[cfg(test)]
use finstack_quant_core::math::special_functions::norm_cdf;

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
    /// `exp(-kappa * dt)`.
    pub(crate) exp_kappa_dt: f64,
    /// `theta * (1 - exp(-kappa * dt))` via `-(-kappa * dt).exp_m1()`.
    pub(crate) immigration: f64,
    /// `0.5 * immigration`.
    pub(crate) half_immigration: f64,
    /// `sigma^2 * integrated_decay`, where `integrated_decay = (1 - exp(-kappa * dt)) / kappa`
    /// (or `dt` when `kappa * dt == 0.0`).
    pub(crate) sigma_sq_integrated_decay: f64,
    /// `integrated_decay.sqrt()`.
    pub(crate) sqrt_integrated_decay: f64,
}

impl QeStepConstants {
    /// Precompute all step-invariant QE constants for `(kappa, theta, sigma, dt)`.
    #[inline]
    pub(crate) fn new(kappa: f64, theta: f64, sigma: f64, dt: f64) -> Self {
        let kappa_dt = kappa * dt;
        let exp_kappa_dt = (-kappa_dt).exp();
        let one_minus_exp = -(-kappa_dt).exp_m1();
        let integrated_decay = if kappa_dt == 0.0 {
            dt
        } else {
            one_minus_exp / kappa
        };
        let immigration = theta * one_minus_exp;
        Self {
            exp_kappa_dt,
            immigration,
            half_immigration: 0.5 * immigration,
            sigma_sq_integrated_decay: sigma * sigma * integrated_decay,
            sqrt_integrated_decay: integrated_decay.sqrt(),
        }
    }
}

/// Test-only convenience wrapper computing conditional moments `(m, s²)`.
#[cfg(test)]
#[inline]
pub(crate) fn qe_conditional_moments(
    v_t: f64,
    kappa: f64,
    theta: f64,
    sigma: f64,
    dt: f64,
) -> (f64, f64) {
    let c = QeStepConstants::new(kappa, theta, sigma, dt);
    let surviving_state = v_t * c.exp_kappa_dt;
    let m = surviving_state + c.immigration;
    let s2 = c.sigma_sq_integrated_decay * (surviving_state + c.half_immigration);
    (m, s2)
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
        sqrt_a: f64,
        /// Squared deterministic component `a·b² = (m - a).max(0.0)`.
        mean_square: f64,
        /// Square root of the scale divided by vol-of-vol before rounding.
        sqrt_a_per_sigma: f64,
    },
    /// Case B: point mass at zero with an exponential positive component.
    Exponential {
        /// Probability of the positive component, retained even when its complement rounds to one.
        positive_mass: f64,
        /// Exponential rate of the positive component.
        beta: f64,
    },
}

impl QeRegime {
    /// Sample `v_{t+Δt}` from this regime given a standard normal shock `z`.
    #[inline]
    pub(crate) fn sample(&self, z: f64) -> finstack_quant_core::Result<f64> {
        if !z.is_finite() {
            return Err(finstack_quant_core::Error::Validation(
                "QE variance shock must be finite".into(),
            ));
        }
        let value = match *self {
            QeRegime::Deterministic { value } => value,
            QeRegime::Quadratic {
                sqrt_a,
                mean_square,
                ..
            } => {
                let base = mean_square.sqrt() + sqrt_a * z;
                base * base
            }
            QeRegime::Exponential {
                positive_mass,
                beta,
            } => {
                let log_tail_ratio = positive_mass.ln() - log_norm_cdf(-z)?;
                log_tail_ratio.max(0.0) / beta
            }
        };
        if !value.is_finite() {
            return Err(finstack_quant_core::Error::Internal(
                "QE variance step overflowed".into(),
            ));
        }
        Ok(value)
    }

    /// Fused variance draw and normalized leverage `A·v_next − log E[exp(A·v_next)]`.
    ///
    /// Computes `mean_square.sqrt()` once in the Quadratic regime, uses
    /// `A·sigma` to retain the centered stochastic term as `sigma -> 0`, and
    /// preserves the exact error precedence (`!value.is_finite()` before pole
    /// checks `g >= 1.0`).
    #[inline]
    pub(crate) fn sample_and_leverage(
        self,
        z: f64,
        a_times_sigma: f64,
        sigma: f64,
    ) -> finstack_quant_core::Result<(f64, f64)> {
        if !z.is_finite() {
            return Err(finstack_quant_core::Error::Validation(
                "QE variance shock must be finite".into(),
            ));
        }
        let pole = || {
            finstack_quant_core::Error::Validation(
                "Heston QE-M conditional stock moment does not exist on this interval".into(),
            )
        };
        let (value, leverage) = match self {
            Self::Deterministic { value } => {
                if !value.is_finite() {
                    return Err(finstack_quant_core::Error::Internal(
                        "QE variance step overflowed".into(),
                    ));
                }
                (value, 0.0)
            }
            Self::Quadratic {
                sqrt_a,
                mean_square,
                sqrt_a_per_sigma,
            } => {
                let sqrt_mean_square = mean_square.sqrt();
                let base = sqrt_mean_square + sqrt_a * z;
                let value = base * base;
                if !value.is_finite() {
                    return Err(finstack_quant_core::Error::Internal(
                        "QE variance step overflowed".into(),
                    ));
                }
                let scaled = a_times_sigma * sqrt_a_per_sigma;
                let scaled_sqrt_a = scaled * sqrt_a;
                let g = 2.0 * scaled_sqrt_a;
                if g >= 1.0 {
                    return Err(pole());
                }
                let loading = scaled * sqrt_mean_square;
                let innovation = scaled_sqrt_a * (z * z - 1.0) + 2.0 * loading * z;
                let centered_moment =
                    2.0 * loading * loading / (1.0 - g) - 0.5 * ((-g).ln_1p() + g);
                (value, innovation - centered_moment)
            }
            Self::Exponential {
                positive_mass,
                beta,
            } => {
                let log_tail_ratio = positive_mass.ln() - log_norm_cdf(-z)?;
                let value = log_tail_ratio.max(0.0) / beta;
                if !value.is_finite() {
                    return Err(finstack_quant_core::Error::Internal(
                        "QE variance step overflowed".into(),
                    ));
                }
                let g = (a_times_sigma / beta) / sigma;
                if g >= 1.0 {
                    return Err(pole());
                }
                // The atom contributes p to the MGF; the positive component
                // contributes (1-p)/(1-g). log1p retains both near zero.
                let leverage = g * (beta * value) - (positive_mass * (g / (1.0 - g))).ln_1p();
                (value, leverage)
            }
        };
        if !leverage.is_finite() {
            return Err(finstack_quant_core::Error::Internal(
                "Heston QE-M normalized leverage is not representable".into(),
            ));
        }
        Ok((value, leverage))
    }

    /// Uncentered reference used by ordinary-parameter independent step tests.
    #[cfg(test)]
    #[inline]
    pub(crate) fn exp_moment(&self, a_coeff: f64) -> Option<f64> {
        match *self {
            QeRegime::Deterministic { value } => {
                let m = (a_coeff * value).exp();
                m.is_finite().then_some(m)
            }
            QeRegime::Quadratic {
                sqrt_a,
                mean_square,
                ..
            } => {
                let a = sqrt_a * sqrt_a;
                let denom = 1.0 - 2.0 * a_coeff * a;
                if denom <= 0.0 {
                    return None;
                }
                let m = (a_coeff * mean_square / denom).exp() / denom.sqrt();
                m.is_finite().then_some(m)
            }
            QeRegime::Exponential {
                positive_mass,
                beta,
            } => {
                if positive_mass == 0.0 {
                    // Degenerate atom at zero: E[exp(A·0)] = 1.
                    return Some(1.0);
                }
                if a_coeff >= beta {
                    return None;
                }
                let m = 1.0 + positive_mass * (a_coeff / (beta - a_coeff));
                m.is_finite().then_some(m)
            }
        }
    }
}

/// Compute the QE regime (Case A / Case B with safeguards) for one variance
/// step from precomputed [`QeStepConstants`].
#[inline]
pub(crate) fn qe_regime_from_constants(
    v_t: f64,
    sigma: f64,
    dt: f64,
    psi_c: f64,
    c: QeStepConstants,
) -> QeRegime {
    let v_t = v_t.max(0.0);
    let surviving_state = v_t * c.exp_kappa_dt;
    let m = surviving_state + c.immigration;

    if m == 0.0 || sigma == 0.0 || dt == 0.0 {
        return QeRegime::Deterministic { value: m };
    }
    let half_weighted = surviving_state + c.half_immigration;
    let s2 = c.sigma_sq_integrated_decay * half_weighted;
    // Case B supports arbitrarily large ψ. Altering ψ changes both the
    // conditional variance and the atom at zero, especially when Feller's
    // condition fails. Divide sequentially to avoid underflow in m².
    let s2_over_m = s2 / m;
    let psi = s2_over_m / m;

    if psi <= psi_c {
        // Rationalized a/m = ψ/[2(1+√(1-ψ/2))] avoids forming b²,
        // which diverges in the deterministic limit. Store a·b² directly
        // so sampling and exponential moments never multiply zero by infinity.
        let sqrt_a_per_sigma = c.sqrt_integrated_decay
            * (half_weighted / m / (2.0 * (1.0 + (1.0 - 0.5 * psi).sqrt()))).sqrt();
        let sqrt_a = sigma * sqrt_a_per_sigma;
        let a = sqrt_a * sqrt_a;
        QeRegime::Quadratic {
            sqrt_a,
            mean_square: (m - a).max(0.0),
            sqrt_a_per_sigma,
        }
    } else {
        // Algebraically β = 2 / (m·(ψ+1)); compute it before p to avoid
        // cancellation in (1-p) for highly concentrated atoms at zero.
        let beta = 2.0 / (s2_over_m + m);
        QeRegime::Exponential {
            positive_mass: m * beta,
            beta,
        }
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
}

/// One QE step of a CIR-type variance process.
///
/// Given current variance `v_t`, mean-reversion parameters `(κ, θ)`,
/// vol-of-variance `σ`, step size `Δt`, a standard normal shock `z`, and
/// the user-facing ψ threshold `psi_c`, returns a non-negative `v_{t+Δt}`
/// using Andersen (2008)'s moment-preserving Case A / Case B switch.
#[inline]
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
    )
    .sample(z)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exponential_regime_rejects_nonfinite_shock() {
        let regime = QeRegime::Exponential {
            positive_mass: 0.8,
            beta: 1.0,
        };
        assert!(regime.sample(f64::NAN).is_err());
    }

    #[test]
    fn rare_exponential_branch_preserves_representable_gaussian_tail() {
        let law = QeRegime::Exponential {
            positive_mass: 1e-20,
            beta: 4.0,
        };
        // P(Z>10)=7.61985302416047e-24, well inside the positive branch.
        assert!(
            (law.sample(10.0).unwrap() - (1e-20_f64 / 7.61985302416047e-24).ln() / 4.0).abs()
                < 1e-13
        );
    }

    #[test]
    fn small_kappa_dt_converges_to_zero_mean_reversion_limit() {
        let (_, s2_exact) = qe_conditional_moments(0.04, 1.0, 0.04, 0.3, 1e-7);
        let (_, s2_taylor) = qe_conditional_moments(0.04, 0.0, 0.04, 0.3, 1e-7);
        assert!(
            (s2_exact - s2_taylor).abs() / s2_taylor.max(1e-20) < 1e-6,
            "near κ≈0 the exact and Taylor s² should agree: exact={s2_exact} taylor={s2_taylor}"
        );
    }

    #[test]
    fn small_positive_mean_reversion_retains_immigration_variance() {
        // Starting at zero does not make the state absorbing when κθ>0.
        // Independent expansions at κΔt=1e-9 give mean θ(x-x²/2) and
        // variance θσ²κΔt²(1-x)/2 to better than 1e-18 relative accuracy.
        let (mean, variance) = qe_conditional_moments(0.0, 1e-9, 0.04, 1.0, 1.0);
        assert!((mean / 3.999_999_998e-11 - 1.0).abs() < 1e-14);
        assert!((variance / 1.999_999_998e-11 - 1.0).abs() < 1e-14);
        let QeRegime::Exponential {
            positive_mass,
            beta,
        } = qe_regime(0.0, 1e-9, 0.04, 1.0, 1.0, 1.5)
        else {
            panic!("positive immigration with high ψ requires a nondegenerate mixture");
        };
        let p = 1.0 - positive_mass;
        assert!(p < 1.0 && p > 0.999_999_999);
        assert!(beta.is_finite() && beta > 0.0);
        assert!(
            qe_regime(0.0, 1e-9, 0.04, 1.0, 1.0, 1.5)
                .sample(8.0)
                .expect("QE sample")
                > 0.0
        );
    }

    #[test]
    fn zero_mean_reversion_has_exact_square_root_diffusion_moments() {
        for theta in [0.0, 0.04, 10.0] {
            let (mean, variance) = qe_conditional_moments(0.03, 0.0, theta, 0.4, 0.5);
            assert_eq!(mean, 0.03);
            assert!((variance - 0.03 * 0.4 * 0.4 * 0.5).abs() < 1e-18);
        }
        assert_eq!(qe_conditional_moments(0.0, 0.0, 0.04, 1.0, 1.0), (0.0, 0.0));
    }

    #[test]
    fn zero_shock_mean_revert_toward_theta() {
        let v_high = qe_step_variance(0.08, 2.0, 0.04, 0.3, 0.1, 0.0, 1.5).expect("QE sample");
        assert!(v_high > 0.04 && v_high < 0.08, "expected mean reversion");

        let v_low = qe_step_variance(0.02, 2.0, 0.04, 0.3, 0.1, 0.0, 1.5).expect("QE sample");
        assert!(v_low > 0.02 && v_low < 0.04, "expected mean reversion");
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
        assert!(v >= 0.0 && v.is_finite());
    }

    #[test]
    fn extreme_psi_uses_case_b() {
        let v = qe_step_variance(0.001, 0.01, 1e-6, 2.0, 1.0, 4.0, 1.5).expect("QE sample");
        assert!(v.is_finite() && v >= 0.0);
    }

    #[test]
    fn high_psi_preserves_both_conditional_moments_and_zero_mass() {
        let (v, kappa, theta, sigma, dt) = (0.0005, 0.5, 0.04, 1.0, 0.5);
        let (mean, variance) = qe_conditional_moments(v, kappa, theta, sigma, dt);
        let psi = variance / mean.powi(2);
        assert!(psi > 10.0);
        let QeRegime::Exponential {
            positive_mass,
            beta,
        } = qe_regime(v, kappa, theta, sigma, dt, 1.5)
        else {
            panic!("high ψ must use the exponential mixture");
        };
        let p = 1.0 - positive_mass;
        let mixture_mean = positive_mass / beta;
        let mixture_variance = (1.0 - p) * (1.0 + p) / beta.powi(2);
        assert!((mixture_mean / mean - 1.0).abs() < 1e-14);
        assert!((mixture_variance / variance - 1.0).abs() < 1e-14);
        assert!((p - (psi - 1.0) / (psi + 1.0)).abs() < 1e-14);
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
    fn nearly_deterministic_quadratic_regime_retains_its_mean_and_exp_moment() {
        for sigma in [1e-80, 1e-160] {
            let regime = qe_regime(0.04, 2.0, 0.04, sigma, 1.0, 1.5);
            for shock in [-8.0, 0.0, 8.0] {
                let sampled = regime.sample(shock).expect("QE sample");
                assert!((sampled - 0.04).abs() < 1e-16, "σ={sigma}, draw={sampled}");
            }
            let moment = regime
                .exp_moment(2.0)
                .expect("finite deterministic-limit moment");
            assert!((moment - 0.08_f64.exp()).abs() < 1e-14);
        }
    }

    #[test]
    fn quadratic_regime_preserves_conditional_moments() {
        let (mean, variance) = qe_conditional_moments(0.05, 2.0, 0.04, 0.3, 0.25);
        let QeRegime::Quadratic {
            sqrt_a,
            mean_square,
            ..
        } = qe_regime(0.05, 2.0, 0.04, 0.3, 0.25, 1.5)
        else {
            panic!("fixture must use the quadratic regime");
        };
        let a = sqrt_a * sqrt_a;
        assert!((a + mean_square - mean).abs() < 1e-16);
        assert!((2.0 * a * a + 4.0 * a * mean_square - variance).abs() < 1e-16);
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

        let (m_target, s2) = qe_conditional_moments(v0, kappa, theta, sigma, dt);
        let n = 200_000usize;

        let mut rng = PhiloxRng::new(0xC0FF_EE01);
        let mut draws = vec![0.0; n];
        rng.fill_std_normals(&mut draws).expect("normal draws");

        let sum: f64 = draws
            .iter()
            .map(|z| qe_step_variance(v0, kappa, theta, sigma, dt, *z, psi_c).expect("QE sample"))
            .sum();
        let mean = sum / n as f64;
        let tol = 4.0 * (s2 / n as f64).sqrt();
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
        let QeRegime::Exponential {
            positive_mass,
            beta,
        } = regime
        else {
            panic!("test parameters must force Case B");
        };
        let p = 1.0 - positive_mass;
        assert!(p < 1.0 && beta > 0.0);

        for z in [-1.0, 0.0, 0.5, 1.0, 2.0, 3.5, 5.0] {
            let u = norm_cdf(z).expect("valid Gaussian variate");
            let v = regime.sample(z).expect("QE sample");
            if u <= p {
                assert_eq!(v, 0.0, "atom at zero for u <= p");
            } else {
                let cdf = p + (1.0 - p) * (1.0 - (-beta * v).exp());
                assert!(
                    (cdf - u).abs() < 1e-12,
                    "Ψ(sample(z)) should equal Φ(z) at z={z}: cdf={cdf}, u={u}"
                );
            }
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
