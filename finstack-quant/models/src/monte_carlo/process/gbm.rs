//! Geometric Brownian Motion (GBM) process for equity and FX simulation.
//!
//! Implements the standard stochastic differential equation for asset prices
//! under the risk-neutral measure. This is the fundamental process underlying
//! the Black-Scholes-Merton framework.
//!
//! # Stochastic Differential Equation
//!
//! Under the risk-neutral measure ℚ:
//!
//! ```text
//! dS_t = (r - q) S_t dt + σ S_t dW_t
//! ```
//!
//! where:
//! - **S_t**: Asset price at time t
//! - **r**: Risk-free interest rate (continuously compounded)
//! - **q**: Dividend yield (equity) or foreign rate (FX)
//! - **σ**: Volatility (constant in standard GBM)
//! - **W_t**: Standard Brownian motion under ℚ
//!
//! # Exact Simulation
//!
//! GBM admits exact simulation without discretization bias. The solution is:
//!
//! ```text
//! S_{t+Δt} = S_t · exp[(r - q - σ²/2)Δt + σ√Δt · Z]
//! ```
//!
//! where Z ~ N(0,1). This is **unbiased** regardless of step size Δt.
//!
//! # Applications
//!
//! - **Equity options**: Standard model for single-stock options
//! - **FX options**: Garman-Kohlhagen model (GBM with two rates)
//! - **Index options**: Assuming constant dividend yield
//! - **Commodity options**: With convenience yield q
//!
//! # Limitations
//!
//! GBM assumes:
//! - Constant volatility (no smile/skew)
//! - Lognormal returns (no jumps)
//! - Continuous trading
//! - No transaction costs
//!
//! For more realistic models, see:
//! - [`crate::monte_carlo::process::heston::HestonProcess`] for stochastic volatility
//! - Local volatility models for calibrated smiles
//!
//! # References
//!
//! - Black, F., & Scholes, M. (1973). "The Pricing of Options and Corporate
//!   Liabilities." *Journal of Political Economy*, 81(3), 637-654. `docs/REFERENCES.md#black-scholes-1973`
//!
//!
//! - Merton, R. C. (1973). "Theory of Rational Option Pricing."
//!   *Bell Journal of Economics and Management Science*, 4(1), 141-183. `docs/REFERENCES.md#merton-1973`
//!
//!
//! - Glasserman, P. (2003). *Monte Carlo Methods in Financial Engineering*.
//!   Springer. Section 3.1: Generating Sample Paths. pp. 97-103. `docs/REFERENCES.md#glasserman-2004-monte-carlo`
//!
//!
//! # Examples
//!
//! ```rust
//! use finstack_quant_models::monte_carlo::process::gbm::GbmProcess;
//! use finstack_quant_models::monte_carlo::traits::StochasticProcess;
//!
//! let gbm = finstack_quant_models::monte_carlo::process::gbm::GbmParams::new(
//!     0.05,  // r = 5% risk-free rate
//!     0.02,  // q = 2% dividend yield
//!     0.20,  // sigma = 20% volatility
//! ).map(GbmProcess::new)
//! .unwrap();
//!
//! let mut drift = [0.0];
//! let mut diffusion = [0.0];
//! gbm.drift(0.0, &[100.0], &mut drift).expect("valid drift");
//! gbm.diffusion(0.0, &[100.0], &mut diffusion).expect("valid diffusion");
//!
//! assert_eq!(gbm.dim(), 1);
//! assert!((drift[0] - 3.0).abs() < 1e-12);
//! assert!((diffusion[0] - 20.0).abs() < 1e-12);
//! ```
//!
//! Full pricing example:
//!
//! ```
//! use finstack_quant_core::currency::Currency;
//! use finstack_quant_models::monte_carlo::discretization::exact::ExactGbm;
//! use finstack_quant_models::monte_carlo::engine::{McEngine, McEngineConfig, McPricingInputs};
//! use finstack_quant_models::monte_carlo::payoff::vanilla::European;
//! use finstack_quant_models::types::OptionType;
//! use finstack_quant_models::monte_carlo::process::gbm::GbmProcess;
//! use finstack_quant_models::monte_carlo::rng::philox::PhiloxRng;
//!
//! let engine = McEngine::new(
//!     McEngineConfig::uniform(10_000, 1.0, 252, false, false)
//!         .expect("valid engine"),
//! );
//! let rng = PhiloxRng::with_stream(42, 0);
//!
//! let gbm = finstack_quant_models::monte_carlo::process::gbm::GbmParams::new(
//!     0.05,  // r = 5% risk-free rate
//!     0.02,  // q = 2% dividend yield
//!     0.20,  // sigma = 20% volatility
//! ).map(GbmProcess::new).unwrap();
//! let disc = ExactGbm::new();
//! let payoff = European::new(OptionType::Call, 100.0, 1.0, 252).expect("valid payoff");
//! let result = engine
//!     .price(McPricingInputs {
//!         rng: &rng,
//!         process: &gbm,
//!         disc: &disc,
//!         initial_state: &[100.0],
//!         payoff: &payoff,
//!         currency: Currency::USD,
//!         discount_factor: 0.951229424500714,
//!     })
//!     .unwrap();
//!
//! // QuantLib Black-Scholes call, 1Y, within four sampling standard errors.
//! assert!((result.estimate.mean.amount() - 9.227005508154061).abs() < 4.0 * result.estimate.stderr.unwrap());
//! ```

