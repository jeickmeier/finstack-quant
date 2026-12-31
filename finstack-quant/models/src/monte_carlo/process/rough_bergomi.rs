//! Rough Bergomi (rBergomi) stochastic volatility model.
//!
//! The rBergomi model (Bayer, Friz, Gatheral 2016) extends classical stochastic
//! volatility by driving the variance process with a Riemann-Liouville
//! Volterra process of Hurst exponent H < 0.5, reproducing the power-law
//! explosion of the at-the-money implied volatility skew observed in equity
//! markets.
//!
//! # Stochastic Differential Equations
//!
//! Under the risk-neutral measure ℚ:
//!
//! ```text
//! dS_t = (r - q) S_t dt + √V_t S_t dW(t)
//! V_t  = ξ₀(t) exp(η Ỹ_t - ½ η² t^{2H})
//!
//! Ỹ_t = √(2H) ∫₀ᵗ (t - s)^{H - ½} dW̃(s)   (Riemann-Liouville Volterra process)
//! dW · dW̃ = ρ dt
//! ```
//!
//! where:
//! - **S_t**: Spot price at time t
//! - **V_t**: Instantaneous variance (stochastic, driven by `Ỹ`)
//! - **ξ₀(t)**: Forward variance curve (market-implied)
//! - **η**: Vol-of-vol scaling parameter
//! - **H**: Hurst exponent, typically 0.07–0.12 for equity indices
//! - **ρ**: Spot-vol correlation (typically negative for equity)
//! - **Ỹ_t**: Riemann-Liouville Volterra process, `Var(Ỹ_t) = t^{2H}`
//!
//! Note that `Ỹ` is the *Riemann-Liouville* (truncated, non-stationary-increment)
//! Volterra process — **not** true fractional Brownian motion. The two share
//! the marginal variance `t^{2H}` but have different autocovariance; the
//! Bayer-Friz-Gatheral rBergomi model is defined with `Ỹ`. See
//! [`RiemannLiouvilleVolterra`](super::super::rng::volterra::RiemannLiouvilleVolterra).
//!
//! The discretization uses the variance of each actual sampled row for compensation.
//!
//! # References
//!
//! - Bayer, C., Friz, P., & Gatheral, J. (2016). "Pricing under rough
//!   volatility." *Quantitative Finance*, 16(6), 887–904. `docs/REFERENCES.md#bayer-friz-gatheral-2016`
//! - Gatheral, J., Jaisson, T., & Rosenbaum, M. (2018). "Volatility is rough."
//!   *Quantitative Finance*, 18(6), 933–949. `docs/REFERENCES.md#gatheral-jaisson-rosenbaum-2018`
//! - McCrickerd, R. & Pakkanen, M. S. (2018). "Turbocharging Monte Carlo
//!   pricing for the rough Bergomi model." *Quantitative Finance*, 18(11),
//!   1877–1886. `docs/REFERENCES.md#mccrickerd-pakkanen-2018`
//!
//! # Examples
//!
//! ```
//! use finstack_quant_models::monte_carlo::process::rough_bergomi::{
//!     RoughBergomiProcess, RoughBergomiParams,
//! };
//! use finstack_quant_models::monte_carlo::traits::StochasticProcess;
//! use finstack_quant_core::market_data::term_structures::ForwardVarianceCurve;
//! use finstack_quant_core::math::fractional::HurstExponent;
//!
//! let params = RoughBergomiParams::new(
//!     0.05,                                      // r = 5%
//!     0.02,                                      // q = 2%
//!     HurstExponent::new(0.1).unwrap(),           // H = 0.1 (rough)
//!     1.9,                                        // η = vol-of-vol
//!     -0.9,                                       // ρ = spot-vol correlation
//!     ForwardVarianceCurve::flat(0.04).unwrap(),  // ξ₀ = 4% (20% vol)
//! )
//! .unwrap();
//!
//! let process = RoughBergomiProcess::new(params);
//! assert_eq!(process.dim(), 1);
//! assert_eq!(process.num_factors(), 3);
//! ```

