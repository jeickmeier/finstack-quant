//! Heston stochastic volatility model with QE discretization scheme.
//!
//! The Heston model extends Black-Scholes by allowing volatility to follow its own
//! stochastic process, capturing the empirically observed volatility smile and term structure.
//! This implementation uses the **Andersen QE (Quadratic Exponential) scheme** for
//! accurate and efficient simulation.
//!
//! # Stochastic Differential Equations
//!
//! Under the risk-neutral measure ℚ:
//!
//! ```text
//! dS_t = (r - q) S_t dt + √v_t S_t dW₁(t)
//! dv_t = κ(θ - v_t) dt + σᵥ √v_t dW₂(t)
//!
//! dW₁ · dW₂ = ρ dt
//! ```
//!
//! where:
//! - **S_t**: Spot price at time t
//! - **v_t**: Instantaneous variance (volatility squared)
//! - **κ**: Mean reversion speed for variance (> 0)
//! - **θ**: Long-term variance level
//! - **σᵥ**: Volatility of variance ("vol of vol")
//! - **ρ**: Correlation between asset and variance innovations
//! - **v₀**: Initial variance level
//!
//! # Feller Condition
//!
//! For positive variance to be guaranteed:
//!
//! ```text
//! 2κθ ≥ σᵥ²
//! ```
//!
//! When violated, variance can reach zero with positive probability.
//! QE samples nonnegative variance, including an atom at zero in its
//! high-dispersion branch.
//!
//! # QE Discretization Scheme (Andersen 2008)
//!
//! QE-M matches the first two conditional variance moments. It samples
//! either a squared shifted normal or an exponential mixture with mass at
//! zero. The spot update handles leverage internally and applies a
//! martingale correction. With zero volatility of variance, it integrates
//! the mean-reverting variance path exactly.
//!
//! The raw state is `[spot, variance]`. The receiving payoff event also
//! exposes [`crate::monte_carlo::traits::StateKey::HestonIntegratedVariance`]
//! when using QE-M. This cell quantity is separate from the endpoint variance
//! and is absent at the initial node.
//!
//! # References
//!
//! ## Primary Sources
//!
//! - Heston, S. L. (1993). "A Closed-Form Solution for Options with Stochastic
//!   Volatility with Applications to Bond and Currency Options."
//!   *Review of Financial Studies*, 6(2), 327-343.
//!   (Original Heston model and semi-analytical pricing via FFT) `docs/REFERENCES.md#heston-1993`
//!
//! - Andersen, L. (2008). "Simple and Efficient Simulation of the Heston
//!   Stochastic Volatility Model." *Journal of Computational Finance*, 11(3), 1-42.
//!   (QE discretization scheme - recommended method) `docs/REFERENCES.md#andersen-2008-heston-qe`
//!
//! ## Alternative Discretization Schemes
//!
//! - Lord, R., Koekkoek, R., & Van Dijk, D. (2010). "A Comparison of Biased
//!   Simulation Schemes for Stochastic Volatility Models." *Quantitative Finance*,
//!   10(2), 177-194.
//!   (Comprehensive comparison: Euler, Milstein, QE, IJK, Broadie-Kaya) `docs/REFERENCES.md#lord-koekkoek-vandijk-2010`
//!
//! - Broadie, M., & Kaya, Ö. (2006). "Exact Simulation of Stochastic Volatility
//!   and Other Affine Jump Diffusion Processes." *Operations Research*, 54(2), 217-231.
//!   (Exact scheme, computationally expensive) `docs/REFERENCES.md#broadie-kaya-2006-exact-heston`
//!
//! ## Calibration and Applications
//!
//! - Bakshi, G., Cao, C., & Chen, Z. (1997). "Empirical Performance of Alternative
//!   Option Pricing Models." *Journal of Finance*, 52(5), 2003-2049.
//!
//! - Gatheral, J. (2006). *The Volatility Surface: A Practitioner's Guide*. Wiley.
//!   (Practical calibration techniques) `docs/REFERENCES.md#gatheral-volatility-surface`
//!
//! # Examples
//!
//! ```
//! use finstack_quant_models::monte_carlo::process::heston::HestonProcessParams;
//! use finstack_quant_models::monte_carlo::process::heston::HestonProcess;
//!
//! // Typical calibrated parameters for equity index
//! let params = HestonProcessParams::new(
//!     0.05,   // r = 5% risk-free rate
//!     0.02,   // q = 2% dividend yield
//!     2.0,    // κ = mean reversion speed
//!     0.04,   // θ = long-term variance (20% long-term vol)
//!     0.3,    // σᵥ = vol of vol
//!     -0.7,   // ρ = correlation (typically negative for equity)
//!     0.04,   // v₀ = initial variance (20% current vol)
//! )
//! .unwrap();
//!
//! let heston = HestonProcess::new(params.clone());
//!
//! // Check Feller condition
//! assert!(params.model.satisfies_feller());
//! ```