use super::super::paths::ProcessParams;
use super::super::traits::{PathState, StateKey, StochasticProcess};
use crate::monte_carlo::traits::ProcessMetadata;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

/// Monotonic instance identifier shared by [`GbmProcess`] and [`MultiGbmProcess`]
/// so prepared discretizations can validate process identity in `O(1)` without
/// cross-type ID collisions.
static NEXT_GBM_PROCESS_ID: AtomicU64 = AtomicU64::new(1);

finstack_quant_core::wire_fields! {
/// Geometric Brownian Motion parameters.
#[derive(Debug, Clone, schemars::JsonSchema)]
#[schemars(deny_unknown_fields)]
pub struct GbmParams {
    /// Risk-free rate (annual)
    pub(crate) r: f64,
    /// Dividend/foreign rate (annual)
    pub(crate) q: f64,
    /// Volatility (annual)
    #[schemars(range(min=0.0))]
    pub(crate) sigma: f64,
}

#[serde(remote="GbmParams",deny_unknown_fields)]
struct GbmParamsWire;
}
finstack_quant_core::checked_wire!(GbmParams, GbmParamsWire, GbmParams::validate);
impl GbmParams {
    fn validate(&self) -> finstack_quant_core::Result<()> {
        Self::new(self.r, self.q, self.sigma).map(|_| ())
    }

    /// Create new GBM parameters with validation.
    ///
    /// # Errors
    ///
    /// Returns an error if:
    /// - `r` is non-finite
    /// - `q` is non-finite
    /// - `sigma` is non-finite or negative
    ///
    /// # Arguments
    ///
    /// * `r` - Continuously compounded risk-free rate in decimal annual units
    /// * `q` - Continuous dividend yield in decimal annual units
    /// * `sigma` - Diffusion volatility of the process in decimal annual units
    pub fn new(r: f64, q: f64, sigma: f64) -> finstack_quant_core::Result<Self> {
        if !r.is_finite() {
            return Err(finstack_quant_core::Error::Validation(format!(
                "GBM r (risk-free rate) must be finite, got {r}"
            )));
        }
        if !q.is_finite() {
            return Err(finstack_quant_core::Error::Validation(format!(
                "GBM q (dividend yield) must be finite, got {q}"
            )));
        }
        if !sigma.is_finite() || sigma < 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "GBM sigma (volatility) must be finite and non-negative, got {sigma}"
            )));
        }
        Ok(Self { r, q, sigma })
    }
}

