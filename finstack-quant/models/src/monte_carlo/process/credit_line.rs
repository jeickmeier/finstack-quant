//! Multi-factor stochastic process for credit lines (revolving facilities) in Monte Carlo pricing.
//!
//! Combines three correlated stochastic factors:
//! - Utilization rate (mean-reverting OU process)
//! - Short interest rate (Hull-White 1F for floating rates, or constant for fixed)
//! - Credit spread/hazard rate (CIR process)
//!
//! # State Variables
//!
//! State vector: [utilization, short_rate, credit_spread]
//!
//! # SDEs
//!
//! ```text
//! dU_t = κ_U (θ_U - U_t) dt + σ_U dW_1
//! dr_t = κ_r [θ_r(t) - r_t] dt + σ_r dW_2  (floating) or dr_t = 0 (fixed)
//! dλ_t = κ_λ (θ_λ - λ_t) dt + σ_λ √λ_t dW_3
//! ```
//!
//! Where W_1, W_2, W_3 are correlated Brownian motions.

use crate::monte_carlo::paths::ProcessParams;
use crate::monte_carlo::process::cir::CirParams;
use crate::monte_carlo::process::ou::HullWhite1FParams;
use crate::monte_carlo::traits::ProcessMetadata;
use crate::monte_carlo::traits::StochasticProcess;

/// Parameters for utilization process (mean-reverting OU).
#[derive(Debug, Clone)]
pub struct UtilizationParams {
    /// Mean reversion speed (κ_U)
    pub kappa: f64,
    /// Long-term mean/target utilization (θ_U)
    pub theta: f64,
    /// Volatility (σ_U)
    pub sigma: f64,
    /// Sensitivity of the target to the relative credit-spread change
    /// (`β_U`): the step uses `θ(t) = clamp(θ_U + β_U · (s(t)/s(0) − 1), 0, 1)`.
    /// Zero (the default) keeps the constant target.
    pub spread_sensitivity: f64,
}

impl UtilizationParams {
    /// Create new utilization parameters.
    ///
    /// # Arguments
    ///
    /// * `kappa` - Strictly positive mean reversion speed per model year.
    /// * `theta` - Long-term utilization fraction in `[0,1]`.
    /// * `sigma` - Nonnegative annualized absolute utilization volatility.
    ///
    /// # Errors
    ///
    /// Returns [`finstack_quant_core::Error::Validation`] when `kappa` is not
    /// strictly positive, `sigma` is negative, or `theta` is outside `[0, 1]`.
    /// `sigma == 0` is accepted: the exact OU transition degenerates cleanly
    /// to the deterministic mean-reversion drift (zero-volatility parity
    /// mode). Invalid MC parameters return errors rather than panicking in
    /// library code.
    pub fn new(kappa: f64, theta: f64, sigma: f64) -> finstack_quant_core::Result<Self> {
        // Reject non-finite values explicitly (a `<= 0.0` test would let NaN
        // slip through, since all NaN comparisons are false).
        if !kappa.is_finite() || kappa <= 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "utilization mean-reversion speed (kappa) must be positive, got {kappa}"
            )));
        }
        if !theta.is_finite() || !(0.0..=1.0).contains(&theta) {
            return Err(finstack_quant_core::Error::Validation(format!(
                "utilization target (theta) must be in [0, 1], got {theta}"
            )));
        }
        if !sigma.is_finite() || sigma < 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "utilization volatility (sigma) must be non-negative, got {sigma}"
            )));
        }

        Ok(Self {
            kappa,
            theta,
            sigma,
            spread_sensitivity: 0.0,
        })
    }

    /// Link the utilization target to the simulated credit spread.
    ///
    /// # Arguments
    ///
    /// * `spread_sensitivity` - Target shift per unit of relative spread
    ///   change (`β_U`, decimal); `0.0` keeps the constant target. Must be
    ///   finite; negative values (drawing less as spreads widen) are accepted.
    ///
    /// # Errors
    ///
    /// Returns [`finstack_quant_core::Error::Validation`] when the value is
    /// not finite.
    pub fn with_spread_sensitivity(
        mut self,
        spread_sensitivity: f64,
    ) -> finstack_quant_core::Result<Self> {
        if !spread_sensitivity.is_finite() {
            return Err(finstack_quant_core::Error::Validation(format!(
                "utilization spread sensitivity must be finite, got {spread_sensitivity}"
            )));
        }
        self.spread_sensitivity = spread_sensitivity;
        Ok(self)
    }
}

