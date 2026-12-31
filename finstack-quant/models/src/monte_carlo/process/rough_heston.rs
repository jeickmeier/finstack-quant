//! Rough Heston stochastic volatility model.
//!
//! The rough Heston model (El Euch & Rosenbaum 2019) generalizes the classical
//! Heston model by replacing the Markovian CIR variance process with a Volterra
//! stochastic integral driven by a singular power-law kernel.  This captures the
//! empirically observed power-law behavior of the at-the-money implied volatility
//! skew at short maturities.
//!
//! # Stochastic Differential Equations
//!
//! Under the risk-neutral measure ℚ:
//!
//! ```text
//! dS_t = √V_t · S_t · dW(t)
//! V_t  = V₀ + (1/Γ(α)) ∫₀ᵗ (t − s)^{α−1} [κ(θ − V_s) ds + σᵥ √V_s dW̃(s)]
//!
//! α = H + 0.5,   H ∈ (0, 0.5)
//! dW · dW̃ = ρ dt
//! ```
//!
//! Unlike the rough Bergomi model the roughness enters through a Volterra
//! integral with a singular kernel, **not** through fractional Brownian motion.
//! The driving noise W̃ is a standard Brownian motion; the fractional memory
//! structure arises from the `(t − s)^{α−1}` kernel.  Consequently the rough
//! Heston engine does **not** require the fBM generator infrastructure — each
//! step consumes three independent standard normals: one for the spot, one for
//! the variance draw correlated with it and one for the remaining noise of the
//! singular kernel.
//!
//! # Design Notes
//!
//! Because the variance at time t depends on the entire history of shocks
//! `{V_s, dW̃_s : s ≤ t}`, the standard `drift`/`diffusion` interface cannot
//! express these non-Markovian dynamics. Coefficient queries return errors.
//! Pricing and simulation use the dedicated
//! [`RoughHestonHybrid`](super::super::discretization::rough_heston::RoughHestonHybrid)
//! discretization, which evaluates the Volterra integral at every step.
//!
//! # References
//!
//! - El Euch, O. & Rosenbaum, M. (2019). "The characteristic function of rough
//!   Heston models." *Mathematical Finance*, 29(1), 3–38. `docs/REFERENCES.md#el-euch-rosenbaum-2019`
//! - El Euch, O. & Rosenbaum, M. (2018). "Perfect hedging in rough Heston
//!   models." *Annals of Applied Probability*, 28(6), 3813–3856. `docs/REFERENCES.md#el-euch-rosenbaum-2019`
//! - Gatheral, J., Jaisson, T. & Rosenbaum, M. (2018). "Volatility is rough."
//!   *Quantitative Finance*, 18(6), 933–949. `docs/REFERENCES.md#gatheral-jaisson-rosenbaum-2018`
//!
//! # Examples
//!
//! ```
//! use finstack_quant_models::monte_carlo::process::rough_heston::{
//!     RoughHestonProcess, RoughHestonParams,
//! };
//! use finstack_quant_models::monte_carlo::traits::StochasticProcess;
//! use finstack_quant_models::volatility::heston::HestonParams;
//! use finstack_quant_core::math::fractional::HurstExponent;
//!
//! let params=RoughHestonParams::new(0.05,0.02,HurstExponent::new(0.1).unwrap(),
//!     HestonParams::new(0.04,2.0,0.04,0.3,-0.7).unwrap()).unwrap();
//!
//! let process = RoughHestonProcess::new(params);
//! assert_eq!(process.dim(), 2);
//! assert_eq!(process.num_factors(), 3);
//! ```

use super::super::paths::ProcessParams;
use super::super::traits::{PathState, StateKey, StochasticProcess};
use crate::monte_carlo::traits::ProcessMetadata;
use crate::volatility::heston::HestonParams;
use finstack_quant_core::math::fractional::HurstExponent;