/// Deterministic time-varying drift schedule for GBM exact simulation.
///
/// Holds the cumulative risk-neutral log-drift `M(t) = ∫₀ᵗ (r(u) − q(u)) du`
/// sampled at a sorted set of knot times, with linear interpolation between
/// knots (equivalently: piecewise-constant instantaneous drift). The standard
/// constant-drift GBM is the special case `M(t) = (r − q)·t`.
///
/// Attaching a schedule to a [`GbmProcess`] lets
/// [`ExactGbm`](crate::monte_carlo::discretization::exact::ExactGbm) price path-dependent
/// payoffs (Asian, lookback) on a non-flat rate curve without the per-fixing
/// forward bias a single maturity-averaged drift introduces.
///
/// GBM and Heston capture store each original knot as `drift_time_{i}` in
/// years and `cumulative_drift_{i}` in log units with zero-based indices.
#[derive(Debug, Clone)]
pub struct DriftSchedule {
    /// Sorted, strictly increasing knot times (years).
    times: Vec<f64>,
    /// Cumulative log-drift `M(t)` at each knot. Only differences are used, so
    /// the absolute offset is immaterial.
    cumulative_drift: Vec<f64>,
}

impl DriftSchedule {
    /// Build a drift schedule from knot times and cumulative log-drift values.
    ///
    /// # Errors
    ///
    /// Returns an error if the inputs are inconsistent: mismatched lengths,
    /// fewer than two knots, times not strictly increasing, or any non-finite
    /// value.
    pub fn new(times: Vec<f64>, cumulative_drift: Vec<f64>) -> finstack_quant_core::Result<Self> {
        if times.len() != cumulative_drift.len() {
            return Err(finstack_quant_core::Error::Validation(format!(
                "DriftSchedule: times ({}) and cumulative_drift ({}) length mismatch",
                times.len(),
                cumulative_drift.len()
            )));
        }
        if times.len() < 2 || times[0] != 0.0 {
            return Err(finstack_quant_core::Error::Validation(
                "DriftSchedule requires at least two knots starting at zero".to_string(),
            ));
        }
        for w in times.windows(2) {
            if w[1] <= w[0] {
                return Err(finstack_quant_core::Error::Validation(
                    "DriftSchedule times must be strictly increasing".to_string(),
                ));
            }
        }
        if times
            .iter()
            .chain(cumulative_drift.iter())
            .any(|v| !v.is_finite())
        {
            return Err(finstack_quant_core::Error::Validation(
                "DriftSchedule times and cumulative_drift values must be finite".to_string(),
            ));
        }
        Ok(Self {
            times,
            cumulative_drift,
        })
    }

    /// Keep the original knots, including the origin, so a consumer can
    /// reproduce the exact drift increments even when observation dates
    /// do not coincide with the pricing grid.
    pub(super) fn append_metadata(&self, params: &mut ProcessParams) {
        for (i, (&time, &drift)) in self.times.iter().zip(&self.cumulative_drift).enumerate() {
            params.add_param(format!("drift_time_{i}"), time);
            params.add_param(format!("cumulative_drift_{i}"), drift);
        }
    }

    /// Interpolated cumulative log carry, including the authored offset.
    ///
    /// # Arguments
    ///
    /// * `t` - Finite nonnegative model time within the supplied knots.
    pub fn cumulative(&self, t: f64) -> finstack_quant_core::Result<f64> {
        self.check_horizon(t)?;
        let i = self.times.partition_point(|&k| k < t);
        if self.times[i].eq(&t) {
            return Ok(self.cumulative_drift[i]);
        }
        let a = self.times[i - 1];
        let b = self.times[i];
        let w = (t - a) / (b - a);
        Ok(self.cumulative_drift[i - 1] * (1. - w) + self.cumulative_drift[i] * w)
    }

    pub(crate) fn check_horizon(&self, t: f64) -> finstack_quant_core::Result<()> {
        if !t.is_finite() || t < 0. || t > self.times[self.times.len() - 1] {
            return Err(finstack_quant_core::Error::Validation(
                "carry query outside drift schedule".into(),
            ));
        }
        Ok(())
    }

