//! Lookback option payoffs.
//!
//! Lookback options depend on the maximum or minimum spot price
//! observed over the life of the option.
//!
//! Event-date extrema implement discrete monitoring. Calling
//! `with_continuous_monitoring` samples the conditional log-GBM Brownian-bridge
//! extremum inside each interval, using the engine's per-step uniform draw.
//!
//! # Unified Implementation
//!
//! This module provides a unified [`Lookback`] struct that handles both call and put
//! lookback options via the crate [`OptionType`] enum.

use super::barrier::BarrierMonitoring;
use crate::monte_carlo::traits::PathState;
use crate::monte_carlo::traits::Payoff;
use crate::types::OptionType;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::money::Money;

/// Conditional log-GBM extremum state shared by fixed and floating payoffs.
#[derive(Debug, Clone)]
struct ContinuousExtremum {
    volatility: f64,
    vol_sq: f64,
    previous: Option<(f64, f64)>,
    /// Running extremum in log-spot space, avoiding per-step `exp()` calls;
    /// exponentiated once when evaluating the terminal payoff.
    extreme_log: f64,
    has_log_sample: bool,
}

impl ContinuousExtremum {
    fn new(volatility: f64) -> finstack_quant_core::Result<Self> {
        if !volatility.is_finite() || volatility < 0.0 {
            return Err(finstack_quant_core::Error::Validation(
                "Continuous lookback volatility must be finite and nonnegative".into(),
            ));
        }
        Ok(Self {
            volatility,
            vol_sq: volatility * volatility,
            previous: None,
            extreme_log: 0.0,
            has_log_sample: false,
        })
    }

    fn reset(&mut self) {
        self.previous = None;
        self.extreme_log = 0.0;
        self.has_log_sample = false;
    }

    #[inline]
    fn observe(
        &mut self,
        state: &PathState,
        spot: f64,
        maximum: bool,
    ) -> finstack_quant_core::Result<()> {
        if spot <= 0.0 || !state.time.is_finite() {
            return Err(finstack_quant_core::Error::Validation(
                "Continuous lognormal lookback requires positive spot and finite time".into(),
            ));
        }
        let current = spot.ln();
        let previous = self.previous.replace((state.time, current));
        let sample_log = match previous {
            None => current,
            Some((time, log_spot)) => {
                let dt = state.time - time;
                if dt < 0.0 {
                    return Err(finstack_quant_core::Error::Validation(
                        "Continuous lookback event times must be nondecreasing".into(),
                    ));
                }
                let variance = self.vol_sq * dt;
                let root = if variance == 0.0 {
                    (current - log_spot).abs()
                } else {
                    let u = state.uniform_random();
                    if !u.is_finite() || !(0.0..=1.0).contains(&u) {
                        return Err(finstack_quant_core::Error::Validation(
                            "Lookback bridge requires a uniform draw in [0,1]".into(),
                        ));
                    }
                    ((current - log_spot).powi(2) - 2.0 * variance * u.max(f64::MIN_POSITIVE).ln())
                        .sqrt()
                };
                0.5 * (current + log_spot + if maximum { root } else { -root })
            }
        };
        if !self.has_log_sample {
            self.extreme_log = sample_log;
            self.has_log_sample = true;
        } else if maximum {
            self.extreme_log = self.extreme_log.max(sample_log);
        } else {
            self.extreme_log = self.extreme_log.min(sample_log);
        }
        Ok(())
    }

    #[inline]
    fn resolved_extreme(&self, base_extreme: f64, maximum: bool) -> f64 {
        if !self.has_log_sample {
            return base_extreme;
        }
        let sampled = self.extreme_log.exp();
        if maximum {
            base_extreme.max(sampled)
        } else {
            base_extreme.min(sampled)
        }
    }
}

