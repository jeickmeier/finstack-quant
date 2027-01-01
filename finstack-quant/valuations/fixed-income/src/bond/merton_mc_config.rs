//! Wire configuration of the Merton Monte Carlo PIK bond model: the
//! structural model, PIK schedule, calibration target, barrier-crossing
//! policy and recovery assumptions.
//!
//! The engine that consumes [`MertonMcConfig`] lives with the bond; this
//! module holds only the serializable vocabulary stored directly on
//! [`Bond::merton_mc_config`](crate::bond::Bond::merton_mc_config).

use finstack_quant_core::{Error, Result};
use finstack_quant_models::credit::DynamicRecoverySpec;
use finstack_quant_models::credit::EndogenousHazardSpec;
use finstack_quant_models::credit::ToggleExerciseModel;
use finstack_quant_models::credit::{MertonBarrierType, MertonModel};
use rust_decimal::Decimal;

/// Barrier-crossing detection policy for first-passage default simulation.
///
/// `Discrete` only checks the barrier at grid points (fast but biased for
/// coarse time steps). `BrownianBridge` uses a Brownian-bridge crossing
/// probability between grid points to approximate continuous monitoring.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    serde::Serialize,
    serde::Deserialize,
    schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum BarrierCrossing {
    /// Discrete monitoring: default if `V(t_i) <= B(t_i)` at origin or any monitored node.
    Discrete,
    /// Brownian-bridge correction for continuous monitoring between steps.
    BrownianBridge,
}

/// Which structural parameter to calibrate in the MC engine.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum CalibrationParameter {
    /// Calibrate the debt barrier B.
    DebtBarrier,
    /// Calibrate the asset volatility sigma_V.
    AssetVol,
}

/// Calibration settings for MC-to-market matching.
///
/// When set on [`MertonMcConfig::calibration`], the pricer runs a low-path
/// bisection to solve for a structural parameter so that the cash base-case
/// MC price matches the target market quote, then re-prices with full paths.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MertonMcCalibrationSpec {
    /// Target market quote to match (interpreted at quote/settlement date).
    pub target: super::bond_quote::BondQuoteInput,
    /// Which structural parameter to solve for.
    pub parameter: CalibrationParameter,
    /// Number of independent MC estimators used during calibration iterations (low paths).
    pub low_paths: usize,
    /// Maximum bisection iterations.
    pub max_iterations: usize,
    /// Absolute tolerance on the **PV residual** (currency units at `as_of`).
    pub tolerance_pv: f64,
    /// Search bracket for the calibrated parameter (low, high).
    /// When `None`, auto-brackets based on the calibration parameter type.
    pub bracket: Option<(f64, f64)>,
    /// Optional seed override used for the calibration run.
    #[serde(default, with = "finstack_quant_core::wire::optional_seed")]
    #[schemars(with = "Option<finstack_quant_core::wire::SeedWire>")]
    pub seed: Option<u64>,
}

/// Per-coupon PIK behavior for the MC engine.
///
/// Determines how each coupon payment is handled: paid in cash, accreted
/// to notional (PIK), split between cash and PIK, or decided dynamically
/// by a [`ToggleExerciseModel`].
#[derive(Debug, Clone, Copy, PartialEq, schemars::JsonSchema)]
#[schemars(rename_all = "snake_case", deny_unknown_fields)]
pub enum PikMode {
    /// Coupon paid in cash.
    Cash,
    /// Coupon accreted to notional (payment-in-kind).
    Pik,
    /// Coupon split between cash and PIK using one exact Decimal cash fraction
    /// in `[0, 1]`; the capitalized PIK share is the exact residual `1 - cash_fraction`.
    Split {
        /// Exact fraction of the coupon paid in cash, in `[0, 1]`.
        #[schemars(with = "finstack_quant_core::wire::DecimalWire")]
        cash_fraction: Decimal,
    },
    /// Two eligible alternatives. The selected annual decimal rate replaces
    /// the scheduled coupon rate for this payment only.
    Toggle {
        /// Nonnegative annual decimal rate if paid in cash.
        #[schemars(range(min = 0.0))]
        cash_rate: f64,
        /// Nonnegative annual decimal rate if capitalized.
        #[schemars(range(min = 0.0))]
        pik_rate: f64,
    },
}