    /// Integrated carry over the covered interval, independent of the offset.
    ///
    /// # Arguments
    ///
    /// * `t0` - Covered left endpoint in model years.
    /// * `t1` - Covered right endpoint in model years at or after `t0`.
    pub fn log_drift_increment(&self, t0: f64, t1: f64) -> finstack_quant_core::Result<f64> {
        use finstack_quant_core::math::scaled::{ScaledFloat as Scale, scaled_float_sum};
        self.check_horizon(t0)?;
        self.check_horizon(t1)?;
        if t0 > t1 {
            return Err(finstack_quant_core::Error::Validation(
                "reversed carry interval".into(),
            ));
        }
        if t0.eq(&t1) {
            return Ok(0.);
        }
        let first = self.times.partition_point(|&k| k <= t0);
        let last = self.times.partition_point(|&k| k < t1);
        scaled_float_sum((first..=last).map(|i| {
            let a = self.times[i - 1];
            let b = self.times[i];
            let width = Scale::new(t1.min(b) - t0.max(a));
            let change = Scale::new(self.cumulative_drift[i])
                .add_scaled(Scale::new(-self.cumulative_drift[i - 1]));
            change.mul_scaled(width).div_scaled(Scale::new(b - a))
        }))?
        .to_f64()
    }
}

/// Single-factor GBM process (1D).
///
/// State: S (spot price)
/// Factor: 1 Brownian motion
#[derive(Debug, Clone)]
pub struct GbmProcess {
    id: u64,
    params: GbmParams,
    /// Optional deterministic time-varying drift schedule. When present,
    /// `ExactGbm` uses it instead of the constant `(r − q)` drift.
    drift_schedule: Option<Arc<DriftSchedule>>,
}

impl GbmProcess {
    /// Create a new GBM process.
    ///
    /// # Arguments
    ///
    /// * `params` - Validated annual risk-free rate, proportional yield and volatility.
    pub fn new(params: GbmParams) -> Self {
        Self {
            id: NEXT_GBM_PROCESS_ID.fetch_add(1, Ordering::Relaxed),
            params,
            drift_schedule: None,
        }
    }

    /// Attach a deterministic time-varying drift schedule.
    ///
    /// When present, [`ExactGbm`](crate::monte_carlo::discretization::exact::ExactGbm) uses
    /// the schedule's per-step log-drift increment instead of the constant
    /// `(r − q)·Δt`, removing the per-fixing forward bias on a non-flat rate
    /// curve. This process requires exact GBM stepping.
    ///
    /// # Arguments
    ///
    /// * `schedule` - Cumulative net carry in model years, covering the run horizon.
    pub fn with_drift_schedule(mut self, schedule: Arc<DriftSchedule>) -> Self {
        self.id = NEXT_GBM_PROCESS_ID.fetch_add(1, Ordering::Relaxed);
        self.drift_schedule = Some(schedule);
        self
    }

    #[inline]
    pub(crate) fn instance_id(&self) -> u64 {
        self.id
    }

    /// Get parameters.
    pub fn params(&self) -> &GbmParams {
        &self.params
    }

    /// Time-varying drift schedule, if one is attached.
    pub fn drift_schedule(&self) -> Option<&DriftSchedule> {
        self.drift_schedule.as_deref()
    }

    /// Risk-neutral drift rate.
    pub fn drift_rate(&self) -> f64 {
        self.params.r - self.params.q
    }

    /// Volatility.
    pub fn volatility(&self) -> f64 {
        self.params.sigma
    }
}

impl StochasticProcess for GbmProcess {
    fn validate_time_grid(
        &self,
        grid: &finstack_quant_core::math::time_grid::TimeGrid,
    ) -> finstack_quant_core::Result<()> {
        if let Some(s) = self.drift_schedule() {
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
        Ok(())
    }
    fn validate_initial_domain(&self, initial_state: &[f64]) -> finstack_quant_core::Result<()> {
        super::validate_initial_spots(initial_state)
    }

    fn dedicated_scheme(&self) -> Option<&'static str> {
        Some("exact_gbm")
    }

    fn dim(&self) -> usize {
        1
    }

    fn num_factors(&self) -> usize {
        1
    }

    fn drift(&self, t: f64, x: &[f64], out: &mut [f64]) -> finstack_quant_core::Result<()> {
        super::validate_query(self.dim(), t, x, out)?;
        super::validate_initial_spots(x)?;
        // μ(S) = (r - q) S
        out[0] = if let Some(schedule) = self.drift_schedule() {
            use finstack_quant_core::math::scaled::ScaledFloat as Scale;
            let i = schedule.times.partition_point(|&k| k <= t);
            if i == schedule.times.len() {
                return Err(finstack_quant_core::Error::Validation(
                    "drift schedule has no outgoing cell".into(),
                ));
            }
            Scale::new(schedule.cumulative_drift[i])
                .add_scaled(Scale::new(-schedule.cumulative_drift[i - 1]))
                .div_scaled(Scale::new(schedule.times[i] - schedule.times[i - 1]))
                .mul_scaled(Scale::new(x[0]))
                .checked_value()?
        } else {
            super::scaled_difference(self.params.r, self.params.q, x[0])?
        };
        Ok(())
    }

