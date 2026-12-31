//! Ornstein-Uhlenbeck and Hull-White 1-factor processes.
//!
//! Implements the single-factor short-rate model in the Vasicek-style
//! mean-reversion-level convention:
//!
//! ```text
//! dr_t = κ·[θ(t) - r_t] dt + σ dW_t
//! ```
//!
//! where:
//! - κ = mean reversion speed
//! - θ(t) = time-dependent mean reversion *level* (the value the rate is
//!   pulled toward — not the Brigo–Mercurio eq. 3.35 "drift term")
//! - σ = instantaneous volatility
//! - W_t = Brownian motion
//!
//! # Convention — θ(t) is the stationary level
//!
//! The HW1F literature also uses a drift form `(θ_BM(t) - κ·r) dt` in
//! which `θ_BM` is **not** the stationary level but `κ` times the
//! stationary level. Both conventions are valid, but they are not
//! interchangeable: feeding a `θ_BM`-convention value into the drift
//! `κ·(θ - r)` gives a stationary mean off by a factor of κ.
//!
//! This crate exclusively uses the Vasicek-style mean-reversion-level
//! convention. Callers supply an explicit stationary rate level.
//! Dated curve fits use [`crate::rates::hw1f::FittedHullWhite`].
//!
//! The Hull-White 1F model uses a time-dependent θ(t) to fit the initial
//! yield curve; the Ornstein-Uhlenbeck (Vasicek) model uses constant θ.

use super::super::paths::ProcessParams;
use super::super::traits::{PathState, StateKey, StochasticProcess};
use crate::monte_carlo::traits::ProcessMetadata;
use crate::rates::hull_white::HullWhiteParams;
use finstack_quant_core::math::piecewise::PiecewiseConstantCurve;
use finstack_quant_core::math::scaled::{ScaledFloat as Scale, scaled_float_sum};
use finstack_quant_core::{Error, Result};
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT_HW1F_PROCESS_ID: AtomicU64 = AtomicU64::new(1);

/// Validated Hull-White one-factor process parameters.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(try_from = "RawHullWhite1FParams")]
pub struct HullWhite1FParams {
    /// Canonical mean reversion and volatility schedule.
    #[serde(flatten)]
    pub(crate) model: HullWhiteParams,
    /// Piecewise-constant mean-reversion levels.
    theta_curve: Vec<f64>,
    /// Left edges for `theta_curve`, starting at zero.
    theta_times: Vec<f64>,
}

#[derive(serde::Deserialize, schemars::JsonSchema)]
struct RawHullWhite1FParams {
    #[serde(flatten)]
    model: HullWhiteParams,
    theta_curve: Vec<f64>,
    theta_times: Vec<f64>,
}

impl TryFrom<RawHullWhite1FParams> for HullWhite1FParams {
    type Error = finstack_quant_core::Error;

    fn try_from(raw: RawHullWhite1FParams) -> Result<Self> {
        Self::from_parts(raw.model, raw.theta_curve, raw.theta_times)
    }
}

impl HullWhite1FParams {
    /// Create constant-volatility, constant-level Hull-White parameters.
    ///
    /// # Arguments
    ///
    /// * `kappa` - Nonnegative finite mean-reversion speed in inverse years.
    /// * `sigma` - Nonnegative finite short-rate volatility per square-root year.
    /// * `theta` - Finite long-run short-rate level as a decimal.
    ///
    /// # Errors
    ///
    /// Returns an error when any parameter violates its finite/range contract.
    pub fn new(kappa: f64, sigma: f64, theta: f64) -> Result<Self> {
        Self::from_parts(
            HullWhiteParams::constant(kappa, sigma)?,
            vec![theta],
            vec![0.0],
        )
    }

    /// Create constant-volatility parameters with time-dependent θ(t).
    ///
    /// # Arguments
    ///
    /// * `kappa` - Nonnegative finite mean-reversion speed in inverse years.
    /// * `sigma` - Nonnegative finite short-rate volatility per square-root year.
    /// * `theta_curve` - Finite piecewise-constant long-run levels.
    /// * `theta_times` - Strictly increasing segment starts in years, beginning at zero.
    ///
    /// # Errors
    ///
    /// Returns an error when the model or theta schedule is invalid.
    pub fn with_time_dependent_theta(
        kappa: f64,
        sigma: f64,
        theta_curve: Vec<f64>,
        theta_times: Vec<f64>,
    ) -> Result<Self> {
        Self::from_parts(
            HullWhiteParams::constant(kappa, sigma)?,
            theta_curve,
            theta_times,
        )
    }