/// Rough Heston model parameters.
///
/// The variance block (v₀, κ, θ, σᵥ, ρ) is the canonical [`HestonParams`],
/// flattened on the wire. The rough specification requires positive v₀, κ, θ, σᵥ and ρ ∈ (−1, 1). `r` and `q` must be finite.
/// The Hurst exponent must be strictly between zero and one half.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(try_from = "RawRoughHestonParams")]
pub struct RoughHestonParams {
    /// Risk-free rate (annual, continuously compounded).
    pub(crate) r: f64,
    /// Dividend yield (annual, continuously compounded).
    pub(crate) q: f64,
    /// Hurst exponent H ∈ (0, 0.5) — controls the roughness of the variance.
    pub(crate) hurst: HurstExponent,
    /// Variance-process parameters (v₀, κ, θ, σᵥ, ρ).
    #[serde(flatten)]
    pub(crate) model: HestonParams,
}

/// Raw deserialization state of [`RoughHestonParams`]: the flat wire layout.
///
/// Flat rather than a flattened [`HestonParams`] because serde's `flatten`
/// ignores unknown fields. Restoration validates the complete rough model.
#[derive(Debug, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
struct RawRoughHestonParams {
    /// Risk-free rate (annual, continuously compounded).
    r: f64,
    /// Dividend yield (annual, continuously compounded).
    q: f64,
    /// Hurst exponent H ∈ (0, 0.5) — controls the roughness of the variance.
    hurst: HurstExponent,
    /// Mean reversion speed (κ > 0).
    kappa: f64,
    /// Long-run variance level (θ > 0).
    theta: f64,
    /// Volatility of variance — vol-of-vol (σᵥ > 0).
    vol_of_vol: f64,
    /// Spot–variance correlation ρ ∈ (−1, 1).
    rho: f64,
    /// Initial variance (v₀ > 0).
    v0: f64,
}

impl TryFrom<RawRoughHestonParams> for RoughHestonParams {
    type Error = finstack_quant_core::Error;
    fn try_from(raw: RawRoughHestonParams) -> finstack_quant_core::Result<Self> {
        Self::new(
            raw.r,
            raw.q,
            raw.hurst,
            HestonParams::new(raw.v0, raw.kappa, raw.theta, raw.vol_of_vol, raw.rho)?,
        )
    }
}

impl RoughHestonParams {
    /// Bind flat carry and strict fractional variance dynamics to a single clock.
    ///
    /// # Arguments
    ///
    /// * `r` - Annual continuously compounded decimal funding rate.
    /// * `q` - Annual continuously compounded decimal dividend yield.
    /// * `hurst` - Dimensionless exponent strictly between zero and one half.
    /// * `model` - Positive initial and long-run annual variance, positive
    ///   mean reversion and volatility of variance in fractional clock units,
    ///   with Brownian correlation strictly between minus and plus one.
    pub fn new(
        r: f64,
        q: f64,
        hurst: HurstExponent,
        model: HestonParams,
    ) -> finstack_quant_core::Result<Self> {
        let params = Self { r, q, hurst, model };
        params.validate()?;
        Ok(params)
    }

    /// Validate a rough Heston parameter set.
    ///
    /// # Errors
    ///
    /// Returns [`finstack_quant_core::Error::Validation`] when `r` or `q` is
    /// not finite, the variance block fails [`HestonParams::validate`], or rough
    /// variance starts at zero or has zero vol-of-vol.
    pub fn validate(&self) -> finstack_quant_core::Result<()> {
        let Self { r, q, hurst, model } = self;
        if !r.is_finite() {
            return Err(finstack_quant_core::Error::Validation(format!(
                "Rough Heston parameter r must be finite, got {r}"
            )));
        }
        if !q.is_finite() {
            return Err(finstack_quant_core::Error::Validation(format!(
                "Rough Heston parameter q must be finite, got {q}"
            )));
        }
        model.validate()?;
        if model.get_v0() <= 0.0
            || model.get_vol_of_vol() <= 0.0
            || model.get_theta() <= 0.
            || model.get_kappa() <= 0.
            || model.get_rho().abs() >= 1.
        {
            return Err(finstack_quant_core::Error::Validation(
                "rough Heston requires positive v0, theta, kappa and vol_of_vol and interior rho"
                    .into(),
            ));
        }

        if !hurst.is_rough() {
            return Err(finstack_quant_core::Error::Validation(
                "rough Heston Hurst must lie strictly between zero and one half".into(),
            ));
        }
        Ok(())
    }
}