    fn diffusion(&self, t: f64, x: &[f64], out: &mut [f64]) -> finstack_quant_core::Result<()> {
        super::validate_query(self.dim(), t, x, out)?;
        super::validate_initial_spots(x)?;
        // σ(S) = σ S
        out[0] = super::scaled_difference(self.params.sigma, 0.0, x[0])?;
        Ok(())
    }
}

impl ProcessMetadata for GbmProcess {
    fn metadata(&self) -> ProcessParams {
        let mut params = ProcessParams::new("GBM");
        params.add_param("r", self.params.r);
        params.add_param("q", self.params.q);
        params.add_param("sigma", self.params.sigma);
        if let Some(schedule) = &self.drift_schedule {
            schedule.append_metadata(&mut params);
        }
        params.with_factors(vec!["spot".to_string()])
    }
}

/// Multi-factor GBM (for correlated assets).
///
/// State: [S_1, S_2, ..., S_n]
/// Factors: n correlated Brownian motions
///
/// Each asset i follows:
/// ```text
/// dS_i = (r - q_i) S_i dt + σ_i S_i dW_i
/// ```
///
/// where W_i are correlated via a correlation matrix ρ.
#[derive(Debug, Clone)]
pub struct MultiGbmProcess {
    id: u64,
    /// Parameters for each asset
    params: Vec<GbmParams>,
    /// Correlation matrix (n x n, row-major)
    correlation: Option<Vec<f64>>,
    /// Conditional-variance tolerance in [0, 1), supplied only with a correlation matrix.
    pivot_tolerance: Option<f64>,
    spot_alias: Option<usize>,
}

impl MultiGbmProcess {
    /// Create a multi-factor GBM process.
    ///
    /// # Arguments
    ///
    /// * `params` - Parameters for each asset
    /// * `correlation` - Optional correlation matrix (if None, assumes independence)
    /// * `pivot_tolerance` - Finite conditional-variance threshold in [0, 1), required with a driver matrix and omitted otherwise.
    ///
    /// # Errors
    ///
    /// Returns an error if a supplied correlation matrix is malformed or not
    /// positive semi-definite.
    pub fn new(
        params: Vec<GbmParams>,
        correlation: Option<Vec<f64>>,
        pivot_tolerance: Option<f64>,
    ) -> finstack_quant_core::Result<Self> {
        let n = params.len();
        if n == 0 {
            return Err(finstack_quant_core::Error::Validation(
                "multi-GBM requires at least one asset".into(),
            ));
        }
        for p in &params {
            GbmParams::new(p.r, p.q, p.sigma)?;
        }
        super::validate_driver(correlation.as_deref(), n, pivot_tolerance)?;
        Ok(Self {
            id: NEXT_GBM_PROCESS_ID.fetch_add(1, Ordering::Relaxed),
            params,
            correlation,
            pivot_tolerance,
            spot_alias: None,
        })
    }

    pub(crate) fn instance_id(&self) -> u64 {
        self.id
    }

    /// Expose one selected asset as the scalar spot for a single-asset payoff.
    ///
    /// # Arguments
    ///
    /// * `index` - Zero-based asset position in the validated parameter order.
    pub fn with_spot_alias(mut self, index: usize) -> finstack_quant_core::Result<Self> {
        if index >= self.params.len() {
            return Err(finstack_quant_core::Error::Validation(
                "GBM spot alias exceeds the asset count".into(),
            ));
        }
        self.spot_alias = Some(index);
        Ok(self)
    }

    pub(crate) fn asset_params(&self, i: usize) -> &GbmParams {
        &self.params[i]
    }

    /// Get correlation matrix (if set).
    pub fn correlation(&self) -> Option<&[f64]> {
        self.correlation.as_deref()
    }
}

