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
//! The inclusive condition 2κθ ≥ σ² prevents a positive variance from
//! reaching zero. It is a diagnostic only, separate from admission.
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
use finstack_quant_core::{Result, math::scaled::ScaledFloat as Scale};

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
    v0: f64,
    /// Mean reversion speed (κ > 0).
    kappa: f64,
    /// Long-run variance (θ > 0).
    theta: f64,
    /// Vol-of-vol (σ ≥ 0).
    vol_of_vol: f64,
    /// Correlation between spot and variance (-1 < ρ < 1).
    rho: f64,
}

/// Check the inclusive Feller condition for a square-root variance process.
///
/// # Arguments
///
/// * `kappa` - Finite positive mean reversion per model year.
/// * `theta` - Finite nonnegative long-run instantaneous variance.
/// * `vol_of_vol` - Finite nonnegative volatility of variance per square root year.
///
/// # Errors
///
/// Invalid primitive inputs return a validation error.
pub fn satisfies_feller(kappa: f64, theta: f64, vol_of_vol: f64) -> Result<bool> {
    if !kappa.is_finite()
        || kappa <= 0.0
        || !theta.is_finite()
        || theta < 0.0
        || !vol_of_vol.is_finite()
        || vol_of_vol < 0.0
    {
        return Err(finstack_quant_core::Error::Validation(
            "Feller requires finite kappa > 0, theta >= 0 and vol_of_vol >= 0".into(),
        ));
    }
    Ok(crate::monte_carlo::process::heston::satisfies_feller(
        kappa, theta, vol_of_vol,
    ))
}

/// Raw deserialization state of [`HestonParams`].
///
/// Mirrors the current serialized field layout; conversion runs
/// [`HestonParams::new`] validation and rejects unknown fields.
#[derive(Debug, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
struct RawHestonParams {
    /// Initial variance.
    #[schemars(range(min = 0.0))]
    v0: f64,
    /// Mean reversion speed.
    #[schemars(extend("exclusiveMinimum"=0.0))]
    kappa: f64,
    /// Long-run variance.
    #[schemars(extend("exclusiveMinimum"=0.0))]
    theta: f64,
    /// Vol-of-vol.
    #[schemars(range(min = 0.0))]
    vol_of_vol: f64,
    /// Spot-variance correlation.
    #[schemars(extend("exclusiveMinimum"=-1.0, "exclusiveMaximum"=1.0))]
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

