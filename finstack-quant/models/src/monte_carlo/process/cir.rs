//! CIR (Cox-Ingersoll-Ross) and CIR++ processes.
//!
//! Implements the square-root diffusion process used for modeling:
//! - Short rates (square-root mean reversion)
//! - Stochastic volatility (variance component in Heston)
//! - Credit intensities (default hazard rates)
//!
//! # CIR SDE
//!
//! ```text
//! dv_t = κ(θ - v_t)dt + σ√v_t dW_t
//! ```
//!
//! where:
//! - κ = mean reversion speed
//! - θ = long-term mean
//! - σ = volatility of volatility
//! - v_t ≥ 0 (ensured by QE discretization)
//!
//! # Feller Condition
//!
//! With positive immigration and diffusion, 2κθ ≥ σ² prevents a positive
//! factor from reaching zero. The QE approximation can have its own atom.

use super::super::paths::ProcessParams;
use super::super::traits::{PathState, StateKey, StochasticProcess};
use crate::monte_carlo::traits::ProcessMetadata;

/// CIR process parameters.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(try_from = "RawCirParams")]
pub struct CirParams {
    /// Mean reversion speed per model year.
    kappa: f64,
    /// Long-term mean (θ)
    theta: f64,
    /// Volatility of volatility (σ)
    sigma: f64,
}

#[derive(serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
struct RawCirParams {
    /// Positive mean reversion speed per model year.
    #[schemars(extend("exclusiveMinimum" = 0.0))]
    kappa: f64,
    /// Nonnegative long-run level in factor units.
    #[schemars(range(min = 0.0))]
    theta: f64,
    /// Diffusion in square-root factor units per square root model year.
    #[schemars(range(min = 0.0))]
    sigma: f64,
}
impl TryFrom<RawCirParams> for CirParams {
    type Error = finstack_quant_core::Error;
    fn try_from(raw: RawCirParams) -> Result<Self, Self::Error> {
        Self::new(raw.kappa, raw.theta, raw.sigma)
    }
}
impl CirParams {
    /// Mean reversion speed in inverse model years.
    pub fn get_kappa(&self) -> f64 {
        self.kappa
    }
    /// Nonnegative long-run factor level.
    pub fn get_theta(&self) -> f64 {
        self.theta
    }
    /// Nonnegative diffusion in square-root factor units per square root model year.
    pub fn get_sigma(&self) -> f64 {
        self.sigma
    }

    /// Create new CIR parameters with validation.
    ///
    /// # Errors
    ///
    /// Returns an error if:
    /// - `kappa <= 0` or non-finite
    /// - `theta < 0` or non-finite
    /// - `sigma < 0` or non-finite
    ///
    /// # Arguments
    ///
    /// * `kappa` - Mean-reversion speed of the stochastic volatility or short-rate factor
    /// * `theta` - Long-run mean level of the mean-reverting stochastic factor
    /// * `sigma` - Nonnegative diffusion in square-root factor units per square root model year
    pub fn new(kappa: f64, theta: f64, sigma: f64) -> finstack_quant_core::Result<Self> {
        if !kappa.is_finite() || kappa <= 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "CIR kappa (mean reversion speed) must be positive, got {kappa}"
            )));
        }
        if !theta.is_finite() || theta < 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "CIR theta (long-term mean) must be non-negative, got {theta}"
            )));
        }
        if !sigma.is_finite() || sigma < 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "CIR sigma (volatility) must be non-negative, got {sigma}"
            )));
        }

        Ok(Self {
            kappa,
            theta,
            sigma,
        })
    }

    /// Check if Feller condition is satisfied.
    ///
    /// Feller condition: 2κθ ≥ σ²
    /// A diagnostic only. The deterministic and absorbing limits are admitted.
    pub fn satisfies_feller(&self) -> bool {
        super::heston::satisfies_feller(self.kappa, self.theta, self.sigma)
    }
}

/// CIR process for modeling short rates or intensities.
///
/// State dimension: 1 (variance/rate v)
/// Factor dimension: 1 (Brownian motion)
///
/// # SDE
///
/// ```text
/// dv_t = κ(θ - v_t)dt + σ√v_t dW_t
/// ```
///
/// # Discretization
///
/// The dedicated QE discretization keeps the factor nonnegative.
#[derive(Debug, Clone)]
pub struct CirProcess {
    params: CirParams,
}