impl PikMode {
    /// Split a coupon between immediate payment and capitalization.
    ///
    /// # Arguments
    ///
    /// * `cash_fraction` - Exact decimal fraction of the coupon paid in cash,
    ///   in `[0, 1]`. The PIK share is the exact complement `1 - cash_fraction`.
    pub fn split(cash_fraction: Decimal) -> Result<Self> {
        Self::Split { cash_fraction }.checked()
    }

    /// Authorize two alternative coupon rates for an exercise decision.
    ///
    /// # Arguments
    ///
    /// * `cash_rate` - Finite nonnegative annual decimal rate paid in cash.
    /// * `pik_rate` - Finite nonnegative annual decimal rate capitalized into principal.
    pub fn toggle(cash_rate: f64, pik_rate: f64) -> Result<Self> {
        Self::Toggle {
            cash_rate,
            pik_rate,
        }
        .checked()
    }

    fn checked(self) -> Result<Self> {
        match self {
            Self::Split { cash_fraction }
                if !(Decimal::ZERO..=Decimal::ONE).contains(&cash_fraction) =>
            {
                Err(Error::Validation(
                    "PIK split cash_fraction must be in [0, 1]".into(),
                ))
            }
            Self::Toggle {
                cash_rate,
                pik_rate,
            } if !cash_rate.is_finite()
                || cash_rate < 0.0
                || !pik_rate.is_finite()
                || pik_rate < 0.0 =>
            {
                Err(Error::Validation(
                    "Merton toggle requires nonnegative finite cash and PIK rates".into(),
                ))
            }
            _ => Ok(self),
        }
    }
}

#[derive(serde::Serialize, serde::Deserialize)]
#[serde(remote = "PikMode", rename_all = "snake_case", deny_unknown_fields)]
enum PikModeWire {
    Cash,
    Pik,
    Split {
        #[serde(with = "finstack_quant_core::wire::decimal")]
        cash_fraction: Decimal,
    },
    Toggle {
        cash_rate: f64,
        pik_rate: f64,
    },
}

impl serde::Serialize for PikMode {
    fn serialize<S: serde::Serializer>(
        &self,
        serializer: S,
    ) -> std::result::Result<S::Ok, S::Error> {
        self.checked().map_err(serde::ser::Error::custom)?;
        PikModeWire::serialize(self, serializer)
    }
}

impl<'de> serde::Deserialize<'de> for PikMode {
    fn deserialize<D: serde::Deserializer<'de>>(
        deserializer: D,
    ) -> std::result::Result<Self, D::Error> {
        PikModeWire::deserialize(deserializer)?
            .checked()
            .map_err(serde::de::Error::custom)
    }
}

/// Time-varying PIK schedule for the MC engine.
///
/// Controls per-coupon PIK behavior, either uniformly or as a step
/// function over time.
///
/// # Examples
///
/// ```
/// use finstack_quant_valuations_fixed_income::{PikMode, PikSchedule};
///
/// // All coupons PIK
/// let uniform = PikSchedule::Uniform(PikMode::Pik);
///
/// // PIK for first 2 years, then cash
/// let stepped = PikSchedule::stepped(vec![(0.0, PikMode::Pik), (2.0, PikMode::Cash)])?;
///
/// // Toggle for 3 years, then mandatory cash
/// let toggle_window = PikSchedule::stepped(vec![(0.0, PikMode::toggle(0.08, 0.10)?), (3.0, PikMode::Cash)])?;
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum PikSchedule {
    /// Same mode for all coupon dates.
    Uniform(PikMode),
    /// Step function: each `(t, mode)` entry means `mode` applies from
    /// time `t` onward. Entries must be sorted by time ascending.
    Stepped(
        #[serde(
            serialize_with = "serialize_steps",
            deserialize_with = "deserialize_steps"
        )]
        Vec<(f64, PikMode)>,
    ),
}