    /// Create parameters with piecewise-constant volatility and θ(t).
    ///
    /// # Arguments
    ///
    /// * `kappa` - Nonnegative finite mean-reversion speed in inverse years.
    /// * `sigma_times` - Strictly increasing volatility knots starting at zero.
    /// * `sigma_values` - Nonnegative finite volatility values aligned with the knots.
    /// * `theta_curve` - Finite piecewise-constant long-run levels.
    /// * `theta_times` - Strictly increasing segment starts in years, beginning at zero.
    ///
    /// # Errors
    ///
    /// Returns an error when either schedule or mean reversion is invalid.
    pub fn with_piecewise_sigma(
        kappa: f64,
        sigma_times: Vec<f64>,
        sigma_values: Vec<f64>,
        theta_curve: Vec<f64>,
        theta_times: Vec<f64>,
    ) -> Result<Self> {
        Self::from_parts(
            HullWhiteParams::new(
                kappa,
                PiecewiseConstantCurve::new(sigma_times, sigma_values)?,
            )?,
            theta_curve,
            theta_times,
        )
    }

    fn from_parts(
        model: HullWhiteParams,
        theta_curve: Vec<f64>,
        theta_times: Vec<f64>,
    ) -> Result<Self> {
        super::validate_piecewise_knots(&theta_times, &theta_curve, true, "Hull-White theta")?;
        if theta_times[0] != 0. {
            return Err(Error::Validation(
                "Hull-White theta schedule must start at zero".into(),
            ));
        }
        Ok(Self {
            model,
            theta_curve,
            theta_times,
        })
    }

    /// Instantaneous short-rate volatility at `t`.
    ///
    /// # Arguments
    ///
    /// * `t` - Finite nonnegative time from the model origin, in years.
    pub fn sigma_at_time(&self, t: f64) -> Result<f64> {
        self.model.get_sigma(t)
    }

    /// Exact OU state variance over `[t, t + dt]`.
    ///
    /// # Arguments
    ///
    /// * `t` - Nonnegative start time in years from the model origin.
    /// * `dt` - Nonnegative interval in years. A positive interval must advance the start time.
    pub fn sigma_variance(&self, t: f64, dt: f64) -> Result<f64> {
        let end = t + dt;
        if !dt.is_finite() || dt < 0.0 || (dt > 0.0 && end <= t) {
            return Err(finstack_quant_core::Error::Validation(
                "unrepresentable Hull-White variance interval".into(),
            ));
        }
        self.model.state_variance_between(t, end)
    }

    /// Signed right-continuous mean-reversion level, flat after the last knot.
    ///
    /// # Arguments
    ///
    /// * `t` - Nonnegative finite model time in years from the origin.
    pub fn theta_at_time(&self, t: f64) -> Result<f64> {
        if !t.is_finite() || t < 0. {
            return Err(Error::Validation("invalid Hull-White theta time".into()));
        }
        Ok(self.theta_level(t))
    }

    pub(crate) fn theta_level(&self, t: f64) -> f64 {
        self.theta_curve[self
            .theta_times
            .partition_point(|&k| k <= t)
            .saturating_sub(1)]
    }

    /// Exact forcing on the actual endpoints, retaining each signed level's scale.
    pub(crate) fn theta_mean_contribution(&self, start: f64, end: f64) -> Result<Scale> {
        if !start.is_finite() || start < 0. || !end.is_finite() || end <= start {
            return Err(Error::Validation(
                "invalid Hull-White theta interval".into(),
            ));
        }
        let kappa = self.model.kappa;
        if kappa == 0. {
            return Ok(Scale::new(0.));
        }
        let first = self.theta_times.partition_point(|&t| t <= start) - 1;
        let stop = self.theta_times.partition_point(|&t| t < end);
        let segment = |i: usize| {
            let l = start.max(self.theta_times[i]);
            let u = end.min(self.theta_times.get(i + 1).copied().unwrap_or(end));
            let z = kappa * (u - l);
            let weight = if z.is_subnormal() || z == 0. {
                Scale::new(kappa).mul_scaled(Scale::new(u - l))
            } else {
                Scale::new(-(-z).exp_m1())
            };
            Scale::new(self.theta_curve[i])
                .mul_scaled(weight)
                .mul_scaled(decay(kappa, end - u))
        };
        if stop == first + 1 {
            return Ok(segment(first));
        }
        scaled_float_sum((first..stop).map(segment))
    }
}

