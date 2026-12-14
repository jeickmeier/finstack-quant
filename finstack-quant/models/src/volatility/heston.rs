//! Heston (1993) stochastic volatility model.
//!
//! Implements the Heston model for European option pricing and global
//! calibration to market-implied volatilities. Uses the Gil-Pelaez / P1-P2
//! Fourier inversion with the "Little Heston Trap" formulation from
//! Albrecher et al. (2007) for numerical stability.
//!
//! # Mathematical Foundation
//!
//! The Heston model describes the joint dynamics of an asset price and its
//! instantaneous variance:
//!
//! ```text
//! dS = (r - q) S dt + √v S dW₁
//! dv = κ(θ - v) dt + σ√v dW₂
//! E[dW₁ dW₂] = ρ dt
//!
//! where:
//!   S = asset price
//!   v = instantaneous variance
//!   κ = mean reversion speed of variance
//!   θ = long-run variance level
//!   σ = volatility of variance (vol-of-vol)
//!   ρ = correlation between asset and variance processes
//! ```
//!
//! # Parameters
//!
//! | Parameter | Symbol | Range | Market Role |
//! |-----------|--------|-------|-------------|
//! | v0 | v₀ | ≥ 0 | Initial variance |
//! | kappa | κ | > 0 | Mean reversion speed |
//! | theta | θ | > 0 | Long-run variance |
//! | vol_of_vol | σ | ≥ 0 | Vol-of-vol (smile curvature) |
//! | rho | ρ | (-1, 1) | Skew direction |
//!
//! # Feller Condition
//!
//! The condition 2κθ > σ² ensures the variance process remains strictly
//! positive. When violated, the process can hit zero, potentially causing
//! numerical instability. The constructor warns but does not reject.
//!
//! # References
//!
//! - Heston, S. L. (1993). "A Closed-Form Solution for Options with Stochastic
//!   Volatility with Applications to Bond and Currency Options."
//!   *Review of Financial Studies*, 6(2), 327-343. `docs/REFERENCES.md#heston-1993`
//!
//! - Albrecher, H., Mayer, P., Schoutens, W., & Tistaert, J. (2007).
//!   "The Little Heston Trap." *Wilmott Magazine*, January 2007. `docs/REFERENCES.md#albrecher-2007-little-heston-trap`
//! - Gatheral, J. (2006). *The Volatility Surface: A Practitioner's Guide*.
//!   Wiley Finance. `docs/REFERENCES.md#gatheral-volatility-surface`
//! - Kahl, C., & Jäckel, P. (2005). "Not-so-complex logarithms in the Heston
//!   model." *Wilmott Magazine*, September 2005. (Characteristic-function
//!   tail decay rate used for the quadrature truncation bound.)

use num_complex::Complex64;

use crate::fourier::numerical;
use finstack_quant_core::Result;

/// Heston stochastic volatility model parameters.
///
/// # Examples
///
/// ```rust,no_run
/// use finstack_quant_models::volatility::heston::HestonParams;
///
/// let params = HestonParams::new(0.04, 2.0, 0.04, 0.3, -0.5).unwrap();
/// assert!(params.satisfies_feller());
///
/// use finstack_quant_models::types::{OptionContractParams, OptionType};
/// let contract = OptionContractParams {
///     spot: 100.0, strike: 100.0, rate: 0.05, dividend_yield: 0.0,
///     time_to_expiry: 1.0, option_type: OptionType::Call,
/// };
/// let call = finstack_quant_models::closed_form::heston_price(
///     &contract, &params,
/// ).expect("checked Heston price");
/// assert!(call > 0.0 && call < 100.0);
/// ```
#[derive(
    Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema,
)]
#[serde(try_from = "RawHestonParams")]
pub struct HestonParams {
    /// Initial variance (v₀ ≥ 0).
    pub v0: f64,
    /// Mean reversion speed (κ > 0).
    pub kappa: f64,
    /// Long-run variance (θ > 0).
    pub theta: f64,
    /// Vol-of-vol (σ ≥ 0).
    pub vol_of_vol: f64,
    /// Correlation between spot and variance (-1 < ρ < 1).
    pub rho: f64,
}