/// Parameters for credit spread process (CIR).
#[derive(Debug, Clone)]
pub struct CreditSpreadParams {
    /// Explicit CIR dynamics, or `None` for a literal constant spread.
    pub cir: Option<CirParams>,
    /// Initial credit spread
    pub initial: f64,
}

impl CreditSpreadParams {
    /// Hold a decimal spread constant at all simulation nodes.
    ///
    /// # Arguments
    ///
    /// * `initial` - Finite nonnegative decimal spread, including zero.
    pub fn constant(initial: f64) -> finstack_quant_core::Result<Self> {
        if !initial.is_finite() || initial < 0.0 {
            return Err(finstack_quant_core::Error::Validation(
                "invalid constant credit spread".into(),
            ));
        }
        Ok(Self { cir: None, initial })
    }

    /// Create new credit spread parameters.
    ///
    /// # Arguments
    ///
    /// * `kappa` - Mean reversion speed per model year.
    /// * `theta` - Nonnegative long-run decimal spread.
    /// * `sigma` - Nonnegative annualized CIR diffusion coefficient.
    /// * `initial` - Finite nonnegative opening decimal spread.
    ///
    /// # Errors
    ///
    /// Returns [`finstack_quant_core::Error::Validation`] when `initial` is
    /// negative, or any error from [`CirParams::new`] for invalid CIR
    /// parameters. Invalid inputs return errors rather than panicking in
    /// library code.
    pub fn new(
        kappa: f64,
        theta: f64,
        sigma: f64,
        initial: f64,
    ) -> finstack_quant_core::Result<Self> {
        // Explicit non-finite rejection: a `< 0.0` test would admit NaN.
        if !initial.is_finite() || initial < 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "initial credit spread must be non-negative, got {initial}"
            )));
        }

        Ok(Self {
            cir: Some(CirParams::new(kappa, theta, sigma)?),
            initial,
        })
    }
}

/// Interest rate process specification.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum InterestRateSpec {
    /// Fixed rate (constant, no dynamics)
    Fixed {
        /// Fixed interest rate
        rate: f64,
    },
    /// Floating rate (Hull-White 1F)
    Floating {
        /// Hull-White parameters
        params: HullWhite1FParams,
        /// Initial short rate
        initial: f64,
    },
    /// Deterministic forward curve (no randomness): short rate = fwd(t)
    /// where fwd(t) is obtained via linear interpolation of provided knots.
    DeterministicForward {
        /// Knot times in years (monotone increasing)
        times: Vec<f64>,
        /// Forward rates at each knot
        rates: Vec<f64>,
    },
}

impl InterestRateSpec {
    /// Validate structural invariants of the rate specification.
    ///
    /// The Monte Carlo discretization indexes `rates` by positions derived
    /// from `times` and interpolates on knot intervals, so a mismatched
    /// length would panic mid-simulation and duplicate or non-monotone knot
    /// times would divide by a zero interval and silently price a zero rate.
    ///
    /// # Errors
    ///
    /// Returns [`finstack_quant_core::Error::Validation`] naming the first
    /// violated invariant.
    pub fn validate(&self) -> finstack_quant_core::Result<()> {
        match self {
            Self::Fixed { rate } => {
                if !rate.is_finite() {
                    return Err(finstack_quant_core::Error::Validation(format!(
                        "fixed interest rate must be finite, got {rate}"
                    )));
                }
                Ok(())
            }
            Self::Floating { initial, .. } => {
                if !initial.is_finite() {
                    return Err(finstack_quant_core::Error::Validation(format!(
                        "floating interest-rate initial value must be finite, got {initial}"
                    )));
                }
                Ok(())
            }
            Self::DeterministicForward { times, rates } => {
                super::validate_piecewise_knots(times, rates, false, "deterministic forward")
            }
        }
    }
}