/// A decay can be smaller than binary64 while its product with a level
/// remains finite. Separate the binary exponent before that multiplication.
pub(crate) fn decay(kappa: f64, width: f64) -> Scale {
    let exponent = -kappa * width;
    if exponent >= -700. {
        return Scale::new(exponent.exp());
    }
    let log2 = exponent * std::f64::consts::LOG2_E;
    if log2 < -4096. {
        return Scale::new(0.);
    }
    Scale::normalize(log2.fract().exp2(), log2.trunc() as i32)
}

/// Hull-White 1-factor short rate process.
///
/// State dimension: 1 (short rate r)
/// Factor dimension: 1 (Brownian motion)
///
/// # SDE
///
/// ```text
/// dr_t = κ[θ(t) - r_t]dt + σ dW_t
/// ```
///
/// # Exact Solution
///
/// For piecewise-constant θ(t), there exists an exact discretization:
///
/// ```text
/// r_{t+Δt} = r_t e^{-κΔt} + θ(1 - e^{-κΔt}) + σ√[(1-e^{-2κΔt})/(2κ)] Z
/// ```
///
/// Use `ExactHullWhite1F` discretization for best accuracy.
#[derive(Debug, Clone)]
pub struct HullWhite1FProcess {
    id: u64,
    params: HullWhite1FParams,
}

impl HullWhite1FProcess {
    /// Create a new Hull-White 1F process.
    ///
    /// # Arguments
    ///
    /// * `params` - Checked mean-reversion speed, signed level knots and annual volatility schedule.
    pub fn new(params: HullWhite1FParams) -> Self {
        Self {
            id: NEXT_HW1F_PROCESS_ID.fetch_add(1, Ordering::Relaxed),
            params,
        }
    }

    /// Monotonic identity for O(1) discretization cache matching.
    #[inline]
    pub(crate) fn instance_id(&self) -> u64 {
        self.id
    }

    /// Borrow the validated process parameters.
    pub fn params(&self) -> &HullWhite1FParams {
        &self.params
    }
}

impl StochasticProcess for HullWhite1FProcess {
    fn dedicated_scheme(&self) -> Option<&'static str> {
        Some("exact_hw1f")
    }

    fn dim(&self) -> usize {
        1
    }

    fn num_factors(&self) -> usize {
        1
    }

    fn drift(&self, t: f64, x: &[f64], out: &mut [f64]) -> finstack_quant_core::Result<()> {
        // μ(r) = κ[θ(t) - r]
        let theta = self.params.theta_at_time(t)?;
        if x.len() != 1 || out.len() != 1 || !x[0].is_finite() {
            return Err(Error::Validation(
                "expected one finite rate and one drift coordinate".into(),
            ));
        }
        out[0] = Scale::new(theta)
            .add_scaled(Scale::new(-x[0]))
            .mul_scaled(Scale::new(self.params.model.kappa))
            .checked_value()?;
        Ok(())
    }

    fn diffusion(&self, t: f64, x: &[f64], out: &mut [f64]) -> finstack_quant_core::Result<()> {
        if x.len() != 1 || out.len() != 1 || !x[0].is_finite() {
            return Err(Error::Validation(
                "expected one finite rate and one diffusion coordinate".into(),
            ));
        }
        out[0] = self.params.sigma_at_time(t)?;
        Ok(())
    }

    /// Publish the signed short rate as a rate observable.
    ///
    /// # Arguments
    ///
    /// * `x` - Process state vector; `x[0]` is the short rate `r_t`.
    /// * `state` - Path-state bag written for the current time step.
    #[inline]
    fn populate_path_state(
        &self,
        x: &[f64],
        state: &mut PathState,
    ) -> finstack_quant_core::Result<()> {
        if x.len() != 1 || !x[0].is_finite() {
            return Err(Error::Validation(
                "expected one finite Hull-White short rate".into(),
            ));
        }
        state.set(StateKey::ShortRate, x[0]);
        Ok(())
    }
}