impl CirProcess {
    /// Create a new CIR process.
    ///
    /// # Arguments
    ///
    /// * `params` - Checked coefficients for the unshifted square-root factor.
    pub fn new(params: CirParams) -> Self {
        Self { params }
    }

    /// Get parameters.
    pub fn params(&self) -> &CirParams {
        &self.params
    }
}

impl StochasticProcess for CirProcess {
    fn dedicated_scheme(&self) -> Option<&'static str> {
        Some("qe_cir")
    }
    fn validate_initial_domain(&self, initial_state: &[f64]) -> finstack_quant_core::Result<()> {
        if initial_state.len() != 1 || !initial_state[0].is_finite() || initial_state[0] < 0.0 {
            return Err(finstack_quant_core::Error::Validation(
                "CIR requires a single finite non-negative factor".into(),
            ));
        }
        Ok(())
    }

    fn dim(&self) -> usize {
        1
    }

    fn num_factors(&self) -> usize {
        1
    }

    fn drift(&self, _t: f64, x: &[f64], out: &mut [f64]) -> finstack_quant_core::Result<()> {
        out[0] = self.params.kappa * (self.params.theta - x[0]);
        Ok(())
    }

    fn diffusion(&self, _t: f64, x: &[f64], out: &mut [f64]) -> finstack_quant_core::Result<()> {
        self.validate_initial_domain(x)?;
        out[0] = self.params.sigma * x[0].sqrt();
        if !out[0].is_finite() {
            return Err(finstack_quant_core::Error::Internal(
                "CIR diffusion overflow".into(),
            ));
        }
        Ok(())
    }

    #[inline]
    fn populate_path_state(
        &self,
        x: &[f64],
        state: &mut PathState,
    ) -> finstack_quant_core::Result<()> {
        self.validate_initial_domain(x)?;
        state.set(StateKey::ShortRate, x[0]);
        Ok(())
    }
}

impl ProcessMetadata for CirProcess {
    fn metadata(&self) -> ProcessParams {
        let mut params = ProcessParams::new("CIR");
        params.add_param("kappa", self.params.kappa);
        params.add_param("theta", self.params.theta);
        params.add_param("sigma", self.params.sigma);
        params.with_factors(vec!["short_rate".to_string()])
    }
}

/// CIR++ process (shifted CIR for yield curve fitting).
///
/// The CIR++ model adds a deterministic shift φ(t) to CIR:
///
/// ```text
/// r_t = x_t + φ(t)
/// dx_t = κ(θ - x_t)dt + σ√x_t dW_t
/// ```
///
/// where φ(t) is chosen to fit the initial yield curve.
///
/// State dimension: 1 (unshifted factor x, actual rate is x + φ(t))
#[derive(Debug, Clone)]
pub struct CirPlusPlusProcess {
    /// Base CIR process
    cir: CirProcess,
    /// Deterministic shift curve φ(t) (piecewise constant)
    shift_curve: Vec<f64>,
    /// Time breakpoints for φ(t)
    shift_times: Vec<f64>,
}

impl CirPlusPlusProcess {
    /// Create a new CIR++ process.
    ///
    /// # Arguments
    ///
    /// * `cir` - Base CIR process
    /// * `shift_curve` - Deterministic shift values φ as decimal rates, one
    ///   per breakpoint; each applies from its breakpoint until the next
    /// * `shift_times` - Strictly increasing finite start times in years from zero, with a flat tail
    ///
    /// # Errors
    ///
    /// Returns a validation error when the two vectors are empty or differ in
    /// length, any value is non-finite, or the times are not strictly
    /// increasing.
    pub fn new(
        cir: CirProcess,
        shift_curve: Vec<f64>,
        shift_times: Vec<f64>,
    ) -> finstack_quant_core::Result<Self> {
        super::validate_piecewise_knots(&shift_times, &shift_curve, false, "CIR++ shift")?;

        if shift_times[0] != 0.0 {
            return Err(finstack_quant_core::Error::Validation(
                "CIR++ shift must start at zero".into(),
            ));
        }
        Ok(Self {
            cir,
            shift_curve,
            shift_times,
        })
    }