impl Default for PikSchedule {
    fn default() -> Self {
        Self::Uniform(PikMode::Cash)
    }
}

fn validate_step_times(steps: &[(f64, PikMode)]) -> Result<()> {
    if steps.first().is_none_or(|(t, _)| *t != 0.0) {
        return Err(Error::Validation(
            "PIK stepped schedule must start with an explicit knot at time 0.0".into(),
        ));
    }
    if steps.iter().any(|(t, _)| !t.is_finite() || *t < 0.0)
        || !steps.windows(2).all(|w| w[0].0 < w[1].0)
    {
        return Err(Error::Validation(
            "PIK step times must be finite, non-negative, and strictly ascending".into(),
        ));
    }
    Ok(())
}

// Each nested mode checks its own rates and fractions on the wire.
fn serialize_steps<S: serde::Serializer>(
    steps: &[(f64, PikMode)],
    serializer: S,
) -> std::result::Result<S::Ok, S::Error> {
    validate_step_times(steps).map_err(serde::ser::Error::custom)?;
    serde::Serialize::serialize(steps, serializer)
}

fn deserialize_steps<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> std::result::Result<Vec<(f64, PikMode)>, D::Error> {
    let steps: Vec<_> = serde::Deserialize::deserialize(deserializer)?;
    validate_step_times(&steps).map_err(serde::de::Error::custom)?;
    Ok(steps)
}

impl PikSchedule {
    /// Build a stepped schedule starting at time `0.0`.
    ///
    /// # Arguments
    ///
    /// * `steps` - Non-empty, strictly ascending, finite non-negative year
    ///   fractions from valuation starting at `0.0`, paired with the coupon
    ///   mode in force from that time, including equality.
    pub fn stepped(steps: Vec<(f64, PikMode)>) -> Result<Self> {
        let schedule = Self::Stepped(steps);
        schedule.validate()?;
        Ok(schedule)
    }

    fn validate(&self) -> Result<()> {
        match self {
            Self::Uniform(mode) => {
                mode.checked()?;
            }
            Self::Stepped(steps) => {
                validate_step_times(steps)?;
                for (_, mode) in steps {
                    mode.checked()?;
                }
            }
        }
        Ok(())
    }

    /// Look up the active coupon mode, including a step at the query time.
    ///
    /// # Arguments
    ///
    /// * `t` - Finite non-negative year fraction from valuation.
    pub fn mode_at(&self, t: f64) -> Result<PikMode> {
        self.validate()?;
        if !t.is_finite() || t < 0.0 {
            return Err(Error::Validation(
                "PIK query time must be finite and non-negative".into(),
            ));
        }
        Ok(self.mode_at_validated(t))
    }

    // The engine validates the entire configuration before entering its path loop.
    pub(super) fn mode_at_validated(&self, t: f64) -> PikMode {
        match self {
            Self::Uniform(mode) => *mode,
            Self::Stepped(steps) => match steps.partition_point(|(time, _)| *time <= t) {
                0 => PikMode::Cash,
                i => steps[i - 1].1,
            },
        }
    }
}