use super::super::paths::ProcessParams;
use super::super::traits::StochasticProcess;
use crate::monte_carlo::traits::ProcessMetadata;
use crate::volatility::heston::HestonParams;

#[derive(Debug, Clone, Copy, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(try_from = "RawHestonProcessParams")]
/// Risk-neutral Heston variance dynamics and continuously compounded carry.
///
/// The stochastic parameters are stored once in the canonical models-layer
/// [`HestonParams`]; this wrapper adds only the continuous carry rates required
/// by the simulated spot process.
///
/// # References
///
/// - Heston, S. L. (1993). "A Closed-Form Solution for Options with Stochastic Volatility
///   with Applications to Bond and Currency Options." *Review of Financial Studies*, 6(2), 327-343. `docs/REFERENCES.md#heston-1993`
pub struct HestonProcessParams {
    /// Continuously compounded risk-free rate as an annual decimal.
    pub r: f64,
    /// Continuously compounded dividend or foreign yield as an annual decimal.
    pub q: f64,
    /// Canonical Heston stochastic parameters.
    #[serde(flatten)]
    pub model: HestonParams,
}

/// Raw deserialization state of [`HestonProcessParams`].
///
/// Mirrors the serialized (flat) field layout exactly; conversion runs
/// [`HestonProcessParams::new`] validation. Flat rather than a flattened
/// [`HestonParams`] because serde's `flatten` ignores unknown fields.
#[derive(Debug, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
struct RawHestonProcessParams {
    /// Continuously compounded risk-free rate as an annual decimal.
    r: f64,
    /// Continuously compounded dividend or foreign yield as an annual decimal.
    q: f64,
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

impl TryFrom<RawHestonProcessParams> for HestonProcessParams {
    type Error = finstack_quant_core::Error;

    fn try_from(raw: RawHestonProcessParams) -> finstack_quant_core::Result<Self> {
        Self::new(
            raw.r,
            raw.q,
            raw.kappa,
            raw.theta,
            raw.vol_of_vol,
            raw.rho,
            raw.v0,
        )
    }
}

impl HestonProcessParams {
    /// Create new Heston model parameters
    ///
    /// # Arguments
    ///
    /// * `r` - Continuously compounded risk-free rate in decimal annual units
    /// * `q` - Continuous dividend yield in decimal annual units
    /// * `kappa` - Mean-reversion speed of the stochastic volatility or short-rate factor
    /// * `theta` - Long-run mean level of the mean-reverting stochastic factor
    /// * `vol_of_vol` - Volatility-of-variance parameter for the Heston-style variance process
    /// * `rho` - Instantaneous correlation between Brownian drivers, in `(-1, 1)`
    /// * `v0` - Initial variance level for the stochastic volatility process at time zero
    pub fn new(
        r: f64,
        q: f64,
        kappa: f64,
        theta: f64,
        vol_of_vol: f64,
        rho: f64,
        v0: f64,
    ) -> finstack_quant_core::Result<Self> {
        if !r.is_finite() {
            return Err(finstack_quant_core::Error::Validation(format!(
                "Heston parameter r (risk-free rate) must be finite, got {r}"
            )));
        }
        if !q.is_finite() {
            return Err(finstack_quant_core::Error::Validation(format!(
                "Heston parameter q (dividend yield) must be finite, got {q}"
            )));
        }
        Ok(Self {
            r,
            q,
            model: HestonParams::new(v0, kappa, theta, vol_of_vol, rho)?,
        })
    }
}

/// Whether the square-root variance process satisfies the inclusive Feller condition.
#[must_use]
pub(crate) fn satisfies_feller(kappa: f64, theta: f64, vol_of_vol: f64) -> bool {
    // Binary64 significands have at most 53 bits each. Normalize the
    // exact 106-bit products and compare exponents before significands.
    fn product(x: f64, y: f64, extra: i32) -> (i32, u128) {
        use num_traits::Float;
        let (a, e, _) = x.integer_decode();
        let (b, f, _) = y.integer_decode();
        let bits = u128::from(a) * u128::from(b);
        if bits == 0 {
            return (i32::MIN, 0);
        }
        let shift = bits.leading_zeros();
        (
            i32::from(e) + i32::from(f) + extra - shift as i32,
            bits << shift,
        )
    }
    product(kappa, theta, 1) >= product(vol_of_vol, vol_of_vol, 0)
}

static NEXT_HESTON_PROCESS_ID: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

/// Heston stochastic volatility process.
///
/// State: [S, v] (spot and variance)
/// Factors: 2 correlated Brownian motions
///
/// Requires the dedicated QE-M transition. Its orthogonal spot and
/// variance innovations are independent at the engine boundary.
/// See [`crate::monte_carlo::discretization::qe_heston::QeHeston`] via
/// [`crate::monte_carlo::pricer::heston::price_heston`].
#[derive(Debug, Clone)]
pub struct HestonProcess {
    id: u64,
    params: HestonProcessParams,
    drift_schedule: Option<std::sync::Arc<super::gbm::DriftSchedule>>,
}

impl HestonProcess {
    /// Create a new Heston process.
    ///
    /// # Feller Condition
    ///
    /// This constructor accepts already validated parameters and does not
    /// enforce the Feller condition (2κθ ≥ σᵥ²). The QE-M transition admits attainable zero variance.
    ///
    /// # Arguments
    ///
    /// * `params` - Validated model or algorithm parameters controlling this calculation.
    pub fn new(params: HestonProcessParams) -> Self {
        Self {
            id: NEXT_HESTON_PROCESS_ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
            params,
            drift_schedule: None,
        }
    }