/// Revolving credit multi-factor process parameters.
#[derive(Debug, Clone)]
pub struct CreditLineProcessParams {
    /// Utilization process parameters
    pub utilization: UtilizationParams,
    /// Interest rate specification (fixed or floating)
    pub interest_rate: InterestRateSpec,
    /// Credit spread process parameters
    pub credit_spread: CreditSpreadParams,
    /// Correlation matrix (3x3) between [utilization, rate, credit]
    /// Must be symmetric and positive semidefinite, with ones on the diagonal.
    pub correlation: Option<[[f64; 3]; 3]>,
    /// Time offset applied to MC time when mapping to market curve time axis
    /// (e.g., base_date→issue_date), so market-t = offset + path-t
    pub time_offset: f64,
}

impl CreditLineProcessParams {
    /// Create new process parameters.
    ///
    /// # Arguments
    ///
    /// * `utilization` - Bounded drawn-fraction dynamics and opening spread response.
    /// * `interest_rate` - Signed decimal fixed, explicit Hull–White, or forward rate.
    /// * `credit_spread` - Constant or CIR decimal spread and run reference.
    pub fn new(
        utilization: UtilizationParams,
        interest_rate: InterestRateSpec,
        credit_spread: CreditSpreadParams,
    ) -> Self {
        Self {
            utilization,
            interest_rate,
            credit_spread,
            correlation: None,
            time_offset: 0.0,
        }
    }

    /// Set the latent step-normal correlation matrix.
    ///
    /// # Arguments
    ///
    /// * `correlation` - PSD unit-diagonal matrix in utilization, rate, spread order.
    pub fn with_correlation(mut self, correlation: [[f64; 3]; 3]) -> Self {
        self.correlation = Some(correlation);
        self
    }

    /// Set time offset within a single model-year clock.
    ///
    /// # Arguments
    ///
    /// * `time_offset` - Signed years added to each model endpoint for rate lookup.
    ///
    /// The offset may be negative (commitment date before the curve base
    /// date): market-t = offset + path-t must hold exactly, and clamping a
    /// negative offset to zero would silently read forwards at the wrong
    /// abscissa for every step of every path.
    pub fn with_time_offset(mut self, time_offset: f64) -> Self {
        self.time_offset = time_offset;
        self
    }

    /// Get initial state vector [utilization, short_rate, credit_spread] at
    /// path time zero.
    ///
    /// # Arguments
    ///
    /// * `initial_utilization` - Observed drawn-to-commitment ratio at the
    ///   simulation anchor, expressed as a decimal in `[0, 1]`.
    ///
    /// # Returns
    ///
    /// Initial utilization, short rate, and credit spread state.
    pub fn initial_state(&self, initial_utilization: f64) -> finstack_quant_core::Result<[f64; 3]> {
        self.initial_state_at(initial_utilization, 0.0)
    }

    /// Get initial state vector at a specific path time.
    ///
    /// Deterministic forward curves live on their own market-time axis, so a
    /// seasoned facility must initialize from `time_offset + path_time`
    /// rather than blindly taking the first curve knot.
    ///
    /// # Arguments
    ///
    /// * `initial_utilization` - Observed drawn-to-commitment ratio at the
    ///   simulation anchor, expressed as a decimal in `[0, 1]`.
    /// * `path_time` - Simulation-anchor time on the facility's year-fraction
    ///   axis, in years from commitment.
    ///
    /// # Returns
    ///
    /// Initial utilization, curve-aligned short rate, and credit spread state.
    pub fn initial_state_at(
        &self,
        initial_utilization: f64,
        path_time: f64,
    ) -> finstack_quant_core::Result<[f64; 3]> {
        self.validate()?;
        if !(0.0..=1.0).contains(&initial_utilization) || !path_time.is_finite() || path_time < 0.0
        {
            return Err(finstack_quant_core::Error::Validation(
                "invalid credit-line utilization or anchor time".into(),
            ));
        }
        let rate = match &self.interest_rate {
            InterestRateSpec::Fixed { rate } => *rate,
            InterestRateSpec::Floating { initial, .. } => *initial,
            InterestRateSpec::DeterministicForward { times, rates } => {
                interpolate_rate(self.time_offset + path_time, times, rates)?
            }
        };
        Ok([initial_utilization, rate, self.credit_spread.initial])
    }