    /// Right-continuous deterministic shift, constant beyond its last knot.
    ///
    /// # Arguments
    ///
    /// * `t` - Nonnegative finite model time in years.
    pub fn shift_at_time(&self, t: f64) -> finstack_quant_core::Result<f64> {
        if !t.is_finite() || t < 0.0 {
            return Err(finstack_quant_core::Error::Validation(
                "CIR++ time must be finite and nonnegative".into(),
            ));
        }
        Ok(super::piecewise_constant_at(
            &self.shift_times,
            &self.shift_curve,
            t,
        ))
    }

    /// Project the factor to a signed decimal short rate.
    ///
    /// # Arguments
    ///
    /// * `x` - Finite nonnegative unshifted factor in decimal rate units.
    /// * `t` - Nonnegative finite model time in years.
    pub fn actual_rate(&self, x: f64, t: f64) -> finstack_quant_core::Result<f64> {
        self.cir.validate_initial_domain(&[x])?;
        let rate = x + self.shift_at_time(t)?;
        if !rate.is_finite() {
            return Err(finstack_quant_core::Error::Internal(
                "CIR++ shifted rate overflow".into(),
            ));
        }
        Ok(rate)
    }

    /// Get base CIR process.
    pub fn cir(&self) -> &CirProcess {
        &self.cir
    }
}

impl StochasticProcess for CirPlusPlusProcess {
    fn dedicated_scheme(&self) -> Option<&'static str> {
        Some("qe_cir")
    }
    fn validate_initial_domain(&self, initial_state: &[f64]) -> finstack_quant_core::Result<()> {
        self.cir.validate_initial_domain(initial_state)
    }

    fn dim(&self) -> usize {
        1
    }

    fn num_factors(&self) -> usize {
        1
    }

    fn drift(&self, t: f64, x: &[f64], out: &mut [f64]) -> finstack_quant_core::Result<()> {
        // The state x follows base CIR dynamics (shift doesn't affect SDE)
        self.cir.drift(t, x, out)
    }

    fn diffusion(&self, t: f64, x: &[f64], out: &mut [f64]) -> finstack_quant_core::Result<()> {
        // Diffusion is same as base CIR
        self.cir.diffusion(t, x, out)?;
        Ok(())
    }

    fn populate_path_state(
        &self,
        x: &[f64],
        state: &mut PathState,
    ) -> finstack_quant_core::Result<()> {
        self.validate_initial_domain(x)?;
        let rate = self.actual_rate(x[0], state.time)?;
        state.set(StateKey::ShortRate, rate);
        Ok(())
    }
}