    /// Attach cumulative deterministic asset carry for QE simulation.
    ///
    /// # Arguments
    /// * `schedule` - Cumulative log forward growth in the simulation clock;
    ///   its increments replace constant `(r - q) * dt` in the QE spot step.
    pub fn with_drift_schedule(
        mut self,
        schedule: std::sync::Arc<super::gbm::DriftSchedule>,
    ) -> Self {
        self.id = NEXT_HESTON_PROCESS_ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        self.drift_schedule = Some(schedule);
        self
    }

    #[inline]
    pub(crate) fn instance_id(&self) -> u64 {
        self.id
    }

    pub(crate) fn log_drift_increment(
        &self,
        start: f64,
        end: f64,
    ) -> finstack_quant_core::Result<f64> {
        if let Some(schedule) = &self.drift_schedule {
            return schedule.log_drift_increment(start, end);
        }
        use finstack_quant_core::math::scaled::ScaledFloat;
        ScaledFloat::new(self.params.r)
            .add_scaled(ScaledFloat::new(-self.params.q))
            .mul_scaled(ScaledFloat::new(end - start))
            .to_f64()
    }

    /// Get parameters.
    pub fn params(&self) -> &HestonProcessParams {
        &self.params
    }
}

impl StochasticProcess for HestonProcess {
    fn validate_time_grid(
        &self,
        grid: &finstack_quant_core::math::time_grid::TimeGrid,
    ) -> finstack_quant_core::Result<()> {
        if let Some(s) = &self.drift_schedule {
            s.check_horizon(grid.get_t_max())?;
        }
        Ok(())
    }

    fn populate_path_state(
        &self,
        x: &[f64],
        state: &mut crate::monte_carlo::traits::PathState,
    ) -> finstack_quant_core::Result<()> {
        use crate::monte_carlo::traits::StateKey;
        state.set(StateKey::Spot, x[0]);
        state.set(StateKey::Variance, x[1]);
        Ok(())
    }
    fn validate_initial_domain(&self, initial_state: &[f64]) -> finstack_quant_core::Result<()> {
        if !self.params.r.is_finite() || !self.params.q.is_finite() {
            return Err(finstack_quant_core::Error::Validation(
                "non-finite Heston carry".into(),
            ));
        }
        super::validate_heston_state(initial_state, self.params.model.get_v0())
    }

    fn dedicated_scheme(&self) -> Option<&'static str> {
        Some("qe_heston")
    }

    fn dim(&self) -> usize {
        2 // S and v
    }

    fn num_factors(&self) -> usize {
        2 // Two Brownian motions
    }

    fn drift(&self, _t: f64, x: &[f64], out: &mut [f64]) -> finstack_quant_core::Result<()> {
        let s = x[0];
        let v = x[1];

        // dS/dt = (r - q) S
        out[0] = (self.params.r - self.params.q) * s;

        // dv/dt = κ(θ - v)
        out[1] = self.params.model.get_kappa() * (self.params.model.get_theta() - v);
        Ok(())
    }