/// Configuration for Monte Carlo PIK bond pricing.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MertonMcConfig {
    /// Merton structural credit model.
    pub merton: MertonModel,
    /// PIK schedule controlling per-coupon cash/PIK/toggle behavior.
    pub pik_schedule: PikSchedule,
    /// Deterministic cash or PIK elections for toggle dates in the no-default
    /// benchmark only. Fixed cash, PIK and split dates keep their contract.
    /// Without these elections a live toggle leaves loss and spread unavailable.
    pub benchmark_pik_schedule: Option<PikSchedule>,
    /// Explicit annual leverage-intensity map required by a hazard toggle.
    /// This map does not drive structural default.
    pub endogenous_hazard: Option<EndogenousHazardSpec>,
    /// Optional dynamic (notional-dependent) recovery rate model.
    ///
    /// Recovery on default is evaluated pathwise as
    /// `DynamicRecoverySpec::recovery_at_notional(N(τ))` with the selected
    /// base plateau and contractual floor. A failed evaluation rejects pricing.
    pub dynamic_recovery: Option<DynamicRecoverySpec>,
    /// Required whenever [`PikSchedule`] includes [`PikMode::Toggle`].
    /// Each equity comparison advances the configured PCG stream by
    /// `(path * leg_count + leg) * coupon_count + coupon`, all zero-based.
    /// Nonzero volatility requires streams disjoint from the outer simulation
    /// when seeds match. A distance trigger requires positive remaining maturity.
    pub toggle_model: Option<ToggleExerciseModel>,
    /// Time steps per year for the simulation grid.
    pub steps_per_year: usize,
    /// Barrier-crossing policy used for `MertonBarrierType::FirstPassage`.
    ///
    /// Default: `BrownianBridge` when the Merton model uses `FirstPassage`,
    /// otherwise `Discrete`.
    pub barrier_crossing: BarrierCrossing,
    /// Recovery on default as a decimal fraction in `[0, 1]`.
    ///
    /// `dynamic_recovery`, when set, takes precedence over this flat rate.
    pub recovery_rate: f64,
    /// Optional market-calibration specification.
    ///
    /// When set, the pricer first calibrates a structural parameter
    /// (barrier or asset vol) to match a market quote using low-path MC
    /// with common random numbers, then re-prices with full paths.
    pub calibration: Option<MertonMcCalibrationSpec>,
    /// Optional explicit absolute PV tolerance (in native currency at `as_of`)
    /// for the independent out-of-sample cash-validation stage after
    /// calibration (VALUATIONS-BONDS-09 §7).
    ///
    /// Required whenever [`Self::calibration`] is `Some`: `|J_val(θ) − F·Q| <=
    /// calibration_validation_tolerance_pv` is enforced directly. Must be
    /// finite and strictly positive when supplied.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub calibration_validation_tolerance_pv: Option<f64>,
    /// Optional explicit decimal spread bracket `(lo, hi)` with `lo < hi`
    /// required to solve `MertonMcResult::effective_spread_bp`
    /// (VALUATIONS-BONDS-08 §10).
    ///
    /// When `None`, `effective_spread_bp` is reported as `None` without
    /// auto-expanding a synthetic bracket.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effective_spread_bracket: Option<(f64, f64)>,
    /// Pre-computed discount factors for term-structure cashflow discounting.
    ///
    /// Each entry is `(year_fraction, discount_factor)`, sorted by time.
    /// When set, cashflows are discounted using log-linear interpolation of
    /// these factors instead of the flat `discount_rate`. The model's own
    /// risk-free rate drives asset drift on either discount basis.
    pub cashflow_dfs: Option<Vec<(f64, f64)>>,
}

impl MertonMcConfig {
    /// Create a new configuration with explicit structural, recovery, and time-grid controls.
    ///
    /// Path count, antithetic sampling, and the seed are resolved separately
    /// into a `MertonMcRun` from explicit `ModelConfig` overrides.
    ///
    /// # Arguments
    ///
    /// * `merton` - Structural credit model driving the simulated asset value
    ///   and default boundary.
    /// * `recovery_rate` - Recovery on default as a decimal fraction in the
    ///   inclusive range `[0, 1]`.
    /// * `steps_per_year` - Strictly positive simulation grid density (time
    ///   steps per ACT/365F year).
    ///
    /// # Errors
    ///
    /// Returns a validation error when `recovery_rate` is non-finite or lies
    /// outside `[0, 1]`, or when `steps_per_year == 0`.
    pub fn new(
        merton: MertonModel,
        recovery_rate: f64,
        steps_per_year: usize,
    ) -> finstack_quant_core::Result<Self> {
        finstack_quant_core::validation::validate_f64_unit_interval(
            recovery_rate,
            "MertonMcConfig recovery_rate",
        )?;
        if steps_per_year == 0 {
            return Err(Error::Validation(
                "Merton MC requires positive steps_per_year".into(),
            ));
        }
        let barrier_crossing = match merton.barrier_type() {
            MertonBarrierType::FirstPassage { .. } => BarrierCrossing::BrownianBridge,
            MertonBarrierType::Terminal => BarrierCrossing::Discrete,
        };
        Ok(Self {
            merton,
            pik_schedule: PikSchedule::default(),
            benchmark_pik_schedule: None,
            endogenous_hazard: None,
            dynamic_recovery: None,
            toggle_model: None,
            steps_per_year,
            barrier_crossing,
            recovery_rate,
            calibration: None,
            calibration_validation_tolerance_pv: None,
            effective_spread_bracket: None,
            cashflow_dfs: None,
        })
    }