impl Default for HestonParams {
    fn default() -> Self {
        Self {
            v0: 0.04,
            kappa: 2.0,
            theta: 0.04,
            vol_of_vol: 0.3,
            rho: -0.5,
        }
    }
}

/// Raw deserialization state of [`HestonParams`].
///
/// Mirrors the current serialized field layout; conversion runs
/// [`HestonParams::new`] validation and rejects unknown fields.
#[derive(Debug, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
struct RawHestonParams {
    /// Initial variance.
    v0: f64,
    /// Mean reversion speed.
    kappa: f64,
    /// Long-run variance.
    theta: f64,
    /// Vol-of-vol.
    vol_of_vol: f64,
    /// Spot-variance correlation.
    rho: f64,
}

impl TryFrom<RawHestonParams> for HestonParams {
    type Error = finstack_quant_core::Error;

    fn try_from(raw: RawHestonParams) -> finstack_quant_core::Result<Self> {
        Self::new(raw.v0, raw.kappa, raw.theta, raw.vol_of_vol, raw.rho)
    }
}

impl HestonParams {
    /// Construct validated Heston parameters.
    ///
    /// # Arguments
    ///
    /// * `v0` - Non-negative initial variance level.
    /// * `kappa` - Positive annual mean-reversion speed of variance.
    /// * `theta` - Positive long-run variance level.
    /// * `vol_of_vol` - Non-negative annualized volatility of variance, zero for deterministic variance.
    /// * `rho` - Instantaneous spot-variance correlation in the open interval
    ///   `(-1, 1)`.
    ///
    /// # Errors
    ///
    /// Returns an error if:
    /// - `v0 < 0` or non-finite
    /// - `kappa <= 0` or non-finite
    /// - `theta <= 0` or non-finite
    /// - `vol_of_vol < 0` or non-finite
    /// - `rho` not in `(-1, 1)` or non-finite
    ///
    /// # Feller Condition
    ///
    /// If 2κθ ≤ σ², a warning is emitted (but the parameters are still accepted).
    pub fn new(
        v0: f64,
        kappa: f64,
        theta: f64,
        vol_of_vol: f64,
        rho: f64,
    ) -> finstack_quant_core::Result<Self> {
        let params = Self {
            v0,
            kappa,
            theta,
            vol_of_vol,
            rho,
        };
        params.validate()?;

        if !params.satisfies_feller() {
            tracing::warn!(
                v0 = v0,
                kappa = kappa,
                theta = theta,
                vol_of_vol = vol_of_vol,
                rho = rho,
                feller_lhs = 2.0 * kappa * theta,
                feller_rhs = vol_of_vol * vol_of_vol,
                "Heston Feller condition violated (2*kappa*theta <= vol_of_vol^2). \
                 Variance process can reach zero. This is acceptable for Fourier pricing \
                 but may cause issues in Monte Carlo simulation.",
            );
        }

        Ok(params)
    }

    /// Check the parameter domains that [`Self::new`] enforces.
    ///
    /// The fields are public, so a value built as a struct literal skips
    /// [`Self::new`]; callers that accept such values run this before use.
    /// Unlike [`Self::new`] it logs no Feller warning.
    ///
    /// # Errors
    ///
    /// Returns [`finstack_quant_core::Error::Validation`] under the conditions
    /// listed on [`Self::new`].
    pub fn validate(&self) -> finstack_quant_core::Result<()> {
        let Self {
            v0,
            kappa,
            theta,
            vol_of_vol,
            rho,
        } = *self;
        if v0 < 0.0 || !v0.is_finite() {
            return Err(finstack_quant_core::Error::Validation(format!(
                "Heston v0 (initial variance) must be non-negative, got {v0}"
            )));
        }
        if kappa <= 0.0 || !kappa.is_finite() {
            return Err(finstack_quant_core::Error::Validation(format!(
                "Heston kappa (mean reversion) must be positive, got {kappa}"
            )));
        }
        if theta <= 0.0 || !theta.is_finite() {
            return Err(finstack_quant_core::Error::Validation(format!(
                "Heston theta (long-run variance) must be positive, got {theta}"
            )));
        }
        if vol_of_vol < 0.0 || !vol_of_vol.is_finite() {
            return Err(finstack_quant_core::Error::Validation(format!(
                "Heston vol_of_vol (vol-of-vol) must be non-negative, got {vol_of_vol}"
            )));
        }
        if rho <= -1.0 || rho >= 1.0 || !rho.is_finite() {
            return Err(finstack_quant_core::Error::Validation(format!(
                "Heston rho (correlation) must be in (-1, 1), got {rho}"
            )));
        }

        Ok(())
    }