/// Rough Heston stochastic volatility process.
///
/// State: \[S, V\] (spot price and instantaneous variance).
///
/// Noise factors: 3 — the independent spot normal, the variance draw
/// correlated with the spot and the remaining kernel noise. The captured
/// state still has two entries; fractional memory lives in the discretization.
#[derive(Debug, Clone)]
pub struct RoughHestonProcess {
    params: RoughHestonParams,
}

impl RoughHestonProcess {
    /// Create a new rough Heston process from validated parameters.
    ///
    /// # Arguments
    ///
    /// * `params` - Checked carry and rough variance dynamics for this process.
    pub fn new(params: RoughHestonParams) -> Self {
        Self { params }
    }

    /// Get a reference to the process parameters.
    pub fn params(&self) -> &RoughHestonParams {
        &self.params
    }
}

impl StochasticProcess for RoughHestonProcess {
    fn validate_initial_domain(&self, initial_state: &[f64]) -> finstack_quant_core::Result<()> {
        super::validate_heston_state(initial_state, self.params.model.get_v0())
    }

    fn dim(&self) -> usize {
        2 // Spot + variance
    }

    fn num_factors(&self) -> usize {
        3 // Spot, correlated variance and remaining kernel noise
    }

    fn drift(&self, _t: f64, _x: &[f64], _out: &mut [f64]) -> finstack_quant_core::Result<()> {
        Err(finstack_quant_core::Error::Validation(
            "rough drift requires a grid-bound history".into(),
        ))
    }

    fn diffusion(&self, _t: f64, _x: &[f64], _out: &mut [f64]) -> finstack_quant_core::Result<()> {
        Err(finstack_quant_core::Error::Validation(
            "rough diffusion requires a grid-bound history".into(),
        ))
    }

    fn dedicated_scheme(&self) -> Option<&'static str> {
        Some("rough_heston_hybrid")
    }

    fn hurst_exponent(&self) -> Option<f64> {
        Some(self.params.hurst.get_value())
    }

    fn populate_path_state(
        &self,
        x: &[f64],
        state: &mut PathState,
    ) -> finstack_quant_core::Result<()> {
        state.set(StateKey::Spot, x[0]);
        state.set(StateKey::Variance, x[1]);
        Ok(())
    }
}