use super::super::paths::ProcessParams;
use super::super::traits::{PathState, StateKey, StochasticProcess};
use crate::monte_carlo::traits::ProcessMetadata;
use finstack_quant_core::market_data::term_structures::ForwardVarianceCurve;
use finstack_quant_core::math::fractional::HurstExponent;
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT_ROUGH_BERGOMI_PROCESS_ID: AtomicU64 = AtomicU64::new(1);

/// rBergomi model parameters.
///
/// Encapsulates all inputs required to define the rough Bergomi dynamics.
/// Serialization carries the forward variance curve `xi`; it is required on
/// deserialization.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(try_from = "RawBergomi", deny_unknown_fields)]
#[schemars(!try_from)]
pub struct RoughBergomiParams {
    /// Risk-free rate (annual, continuously compounded).
    pub(crate) r: f64,
    /// Dividend yield (annual, continuously compounded).
    pub(crate) q: f64,
    /// Hurst exponent H ∈ (0, 0.5), typically 0.07–0.12 for equity indices.
    pub(crate) hurst: HurstExponent,
    /// Vol-of-vol scaling (η ≥ 0).
    pub(crate) eta: f64,
    /// Spot-vol correlation ρ ∈ [-1, 1].
    pub(crate) rho: f64,
    /// Initial forward variance curve ξ₀(t).
    pub(crate) xi: ForwardVarianceCurve,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct RawBergomi {
    r: f64,
    q: f64,
    hurst: HurstExponent,
    eta: f64,
    rho: f64,
    xi: ForwardVarianceCurve,
}
impl TryFrom<RawBergomi> for RoughBergomiParams {
    type Error = finstack_quant_core::Error;
    fn try_from(p: RawBergomi) -> finstack_quant_core::Result<Self> {
        Self::new(p.r, p.q, p.hurst, p.eta, p.rho, p.xi)
    }
}
impl RoughBergomiParams {
    /// Create new rBergomi parameters with full validation.
    ///
    /// # Arguments
    ///
    /// * `r` - Risk-free rate (must be finite)
    /// * `q` - Dividend yield (must be finite)
    /// * `hurst` - Hurst exponent; must be strictly between zero and one half
    /// * `eta` - Vol-of-vol (must be nonnegative and finite)
    /// * `rho` - Spot-vol correlation (must be in [-1, 1] and finite)
    /// * `xi` - Forward variance curve (passed through as-is)
    ///
    /// # Errors
    ///
    /// Returns [`finstack_quant_core::Error::Validation`] when any parameter is out
    /// of range.
    pub fn new(
        r: f64,
        q: f64,
        hurst: HurstExponent,
        eta: f64,
        rho: f64,
        xi: ForwardVarianceCurve,
    ) -> finstack_quant_core::Result<Self> {
        if !r.is_finite() {
            return Err(finstack_quant_core::Error::Validation(format!(
                "rBergomi parameter r must be finite, got {r}"
            )));
        }
        if !q.is_finite() {
            return Err(finstack_quant_core::Error::Validation(format!(
                "rBergomi parameter q must be finite, got {q}"
            )));
        }
        if eta < 0.0 || !eta.is_finite() {
            return Err(finstack_quant_core::Error::Validation(format!(
                "rBergomi parameter eta must be nonnegative and finite, got {eta}"
            )));
        }
        if !(-1.0..=1.0).contains(&rho) || !rho.is_finite() {
            return Err(finstack_quant_core::Error::Validation(format!(
                "rBergomi parameter rho must be in [-1, 1], got {rho}"
            )));
        }

        if !hurst.is_rough() {
            return Err(finstack_quant_core::Error::Validation(
                "rough paths require 0 < H < 0.5".into(),
            ));
        }

        Ok(Self {
            r,
            q,
            hurst,
            eta,
            rho,
            xi,
        })
    }
}

/// Rough Bergomi stochastic volatility process.
///
/// State: \[S\] (spot only; variance is a functional of the Volterra path and
/// is reconstructed by the discretization).
///
/// Factors are Brownian drive, newest-cell residual and independent innovation.
#[derive(Debug, Clone)]
pub struct RoughBergomiProcess {
    id: u64,
    params: RoughBergomiParams,
}

impl RoughBergomiProcess {
    /// Create a new rough Bergomi process.
    ///
    /// # Arguments
    ///
    /// * `params` - Validated dynamics and schedules on the model-year clock.
    pub fn new(params: RoughBergomiParams) -> Self {
        Self {
            id: NEXT_ROUGH_BERGOMI_PROCESS_ID.fetch_add(1, Ordering::Relaxed),
            params,
        }
    }