impl StochasticProcess for MultiGbmProcess {
    fn dedicated_scheme(&self) -> Option<&'static str> {
        Some("exact_multi_gbm")
    }
    fn validate_initial_domain(&self, initial_state: &[f64]) -> finstack_quant_core::Result<()> {
        super::validate_initial_spots(initial_state)
    }

    fn dim(&self) -> usize {
        self.params.len()
    }

    fn num_factors(&self) -> usize {
        self.params.len()
    }

    fn drift(&self, t: f64, x: &[f64], out: &mut [f64]) -> finstack_quant_core::Result<()> {
        super::validate_query(self.dim(), t, x, out)?;
        super::validate_initial_spots(x)?;
        for (i, params) in self.params.iter().enumerate() {
            out[i] = super::scaled_difference(params.r, params.q, x[i])?;
        }
        Ok(())
    }

    fn diffusion(&self, t: f64, x: &[f64], out: &mut [f64]) -> finstack_quant_core::Result<()> {
        super::validate_query(self.dim(), t, x, out)?;
        super::validate_initial_spots(x)?;
        for (i, params) in self.params.iter().enumerate() {
            out[i] = super::scaled_difference(params.sigma, 0.0, x[i])?;
        }
        Ok(())
    }

    fn correlation_tolerance(&self) -> Option<f64> {
        self.pivot_tolerance
    }

    fn factor_correlation(&self) -> Option<Vec<f64>> {
        self.correlation.clone()
    }

    #[inline]
    fn populate_path_state(
        &self,
        x: &[f64],
        state: &mut PathState,
    ) -> finstack_quant_core::Result<()> {
        self.validate_initial_state(x)?;
        if let Some(index) = self.spot_alias {
            state.set(StateKey::Spot, x[index]);
        }
        state.set_indexed_spots(x);
        Ok(())
    }
}

