//! Explicit fit controls, observations and accepted slice diagnostics.
use super::super::parameters::SabrParameters;
use super::fit::PreparedSabrFit;
use super::multi_start::{axis, fit_starts};
use crate::volatility::{VolatilityConvention, same_number};
use finstack_quant_core::math::{solver::BrentSolver, solver_multi::LevenbergMarquardtSolver};
use finstack_quant_core::{Error, Result};

/// Local solver budgets and open physical search intervals.
#[derive(
    Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema,
)]
#[serde(deny_unknown_fields)]
pub struct SabrFitControls {
    /// Positive stopping threshold for the weighted relative residual norm.
    pub residual_tolerance: f64,
    /// Positive Euclidean step threshold in log-alpha ratio (free fits only) and sinh of the nu and rho logits.
    pub step_tolerance: f64,
    /// Positive attempted step budget per deterministic start.
    pub max_iterations: usize,
    /// Strictly ordered nonnegative endpoints in inverse square root years.
    pub nu_bounds: [f64; 2],
    /// Strictly ordered correlation endpoints in [-1,1].
    pub rho_bounds: [f64; 2],
}

/// Free alpha or a root on the supplied increasing branch of the observed ATM quote.
#[derive(
    Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum SabrFitMode {
    /// Optimize log alpha relative to the nearest quote's leading-order seed.
    Free,
    /// Solve for alpha on every physical nu/rho trial.
    Pinned {
        /// Positive closed alpha bracket in model scale units.
        alpha_bracket: [f64; 2],
        /// Positive absolute root tolerance in alpha units.
        alpha_tolerance: f64,
        /// Positive maximum Brent updates per pin.
        max_updates: usize,
        /// Positive ATM volatility error budget, no greater than the slice cap.
        quote_tolerance: f64,
    },
}

/// One smile at fixed beta. All observations use the same annualization clock.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SabrCalibrationRequest {
    /// Original forward in decimal rates or price units.
    pub forward: f64,
    /// Distinct unshifted strikes in forward units, aligned with market vols.
    pub strikes: Vec<f64>,
    /// Positive annual volatilities, absolute decimals for Normal and relative decimals for Black.
    pub market_vols: Vec<f64>,
    /// Positive model expiry in years.
    pub time_to_expiry: f64,
    /// Fixed CEV exponent in `[0, 1]`.
    pub beta: f64,
    /// Source annual volatility convention including any quote displacement.
    pub convention: VolatilityConvention,
    /// Optional signed displacement in original forward units.
    pub shift: Option<f64>,
    /// Free or observed ATM pinned alpha.
    pub mode: SabrFitMode,
    /// Positive absolute error limit on each original volatility.
    pub max_abs_quote_error: f64,
    /// Additional observations at optimizer strikes checked before ranking, excluded from the objective.
    #[serde(default)]
    pub companion_quotes: Vec<(f64, f64)>,
}

/// Checked deterministic nine-start fit.
#[derive(Clone, Debug)]
pub struct SabrCalibrator(pub(super) SabrFitControls);

/// Accepted fit with complete request provenance and actual work across all starts.
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(remote = "Self", deny_unknown_fields)]
pub struct SabrCalibrationOutcome {
    /// Original observations and native error policy.
    pub request: SabrCalibrationRequest,
    /// Solver controls and physical search bounds.
    pub controls: SabrFitControls,
    /// Calibrated parameters with literal beta and displacement.
    pub parameters: SabrParameters,
    /// Attempted steps across starts, unavailable when a solver aborted without statistics.
    pub total_iterations: Option<usize>,
    /// Attempted steps at the selected start.
    pub winning_iterations: usize,
    /// Accepted steps at the selected start.
    pub accepted_steps: usize,
    /// Literal LM termination reason of the selected start.
    pub termination: String,
    /// Zero-based nu-major schedule index.
    pub winning_index: usize,
    /// Actual physical alpha, nu and rho at the selected start.
    pub winning_start: [f64; 3],
    /// Residual callback invocations including aborted work.
    pub residual_evaluations: usize,
    /// Analytic Jacobian callback invocations including aborted work.
    pub jacobian_evaluations: usize,
    /// Attempted inner alpha solves excluding cache hits.
    pub pin_solves: usize,
    /// ATM evaluations for pinning including bracket and final checks.
    pub atm_evaluations: usize,
    /// Final candidate quote evaluations across all starts.
    pub candidate_reprices: usize,
    /// Signed model minus observed annual volatilities in caller order.
    pub quote_errors: Vec<f64>,
    /// Largest absolute original quote error, including companions.
    pub max_abs_quote_error: f64,
    /// Norm of the final weighted relative volatility residuals.
    pub weighted_norm: f64,
    /// Start indices and causes for each failed or rejected start.
    pub rejections: Vec<String>,
}