/// Unified fixed-strike lookback option.
///
/// Supports both call and put lookback options through the [`OptionType`] parameter.
///
/// # Payoffs
///
/// - **Call**: max(S_max - K, 0) × N, where S_max is the maximum spot observed
/// - **Put**: max(K - S_min, 0) × N, where S_min is the minimum spot observed
///
/// # Seasoning
///
/// For seasoned options where some monitoring has already occurred, use
/// [`with_initial_extremum`](Lookback::with_initial_extremum) to seed the
/// historical extremum. This ensures each MC path starts from the known
/// historical max/min rather than the default (±infinity).
///
/// # Examples
///
/// ```text
/// use finstack_quant_models::monte_carlo::payoff::lookback::Lookback;
/// use finstack_quant_models::types::OptionType;
///
/// // Create a lookback call
/// let call = Lookback::new(OptionType::Call, 100.0, 1.0, 10);
///
/// // Create a lookback put
/// let put = Lookback::new(OptionType::Put, 100.0, 1.0, 10);
///
/// // Seasoned: observed max so far is 120
/// let seasoned_call = Lookback::with_initial_extremum(OptionType::Call, 100.0, 1.0, 10, 120.0);
/// ```
#[derive(Debug, Clone)]
pub struct Lookback {
    calendar: Option<std::sync::Arc<[Option<time::Date>]>>,
    /// Direction (call or put)
    pub option_type: OptionType,
    /// Strike price
    pub strike: f64,
    /// Notional amount
    pub notional: f64,
    /// Time step index for maturity
    pub maturity_step: usize,

    /// Steps at which the extremum is observed (every step by default).
    monitoring: BarrierMonitoring,
    bridge: Option<ContinuousExtremum>,
    /// Extreme spot price observed (max for Call, min for Put)
    extreme_spot: f64,
    /// Initial extremum for reset (preserves seasoning across MC paths)
    initial_extreme: f64,
}

impl Lookback {
    observation_calendar!();

    /// Create a new fixed-strike lookback option.
    ///
    /// The `extreme_spot` is initialized to:
    /// - `NEG_INFINITY` for calls (to track maximum)
    /// - `INFINITY` for puts (to track minimum)
    pub fn new(option_type: OptionType, strike: f64, notional: f64, maturity_step: usize) -> Self {
        let extreme_spot = match option_type {
            OptionType::Call => f64::NEG_INFINITY,
            OptionType::Put => f64::INFINITY,
        };

        Self {
            calendar: None,
            option_type,
            strike,
            notional,
            maturity_step,
            monitoring: BarrierMonitoring::Continuous { start_step: 0 },
            bridge: None,
            extreme_spot,
            initial_extreme: extreme_spot,
        }
    }

    /// Create a new fixed-strike lookback option with a known historical extremum.
    ///
    /// Use this for seasoned options where some monitoring has already occurred.
    /// The `initial_extremum` seeds the tracking and is preserved across MC path resets.
    ///
    /// - For **Call**: pass the observed maximum so far (e.g., `max(observed_max, spot)`)
    /// - For **Put**: pass the observed minimum so far (e.g., `min(observed_min, spot)`)
    ///
    /// # Arguments
    ///
    /// * `option_type` - Payoff direction selecting call/upside or put/downside behavior.
    /// * `strike` - Option strike in the surface's quote units (absolute or relative)
    /// * `notional` - Trade notional amount in the instrument currency's major units
    /// * `maturity_step` - Zero-based simulation step at which the payoff matures.
    /// * `initial_extremum` - Observed pre-simulation extremum in underlying price units.
    pub fn with_initial_extremum(
        option_type: OptionType,
        strike: f64,
        notional: f64,
        maturity_step: usize,
        initial_extremum: f64,
    ) -> Self {
        Self {
            calendar: None,
            option_type,
            strike,
            notional,
            maturity_step,
            monitoring: BarrierMonitoring::Continuous { start_step: 0 },
            bridge: None,
            extreme_spot: initial_extremum,
            initial_extreme: initial_extremum,
        }
    }

    /// Restrict extremum tracking to the given monitoring steps.
    ///
    /// # Arguments
    ///
    /// * `monitoring` - `Continuous { start_step }` observes every event step
    ///   from `start_step`; `Discrete { observation_steps }` observes only the
    ///   listed contractual observations in strictly increasing step order.
    ///   An empty list requires a finite historical extremum and means
    ///   that all observations occurred before the simulation started.
    #[must_use]
    pub fn with_monitoring(mut self, monitoring: BarrierMonitoring) -> Self {
        self.monitoring = monitoring;
        self.bridge = None;
        self
    }