    /// Set the simulated coupon elections.
    ///
    /// # Arguments
    ///
    /// * `s` - Cash, PIK, split or toggle schedule on the model clock.
    #[must_use]
    pub fn pik_schedule(mut self, s: PikSchedule) -> Self {
        self.pik_schedule = s;
        self
    }

    /// Elect the no-default payment program for toggle dates only.
    ///
    /// # Arguments
    ///
    /// * `schedule` - Cash or PIK, uniform or stepped from year zero on the
    ///   model clock. The simulated paths keep their original elections.
    ///
    /// # Errors
    ///
    /// Rejects non-deterministic or split elections and incomplete or
    /// unordered stepped schedules.
    pub fn benchmark_pik_schedule(
        mut self,
        schedule: PikSchedule,
    ) -> finstack_quant_core::Result<Self> {
        self.benchmark_pik_schedule = Some(schedule);
        self.validate()?;
        Ok(self)
    }

    /// Set the simulation time-grid density.
    ///
    /// # Arguments
    ///
    /// * `n` - Positive time steps per year; the grid is sized to end exactly at
    ///   maturity.
    #[must_use]
    pub fn steps_per_year(mut self, n: usize) -> Self {
        self.steps_per_year = n;
        self
    }

    /// Set barrier-crossing policy for first-passage default monitoring.
    #[must_use]
    pub fn barrier_crossing(mut self, p: BarrierCrossing) -> Self {
        self.barrier_crossing = p;
        self
    }

    /// Set the market-calibration specification.
    ///
    /// # Arguments
    ///
    /// * `c` - Market-quote calibration that the MC engine uses to solve for barrier
    ///   or asset vol before the full-path reprice.
    #[must_use]
    pub fn calibration(mut self, c: MertonMcCalibrationSpec) -> Self {
        self.calibration = Some(c);
        self
    }

    /// Set the explicit absolute PV tolerance for the independent
    /// cash-validation stage after calibration (VALUATIONS-BONDS-09 §7).
    ///
    /// # Arguments
    ///
    /// * `tolerance_pv` - Finite strictly positive absolute PV tolerance in
    ///   native bond currency.
    ///
    /// # Errors
    ///
    /// Returns a validation error when `tolerance_pv` is non-finite or `<= 0.0`.
    pub fn calibration_validation_tolerance_pv(
        mut self,
        tolerance_pv: f64,
    ) -> finstack_quant_core::Result<Self> {
        if !tolerance_pv.is_finite() || tolerance_pv <= 0.0 {
            return Err(Error::Validation(format!(
                "Merton MC calibration_validation_tolerance_pv must be finite and positive, got {tolerance_pv}"
            )));
        }
        self.calibration_validation_tolerance_pv = Some(tolerance_pv);
        Ok(self)
    }