        Ok(params)
    }

    /// Opening instantaneous variance in squared annual volatility units.
    #[must_use]
    pub fn get_v0(&self) -> f64 {
        self.v0
    }

    /// Mean reversion speed per model year.
    #[must_use]
    pub fn get_kappa(&self) -> f64 {
        self.kappa
    }

    /// Long-run instantaneous variance in squared annual volatility units.
    #[must_use]
    pub fn get_theta(&self) -> f64 {
        self.theta
    }

    /// Volatility of variance per square root of a model year.
    #[must_use]
    pub fn get_vol_of_vol(&self) -> f64 {
        self.vol_of_vol
    }

    /// Instantaneous correlation of the asset and variance innovations.
    #[must_use]
    pub fn get_rho(&self) -> f64 {
        self.rho
    }

    /// Check the parameter domains that [`Self::new`] enforces.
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

    /// Mean integrated variance, exact when vol-of-vol is zero.
    /// Store each positive term in scale through its time product so a
    /// small immigration weight survives multiplication by a large theta.
    pub(crate) fn mean_integral(&self, t: f64) -> Result<Scale> {
        if !t.is_finite() || t < 0.0 {
            return Err(numerical("invalid Heston horizon"));
        }
        let x = self.kappa * t;
        let h = Scale::new(t);
        let (initial, immigration) = if x < 1e-3 {
            let b = 0.5 - x * (1.0 / 6.0 - x * (1.0 / 24.0 - x * (1.0 / 120.0 - x / 720.0)));
            let gap = Scale::new(self.kappa)
                .mul_scaled(h)
                .mul_scaled(h)
                .mul_scaled(Scale::new(b));
            (h.add_scaled(gap.neg_scaled()), gap)
        } else {
            let l = Scale::new(-(-x).exp_m1()).div_scaled(Scale::new(self.kappa));
            (l, h.add_scaled(l.neg_scaled()))
        };
        Ok(initial
            .mul_scaled(Scale::new(self.v0))
            .add_scaled(immigration.mul_scaled(Scale::new(self.theta))))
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
        let linear = p
            .mean_integral(t)?
            .mul_scaled(Scale::new(u))
            .mul_scaled(Scale::new(0.5));
        let log = Complex64::new(
            linear.mul_scaled(Scale::new(-u)).checked_value()?,
            sign * linear.checked_value()?,
        );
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
    fn feller_compares_the_exact_binary_inputs() {
        // The left side is half the right in both cases. Binary64 products
        // would compare two infinities or two zeros.
        for (kappa, theta, sigma) in [(1e200, 2.5e199, 1e200), (1e-200, 2.5e-201, 1e-200)] {
            assert!(!satisfies_feller(kappa, theta, sigma).unwrap());
            assert!(
                !HestonParams::new(0.0, kappa, theta, sigma, 0.0)
                    .unwrap()
                    .satisfies_feller()
            );
        }
        assert!(satisfies_feller(0.5, 0.25, 0.5).unwrap());
        assert!(!satisfies_feller(0.5, 0.25_f64.next_down(), 0.5).unwrap());
        assert!(satisfies_feller(1.0, 0.0, 0.0).unwrap());
        assert!(!satisfies_feller(1.0, 0.0, f64::from_bits(1)).unwrap());
        assert!(satisfies_feller(0.0, 0.0, 0.0).is_err());
        assert!(satisfies_feller(1.0, -0.1, 0.0).is_err());
        assert!(satisfies_feller(1.0, 0.0, f64::NAN).is_err());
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
    fn discounted_call_and_put_match_quantlib() {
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
        // QuantLib AnalyticHestonEngine, 160-point Gauss–Laguerre. Both
        // discounted premiums are independently accurate to native roundoff.
        assert!((call - 9.059506894704413).abs() < 1e-12, "call {call}");
        assert!((put - 6.16258201410027).abs() < 1e-12, "put {put}");
    }

    #[test]
    fn moneyness_ordering() {
        let model = HestonParams::new(0.04, 2.0, 0.04, 0.3, -0.5).expect("valid");
        let [itm, atm, otm] = [90.0, 100.0, 110.0].map(|strike| {
            crate::closed_form::heston_price(
                &crate::types::OptionContractParams {
                    spot: 100.0,
                    strike,
                    rate: 0.05,
                    dividend_yield: 0.0,
                    time_to_expiry: 1.0,
                    option_type: crate::types::OptionType::Call,
                },
                &model,
            )
            .expect("checked Heston price")
        });
        assert!((itm - 16.9662416118307).abs() < 1e-10);
        assert!((atm - 10.368685937786815).abs() < 1e-10);
        assert!((otm - 5.562389653470972).abs() < 1e-10);
        assert!(atm > 0.0, "Call should be positive, got {atm}");
        assert!(atm < 100.0, "Call should be < spot, got {atm}");
        assert!(itm > atm, "ITM > ATM: {itm:.4} vs {atm:.4}");
        assert!(atm > otm, "ATM > OTM: {atm:.4} vs {otm:.4}");
    }

    #[test]
    fn black_scholes_limit() {
        // QuantLib blackFormula, 20% annual volatility. Check exact zero
        // and the original small positive vol-of-vol limit separately.
        for sigma in [0.0, 1e-12] {
            let model = HestonParams::new(0.04, 2.0, 0.04, sigma, 0.0).unwrap();
            let premium = crate::closed_form::heston_price(
                &crate::types::OptionContractParams {
                    spot: 100.0,
                    strike: 100.0,
                    rate: 0.05,
                    dividend_yield: 0.0,
                    time_to_expiry: 1.0,
                    option_type: crate::types::OptionType::Call,
                },
                &model,
            )
            .unwrap();
            assert!((premium - 10.450583572185577).abs() < 1e-10);
        }
    }

    #[test]
    fn sigma_v_zero_limit_uses_time_averaged_variance() {
        // QuantLib blackFormula with integrated deterministic CIR variance
        // 0.05541341132946451 over one year. 1e-10 covers double rounding.
        for sigma in [0.0, 1e-12] {
            let model = HestonParams::new(0.01, 2.0, 0.09, sigma, 0.0).unwrap();
            let premium = crate::closed_form::heston_price(
                &crate::types::OptionContractParams {
                    spot: 100.0,
                    strike: 100.0,
                    rate: 0.05,
                    dividend_yield: 0.0,
                    time_to_expiry: 1.0,
                    option_type: crate::types::OptionType::Call,
                },
                &model,
            )
            .unwrap();
            assert!((premium - 11.783964072886002).abs() < 1e-10);
        }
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
        // Independent 60-digit Taylor integration of the affine Riccati ODE
        // on the share and cash contours. Refining 128 to 256 steps changed
        // each component by < 1e-22. Allow 1e-12 for binary64 arithmetic.
        // At |u| = 40 the phase exceeds pi, so the logarithm's branch matters.
        for (side, u, real, imag) in [
            (
                Contour::Share,
                2.5,
                -0.16515512877259086,
                0.14941392824355093,
            ),
            (
                Contour::Share,
                -2.5,
                -0.16515512877259086,
                -0.14941392824355093,
            ),
            (
                Contour::Cash,
                2.5,
                -0.24447244054568498,
                0.024524928183030512,
            ),
            (
                Contour::Cash,
                -2.5,
                -0.24447244054568498,
                -0.024524928183030512,
            ),
            (Contour::Share, 40., -6.3819115702519875, 5.499900579202872),
            (
                Contour::Share,
                -40.,
                -6.3819115702519875,
                -5.499900579202872,
            ),
            (Contour::Cash, 40., -6.53002891898017, 5.327147332877695),
            (Contour::Cash, -40., -6.53002891898017, -5.327147332877695),
        ] {
            let log = heston_log_cf(side, u, 1.7, &model).unwrap();
            assert!(
                (log - Complex64::new(real, imag)).norm() < 1e-12,
                "{side:?} at {u}: {log}"
            );
        }
        for side in [Contour::Share, Contour::Cash] {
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