    pub(crate) fn validate(&self) -> finstack_quant_core::Result<()> {
        let u = &self.utilization;
        UtilizationParams::new(u.kappa, u.theta, u.sigma)?
            .with_spread_sensitivity(u.spread_sensitivity)?;
        self.interest_rate.validate()?;
        let initial = self.credit_spread.initial;
        if !self.time_offset.is_finite()
            || !initial.is_finite()
            || initial < 0.0
            || (u.spread_sensitivity != 0.0 && initial == 0.0)
        {
            return Err(finstack_quant_core::Error::Validation(
                "invalid model offset or reference spread for utilization".into(),
            ));
        }
        Ok(())
    }
}

static NEXT_CREDIT_LINE_PROCESS_ID: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(1);

/// Multi-factor stochastic process for revolving credit facilities.
///
/// State dimension: 3 [utilization, short_rate, credit_spread]
/// Factor dimension: 3 (correlated Brownian motions)
///
/// When using correlation, the Cholesky decomposition should be applied
/// in the discretization scheme.
///
/// # Adverse selection
///
/// The dedicated discretization moves the utilization target with the
/// relative spread change when spread sensitivity is nonzero. Correlated
/// innovations provide an independent source of dependence. Generic Euler
/// dynamics cannot reproduce that target or the deterministic forward curve.
#[derive(Debug, Clone)]
pub struct CreditLineProcess {
    id: u64,
    params: CreditLineProcessParams,
}

impl CreditLineProcess {
    /// Create a new revolving credit process.
    ///
    /// # Arguments
    ///
    /// * `params` - Immutable dynamics, anchor levels and correlation, checked on admission.
    pub fn new(params: CreditLineProcessParams) -> Self {
        Self {
            id: NEXT_CREDIT_LINE_PROCESS_ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
            params,
        }
    }

    /// Monotonic identity for O(1) discretization cache matching.
    #[inline]
    pub(crate) fn instance_id(&self) -> u64 {
        self.id
    }

    /// Get process parameters.
    pub fn get_params(&self) -> &CreditLineProcessParams {
        &self.params
    }

    /// Get correlation matrix (if specified).
    pub fn correlation(&self) -> Option<&[[f64; 3]; 3]> {
        self.params.correlation.as_ref()
    }
}

impl StochasticProcess for CreditLineProcess {
    fn validate_initial_domain(&self, initial_state: &[f64]) -> finstack_quant_core::Result<()> {
        if initial_state.len() != 3
            || self.params.initial_state(initial_state[0])?.as_slice() != initial_state
        {
            return Err(finstack_quant_core::Error::Validation(
                "initial credit-line state disagrees with anchor levels".into(),
            ));
        }
        Ok(())
    }

    fn dedicated_scheme(&self) -> Option<&'static str> {
        Some("credit_line")
    }

    fn dim(&self) -> usize {
        3
    }

    fn num_factors(&self) -> usize {
        3
    }

    fn drift(&self, t: f64, x: &[f64], out: &mut [f64]) -> finstack_quant_core::Result<()> {
        // x[0] = utilization, x[1] = short_rate, x[2] = credit_spread

        // Utilization: κ_U (θ_U - U_t)
        out[0] =
            self.params.utilization.kappa * (self.params.utilization.theta - x[0].clamp(0.0, 1.0));

        // Short rate: κ_r [θ_r(t) - r_t] for floating, or 0 for fixed
        out[1] = match &self.params.interest_rate {
            InterestRateSpec::Floating { params, .. } => {
                params.model.kappa * (params.theta_level(self.params.time_offset + t) - x[1])
            }
            InterestRateSpec::Fixed { .. } | InterestRateSpec::DeterministicForward { .. } => 0.0,
        };

        // Credit spread: κ_λ (θ_λ - λ_t)
        out[2] = self
            .params
            .credit_spread
            .cir
            .as_ref()
            .map_or(0., |cir| cir.get_kappa() * (cir.get_theta() - x[2]));
        Ok(())
    }

    fn diffusion(&self, t: f64, x: &[f64], out: &mut [f64]) -> finstack_quant_core::Result<()> {
        // x[0] = utilization, x[1] = short_rate, x[2] = credit_spread

        // Utilization: σ_U (constant volatility)
        out[0] = self.params.utilization.sigma;

        // Short rate: σ_r (constant) for floating, or 0 for fixed
        out[1] = match &self.params.interest_rate {
            InterestRateSpec::Floating { params, .. } => {
                params.sigma_at_time(self.params.time_offset + t)?
            }
            InterestRateSpec::Fixed { .. } | InterestRateSpec::DeterministicForward { .. } => 0.0,
        };

        // Credit spread: σ_λ √λ_t (square-root diffusion)
        let lambda = x[2];
        if !lambda.is_finite() || lambda < 0.0 {
            return Err(finstack_quant_core::Error::Validation(
                "invalid credit spread factor".into(),
            ));
        }
        out[2] = self
            .params
            .credit_spread
            .cir
            .as_ref()
            .map_or(0., |cir| cir.get_sigma() * lambda.sqrt());
        Ok(())
    }

    fn factor_correlation(&self) -> Option<Vec<f64>> {
        self.params.correlation.as_ref().map(|m| {
            let mut out = Vec::with_capacity(9);
            for row in m.iter() {
                out.extend_from_slice(row);
            }
            out
        })
    }

    #[inline]
    fn populate_path_state(
        &self,
        x: &[f64],
        state: &mut crate::monte_carlo::traits::PathState,
    ) -> finstack_quant_core::Result<()> {
        use crate::monte_carlo::traits::StateKey;
        let &[util, rate, spread] = x else {
            return Err(finstack_quant_core::InputError::DimensionMismatch.into());
        };
        state.set(StateKey::Utilization, util);
        state.set(
            match self.params.interest_rate {
                InterestRateSpec::Fixed { .. } => StateKey::FixedRate,
                InterestRateSpec::DeterministicForward { .. } => StateKey::ForwardRate,
                InterestRateSpec::Floating { .. } => StateKey::ShortRate,
            },
            rate,
        );
        state.set(StateKey::CreditSpread, spread);
        Ok(())
    }
}