impl SabrCalibrator {
    /// Validate explicit local solver and search controls.
    ///
    /// # Arguments
    ///
    /// * `controls` - Finite strictly ordered physical search intervals, positive numerical tolerances and attempted steps per start.
    pub fn new(controls: SabrFitControls) -> Result<Self> {
        let c = controls;
        LevenbergMarquardtSolver::new(c.residual_tolerance, c.step_tolerance, c.max_iterations)?;
        if c.nu_bounds[0] < 0. || c.rho_bounds[0] < -1. || c.rho_bounds[1] > 1. {
            return Err(Error::Validation(
                "SABR bounds require nonnegative nu and correlation in [-1,1]".into(),
            ));
        }
        for bounds in [c.nu_bounds, c.rho_bounds] {
            let [a, b, c] = axis(bounds)?;
            if !(a < b && b < c) {
                return Err(Error::Validation(
                    "SABR requires distinct interior starts".into(),
                ));
            }
        }
        Ok(Self(controls))
    }

    /// Fit one complete observed smile using the checked expansion and native quote gate.
    ///
    /// # Arguments
    ///
    /// * `request` - Original paired annual volatility observations, conventions, mode and positive native quote limit.
    pub fn calibrate(&self, request: &SabrCalibrationRequest) -> Result<SabrCalibrationOutcome> {
        fit_starts(&self.prepare(request)?)
    }

    fn prepare<'a>(&self, request: &'a SabrCalibrationRequest) -> Result<PreparedSabrFit<'a>> {
        let cap = request.max_abs_quote_error;
        if !cap.is_finite() || cap <= 0. {
            return Err(Error::Validation(
                "SABR requires a finite positive native quote cap".into(),
            ));
        }
        let pin_work = match request.mode {
            SabrFitMode::Free => Some(0),
            SabrFitMode::Pinned {
                alpha_bracket: [lo, hi],
                alpha_tolerance,
                max_updates,
                quote_tolerance,
            } => {
                if !(lo > 0.
                    && lo < hi
                    && hi.is_finite()
                    && quote_tolerance > 0.
                    && quote_tolerance <= cap)
                {
                    return Err(Error::Validation("SABR pin requires a positive ordered alpha bracket and a positive ATM limit within the quote cap".into()));
                }
                BrentSolver::new(alpha_tolerance, max_updates)?;
                max_updates.checked_add(3)
            }
        };
        let callbacks = self
            .0
            .max_iterations
            .checked_mul(2)
            .and_then(|x| x.checked_add(3));
        let rows = request
            .strikes
            .len()
            .checked_add(request.companion_quotes.len());
        let _budget = (|| {
            callbacks?.checked_mul(9)?.checked_mul(
                pin_work?
                    .checked_add(rows?.checked_mul(3)?)?
                    .checked_add(1)?,
            )
        })()
        .ok_or_else(|| Error::Validation("SABR calibration work budget overflow".into()))?;
        PreparedSabrFit::new(request, self.0)
    }
}

impl serde::Serialize for SabrCalibrationOutcome {
    fn serialize<S: serde::Serializer>(
        &self,
        serializer: S,
    ) -> std::result::Result<S::Ok, S::Error> {
        Self::serialize(self, serializer)
    }
}

impl<'de> serde::Deserialize<'de> for SabrCalibrationOutcome {
    fn deserialize<D: serde::Deserializer<'de>>(
        deserializer: D,
    ) -> std::result::Result<Self, D::Error> {
        let value = Self::deserialize(deserializer)?;
        value
            .validate_restored()
            .map_err(serde::de::Error::custom)?;
        Ok(value)
    }
}