    /// Check whether the inclusive Feller condition (2κθ ≥ σ²) is satisfied.
    ///
    /// At equality the CIR variance boundary remains unattainable. When the
    /// condition is violated, variance can reach zero, which causes numerical
    /// issues in Monte Carlo simulation (though Fourier pricing remains valid).
    #[must_use]
    pub fn satisfies_feller(&self) -> bool {
        crate::monte_carlo::process::heston::satisfies_feller(
            self.kappa,
            self.theta,
            self.vol_of_vol,
        )
    }

    /// Return deterministic average variance over `[0, t]`.
    ///
    /// This integrates the mean variance path
    /// `E[v_s] = theta + (v0 - theta) exp(-kappa s)`. A Taylor branch handles
    /// `kappa * t` near zero; non-positive `t` returns the initial variance.
    ///
    /// # Arguments
    ///
    /// * `t` - Time horizon in years.
    #[must_use]
    pub fn deterministic_avg_variance(&self, t: f64) -> f64 {
        if t <= 0.0 {
            return self.v0;
        }
        let kt = self.kappa * t;
        let mean_weight = if kt < 1e-4 {
            kt * (0.5 + kt * (-1.0 / 6.0 + kt / 24.0))
        } else {
            1.0 + (-kt).exp_m1() / kt
        };
        // Evaluate both weights directly; either component can dominate.
        let initial_weight = if kt == 0.0 { 1.0 } else { -(-kt).exp_m1() / kt };
        self.theta * mean_weight + self.v0 * initial_weight
    }
}

/// The two normalized transforms used in Heston probability inversion.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Contour {
    Share,
    Cash,
}

impl Contour {
    pub(crate) fn drift(self, p: &HestonParams) -> f64 {
        match self {
            Self::Share => (-p.rho).mul_add(p.vol_of_vol, p.kappa),
            Self::Cash => p.kappa,
        }
    }
}

/// Return J = (1 - exp(-dT))/d and T-J. The latter controls the affine
/// constant at short horizons and must retain its O(T²) leading term.
fn decay_integrals(d: Complex64, t: f64) -> (Complex64, Complex64) {
    let x = d * t;
    if x.norm_sqr() < 1e-6 {
        let gap =
            x * t * (0.5 - x * (1.0 / 6.0 - x * (1.0 / 24.0 - x * (1.0 / 120.0 - x / 720.0))));
        (t - gap, gap)
    } else {
        let j = (1.0 - (-x).exp()) / d;
        (j, t - j)
    }
}