impl ProcessMetadata for CreditLineProcess {
    fn metadata(&self) -> ProcessParams {
        let mut params = ProcessParams::new("RevolvingCredit");

        // Utilization parameters
        params.add_param("util_kappa", self.params.utilization.kappa);
        params.add_param("util_theta", self.params.utilization.theta);
        params.add_param("util_sigma", self.params.utilization.sigma);
        params.add_param(
            "util_spread_sensitivity",
            self.params.utilization.spread_sensitivity,
        );

        // Interest rate parameters
        match &self.params.interest_rate {
            InterestRateSpec::Fixed { rate } => {
                params.add_param("rate_type", 0.0); // 0.0 = fixed
                params.add_param("rate_fixed", *rate);
            }
            InterestRateSpec::Floating {
                params: hw_params,
                initial,
            } => {
                params.add_param("rate_type", 1.0); // 1.0 = floating
                params.add_param("rate_kappa", hw_params.model.kappa);
                params.add_param("rate_sigma", hw_params.model.get_values()[0]);
                params.add_param("rate_initial", *initial);
            }
            InterestRateSpec::DeterministicForward { times, .. } => {
                params.add_param("rate_type", 2.0); // 2.0 = deterministic forward
                params.add_param("rate_knots", times.len() as f64);
            }
        }

        // Credit spread parameters
        if let Some(cir) = &self.params.credit_spread.cir {
            params.add_param("spread_kappa", cir.get_kappa());
            params.add_param("spread_theta", cir.get_theta());
            params.add_param("spread_sigma", cir.get_sigma());
        } else {
            params.add_param("spread_sigma", 0.);
        }
        params.add_param("spread_initial", self.params.credit_spread.initial);

        // Add correlation matrix if present (3x3 matrix)
        let params = if let Some(ref corr_matrix) = self.params.correlation {
            let correlation = vec![
                corr_matrix[0][0],
                corr_matrix[0][1],
                corr_matrix[0][2],
                corr_matrix[1][0],
                corr_matrix[1][1],
                corr_matrix[1][2],
                corr_matrix[2][0],
                corr_matrix[2][1],
                corr_matrix[2][2],
            ];
            params.with_correlation(correlation)
        } else {
            params
        };

        params.with_factors(vec![
            "utilization".to_string(),
            match self.params.interest_rate {
                InterestRateSpec::Fixed { .. } => "fixed_rate",
                InterestRateSpec::DeterministicForward { .. } => "forward_rate",
                InterestRateSpec::Floating { .. } => "short_rate",
            }
            .to_string(),
            "credit_spread".to_string(),
        ])
    }
}