// The state vector holds the unshifted CIR factor `x_t`; the short rate is
// `x_t + φ(t)` (see `actual_rate`).
impl ProcessMetadata for CirPlusPlusProcess {
    fn metadata(&self) -> ProcessParams {
        let cir = self.cir.params();
        let mut params = ProcessParams::new("CIR++");
        params.add_param("kappa", cir.kappa);
        params.add_param("theta", cir.theta);
        params.add_param("sigma", cir.sigma);
        params.with_factors(vec!["x".to_string()])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_cir_params_feller_condition() {
        // Satisfies Feller: 2κθ ≥ σ²
        let params1 = CirParams::new(0.5, 0.04, 0.1).unwrap();
        assert!(params1.satisfies_feller());
        // 2 * 0.5 * 0.04 = 0.04 >= 0.01 ✓

        // Violates Feller
        let params2 = CirParams::new(0.1, 0.01, 0.2).unwrap();
        assert!(!params2.satisfies_feller());
        // 2 * 0.1 * 0.01 = 0.002 < 0.04 ✗
    }

    #[test]
    fn test_cir_drift() {
        let params = CirParams::new(0.3, 0.04, 0.1).unwrap();
        let process = CirProcess::new(params);

        // Above mean
        let x = vec![0.05];
        let mut drift = vec![0.0];
        process.drift(0.0, &x, &mut drift).expect("valid drift");
        assert!(drift[0] < 0.0); // Pull down
        // Conditional coefficients evaluated separately in binary64.
        assert_eq!(drift[0], -0.0030000000000000005);

        // Below mean
        let x2 = vec![0.03];
        process.drift(0.0, &x2, &mut drift).expect("valid drift");
        assert!(drift[0] > 0.0); // Pull up
        assert_eq!(drift[0], 0.0030000000000000005);
    }

    #[test]
    fn test_cir_diffusion() {
        let params = CirParams::new(0.3, 0.04, 0.1).unwrap();
        let process = CirProcess::new(params);

        let x = vec![0.04];
        let mut diffusion = vec![0.0];
        process
            .diffusion(0.0, &x, &mut diffusion)
            .expect("valid diffusion");

        // σ√v = 0.1 * √0.04 = 0.1 * 0.2 = 0.02
        assert_eq!(diffusion[0], 0.020000000000000004);
    }

    #[test]
    fn test_cir_plus_plus_shift() {
        let cir = crate::monte_carlo::process::cir::CirParams::new(0.1, 0.03, 0.05)
            .map(CirProcess::new)
            .unwrap();
        let shift_curve = vec![0.01, 0.02];
        let shift_times = vec![0.0, 1.0];

        let cir_pp = CirPlusPlusProcess::new(cir, shift_curve, shift_times).unwrap();

        assert_eq!(cir_pp.shift_at_time(0.0).unwrap(), 0.01);
        assert_eq!(cir_pp.shift_at_time(0.5).unwrap(), 0.01);
        assert_eq!(cir_pp.shift_at_time(1.0).unwrap(), 0.02);
        assert_eq!(cir_pp.shift_at_time(2.0).unwrap(), 0.02);

        // Actual rate
        assert_eq!(cir_pp.actual_rate(0.03, 0.0).unwrap(), 0.04); // x + φ(0)
        assert_eq!(cir_pp.actual_rate(0.03, 1.5).unwrap(), 0.05); // x + φ(1.5)
    }

    #[test]
    fn test_cir_plus_plus_populates_shifted_short_rate() {
        let cir = crate::monte_carlo::process::cir::CirParams::new(0.1, 0.03, 0.05)
            .map(CirProcess::new)
            .unwrap();
        let cir_pp = CirPlusPlusProcess::new(cir, vec![0.01, 0.02], vec![0.0, 1.0]).unwrap();
        let mut state = PathState::new(1, 1.5);

        cir_pp.populate_path_state(&[0.03], &mut state).unwrap();

        assert_eq!(state.get(StateKey::ShortRate), Some(0.05));
        assert_eq!(state.spot(), None);
    }

    #[test]
    fn test_cir_plus_plus_dynamics() {
        let cir = crate::monte_carlo::process::cir::CirParams::new(0.1, 0.03, 0.05)
            .map(CirProcess::new)
            .unwrap();
        let cir_pp = CirPlusPlusProcess::new(cir, vec![0.02], vec![0.0]).unwrap();

        // The state x follows base CIR dynamics
        let x = vec![0.04];
        let mut drift = vec![0.0];
        cir_pp.drift(0.0, &x, &mut drift).expect("valid drift");

        // Drift should be same as base CIR
        // Hand-evaluated mean reversion at a one-point spread (binary64).
        assert_eq!(drift[0], -0.0010000000000000002);
    }

    #[test]
    fn invalid_cir_plus_plus_shift_schedules_are_errors() {
        let cir = || {
            crate::monte_carlo::process::cir::CirParams::new(0.1, 0.03, 0.05)
                .map(CirProcess::new)
                .unwrap()
        };
        assert!(CirPlusPlusProcess::new(cir(), vec![0.01], vec![0.5]).is_err());
        let signed = CirPlusPlusProcess::new(cir(), vec![-0.5, f64::MAX], vec![0., 1.]).unwrap();
        assert_eq!(signed.actual_rate(0.125, 0.).unwrap(), -0.375);
        assert!(signed.actual_rate(-0.01, 0.).is_err());
        assert!(signed.actual_rate(f64::MAX, 1.).is_err());
        assert!(signed.actual_rate(0.03, f64::NAN).is_err());
        assert!(CirPlusPlusProcess::new(cir(), vec![], vec![]).is_err());
        assert!(CirPlusPlusProcess::new(cir(), vec![0.01], vec![0.0, 1.0]).is_err());
        assert!(CirPlusPlusProcess::new(cir(), vec![0.01, 0.02], vec![1.0, 1.0]).is_err());
        assert!(CirPlusPlusProcess::new(cir(), vec![f64::NAN], vec![0.0]).is_err());
    }
}