    /// Monitor the continuous GBM extremum between engine event dates.
    ///
    /// The bridge is exact for constant volatility and piecewise-constant
    /// log drift on the supplied grid. It samples one independent uniform
    /// per step and changes the payoff's random-stream consumption.
    ///
    /// # Arguments
    ///
    /// * `volatility` - Finite nonnegative annualized lognormal spot volatility
    ///   in decimal units, using the same year clock as the simulated process.
    ///
    /// # Errors
    ///
    /// Returns a validation error for negative or non-finite volatility.
    pub fn with_continuous_monitoring(
        mut self,
        volatility: f64,
    ) -> finstack_quant_core::Result<Self> {
        self.bridge = Some(ContinuousExtremum::new(volatility)?);
        self.monitoring = BarrierMonitoring::Continuous { start_step: 0 };
        Ok(self)
    }
}

impl Payoff for Lookback {
    fn observation_dates(&self) -> &[Option<time::Date>] {
        self.calendar.as_deref().unwrap_or_default()
    }

    fn capture_settlement(
        &self,
        step: usize,
        time: f64,
        amount: Money,
        path: &mut crate::monte_carlo::traits::PayoffCapture<'_>,
    ) -> finstack_quant_core::Result<()> {
        super::record_settlement(path, step, time, None, amount, "lookback")
    }

    fn capture(
        &self,
        state: &PathState,
        _currency: Currency,
        path: &mut crate::monte_carlo::traits::PayoffCapture<'_>,
    ) -> finstack_quant_core::Result<()> {
        if !path.request().events {
            return Ok(());
        }
        if state.step <= self.maturity_step && self.monitoring.observes(state.step) {
            let maximum = self.option_type == OptionType::Call;
            let kind = if maximum {
                "running_max"
            } else {
                "running_min"
            };
            let extreme = self.bridge.as_ref().map_or(self.extreme_spot, |bridge| {
                bridge.resolved_extreme(self.extreme_spot, maximum)
            });
            super::record_event(path, state, kind, extreme)?;
        }
        Ok(())
    }

    fn validate_events(
        &self,
        grid: &finstack_quant_core::math::time_grid::TimeGrid,
    ) -> finstack_quant_core::Result<()> {
        self.monitoring
            .validate(self.maturity_step, grid, self.initial_extreme.is_finite())
    }

    fn supports_lrm_greeks(&self) -> bool {
        self.bridge.is_none() && self.maturity_step > 0 && !self.monitoring.observes(0)
    }

    fn needs_uniform_random(&self) -> bool {
        self.bridge
            .as_ref()
            .is_some_and(|bridge| bridge.volatility > 0.0)
    }

    /// Update the tracked extremum when the event falls on or before maturity.
    ///
    /// # Arguments
    ///
    /// * `state` - Path state at the current engine event date. Must contain a
    ///   finite `SPOT` when `state.step <= maturity_step`.
    ///
    /// # Errors
    ///
    /// Returns an error if `SPOT` is missing or non-finite at an in-window event.
    #[inline]
    fn on_event(&mut self, state: &mut PathState) -> finstack_quant_core::Result<()> {
        if state.step <= self.maturity_step && self.monitoring.observes(state.step) {
            let spot = super::require_finite_state(state.spot(), "SPOT", state.step)?;
            match &mut self.bridge {
                Some(bridge) => {
                    bridge.observe(state, spot, self.option_type == OptionType::Call)?
                }
                None => {
                    self.extreme_spot = match self.option_type {
                        OptionType::Call => self.extreme_spot.max(spot),
                        OptionType::Put => self.extreme_spot.min(spot),
                    };
                }
            }
        }
        Ok(())
    }

    fn value(&self, currency: Currency) -> finstack_quant_core::Result<Money> {
        let extreme = match &self.bridge {
            Some(bridge) => {
                bridge.resolved_extreme(self.extreme_spot, self.option_type == OptionType::Call)
            }
            None => self.extreme_spot,
        };
        let intrinsic = self.option_type.intrinsic(extreme, self.strike);
        Money::from_model_value(intrinsic * self.notional, currency)
    }

    #[inline]
    fn value_amount(&self, currency: Currency) -> finstack_quant_core::Result<f64> {
        let extreme = match &self.bridge {
            Some(bridge) => {
                bridge.resolved_extreme(self.extreme_spot, self.option_type == OptionType::Call)
            }
            None => self.extreme_spot,
        };
        let intrinsic = self.option_type.intrinsic(extreme, self.strike);
        super::model_value_amount(intrinsic * self.notional, currency)
    }

    fn reset(&mut self) {
        self.extreme_spot = self.initial_extreme;
        if let Some(bridge) = &mut self.bridge {
            bridge.reset();
        }
    }