    /// Set the explicit decimal spread bracket `(lo, hi)` for solving
    /// `MertonMcResult::effective_spread_bp` (VALUATIONS-BONDS-08 §10).
    ///
    /// # Arguments
    ///
    /// * `lo` - Finite lower decimal spread bound (for example `-0.10` for `-1000 bp`).
    /// * `hi` - Finite upper decimal spread bound strictly greater than `lo`
    ///   (for example `1.00` for `+10000 bp`).
    ///
    /// # Errors
    ///
    /// Returns a validation error when either bound is non-finite or `lo >= hi`.
    pub fn effective_spread_bracket(
        mut self,
        lo: f64,
        hi: f64,
    ) -> finstack_quant_core::Result<Self> {
        if !lo.is_finite() || !hi.is_finite() || lo >= hi {
            return Err(Error::Validation(format!(
                "Merton MC effective_spread_bracket requires finite lo < hi, got ({lo}, {hi})"
            )));
        }
        self.effective_spread_bracket = Some((lo, hi));
        Ok(self)
    }

    /// Set pre-computed discount factors for term-structure cashflow discounting.
    #[must_use]
    pub fn cashflow_dfs(mut self, dfs: Vec<(f64, f64)>) -> Self {
        self.cashflow_dfs = Some(dfs);
        self
    }

    /// Set the endogenous hazard model.
    #[must_use]
    pub fn endogenous_hazard(mut self, h: EndogenousHazardSpec) -> Self {
        self.endogenous_hazard = Some(h);
        self
    }

    /// Set the dynamic recovery model.
    #[must_use]
    pub fn dynamic_recovery(mut self, r: DynamicRecoverySpec) -> Self {
        self.dynamic_recovery = Some(r);
        self
    }

    /// Set the flat recovery used when no dynamic recovery model is configured.
    ///
    /// # Arguments
    ///
    /// * `recovery_rate` - Recovery on default as a decimal fraction in the
    ///   inclusive range `[0, 1]`.
    ///
    /// # Errors
    ///
    /// Returns a validation error when `recovery_rate` is non-finite or lies
    /// outside `[0, 1]`.
    pub fn recovery_rate(mut self, recovery_rate: f64) -> finstack_quant_core::Result<Self> {
        finstack_quant_core::validation::validate_f64_unit_interval(
            recovery_rate,
            "MertonMcConfig recovery_rate",
        )?;
        self.recovery_rate = recovery_rate;
        Ok(self)
    }

    /// Set the toggle exercise model.
    #[must_use]
    pub fn toggle_model(mut self, t: ToggleExerciseModel) -> Self {
        self.toggle_model = Some(t);
        self
    }