    fn diffusion(&self, _t: f64, x: &[f64], out: &mut [f64]) -> finstack_quant_core::Result<()> {
        let s = x[0];
        let v = x[1];
        if !s.is_finite() || s <= 0.0 || !v.is_finite() || v < 0.0 {
            return Err(finstack_quant_core::Error::Validation(
                "invalid Heston state".into(),
            ));
        }
        let sqrt_v = v.sqrt();

        // Diffusion for S: √v S
        out[0] = sqrt_v * s;

        // Diffusion for v: σ_v √v
        out[1] = self.params.model.get_vol_of_vol() * sqrt_v;
        Ok(())
    }

    fn factor_correlation(&self) -> Option<Vec<f64>> {
        let rho = self.params.model.get_rho();
        Some(vec![1.0, rho, rho, 1.0])
    }
}

impl ProcessMetadata for HestonProcess {
    fn metadata(&self) -> ProcessParams {
        let mut params = ProcessParams::new("Heston");
        params.add_param("r", self.params.r);
        params.add_param("q", self.params.q);
        params.add_param("kappa", self.params.model.get_kappa());
        params.add_param("theta", self.params.model.get_theta());
        params.add_param("vol_of_vol", self.params.model.get_vol_of_vol());
        params.add_param("rho", self.params.model.get_rho());
        params.add_param("v0", self.params.model.get_v0());
        if let Some(schedule) = &self.drift_schedule {
            schedule.append_metadata(&mut params);
        }

        // Create 2x2 correlation matrix for [S, v]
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

    #[test]
    fn test_heston_params() {
        let params = HestonProcessParams::new(
            0.05, // r
            0.02, // q
            2.0,  // kappa
            0.04, // theta
            0.3,  // vol_of_vol
            -0.5, // rho
            0.04, // v0
        )
        .expect("valid");

        assert_eq!(params.model.get_kappa(), 2.0);
        assert!(params.model.satisfies_feller());
    }

    #[test]
    fn test_feller_condition() {
        let params_feller =
            HestonProcessParams::new(0.05, 0.02, 2.0, 0.04, 0.2, -0.5, 0.04).expect("valid");
        assert!(params_feller.model.satisfies_feller());

        let params_no_feller =
            HestonProcessParams::new(0.05, 0.02, 0.5, 0.04, 0.5, -0.5, 0.04).expect("valid");
        assert!(!params_no_feller.model.satisfies_feller());
    }

    #[test]
    fn feller_condition_is_inclusive_at_the_boundary() {
        // 2κθ = 2 * 1.0 * 0.045 = 0.09 = σ_v² = 0.3² exactly: the boundary
        // case satisfies the condition (non-attainment holds iff 2κθ ≥ σ_v²).
        assert!(satisfies_feller(1.0, 0.045, 0.3));
        // Just below the boundary it must fail.
        assert!(!satisfies_feller(1.0, 0.045 - 1e-12, 0.3));
        // The params method delegates to the same predicate.
        let boundary =
            HestonProcessParams::new(0.05, 0.02, 1.0, 0.045, 0.3, -0.5, 0.04).expect("valid");
        assert!(boundary.model.satisfies_feller());
    }

    #[test]
    fn test_heston_drift_diffusion() {
        let heston = HestonProcessParams::new(0.05, 0.02, 2.0, 0.04, 0.3, -0.5, 0.04)
            .map(HestonProcess::new)
            .expect("valid");

        let x = vec![100.0_f64, 0.04_f64];
        let mut drift = vec![0.0_f64; 2];
        let mut diffusion = vec![0.0_f64; 2];

        heston.drift(0.0, &x, &mut drift).expect("valid drift");
        heston
            .diffusion(0.0, &x, &mut diffusion)
            .expect("valid diffusion");

        // S drift: (r-q)S = 0.03 * 100 = 3.0
        assert!((drift[0] - 3.0).abs() < 1e-10);

        // v drift: κ(θ-v) = 2.0 * (0.04 - 0.04) = 0
        assert!((drift[1] - 0.0).abs() < 1e-10);

        // S diffusion: √v S = √0.04 * 100 = 0.2 * 100 = 20
        assert!((diffusion[0] - 20.0).abs() < 1e-10);

        // v diffusion: σ_v √v = 0.3 * 0.2 = 0.06
        assert!((diffusion[1] - 0.06).abs() < 1e-10);
    }

    #[test]
    fn test_invalid_params_negative_kappa() {
        assert!(HestonProcessParams::new(0.05, 0.02, -1.0, 0.04, 0.3, -0.5, 0.04).is_err());
    }

    #[test]
    fn test_invalid_params_rho_out_of_range() {
        assert!(HestonProcessParams::new(0.05, 0.02, 2.0, 0.04, 0.3, 1.5, 0.04).is_err());
    }
}