    fn max_event_step(&self) -> Option<usize> {
        Some(self.maturity_step)
    }
}

/// Floating-strike lookback call or put.
///
/// - **Call**: (S_T - S_min) × N, the strike floats to the minimum observed price
/// - **Put**: (S_max - S_T) × N, the strike floats to the maximum observed price
///
/// For seasoned options, use
/// [`with_initial_extremum`](FloatingStrikeLookback::with_initial_extremum)
/// to seed the historical minimum (call) or maximum (put).
#[derive(Debug, Clone)]
pub struct FloatingStrikeLookback {
    calendar: Option<std::sync::Arc<[Option<time::Date>]>>,
    /// Direction (call or put)
    pub option_type: OptionType,
    /// Notional amount
    pub notional: f64,
    /// Time step index for maturity
    pub maturity_step: usize,

    /// Steps at which the extremum is observed (every step by default).
    monitoring: BarrierMonitoring,
    bridge: Option<ContinuousExtremum>,
    terminal_spot: f64,
    /// Extreme spot price observed (min for Call, max for Put)
    extreme_spot: f64,
    /// Initial extremum for reset (preserves seasoning across MC paths)
    initial_extreme: f64,
}

impl FloatingStrikeLookback {
    observation_calendar!();

    /// Create a new floating-strike lookback option.
    ///
    /// The `extreme_spot` is initialized to:
    /// - `INFINITY` for calls (to track minimum)
    /// - `NEG_INFINITY` for puts (to track maximum)
    pub fn new(option_type: OptionType, notional: f64, maturity_step: usize) -> Self {
        let initial_extremum = match option_type {
            OptionType::Call => f64::INFINITY,
            OptionType::Put => f64::NEG_INFINITY,
        };
        Self::with_initial_extremum(option_type, notional, maturity_step, initial_extremum)
    }

    /// Create a floating-strike lookback option with a known historical extremum.
    ///
    /// Use this for seasoned options where some monitoring has already occurred.
    /// The `initial_extremum` is preserved across MC path resets.
    ///
    /// # Arguments
    ///
    /// * `option_type` - Call (strike floats to the minimum) or put (strike
    ///   floats to the maximum).
    /// * `notional` - Trade notional amount in the instrument currency's major units
    /// * `maturity_step` - Zero-based simulation step at which the payoff matures.
    /// * `initial_extremum` - Observed pre-simulation minimum (call) or
    ///   maximum (put) in underlying price units.
    pub fn with_initial_extremum(
        option_type: OptionType,
        notional: f64,
        maturity_step: usize,
        initial_extremum: f64,
    ) -> Self {
        Self {
            calendar: None,
            option_type,
            notional,
            maturity_step,
            monitoring: BarrierMonitoring::Continuous { start_step: 0 },
            bridge: None,
            terminal_spot: 0.0,
            extreme_spot: initial_extremum,
            initial_extreme: initial_extremum,
        }
    }

    /// Restrict extremum tracking to the given monitoring steps.
    ///
    /// # Arguments
    ///
    /// * `monitoring` - `Continuous { start_step }` observes every event step
    ///   from `start_step`; `Discrete { observation_steps }` observes only the
    ///   listed contractual observations in strictly increasing step order.
    ///   An empty list requires a finite historical extremum and means
    ///   that all observations occurred before the simulation started.
    #[must_use]
    pub fn with_monitoring(mut self, monitoring: BarrierMonitoring) -> Self {
        self.monitoring = monitoring;
        self.bridge = None;
        self
    }

    /// Monitor the continuous GBM extremum between engine event dates.
    ///
    /// The bridge is exact for constant volatility and piecewise-constant
    /// log drift on the supplied grid. It samples one independent uniform
    /// per step and changes the payoff's random-stream consumption.
    ///
    /// # Arguments
    ///
    /// * `volatility` - Finite nonnegative annualized lognormal spot volatility
    ///   in decimal units, using the same year clock as the simulated process.
    ///
    /// # Errors
    ///
    /// Returns a validation error for negative or non-finite volatility.
    pub fn with_continuous_monitoring(
        mut self,
        volatility: f64,
    ) -> finstack_quant_core::Result<Self> {
        self.bridge = Some(ContinuousExtremum::new(volatility)?);
        self.monitoring = BarrierMonitoring::Continuous { start_step: 0 };
        Ok(self)
    }
}