    /// Validate recovery and the optional deterministic benchmark elections.
    ///
    /// # Errors
    ///
    /// Returns a validation error for invalid recovery or toggle rates, a
    /// missing exercise model, a hazard trigger without a leverage map, or a
    /// benchmark without explicit cash or PIK elections from year zero.
    pub fn validate(&self) -> finstack_quant_core::Result<()> {
        finstack_quant_core::validation::validate_f64_unit_interval(
            self.recovery_rate,
            "MertonMcConfig recovery_rate",
        )?;
        if self.steps_per_year == 0 {
            return Err(finstack_quant_core::Error::Validation(
                "Merton MC requires positive steps_per_year".into(),
            ));
        }
        if self.calibration.is_some() && self.calibration_validation_tolerance_pv.is_none() {
            return Err(Error::Validation(
                "Merton MC calibration requires explicit calibration_validation_tolerance_pv"
                    .into(),
            ));
        }
        if let Some(val_tol) = self.calibration_validation_tolerance_pv
            && (!val_tol.is_finite() || val_tol <= 0.0)
        {
            return Err(Error::Validation(format!(
                "Merton MC calibration_validation_tolerance_pv must be finite and positive, got {val_tol}"
            )));
        }
        if let Some((lo, hi)) = self.effective_spread_bracket
            && (!lo.is_finite() || !hi.is_finite() || lo >= hi)
        {
            return Err(Error::Validation(format!(
                "Merton MC effective_spread_bracket requires finite lo < hi, got ({lo}, {hi})"
            )));
        }
        self.pik_schedule.validate()?;
        let has_toggle = match &self.pik_schedule {
            PikSchedule::Uniform(mode) => matches!(mode, PikMode::Toggle { .. }),
            PikSchedule::Stepped(steps) => steps
                .iter()
                .any(|(_, mode)| matches!(mode, PikMode::Toggle { .. })),
        };
        if has_toggle {
            let model = self.toggle_model.as_ref().ok_or_else(|| {
                Error::Validation("Merton toggle requires an exercise model".into())
            })?;
            if model.state_variable()
                == Some(finstack_quant_models::credit::CreditStateVariable::HazardRate)
                && self.endogenous_hazard.is_none()
            {
                return Err(Error::Validation(
                    "Merton hazard trigger requires an explicit leverage-intensity map".into(),
                ));
            }
        }
        if let Some(schedule) = &self.benchmark_pik_schedule {
            schedule.validate()?;
            let elected = |mode: &PikMode| matches!(mode, PikMode::Cash | PikMode::Pik);
            let valid = match schedule {
                PikSchedule::Uniform(mode) => elected(mode),
                PikSchedule::Stepped(steps) => {
                    steps.first().is_some_and(|(time, _)| *time == 0.0)
                        && steps.iter().all(|(_, mode)| elected(mode))
                }
            };
            if !valid {
                return Err(finstack_quant_core::Error::Validation(
                    "Merton benchmark requires cash or PIK elections from year zero with finite, strictly increasing times".into(),
                ));
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pik_terms_reject_invalid_queries_and_wire_values() {
        for mode in [
            PikMode::Toggle {
                cash_rate: f64::NAN,
                pik_rate: 0.1,
            },
            PikMode::Split {
                cash_fraction: Decimal::new(11, 1),
            },
            PikMode::Split {
                cash_fraction: Decimal::new(-1, 1),
            },
        ] {
            assert!(serde_json::to_value(mode).is_err());
            assert!(PikSchedule::Uniform(mode).mode_at(1.0).is_err());
        }
        assert!(PikMode::split(Decimal::ZERO).is_ok());
        assert!(PikMode::split(Decimal::new(3, 1)).is_ok());
        assert!(PikMode::split(Decimal::ONE).is_ok());
        assert!(PikMode::split(Decimal::new(-1, 2)).is_err());
        assert!(PikMode::split(Decimal::new(101, 2)).is_err());
        let unsorted = PikSchedule::Stepped(vec![(1.0, PikMode::Pik), (0.5, PikMode::Cash)]);
        assert!(serde_json::to_value(&unsorted).is_err());
        assert!(unsorted.mode_at(0.75).is_err());
        assert!(PikSchedule::stepped(vec![]).is_err());
        assert!(PikSchedule::stepped(vec![(1.0, PikMode::Pik)]).is_err());
        assert!(PikSchedule::stepped(vec![(-0.5, PikMode::Cash)]).is_err());
        assert!(PikSchedule::default().mode_at(f64::NAN).is_err());
        assert!(PikSchedule::default().mode_at(-0.01).is_err());
        let valid = PikSchedule::stepped(vec![(0.0, PikMode::Cash), (1.0, PikMode::Pik)]).unwrap();
        assert_eq!(valid.mode_at(0.0).unwrap(), PikMode::Cash);
        assert_eq!(valid.mode_at(0.75).unwrap(), PikMode::Cash);
        assert_eq!(valid.mode_at(1.0).unwrap(), PikMode::Pik);
    }

    #[test]
    // schema-rejection-test
    fn pik_mode_split_rejects_unknown_fields() {
        assert!(
            serde_json::from_str::<PikMode>(
                r#"{"split":{"cash_fraction":"0.5","pik_fraction":"0.5"}}"#
            )
            .is_err()
        );
        assert!(
            serde_json::from_str::<PikMode>(r#"{"split":{"cash_fraction":"0.5","extra":1}}"#)
                .is_err()
        );
    }
}