/// Normalized affine logarithm on the cash or share contour. The price
/// driver validates the model and maturity once before sampling the grid.
pub(crate) fn heston_log_cf(
    contour: Contour,
    u: f64,
    t: f64,
    p: &HestonParams,
) -> Result<Complex64> {
    if !u.is_finite() || !t.is_finite() || t < 0.0 {
        return Err(numerical("Heston frequency or horizon is invalid"));
    }
    if u == 0.0 || t == 0.0 {
        return Ok(Complex64::default());
    }
    let sigma = p.vol_of_vol;
    let sign = match contour {
        Contour::Share => 1.0,
        Contour::Cash => -1.0,
    };
    let q = Complex64::new(-u * u, sign * u);
    if sigma == 0.0 {
        let log = q * (0.5 * t * p.deterministic_avg_variance(t));
        return if log.is_finite() {
            Ok(log)
        } else {
            Err(numerical(
                "Heston deterministic log transform is unrepresentable",
            ))
        };
    }
    let b = contour.drift(p);
    let su = sigma * u;
    let beta = Complex64::new(b, -p.rho * su);
    // Scale the discriminant before squaring. Its real part is a sum of
    // nonnegative terms even when the share drift is zero or negative.
    let scale = b.abs().max(su.abs()).max(sigma * u.abs().sqrt());
    let x = b / scale;
    let y = su / scale;
    let d = Complex64::new(
        x * x + (1.0 - p.rho) * (1.0 + p.rho) * y * y,
        -2.0 * x * p.rho * y - sign * (sigma / scale) * y,
    )
    .sqrt()
        * scale;
    if !d.is_finite() || d.re <= 0.0 {
        return Err(numerical(format!(
            "Heston {contour:?} root unresolved at u={u}"
        )));
    }
    // Near the negative-drift share origin, factor exp(-dT) out of Z.
    // This replaces d by -d in J and cancels the corresponding linear
    // term in Log(Z) analytically. With Re(dT) < 1/2, |Im(dT)| < 1/2
    // too, so the factor stays on the same logarithm branch.
    let factor_decay = b < 0.0 && d.re * t < 0.5;
    let d = if factor_decay { -d } else { d };
    // (beta-d)(beta+d) = sigma² Q. Rationalize the cancelling factor.
    let (difference_over_sigma_sq, sum) = if b >= 0.0 || factor_decay {
        (q / (beta + d), beta + d)
    } else {
        let diff = beta - d;
        (diff / sigma / sigma, q / diff * sigma * sigma)
    };
    let (j, gap) = decay_integrals(d, t);
    let scaled_w = 0.5 * difference_over_sigma_sq * j;
    let w = scaled_w * sigma * sigma;
    let z = if w.re < -0.5 {
        (-d * t).exp() + 0.5 * sum * j
    } else {
        1.0 + w
    };
    // A = kappa theta [(beta-d)T - 2 Log(Z)] / sigma². Preserve the
    // difference W-Log(1+W) as both time and vol-of-vol approach zero.
    let affine = if w.norm_sqr() < 1e-6 {
        let remainder = w * (0.5 - w * (1.0 / 3.0 - w * (0.25 - w * (0.2 - w / 6.0))));
        difference_over_sigma_sq * gap + 2.0 * scaled_w * remainder
    } else {
        difference_over_sigma_sq * t - 2.0 * z.ln() / sigma / sigma
    };
    let log = affine * p.kappa * p.theta + 0.5 * q * j / z * p.v0;
    if !log.is_finite() || log.re > 0.0 {
        return Err(numerical(format!(
            "Heston {contour:?} log transform unresolved at u={u}, T={t}"
        )));
    }
    Ok(log)
}