impl Payoff for FloatingStrikeLookback {
    fn observation_dates(&self) -> &[Option<time::Date>] {
        self.calendar.as_deref().unwrap_or_default()
    }

    fn capture_settlement(
        &self,
        step: usize,
        time: f64,
        amount: Money,
        path: &mut crate::monte_carlo::traits::PayoffCapture<'_>,
    ) -> finstack_quant_core::Result<()> {
        super::record_settlement(path, step, time, None, amount, "lookback")
    }

    fn capture(
        &self,
        state: &PathState,
        _currency: Currency,
        path: &mut crate::monte_carlo::traits::PayoffCapture<'_>,
    ) -> finstack_quant_core::Result<()> {
        if !path.request().events {
            return Ok(());
        }
        if state.step <= self.maturity_step && self.monitoring.observes(state.step) {
            let maximum = self.option_type == OptionType::Put;
            let kind = if maximum {
                "running_max"
            } else {
                "running_min"
            };
            let extreme = self.bridge.as_ref().map_or(self.extreme_spot, |bridge| {
                bridge.resolved_extreme(self.extreme_spot, maximum)
            });
            super::record_event(path, state, kind, extreme)?;
        }
        Ok(())
    }

    fn validate_events(
        &self,
        grid: &finstack_quant_core::math::time_grid::TimeGrid,
    ) -> finstack_quant_core::Result<()> {
        self.monitoring
            .validate(self.maturity_step, grid, self.initial_extreme.is_finite())
    }

    fn supports_lrm_greeks(&self) -> bool {
        self.bridge.is_none() && self.maturity_step > 0 && !self.monitoring.observes(0)
    }

    fn needs_uniform_random(&self) -> bool {
        self.bridge
            .as_ref()
            .is_some_and(|bridge| bridge.volatility > 0.0)
    }

    /// Update the tracked extremum and capture terminal spot at maturity.
    ///
    /// # Arguments
    ///
    /// * `state` - Path state at the current engine event date. Must contain a
    ///   finite `SPOT` when `state.step <= maturity_step`.
    ///
    /// # Errors
    ///
    /// Returns an error if `SPOT` is missing or non-finite at an in-window event.
    #[inline]
    fn on_event(&mut self, state: &mut PathState) -> finstack_quant_core::Result<()> {
        if state.step <= self.maturity_step {
            let spot = super::require_finite_state(state.spot(), "SPOT", state.step)?;
            if self.monitoring.observes(state.step) {
                match &mut self.bridge {
                    Some(bridge) => {
                        bridge.observe(state, spot, self.option_type == OptionType::Put)?
                    }
                    None => {
                        self.extreme_spot = match self.option_type {
                            OptionType::Call => self.extreme_spot.min(spot),
                            OptionType::Put => self.extreme_spot.max(spot),
                        };
                    }
                }
            }
            if state.step == self.maturity_step {
                self.terminal_spot = spot;
            }
        }
        Ok(())
    }

    fn value(&self, currency: Currency) -> finstack_quant_core::Result<Money> {
        let extreme = match &self.bridge {
            Some(bridge) => {
                bridge.resolved_extreme(self.extreme_spot, self.option_type == OptionType::Put)
            }
            None => self.extreme_spot,
        };
        // Floor at zero for defensive coding: while mathematically
        // S_min <= S_T <= S_max, floating-point edge cases (e.g., pathological
        // reset states) could produce negative values without this guard.
        let payoff = self.option_type.intrinsic(self.terminal_spot, extreme);
        Money::from_model_value(payoff * self.notional, currency)
    }

    #[inline]
    fn value_amount(&self, currency: Currency) -> finstack_quant_core::Result<f64> {
        let extreme = match &self.bridge {
            Some(bridge) => {
                bridge.resolved_extreme(self.extreme_spot, self.option_type == OptionType::Put)
            }
            None => self.extreme_spot,
        };
        let payoff = self.option_type.intrinsic(self.terminal_spot, extreme);
        super::model_value_amount(payoff * self.notional, currency)
    }

    fn reset(&mut self) {
        self.terminal_spot = 0.0;
        self.extreme_spot = self.initial_extreme;
        if let Some(bridge) = &mut self.bridge {
            bridge.reset();
        }
    }

    fn max_event_step(&self) -> Option<usize> {
        Some(self.maturity_step)
    }
}

#[cfg(test)]
#[path = "tests/lookback.rs"]
mod tests;