    /// Get a reference to the process parameters.
    pub fn params(&self) -> &RoughBergomiParams {
        &self.params
    }

    /// Monotonic identity for O(1) discretization cache matching.
    #[inline]
    pub(crate) fn id(&self) -> u64 {
        self.id
    }
}

impl StochasticProcess for RoughBergomiProcess {
    fn validate_initial_domain(&self, initial_state: &[f64]) -> finstack_quant_core::Result<()> {
        super::validate_initial_spots(initial_state)
    }

    fn dim(&self) -> usize {
        1 // Spot only; variance is non-Markovian and handled by the discretization
    }

    fn num_factors(&self) -> usize {
        3
    } // Brownian drive, near residual, independent model draw

    fn hurst_exponent(&self) -> Option<f64> {
        Some(self.params.hurst.get_value())
    }

    fn dedicated_scheme(&self) -> Option<&'static str> {
        Some("rough_bergomi_euler")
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

    #[inline]
    fn populate_path_state(
        &self,
        x: &[f64],
        state: &mut PathState,
    ) -> finstack_quant_core::Result<()> {
        state.set(StateKey::Spot, x[0]);
        Ok(())
    }
}

impl ProcessMetadata for RoughBergomiProcess {
    fn metadata(&self) -> ProcessParams {
        let mut params = ProcessParams::new("rBergomi");
        params.add_param("r", self.params.r);
        params.add_param("q", self.params.q);
        params.add_param("H", self.params.hurst.get_value());
        params.add_param("eta", self.params.eta);
        params.add_param("rho", self.params.rho);
        // Retain the original interval ordinates. Querying at interval ends
        // would shift the variance forward by one bucket at every boundary.
        let time_key = if self.params.xi.is_piecewise_constant() {
            "xi_interval_end"
        } else {
            "xi_time"
        };
        for (index, (time, variance)) in self.params.xi.knots().enumerate() {
            params.add_param(format!("{time_key}_{index}"), time);
            params.add_param(format!("xi_{index}"), variance);
        }

        params.with_factors(vec!["spot".to_string()])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_xi() -> ForwardVarianceCurve {
        ForwardVarianceCurve::flat(0.04).expect("valid flat curve")
    }

    fn make_hurst(h: f64) -> HurstExponent {
        HurstExponent::new(h).expect("valid hurst")
    }

    #[test]
    fn parameter_json_rejects_invalid_nested_hurst() {
        let params = RoughBergomiParams::new(0.05, 0.02, make_hurst(0.1), 1.9, -0.9, make_xi())
            .expect("valid parameters");
        let mut json = serde_json::to_value(&params).expect("serialize parameters");
        let restored: RoughBergomiParams =
            serde_json::from_value(json.clone()).expect("valid nested Hurst exponent");
        assert_eq!(restored.hurst, params.hurst);
        for h in [-0.5, 0.0, 0.5, 0.75, 1.0, 1.5] {
            json["hurst"]["h"] = serde_json::json!(h);
            assert!(serde_json::from_value::<RoughBergomiParams>(json.clone()).is_err());
        }
    }

    #[test]
    fn test_r_must_be_finite() {
        let res =
            RoughBergomiParams::new(f64::INFINITY, 0.02, make_hurst(0.1), 1.9, -0.9, make_xi());
        assert!(res.is_err());
    }

    #[test]
    fn test_q_must_be_finite() {
        let res = RoughBergomiParams::new(0.05, f64::NAN, make_hurst(0.1), 1.9, -0.9, make_xi());
        assert!(res.is_err());
    }

    #[test]
    fn eta_allows_zero() {
        assert!(RoughBergomiParams::new(0.05, 0.02, make_hurst(0.1), 0., -0.9, make_xi()).is_ok());

        let res = RoughBergomiParams::new(0.05, 0.02, make_hurst(0.1), -1.0, -0.9, make_xi());
        assert!(res.is_err());
    }

    #[test]
    fn test_eta_must_be_finite() {
        let res =
            RoughBergomiParams::new(0.05, 0.02, make_hurst(0.1), f64::INFINITY, -0.9, make_xi());
        assert!(res.is_err());
    }

    #[test]
    fn test_rho_must_be_in_range() {
        let res = RoughBergomiParams::new(0.05, 0.02, make_hurst(0.1), 1.9, -1.1, make_xi());
        assert!(res.is_err());

        let res = RoughBergomiParams::new(0.05, 0.02, make_hurst(0.1), 1.9, 1.1, make_xi());
        assert!(res.is_err());
    }

    #[test]
    fn test_rho_must_be_finite() {
        let res = RoughBergomiParams::new(0.05, 0.02, make_hurst(0.1), 1.9, f64::NAN, make_xi());
        assert!(res.is_err());
    }

    #[test]
    fn test_rho_boundary_values() {
        // Exact -1 and 1 are valid
        let res = RoughBergomiParams::new(0.05, 0.02, make_hurst(0.1), 1.9, -1.0, make_xi());
        assert!(res.is_ok());

        let res = RoughBergomiParams::new(0.05, 0.02, make_hurst(0.1), 1.9, 1.0, make_xi());
        assert!(res.is_ok());
    }

    #[test]
    fn markov_coefficient_queries_are_rejected() {
        let params = RoughBergomiParams::new(0.05, 0.02, make_hurst(0.1), 1.9, -0.9, make_xi())
            .expect("valid");
        let process = RoughBergomiProcess::new(params);

        let x = [100.0];
        let mut diff = [0.; 2];
        assert!(process.drift(0.5, &x, &mut diff).is_err());
        assert!(process.diffusion(0.5, &x, &mut diff).is_err());
    }

    #[test]
    fn test_populate_path_state() {
        let params = RoughBergomiParams::new(0.05, 0.02, make_hurst(0.1), 1.9, -0.9, make_xi())
            .expect("valid");
        let process = RoughBergomiProcess::new(params);

        let x = [105.0];
        let mut state = PathState::new(0, 0.0);
        process.populate_path_state(&x, &mut state).unwrap();

        assert_eq!(state.get(StateKey::Spot), Some(105.0));
    }

    #[test]
    fn test_metadata() {
        let params = RoughBergomiParams::new(0.05, 0.02, make_hurst(0.1), 1.9, -0.9, make_xi())
            .expect("valid");
        let process = RoughBergomiProcess::new(params);
        assert_eq!(process.dim(), 1);
        assert_eq!(process.num_factors(), 3);
        let meta = process.metadata();

        assert_eq!(meta.process_type, "rBergomi");
        assert_eq!(meta.parameters.get("H"), Some(&0.1));
        assert_eq!(meta.parameters.get("eta"), Some(&1.9));
        assert_eq!(meta.parameters["xi_time_0"], 0.0);
        assert_eq!(meta.parameters["xi_0"], 0.04);
        assert_eq!(meta.factor_names, vec!["spot"]);
    }

    #[test]
    fn capture_preserves_forward_variance_intervals_at_their_own_boundaries() {
        let xi = ForwardVarianceCurve::from_intervals(&[(0.25, 0.04), (1.0, 0.09)]).unwrap();
        let params = RoughBergomiParams::new(0.05, 0.02, make_hurst(0.1), 1.9, -0.9, xi).unwrap();
        let metadata = RoughBergomiProcess::new(params).metadata();
        assert_eq!(metadata.parameters["xi_interval_end_0"], 0.25);
        assert_eq!(metadata.parameters["xi_0"], 0.04);
        assert_eq!(metadata.parameters["xi_interval_end_1"], 1.0);
        assert_eq!(metadata.parameters["xi_1"], 0.09);
        assert!(!metadata.parameters.contains_key("xi_time_0"));
    }
}