/// Independent Black-Scholes reference for the deterministic-variance limit.
#[cfg(test)]
fn bs_reference(spot: f64, strike: f64, r: f64, q: f64, t: f64, vol: f64, is_call: bool) -> f64 {
    use finstack_quant_core::math::special_functions::norm_cdf;

    if vol <= 0.0 || t <= 0.0 {
        return if is_call {
            (spot * (-q * t).exp() - strike * (-r * t).exp()).max(0.0)
        } else {
            (strike * (-r * t).exp() - spot * (-q * t).exp()).max(0.0)
        };
    }

    let sqrt_t = t.sqrt();
    // d1/d2 intentionally inline: In finstack_quant_core, cannot import from valuations
    let d1 = ((spot / strike).ln() + (r - q + 0.5 * vol * vol) * t) / (vol * sqrt_t);
    let d2 = d1 - vol * sqrt_t;

    let call = spot * (-q * t).exp() * norm_cdf(d1).expect("valid Gaussian variate")
        - strike * (-r * t).exp() * norm_cdf(d2).expect("valid Gaussian variate");

    if is_call {
        call.max(0.0)
    } else {
        (call - spot * (-q * t).exp() + strike * (-r * t).exp()).max(0.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn heston_params_validation() {
        assert!(HestonParams::new(0.04, 2.0, 0.04, 0.3, -0.5).is_ok());
        assert!(HestonParams::new(0.0, 2.0, 0.04, 0.3, -0.5).is_ok()); // v0 = 0
        assert!(HestonParams::new(-0.01, 2.0, 0.04, 0.3, -0.5).is_err()); // v0 < 0
        assert!(HestonParams::new(0.04, 0.0, 0.04, 0.3, -0.5).is_err()); // kappa = 0
        assert!(HestonParams::new(0.04, 2.0, 0.0, 0.3, -0.5).is_err()); // theta = 0
        assert!(HestonParams::new(0.04, 2.0, 0.04, 0.0, -0.5).is_ok()); // vol_of_vol = 0
        assert!(HestonParams::new(0.04, 2.0, 0.04, 0.3, -1.0).is_err()); // rho = -1
        assert!(HestonParams::new(0.04, 2.0, 0.04, 0.3, 1.0).is_err()); // rho = 1
    }

    #[test]
    fn feller_condition() {
        // Satisfies: 2*2*0.04 = 0.16 > 0.09 = 0.3²
        let p = HestonParams::new(0.04, 2.0, 0.04, 0.3, -0.5).expect("valid");
        assert!(p.satisfies_feller());

        // Violates: 2*0.5*0.04 = 0.04 < 0.25 = 0.5²
        let p2 = HestonParams::new(0.04, 0.5, 0.04, 0.5, -0.5).expect("valid");
        assert!(!p2.satisfies_feller());
    }

    #[test]
    fn call_price_positive_and_bounded() {
        let p = HestonParams::new(0.04, 2.0, 0.04, 0.3, -0.5).expect("valid");
        let call = {
            let dynamics = &crate::monte_carlo::process::heston::HestonProcessParams {
                r: 0.05,
                q: 0.0,
                model: p,
            };
            crate::closed_form::heston_price(
                &crate::types::OptionContractParams {
                    spot: 100.0,
                    strike: 100.0,
                    rate: dynamics.r,
                    dividend_yield: dynamics.q,
                    time_to_expiry: 1.0,
                    option_type: crate::types::OptionType::Call,
                },
                &dynamics.model,
            )
        }
        .expect("checked Heston price");
        assert!(call > 0.0, "Call should be positive, got {call}");
        assert!(call < 100.0, "Call should be < spot, got {call}");
    }

    #[test]
    fn put_call_parity() {
        let model = HestonParams::new(0.04, 2.0, 0.04, 0.3, -0.7).unwrap();
        let contract = crate::types::OptionContractParams {
            spot: 100.0,
            strike: 100.0,
            rate: 0.05,
            dividend_yield: 0.02,
            time_to_expiry: 1.0,
            option_type: crate::types::OptionType::Call,
        };
        let call = crate::closed_form::heston_price(&contract, &model).unwrap();
        let put = crate::closed_form::heston_price(
            &crate::types::OptionContractParams {
                option_type: crate::types::OptionType::Put,
                ..contract
            },
            &model,
        )
        .unwrap();
        let parity = contract.spot * (-contract.dividend_yield).exp()
            - contract.strike * (-contract.rate).exp();
        assert!((call - put - parity).abs() < 1e-12);
    }

    #[test]
    fn moneyness_ordering() {
        let p = HestonParams::new(0.04, 2.0, 0.04, 0.3, -0.5).expect("valid");
        let itm = {
            let dynamics = &crate::monte_carlo::process::heston::HestonProcessParams {
                r: 0.05,
                q: 0.0,
                model: p,
            };
            crate::closed_form::heston_price(
                &crate::types::OptionContractParams {
                    spot: 100.0,
                    strike: 90.0,
                    rate: dynamics.r,
                    dividend_yield: dynamics.q,
                    time_to_expiry: 1.0,
                    option_type: crate::types::OptionType::Call,
                },
                &dynamics.model,
            )
        }
        .expect("checked Heston price");
        let atm = {
            let dynamics = &crate::monte_carlo::process::heston::HestonProcessParams {
                r: 0.05,
                q: 0.0,
                model: p,
            };
            crate::closed_form::heston_price(
                &crate::types::OptionContractParams {
                    spot: 100.0,
                    strike: 100.0,
                    rate: dynamics.r,
                    dividend_yield: dynamics.q,
                    time_to_expiry: 1.0,
                    option_type: crate::types::OptionType::Call,
                },
                &dynamics.model,
            )
        }
        .expect("checked Heston price");
        let otm = {
            let dynamics = &crate::monte_carlo::process::heston::HestonProcessParams {
                r: 0.05,
                q: 0.0,
                model: p,
            };
            crate::closed_form::heston_price(
                &crate::types::OptionContractParams {
                    spot: 100.0,
                    strike: 110.0,
                    rate: dynamics.r,
                    dividend_yield: dynamics.q,
                    time_to_expiry: 1.0,
                    option_type: crate::types::OptionType::Call,
                },
                &dynamics.model,
            )
        }
        .expect("checked Heston price");

        assert!(itm > atm, "ITM > ATM: {itm:.4} vs {atm:.4}");
        assert!(atm > otm, "ATM > OTM: {atm:.4} vs {otm:.4}");
    }

    #[test]
    fn black_scholes_limit() {
        let vol = 0.2;
        let var = vol * vol;
        // vol_of_vol → 0: Heston degenerates to Black-Scholes
        let p = HestonParams::new(var, 2.0, var, 1e-12, 0.0).expect("valid");
        let heston = {
            let dynamics = &crate::monte_carlo::process::heston::HestonProcessParams {
                r: 0.05,
                q: 0.0,
                model: p,
            };
            crate::closed_form::heston_price(
                &crate::types::OptionContractParams {
                    spot: 100.0,
                    strike: 100.0,
                    rate: dynamics.r,
                    dividend_yield: dynamics.q,
                    time_to_expiry: 1.0,
                    option_type: crate::types::OptionType::Call,
                },
                &dynamics.model,
            )
        }
        .expect("checked Heston price");
        let bs = bs_reference(100.0, 100.0, 0.05, 0.0, 1.0, vol, true);

        assert!(
            (heston - bs).abs() < 0.01,
            "Heston → BS limit: Heston={heston:.4}, BS={bs:.4}"
        );
    }

    #[test]
    fn sigma_v_zero_limit_uses_time_averaged_variance() {
        // v0 ≠ θ: the σ_v → 0 limit is the time-averaged deterministic CIR
        // variance, NOT v0. v̄ = θ + (v0−θ)(1−e^{−κT})/(κT).
        let v0 = 0.01;
        let theta = 0.09;
        let kappa = 2.0;
        let t = 1.0;
        let p = HestonParams::new(v0, kappa, theta, 1e-12, 0.0).expect("valid");

        // Closed form
        let v_bar = theta + (v0 - theta) * (1.0 - (-kappa * t).exp()) / (kappa * t);
        assert!(
            (v_bar - 0.0554134).abs() < 1e-6,
            "expected v̄ ≈ 0.0554, got {v_bar:.6}"
        );

        // Brute-force average of the deterministic variance path
        // v(s) = θ + (v0−θ)e^{−κs} via fine trapezoidal integration.
        let n = 100_000;
        let h = t / n as f64;
        let v = |s: f64| theta + (v0 - theta) * (-kappa * s).exp();
        let mut integral = 0.0;
        for j in 0..n {
            integral += 0.5 * (v(j as f64 * h) + v((j + 1) as f64 * h)) * h;
        }
        let v_bar_numeric = integral / t;
        assert!(
            (v_bar - v_bar_numeric).abs() < 1e-9,
            "closed form v̄={v_bar:.10} vs brute force {v_bar_numeric:.10}"
        );

        // The limiting price must match Black-Scholes at σ = √v̄ (≈ 23.5%),
        // not at √v0 = 10%.
        let heston = {
            let dynamics = &crate::monte_carlo::process::heston::HestonProcessParams {
                r: 0.05,
                q: 0.0,
                model: p,
            };
            crate::closed_form::heston_price(
                &crate::types::OptionContractParams {
                    spot: 100.0,
                    strike: 100.0,
                    rate: dynamics.r,
                    dividend_yield: dynamics.q,
                    time_to_expiry: t,
                    option_type: crate::types::OptionType::Call,
                },
                &dynamics.model,
            )
        }
        .expect("checked Heston price");
        let bs_avg = bs_reference(100.0, 100.0, 0.05, 0.0, t, v_bar.sqrt(), true);
        let bs_v0 = bs_reference(100.0, 100.0, 0.05, 0.0, t, v0.sqrt(), true);
        assert!(
            (heston - bs_avg).abs() < 1e-10,
            "limit should use √v̄: heston={heston:.6}, bs(√v̄)={bs_avg:.6}"
        );
        assert!(
            (heston - bs_v0).abs() > 1.0,
            "limit must not collapse to √v0: heston={heston:.6}, bs(√v0)={bs_v0:.6}"
        );
    }

    #[test]
    fn unresolved_time_value_is_an_error_on_both_payoff_sides() {
        let model = HestonParams::new(0.04, 2.0, 0.04, 0.3, -0.5).unwrap();
        for option_type in [
            crate::types::OptionType::Call,
            crate::types::OptionType::Put,
        ] {
            let contract = crate::types::OptionContractParams {
                spot: 100.0,
                strike: 300.0,
                rate: 0.05,
                dividend_yield: 0.0,
                time_to_expiry: 0.5,
                option_type,
            };
            assert!(crate::closed_form::heston_price(&contract, &model).is_err());
        }
    }

    #[test]
    fn heston_params_serde_validates_on_deserialize() {
        // Valid JSON round-trips.
        let p = HestonParams::new(0.04, 2.0, 0.04, 0.3, -0.5).expect("valid");
        let json = serde_json::to_string(&p).expect("serialize");
        let back: HestonParams = serde_json::from_str(&json).expect("round-trip");
        assert_eq!(p, back);

        // Out-of-range rho rejected.
        let bad = r#"{"v0":0.04,"kappa":2.0,"theta":0.04,"vol_of_vol":0.3,"rho":1.5}"#;
        assert!(serde_json::from_str::<HestonParams>(bad).is_err());

        // Unknown field rejected.
        let unknown =
            r#"{"v0":0.04,"kappa":2.0,"theta":0.04,"vol_of_vol":0.3,"rho":-0.5,"extra":1.0}"#;
        assert!(serde_json::from_str::<HestonParams>(unknown).is_err());
    }

    #[test]
    fn expired_option() {
        let model = HestonParams::new(0.04, 2.0, 0.04, 0.3, -0.5).unwrap();
        use crate::types::OptionType::{Call, Put};
        for (option_type, strike, expected) in
            [(Call, 90.0, 10.0), (Call, 110.0, 0.0), (Put, 110.0, 10.0)]
        {
            let contract = crate::types::OptionContractParams {
                spot: 100.0,
                strike,
                rate: 0.05,
                dividend_yield: 0.0,
                time_to_expiry: 0.0,
                option_type,
            };
            assert_eq!(
                crate::closed_form::heston_price(&contract, &model).unwrap(),
                expected
            );
        }
    }

    #[test]
    fn invalid_inputs_return_errors() {
        let p = HestonParams::new(0.04, 2.0, 0.04, 0.3, -0.5).expect("valid");
        let price = {
            let dynamics = &crate::monte_carlo::process::heston::HestonProcessParams {
                r: 0.05,
                q: 0.0,
                model: p,
            };
            crate::closed_form::heston_price(
                &crate::types::OptionContractParams {
                    spot: 100.0,
                    strike: 0.0,
                    rate: dynamics.r,
                    dividend_yield: dynamics.q,
                    time_to_expiry: 1.0,
                    option_type: crate::types::OptionType::Call,
                },
                &dynamics.model,
            )
        };
        assert!(price.is_err());
    }

    #[test]
    fn normalized_transform_matches_independent_riccati_solution() {
        let model = HestonParams::new(0.04, 1.2, 0.07, 0.8, -0.65).unwrap();
        for (side, reference) in [
            (
                Contour::Share,
                Complex64::new(0.838316830407, 0.126196705081),
            ),
            (
                Contour::Cash,
                Complex64::new(0.782882070479, 0.019203976927),
            ),
        ] {
            let log = heston_log_cf(side, 2.5, 1.7, &model).unwrap();
            assert!((log.exp() - reference).norm() < 1e-12);
            assert_eq!(log.conj(), heston_log_cf(side, -2.5, 1.7, &model).unwrap());
            assert_eq!(
                heston_log_cf(side, 0.0, 1.7, &model).unwrap(),
                Complex64::default()
            );
        }
    }

    #[test]
    fn share_origin_and_scaled_short_time_survive_cancellation() {
        let model = HestonParams::new(0.04, 0.125, 1.0, 0.5, 0.5).unwrap();
        let log = heston_log_cf(Contour::Share, 1e-12, 1.0, &model).unwrap();
        assert!((log.im - 5.39e-14).abs() < 1e-16);
        let model = HestonParams::new(1.0, 1.0, 2.0_f64.powi(200), 1.0, 0.5).unwrap();
        let log = heston_log_cf(Contour::Cash, 2.0, 2.0_f64.powi(-100), &model).unwrap();
        assert!((log - Complex64::new(-1.0, -0.5)).norm() < 1e-14);
    }
}