impl SabrCalibrationOutcome {
    // Recheck the native gate without repeating the optimization or fabricating
    // solver statistics. Failed solves can leave the aggregate count unknown.
    fn validate_restored(&self) -> Result<()> {
        let r = &self.request;
        let c = self.controls;
        let fit = SabrCalibrator::new(c)?.prepare(r)?;
        let p = &self.parameters;
        let error = || Error::Validation("SABR fit and reported evidence disagree".into());
        if self.winning_index >= 9
            || self.rejections.len() > 8
            || self.winning_iterations > c.max_iterations
            || self.accepted_steps > self.winning_iterations
            || self
                .total_iterations
                .is_some_and(|n| n < self.winning_iterations || n > 9 * c.max_iterations)
            || !match self.termination.as_str() {
                "ConvergedResidualNorm" => self.winning_iterations == 0 || self.accepted_steps > 0,
                "StepTooSmall" | "DampingLimit" => self.accepted_steps < self.winning_iterations,
                "MaxIterations" => self.winning_iterations == c.max_iterations,
                _ => false,
            }
            || self.residual_evaluations == 0
            || self.residual_evaluations > 9 * (c.max_iterations + 1)
            || (self.winning_iterations > 0 && self.jacobian_evaluations == 0)
            || self.jacobian_evaluations > self.total_iterations.unwrap_or(9 * c.max_iterations)
            || self.candidate_reprices < r.strikes.len() + r.companion_quotes.len()
            || self.candidate_reprices > 9 * (r.strikes.len() + r.companion_quotes.len())
            || !same_number(p.beta(), r.beta)
            || p.shift() != r.shift
            || !(c.nu_bounds[0] < p.nu()
                && p.nu() < c.nu_bounds[1]
                && c.rho_bounds[0] < p.rho()
                && p.rho() < c.rho_bounds[1])
            || self.quote_errors.len() != r.strikes.len()
            || !self.weighted_norm.is_finite()
            || self.weighted_norm < 0.
            || !self.max_abs_quote_error.is_finite()
            || self.max_abs_quote_error > r.max_abs_quote_error
            || self
                .quote_errors
                .iter()
                .any(|v| !v.is_finite() || v.abs() > self.max_abs_quote_error)
        {
            return Err(error());
        }
        let [a, n, h] = self.winning_start;
        if !a.is_finite()
            || a <= 0.
            || !same_number(n, axis(c.nu_bounds)?[self.winning_index / 3])
            || !same_number(h, axis(c.rho_bounds)?[self.winning_index % 3])
        {
            return Err(error());
        }
        let start_alpha = match r.mode {
            SabrFitMode::Free => {
                if self.pin_solves != 0 || self.atm_evaluations != 0 {
                    return Err(error());
                }
                fit.reference
            }
            SabrFitMode::Pinned {
                alpha_bracket: [lo, hi],
                max_updates,
                ..
            } => {
                if self.pin_solves == 0
                    || self.pin_solves > 9 * (2 * c.max_iterations + 3)
                    // Every attempted solve evaluates at least one endpoint.
                    // A winning start also checked the other endpoint and root.
                    || self.atm_evaluations < self.pin_solves + 2
                    || self.atm_evaluations > self.pin_solves * (max_updates + 3)
                    || !(lo..=hi).contains(&p.alpha())
                    || !(lo..=hi).contains(&a)
                {
                    return Err(error());
                }
                fit.atm.check_pin_branch(lo, hi, p.nu(), p.rho())?;
                fit.pin(n, h)?
            }
        };
        // The wire format preserves each binary64 value. Replay in the same
        // input order as calibration, accepting either sign of zero.
        let (errors, maximum, norm) = fit.candidate(p)?;
        if !same_number(start_alpha, a)
            || errors != self.quote_errors
            || !same_number(maximum, self.max_abs_quote_error)
            || !same_number(norm, self.weighted_norm)
        {
            return Err(error());
        }
        Ok(())
    }
}