impl ProcessMetadata for MultiGbmProcess {
    fn metadata(&self) -> ProcessParams {
        let mut params = ProcessParams::new("MultiGBM");

        if let Some(index) = self.spot_alias {
            params.add_param("spot_alias", index as f64);
        }
        // Add per-asset parameters
        for (i, asset_params) in self.params.iter().enumerate() {
            params.add_param(format!("r_{}", i), asset_params.r);
            params.add_param(format!("q_{}", i), asset_params.q);
            params.add_param(format!("sigma_{}", i), asset_params.sigma);
        }

        // Add correlation matrix if present
        if let Some(tol) = self.pivot_tolerance {
            params.add_param("pivot_tolerance", tol);
        }
        let params = if let Some(ref corr) = self.correlation {
            params.with_correlation(corr.clone())
        } else {
            params
        };

        // Add factor names
        let factor_names: Vec<String> = (0..self.params.len())
            .map(|i| format!("spot_{}", i))
            .collect();
        params.with_factors(factor_names)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::monte_carlo::traits::PathState;

    #[test]
    fn test_gbm_creation() {
        let params = GbmParams::new(0.05, 0.02, 0.2).unwrap();
        let gbm = GbmProcess::new(params);

        assert_eq!(gbm.dim(), 1);
        assert!((gbm.drift_rate() - 0.03).abs() < 1e-10); // r - q
        assert!((gbm.volatility() - 0.2).abs() < 1e-10);

        let metadata = gbm.metadata();
        assert_eq!(metadata.process_type, "GBM");
        assert_eq!(metadata.parameters.get("r"), Some(&0.05));
        assert_eq!(metadata.parameters.get("q"), Some(&0.02));
        assert_eq!(metadata.parameters.get("sigma"), Some(&0.2));
        assert_eq!(metadata.factor_names, vec!["spot".to_string()]);
        assert!(metadata.correlation.is_none());
    }

    #[test]
    fn schedule_has_a_checked_right_hand_drift() {
        let p = GbmProcess::new(GbmParams::new(0.0, 0.0, 0.1).unwrap()).with_drift_schedule(
            std::sync::Arc::new(
                DriftSchedule::new(vec![0.0, 1.0, 2.0], vec![1.0, 1.25, 1.125]).unwrap(),
            ),
        );
        let mut out = [0.0];
        p.drift(1.0, &[80.0], &mut out).unwrap();
        // Next unit cell has log carry -1/8, on 80 units.
        assert_eq!(out, [-10.0]);
        assert!(p.drift(2.0, &[80.0], &mut out).is_err());
        assert!(p.drift(0.0, &[], &mut out).is_err());
        assert!(p.diffusion(0.0, &[80.0], &mut []).is_err());
    }

    #[test]
    fn test_gbm_drift_diffusion() {
        let gbm = crate::monte_carlo::process::gbm::GbmParams::new(0.05, 0.02, 0.2)
            .map(GbmProcess::new)
            .unwrap();
        let x = [100.0];
        let mut drift = [0.0];
        let mut diffusion = [0.0];

        gbm.drift(0.0, &x, &mut drift).expect("valid drift");
        gbm.diffusion(0.0, &x, &mut diffusion)
            .expect("valid diffusion");

        assert!((drift[0] - 3.0).abs() < 1e-10); // 0.03 * 100
        assert!((diffusion[0] - 20.0).abs() < 1e-10); // 0.2 * 100
    }

    #[test]
    fn test_multi_gbm() {
        let params = vec![
            GbmParams::new(0.05, 0.02, 0.2).unwrap(),
            GbmParams::new(0.05, 0.03, 0.3).unwrap(),
        ];
        let multi_gbm = MultiGbmProcess::new(params, None, None).unwrap();

        assert_eq!(multi_gbm.dim(), 2);
        assert!(multi_gbm.factor_correlation().is_none());
    }

    #[test]
    fn test_multi_gbm_with_correlation() {
        let params = vec![
            GbmParams::new(0.05, 0.02, 0.2).unwrap(),
            GbmParams::new(0.05, 0.03, 0.3).unwrap(),
        ];
        // Correlation matrix: [[1.0, 0.5], [0.5, 1.0]]
        let corr = vec![1.0, 0.5, 0.5, 1.0];
        let multi_gbm = MultiGbmProcess::new(params, Some(corr), Some(0.0)).unwrap();

        assert!(multi_gbm.factor_correlation().is_some());
        assert!(multi_gbm.correlation().is_some());
    }

    #[test]
    fn test_multi_gbm_populates_indexed_spot_state() {
        let params = vec![
            GbmParams::new(0.05, 0.02, 0.2).unwrap(),
            GbmParams::new(0.05, 0.03, 0.3).unwrap(),
        ];
        let process = MultiGbmProcess::new(params, None, None).unwrap();
        let mut state = PathState::new(0, 0.0);

        process
            .populate_path_state(&[100.0, 120.0], &mut state)
            .unwrap();

        assert_eq!(state.get(StateKey::Spot), None);
        let mapped = process.with_spot_alias(1).unwrap();
        mapped
            .populate_path_state(&[100., 120.], &mut state)
            .unwrap();
        assert_eq!(state.get(StateKey::Spot), Some(120.));
        assert_eq!(state.indexed_spot(0), Some(100.0));
        assert_eq!(state.indexed_spot(1), Some(120.0));
    }

    #[test]
    fn test_multi_gbm_new_rejects_asymmetric_correlation() {
        let params = vec![
            GbmParams::new(0.05, 0.02, 0.2).unwrap(),
            GbmParams::new(0.05, 0.03, 0.3).unwrap(),
        ];
        let corr = vec![1.0, 0.2, 0.4, 1.0];

        assert!(MultiGbmProcess::new(params, Some(corr), Some(0.0)).is_err());
    }

    #[test]
    fn drift_schedule_constant_drift_matches_linear() {
        // M(t) = (r-q)*t reproduces the constant-drift increment exactly, so a
        // flat-curve schedule is bit-equivalent to the constant-drift GBM.
        let times = vec![0.0, 0.25, 0.5, 1.0];
        let cum = vec![0.0, 0.0075, 0.015, 0.03];
        let sched = DriftSchedule::new(times, cum).expect("valid schedule");

        for (t0, t1, expected) in [
            (0.0, 0.25, 0.0075),
            (0.1, 0.4, 0.009),
            (0.5, 1.0, 0.015),
            (0.3, 0.3, 0.0),
        ] {
            let inc = sched.log_drift_increment(t0, t1).unwrap();
            assert!(
                (inc - expected).abs() < 1e-12,
                "increment {inc} over [{t0},{t1}] should be {expected}"
            );
        }
    }

    #[test]
    fn drift_schedule_interpolates_within_coverage() {
        // Front-loaded cumulative drift: steeper over the first year.
        let sched =
            DriftSchedule::new(vec![0.0, 1.0, 2.0], vec![0.0, 0.06, 0.08]).expect("valid schedule");

        assert!((sched.cumulative(0.5).unwrap() - 0.03).abs() < 1e-12); // linear in [0,1]
        assert!((sched.cumulative(1.5).unwrap() - 0.07).abs() < 1e-12); // linear in [1,2]
        assert!(sched.cumulative(3.0).is_err());
        // A quarter increment above a 2^52 offset is lost by subtracting
        // separately rounded cumulative levels.
        let offset =
            DriftSchedule::new(vec![0., 1.], vec![4503599627370496., 4503599627370497.]).unwrap();
        assert_eq!(offset.log_drift_increment(0., 0.25).unwrap(), 0.25);

        assert!(
            sched.log_drift_increment(0.0, 1.0).unwrap()
                > sched.log_drift_increment(1.0, 2.0).unwrap(),
            "front-loaded schedule must carry more drift in its first half"
        );
    }

    #[test]
    fn drift_schedule_rejects_invalid_inputs() {
        assert!(
            DriftSchedule::new(vec![0.0], vec![0.0]).is_err(),
            "fewer than two knots must be rejected"
        );
        assert!(
            DriftSchedule::new(vec![0.0, 1.0], vec![0.0]).is_err(),
            "length mismatch must be rejected"
        );
        assert!(
            DriftSchedule::new(vec![0.0, 1.0, 1.0], vec![0.0, 0.03, 0.05]).is_err(),
            "non-increasing times must be rejected"
        );
        assert!(
            DriftSchedule::new(vec![0.0, f64::NAN], vec![0.0, 0.03]).is_err(),
            "non-finite time must be rejected"
        );
    }

    #[test]
    fn capture_metadata_records_each_effective_gbm_and_heston_drift_knot() {
        use crate::monte_carlo::process::heston::{HestonProcess, HestonProcessParams};
        let gbm = GbmProcess::new(GbmParams::new(0.02, 0.01, 0.20).unwrap());
        let heston = HestonProcess::new(
            HestonProcessParams::new(0.02, 0.01, 2.0, 0.04, 0.20, -0.5, 0.04).unwrap(),
        );
        let original = [gbm.metadata(), heston.metadata()];
        let times = [0.0, 0.25, 0.75, 1.0];
        let drifts = [0.0, -0.002, 0.006, 0.01];
        let schedule = Arc::new(DriftSchedule::new(times.to_vec(), drifts.to_vec()).unwrap());
        let effective = [
            gbm.with_drift_schedule(Arc::clone(&schedule)).metadata(),
            heston.with_drift_schedule(schedule).metadata(),
        ];
        for (flat, scheduled) in original.into_iter().zip(effective) {
            assert_eq!(
                scheduled.parameters.len(),
                flat.parameters.len() + 2 * times.len()
            );
            for (key, value) in flat.parameters {
                assert_eq!(scheduled.parameters[&key], value);
            }
            for (i, (time, drift)) in times.into_iter().zip(drifts).enumerate() {
                assert_eq!(scheduled.parameters[&format!("drift_time_{i}")], time);
                assert_eq!(
                    scheduled.parameters[&format!("cumulative_drift_{i}")],
                    drift
                );
            }
        }
    }

    #[test]
    fn gbm_process_carries_optional_drift_schedule() {
        let process = crate::monte_carlo::process::gbm::GbmParams::new(0.05, 0.02, 0.2)
            .map(GbmProcess::new)
            .expect("valid gbm");
        assert!(process.drift_schedule().is_none());

        let sched =
            Arc::new(DriftSchedule::new(vec![0.0, 1.0], vec![0.0, 0.03]).expect("valid schedule"));
        let with_sched = process.with_drift_schedule(sched);
        assert!(with_sched.drift_schedule().is_some());
    }
}