// The volatility and θ schedules are piecewise and do not fit the scalar
// parameter map; only the mean-reversion speed is recorded.
impl ProcessMetadata for HullWhite1FProcess {
    fn metadata(&self) -> ProcessParams {
        let mut params = ProcessParams::new("HullWhite1F");
        params.add_param("kappa", self.params.model.kappa);
        params.with_factors(vec!["short_rate".to_string()])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_hw1f_params_constant_theta() {
        let params = HullWhite1FParams::new(0.1, 0.01, 0.03).expect("valid parameters");

        assert_eq!(params.model.kappa, 0.1);
        assert_eq!(params.sigma_at_time(0.0).unwrap(), 0.01);
        assert_eq!(params.theta_at_time(0.0).unwrap(), 0.03);
        assert_eq!(params.theta_at_time(1.0).unwrap(), 0.03);
        assert_eq!(params.theta_at_time(10.0).unwrap(), 0.03);
    }

    #[test]
    fn test_hw1f_params_time_dependent_theta() {
        let theta_curve = vec![0.02, 0.03, 0.04];
        let theta_times = vec![0.0, 1.0, 2.0];

        let params =
            HullWhite1FParams::with_time_dependent_theta(0.1, 0.01, theta_curve, theta_times)
                .expect("valid theta schedule");

        assert_eq!(params.theta_at_time(0.0).unwrap(), 0.02);
        assert_eq!(params.theta_at_time(0.5).unwrap(), 0.02);
        assert_eq!(params.theta_at_time(1.0).unwrap(), 0.03);
        assert_eq!(params.theta_at_time(1.5).unwrap(), 0.03);
        assert_eq!(params.theta_at_time(2.0).unwrap(), 0.04);
        assert_eq!(params.theta_at_time(10.0).unwrap(), 0.04);
    }

    #[test]
    fn theta_requires_a_checked_origin_and_rolls_right_at_knots() {
        assert!(HullWhite1FParams::with_time_dependent_theta(1., 0., vec![0.], vec![1.]).is_err());
        let params = HullWhite1FParams::new(0., 0., -0.01).unwrap();
        assert!(params.theta_at_time(-1.).is_err());
        assert!(params.theta_at_time(f64::NAN).is_err());
        let mut state = PathState::new(0, 0.);
        HullWhite1FProcess::new(params)
            .populate_path_state(&[-0.01], &mut state)
            .unwrap();
        assert_eq!(state.get(StateKey::ShortRate), Some(-0.01));
        assert_eq!(state.spot(), None);
    }

    #[test]
    fn test_hw1f_drift() {
        let params = HullWhite1FParams::new(0.1, 0.01, 0.03).expect("valid parameters");
        let process = HullWhite1FProcess::new(params);

        let x = vec![0.04]; // Rate above mean
        let mut drift = vec![0.0];

        process.drift(0.0, &x, &mut drift).expect("valid drift");

        assert!(drift[0] < 0.0);
        // Hand-evaluated mean reversion at a one-point spread (binary64).
        assert_eq!(drift[0], -0.0010000000000000002);
    }

    #[test]
    fn test_hw1f_diffusion() {
        let params = HullWhite1FParams::new(0.1, 0.01, 0.03).expect("valid parameters");
        let process = HullWhite1FProcess::new(params);

        let x = vec![0.05];
        let mut diffusion = vec![0.0];

        process
            .diffusion(0.0, &x, &mut diffusion)
            .expect("valid diffusion");

        assert_eq!(diffusion[0], 0.01);
    }

    #[test]
    fn test_constant_theta_process() {
        let process = crate::monte_carlo::process::ou::HullWhite1FParams::new(0.1, 0.01, 0.03)
            .map(HullWhite1FProcess::new)
            .expect("valid Vasicek parameters");

        assert_eq!(process.params().model.kappa, 0.1);
        assert_eq!(process.params().sigma_at_time(0.0).unwrap(), 0.01);
        assert_eq!(process.params().theta_at_time(0.0).unwrap(), 0.03);
    }

    #[test]
    fn piecewise_sigma_uses_the_active_segment() {
        let params = HullWhite1FParams::with_piecewise_sigma(
            0.1,
            vec![0.0, 1.0],
            vec![0.01, 0.02],
            vec![0.03],
            vec![0.0],
        )
        .expect("valid schedule");

        assert_eq!(params.sigma_at_time(0.5).unwrap(), 0.01);
        assert_eq!(params.sigma_at_time(1.0).unwrap(), 0.02);
        assert_eq!(params.sigma_at_time(10.0).unwrap(), 0.02);
    }
}