/// Interpolate a signed decimal rate within a closed model-year schedule.
pub(crate) fn interpolate_rate(
    t: f64,
    times: &[f64],
    rates: &[f64],
) -> finstack_quant_core::Result<f64> {
    super::validate_piecewise_knots(times, rates, false, "deterministic forward")?;
    if !t.is_finite() || t < times[0] || t > times[times.len() - 1] {
        return Err(finstack_quant_core::Error::Validation(
            "missing deterministic forward coverage".into(),
        ));
    }
    let i = times.partition_point(|&k| k < t);
    if times[i].eq(&t) {
        return Ok(rates[i]);
    }
    let width = times[i] - times[i - 1];
    let w = (t - times[i - 1]) / width;
    let result = w.mul_add(rates[i], (1.0 - w) * rates[i - 1]);
    if !width.is_finite() || !result.is_finite() {
        return Err(finstack_quant_core::Error::Validation(
            "unresolved forward interpolation".into(),
        ));
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn utilization_and_rate_are_published_by_role() {
        use crate::monte_carlo::traits::{PathState, StateKey};
        let process = CreditLineProcess::new(CreditLineProcessParams::new(
            UtilizationParams::new(1., 0.3, 0.).unwrap(),
            InterestRateSpec::Fixed { rate: -0.01 },
            CreditSpreadParams::constant(0.04).unwrap(),
        ));
        let mut state = PathState::new(0, 0.);
        process
            .populate_path_state(&[0.25, -0.01, 0.04], &mut state)
            .unwrap();
        assert_eq!(state.get(StateKey::Utilization), Some(0.25));
        assert_eq!(state.get(StateKey::Spot), None);
        assert_eq!(state.get(StateKey::ShortRate), None);
        assert_eq!(state.get(StateKey::FixedRate), Some(-0.01));
        assert_eq!(state.get(StateKey::CreditSpread), Some(0.04));
    }

    #[test]
    fn test_utilization_params() {
        let params = UtilizationParams::new(0.5, 0.6, 0.1).expect("valid utilization params");
        assert_eq!(params.kappa, 0.5);
        assert_eq!(params.theta, 0.6);
        assert_eq!(params.sigma, 0.1);
    }

    /// Item 16 regression: invalid MC parameters must return
    /// `Error::Validation`, not panic via `assert!` inside library code.
    #[test]
    fn utilization_params_reject_invalid_inputs_without_panicking() {
        // Non-positive mean-reversion speed.
        let bad_kappa = UtilizationParams::new(0.0, 0.5, 0.1);
        assert!(
            matches!(bad_kappa, Err(finstack_quant_core::Error::Validation(_))),
            "kappa=0 should yield a Validation error, got {bad_kappa:?}"
        );
        // theta outside [0, 1].
        let bad_theta = UtilizationParams::new(0.5, 1.5, 0.1);
        assert!(
            matches!(bad_theta, Err(finstack_quant_core::Error::Validation(_))),
            "theta=1.5 should yield a Validation error, got {bad_theta:?}"
        );
        // Negative volatility.
        let bad_sigma = UtilizationParams::new(0.5, 0.5, -0.1);
        assert!(
            matches!(bad_sigma, Err(finstack_quant_core::Error::Validation(_))),
            "sigma=-0.1 should yield a Validation error, got {bad_sigma:?}"
        );
        // Zero volatility is valid: parity mode with deterministic drift.
        let zero_sigma = UtilizationParams::new(0.5, 0.5, 0.0);
        assert!(
            zero_sigma.is_ok(),
            "sigma=0 (parity mode) should be accepted, got {zero_sigma:?}"
        );
    }

    #[test]
    fn test_credit_spread_params() {
        let params = CreditSpreadParams::new(0.3, 0.02, 0.05, 0.015).unwrap();
        assert_eq!(params.initial, 0.015);
        assert_eq!(params.cir.as_ref().unwrap().get_kappa(), 0.3);
    }

    /// Item 16 regression: a negative initial credit spread must return
    /// `Error::Validation`, not panic.
    #[test]
    fn credit_spread_params_reject_negative_initial_without_panicking() {
        let bad = CreditSpreadParams::new(0.3, 0.02, 0.05, -0.01);
        assert!(
            matches!(bad, Err(finstack_quant_core::Error::Validation(_))),
            "negative initial spread should yield a Validation error, got {bad:?}"
        );
    }

    #[test]
    fn test_process_params_initial_state() {
        let utilization = UtilizationParams::new(0.5, 0.6, 0.1).expect("valid utilization params");
        let interest_rate = InterestRateSpec::Fixed { rate: 0.05 };
        let credit_spread = CreditSpreadParams::new(0.3, 0.02, 0.05, 0.015).unwrap();

        let params = CreditLineProcessParams::new(utilization, interest_rate, credit_spread);
        let state = params.initial_state(0.5).unwrap();

        assert_eq!(state[0], 0.5); // utilization
        assert_eq!(state[1], 0.05); // fixed rate
        assert_eq!(state[2], 0.015); // credit spread
    }

    #[test]
    fn test_process_params_floating_rate() {
        let utilization = UtilizationParams::new(0.5, 0.6, 0.1).expect("valid utilization params");
        let hw_params =
            HullWhite1FParams::new(0.1, 0.01, 0.03).expect("valid Hull-White parameters");
        let interest_rate = InterestRateSpec::Floating {
            params: hw_params,
            initial: 0.04,
        };
        let credit_spread = CreditSpreadParams::new(0.3, 0.02, 0.05, 0.015).unwrap();

        let params = CreditLineProcessParams::new(utilization, interest_rate, credit_spread);
        let state = params.initial_state(0.5).unwrap();

        assert_eq!(state[0], 0.5); // utilization
        assert_eq!(state[1], 0.04); // initial floating rate
        assert_eq!(state[2], 0.015); // credit spread
    }

    #[test]
    fn deterministic_forward_initial_state_uses_curve_time_offset() {
        let utilization = UtilizationParams::new(0.5, 0.6, 0.1).expect("utilization");
        let interest_rate = InterestRateSpec::DeterministicForward {
            times: vec![0.0, 1.0, 2.0],
            rates: vec![0.01, 0.03, 0.05],
        };
        let credit_spread = CreditSpreadParams::new(0.3, 0.02, 0.05, 0.015).unwrap();
        let params = CreditLineProcessParams::new(utilization, interest_rate, credit_spread)
            .with_time_offset(0.25);

        let state = params.initial_state_at(0.5, 0.50).unwrap();
        assert!((state[1] - 0.025).abs() < 1e-12);
    }

    #[test]
    fn interest_rate_spec_validate_accepts_well_formed_specs() {
        InterestRateSpec::Fixed { rate: 0.05 }
            .validate()
            .expect("fixed spec");
        InterestRateSpec::Floating {
            params: HullWhite1FParams::new(0.1, 0.01, 0.03).expect("valid Hull-White parameters"),
            initial: 0.04,
        }
        .validate()
        .expect("floating spec");
        InterestRateSpec::DeterministicForward {
            times: vec![0.0, 1.0, 2.0],
            rates: vec![0.01, 0.03, 0.05],
        }
        .validate()
        .expect("forward spec");
    }

    /// The discretization indexes `rates` by positions derived from `times`
    /// and interpolates on knot intervals; malformed curves must be rejected
    /// at the boundary instead of panicking mid-simulation or silently
    /// pricing a zero rate.
    #[test]
    fn interest_rate_spec_validate_rejects_malformed_forward_curves() {
        let mismatched = InterestRateSpec::DeterministicForward {
            times: vec![0.0, 1.0, 2.0],
            rates: vec![0.01, 0.03],
        };
        assert!(
            matches!(
                mismatched.validate(),
                Err(finstack_quant_core::Error::Validation(_))
            ),
            "length mismatch must yield a Validation error"
        );

        let empty = InterestRateSpec::DeterministicForward {
            times: Vec::new(),
            rates: Vec::new(),
        };
        assert!(
            matches!(
                empty.validate(),
                Err(finstack_quant_core::Error::Validation(_))
            ),
            "empty knots must yield a Validation error"
        );

        let duplicate_knots = InterestRateSpec::DeterministicForward {
            times: vec![0.0, 1.0, 1.0],
            rates: vec![0.01, 0.03, 0.05],
        };
        assert!(
            matches!(
                duplicate_knots.validate(),
                Err(finstack_quant_core::Error::Validation(_))
            ),
            "duplicate knot times must yield a Validation error"
        );

        let non_finite_rate = InterestRateSpec::DeterministicForward {
            times: vec![0.0, 1.0],
            rates: vec![0.01, f64::NAN],
        };
        assert!(
            matches!(
                non_finite_rate.validate(),
                Err(finstack_quant_core::Error::Validation(_))
            ),
            "non-finite rate must yield a Validation error"
        );
    }

    #[test]
    fn test_process_drift_fixed_rate() {
        let utilization = UtilizationParams::new(0.5, 0.6, 0.1).expect("valid utilization params");
        let interest_rate = InterestRateSpec::Fixed { rate: 0.05 };
        let credit_spread = CreditSpreadParams::new(0.3, 0.02, 0.05, 0.015).unwrap();

        let params = CreditLineProcessParams::new(utilization, interest_rate, credit_spread);
        let process = CreditLineProcess::new(params);

        let x = [0.5, 0.05, 0.015];
        let mut drift = [0.0; 3];

        process.drift(0.0, &x, &mut drift).expect("valid drift");

        // Utilization drift: 0.5 * (0.6 - 0.5) = 0.05
        assert!((drift[0] - 0.05).abs() < 1e-10);

        // Fixed rate drift: 0
        assert_eq!(drift[1], 0.0);

        // Credit spread drift: 0.3 * (0.02 - 0.015) = 0.0015
        assert!((drift[2] - 0.0015).abs() < 1e-10);
    }

    #[test]
    fn test_process_diffusion() {
        let utilization = UtilizationParams::new(0.5, 0.6, 0.1).expect("valid utilization params");
        let interest_rate = InterestRateSpec::Fixed { rate: 0.05 };
        let credit_spread = CreditSpreadParams::new(0.3, 0.02, 0.05, 0.015).unwrap();

        let params = CreditLineProcessParams::new(utilization, interest_rate, credit_spread);
        let process = CreditLineProcess::new(params);

        let x = [0.5, 0.05, 0.015];
        let mut diffusion = [0.0; 3];

        process
            .diffusion(0.0, &x, &mut diffusion)
            .expect("valid diffusion");

        // Utilization: σ_U = 0.1
        assert_eq!(diffusion[0], 0.1);

        // Fixed rate: 0
        assert_eq!(diffusion[1], 0.0);

        // Credit spread: σ_λ * √λ = 0.05 * √0.015
        assert!((diffusion[2] - 0.0061237243569579455).abs() < 1e-10);
    }

    #[test]
    fn test_factor_correlation() {
        let utilization = UtilizationParams::new(0.5, 0.6, 0.1).expect("valid utilization params");
        let interest_rate = InterestRateSpec::Fixed { rate: 0.05 };
        let credit_spread = CreditSpreadParams::new(0.3, 0.02, 0.05, 0.015).unwrap();

        let params = CreditLineProcessParams::new(utilization, interest_rate, credit_spread);
        let process_no_corr = CreditLineProcess::new(params);
        assert!(process_no_corr.factor_correlation().is_none());

        let utilization2 = UtilizationParams::new(0.5, 0.6, 0.1).expect("valid utilization params");
        let interest_rate2 = InterestRateSpec::Fixed { rate: 0.05 };
        let credit_spread2 = CreditSpreadParams::new(0.3, 0.02, 0.05, 0.015).unwrap();
        let correlation = [[1.0, 0.2, 0.1], [0.2, 1.0, 0.3], [0.1, 0.3, 1.0]];

        let params2 = CreditLineProcessParams::new(utilization2, interest_rate2, credit_spread2)
            .with_correlation(correlation);
        let process_corr = CreditLineProcess::new(params2);
        let corr = process_corr.factor_correlation().expect("correlation set");
        assert_eq!(corr.len(), 9);
        assert!((corr[1] - 0.2).abs() < 1e-12);
    }

    #[test]
    fn forward_schedule_rejects_duplicate_knots_and_uncovered_times() {
        assert!(interpolate_rate(1.0, &[0., 1., 1., 2.], &[0.01, 0.02, 0.03, 0.04]).is_err());
        let times = [0., 1., 2.];
        let rates = [0.01, 0.02, 0.04];
        assert!((interpolate_rate(0.5, &times, &rates).unwrap() - 0.015).abs() < 1e-15);
        assert!(interpolate_rate(-1., &times, &rates).is_err());
        assert!(interpolate_rate(5., &times, &rates).is_err());
        assert!(interpolate_rate(1., &[], &[]).is_err());
    }
}