impl ProcessMetadata for RoughHestonProcess {
    fn metadata(&self) -> ProcessParams {
        let mut params = ProcessParams::new("RoughHeston");
        params.add_param("r", self.params.r);
        params.add_param("q", self.params.q);
        params.add_param("H", self.params.hurst.get_value());
        params.add_param("kappa", self.params.model.get_kappa());
        params.add_param("theta", self.params.model.get_theta());
        params.add_param("vol_of_vol", self.params.model.get_vol_of_vol());
        params.add_param("rho", self.params.model.get_rho());
        params.add_param("v0", self.params.model.get_v0());

        let correlation = vec![
            1.0,
            self.params.model.get_rho(),
            self.params.model.get_rho(),
            1.0,
        ];

        params
            .with_correlation(correlation)
            .with_factors(vec!["spot".to_string(), "variance".to_string()])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_hurst(h: f64) -> HurstExponent {
        HurstExponent::new(h).expect("valid hurst")
    }

    #[test]
    fn test_valid_params() {
        let params = RoughHestonParams::new(
            0.05,
            0.02,
            make_hurst(0.1),
            HestonParams::new(0.04, 2.0, 0.04, 0.3, -0.7).expect("valid Heston parameters"),
        );
        assert!(params.is_ok());
    }

    #[test]
    fn parameter_json_rejects_invalid_nested_hurst() {
        let params = RoughHestonParams::new(
            0.05,
            0.02,
            make_hurst(0.1),
            HestonParams::new(0.04, 2.0, 0.04, 0.3, -0.7).expect("valid Heston parameters"),
        )
        .expect("valid rough model");
        let mut json = serde_json::to_value(&params).expect("serialize parameters");
        let restored: RoughHestonParams =
            serde_json::from_value(json.clone()).expect("valid nested Hurst exponent");
        assert_eq!(restored.hurst, params.hurst);
        for h in [-0.5, 0.0, 0.5, 0.8, 1.0, 1.5] {
            json["hurst"]["h"] = serde_json::json!(h);
            assert!(serde_json::from_value::<RoughHestonParams>(json.clone()).is_err());
        }
    }

    #[test]
    fn test_r_must_be_finite() {
        let res = RoughHestonParams::new(
            f64::INFINITY,
            0.02,
            make_hurst(0.1),
            HestonParams::new(0.04, 2.0, 0.04, 0.3, -0.7).expect("valid Heston parameters"),
        );
        assert!(res.is_err());
    }

    #[test]
    fn test_q_must_be_finite() {
        let res = RoughHestonParams::new(
            0.05,
            f64::NAN,
            make_hurst(0.1),
            HestonParams::new(0.04, 2.0, 0.04, 0.3, -0.7).expect("valid Heston parameters"),
        );
        assert!(res.is_err());
    }

    #[test]
    fn invalid_variance_dynamics_fail_during_restoration() {
        let valid = serde_json::json!({
            "r":0.05, "q":0.02, "hurst":{"h":0.1}, "v0":0.04, "kappa":2.0,
            "theta":0.04, "vol_of_vol":0.3,"rho":-0.7
        });
        serde_json::from_value::<RoughHestonParams>(valid.clone()).unwrap();
        for (key, value) in [
            ("kappa", 0.0),
            ("kappa", -1.0),
            ("theta", 0.0),
            ("vol_of_vol", 0.0),
            ("v0", 0.0),
            ("rho", 1.5),
            ("rho", -1.5),
            ("rho", 1.0),
            ("rho", -1.0),
        ] {
            let mut invalid = valid.clone();
            invalid[key] = serde_json::json!(value);
            assert!(serde_json::from_value::<RoughHestonParams>(invalid).is_err());
        }
    }

    #[test]
    fn test_sigma_v_must_be_positive() {
        let res = RoughHestonParams::new(
            0.05,
            0.02,
            make_hurst(0.1),
            HestonParams::new(0.04, 2.0, 0.04, 0.0, -0.7).expect("valid Heston parameters"),
        );
        assert!(res.is_err());
    }

    #[test]
    fn test_v0_must_be_positive() {
        let res = RoughHestonParams::new(
            0.05,
            0.02,
            make_hurst(0.1),
            HestonParams::new(0.0, 2.0, 0.04, 0.3, -0.7).expect("valid Heston parameters"),
        );
        assert!(res.is_err());
    }

    #[test]
    fn test_dim_and_factors() {
        let process = RoughHestonProcess::new(
            RoughHestonParams::new(
                0.05,
                0.02,
                make_hurst(0.1),
                HestonParams::new(0.04, 2.0, 0.04, 0.3, -0.7).expect("valid Heston parameters"),
            )
            .expect("valid rough model"),
        );

        assert_eq!(process.dim(), 2);
        assert_eq!(process.num_factors(), 3);
        assert_eq!(process.metadata().process_type, "RoughHeston");
    }

    #[test]
    fn rough_dynamics_reject_markov_coefficient_queries() {
        let process = RoughHestonProcess::new(
            RoughHestonParams::new(
                0.05,
                0.02,
                make_hurst(0.1),
                HestonParams::new(0.04, 2.0, 0.04, 0.3, -0.7).expect("valid Heston parameters"),
            )
            .expect("valid rough model"),
        );

        let x = vec![100.0_f64, 0.04_f64];
        let mut drift = vec![0.0_f64; 2];
        let mut diffusion = vec![0.0_f64; 2];

        assert!(process.drift(0., &x, &mut drift).is_err());
        assert!(process.diffusion(0., &x, &mut diffusion).is_err());
    }
}
