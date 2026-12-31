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

use finstack_quant_core::{
    Error, Result,
    math::{scale_mul_exp, scaled::ScaledFloat, stable_positive_log_ratio},
};

/// The exact endpoint and log excursion remain separate through settlement.
#[derive(Debug, Clone, Copy)]
struct Extreme {
    anchor: f64,
    shift: f64,
}

impl Extreme {
    fn exceeds(self, other: Self, maximum: bool) -> Result<bool> {
        let gap =
            stable_positive_log_ratio(self.anchor, other.anchor)? + (self.shift - other.shift);
        Ok(if maximum { gap > 0.0 } else { gap < 0.0 })
    }

    fn amount(self, reference: f64, maximum: bool, quantity: f64) -> Result<f64> {
        if quantity == 0.0 {
            return Ok(0.0);
        }
        let kind = if maximum {
            OptionType::Call
        } else {
            OptionType::Put
        };
        if self.shift == 0.0 || reference <= 0.0 {
            return super::vanilla::option_amount(
                kind,
                scale_mul_exp(self.anchor, self.shift)?,
                reference,
                quantity,
            );
        }
        let gap = stable_positive_log_ratio(self.anchor, reference)? + self.shift;
        if (maximum && gap <= 0.) || (!maximum && gap >= 0.) {
            return Ok(0.0);
        }
        if gap > 1.0 {
            let sample = scale_mul_exp(self.anchor, self.shift)?;
            return super::vanilla::signed_difference(sample, reference, quantity);
        }
        ScaledFloat::new(reference)
            .mul_scaled(ScaledFloat::new(gap.exp_m1().abs()))
            .mul_scaled(ScaledFloat::new(quantity))
            .checked_value()
    }
}

#[derive(Debug, Clone)]
struct ContinuousExtremum {
    volatility: f64,
    previous: Option<(f64, f64)>,
    selected: Option<Extreme>,
}

impl ContinuousExtremum {
    fn new(volatility: f64) -> Result<Self> {
        if !volatility.is_finite() || volatility < 0.0 {
            return Err(Error::Validation(
                "continuous lookback requires finite nonnegative volatility".into(),
            ));
        }
        Ok(Self {
            volatility,
            previous: None,
            selected: None,
        })
    }

    fn reset(&mut self) {
        self.previous = None;
        self.selected = None;
    }

    fn observe(&mut self, state: &PathState, spot: f64, maximum: bool) -> Result<()> {
        if spot <= 0.0 || !state.time.is_finite() {
            return Err(Error::Validation(
                "continuous lookback requires positive spot and finite time".into(),
            ));
        }
        let mut sample = Extreme {
            anchor: spot,
            shift: 0.0,
        };
        if let Some((time, left)) = self.previous {
            let dt = state.time - time;
            let u = state.uniform_random();
            if !(dt > 0.0 && dt.is_finite() && u > 0.0 && u < 1.0) {
                return Err(Error::Validation(
                    "lookback bridge requires a positive interval and open uniform".into(),
                ));
            }
            sample.anchor = if maximum {
                spot.max(left)
            } else {
                spot.min(left)
            };
            if self.volatility > 0.0 {
                let d = stable_positive_log_ratio(spot, left)?.abs();
                let w = self.volatility * dt.sqrt() * (-2.0 * u.ln()).sqrt();
                let excursion = (0.5 * w) * (w / (d.hypot(w) + d));
                if !excursion.is_finite() || excursion <= 0.0 {
                    return Err(Error::Validation("unresolved lookback excursion".into()));
                }
                sample.shift = if maximum { excursion } else { -excursion };
            }
        } else if state.uniform_random() != 0.0 {
            return Err(Error::Validation(
                "no draw permitted at first lookback observation".into(),
            ));
        }
        if self
            .selected
            .map(|prior| sample.exceeds(prior, maximum))
            .transpose()?
            .unwrap_or(true)
        {
            self.selected = Some(sample);
        }
        self.previous = Some((state.time, spot));
        Ok(())
    }

    fn resolved(&self, history: Option<f64>, maximum: bool) -> Result<Extreme> {
        let selected = self
            .selected
            .ok_or_else(|| Error::Validation("missing lookback observation".into()))?;
        let Some(history) = history else {
            return Ok(selected);
        };
        let prior = Extreme {
            anchor: history,
            shift: 0.0,
        };
        if prior.exceeds(selected, maximum)? {
            Ok(prior)
        } else {
            Ok(selected)
        }
    }
}

fn next_observation(
    monitoring: &BarrierMonitoring,
    maturity: usize,
    consumed: usize,
) -> Option<usize> {
    match monitoring {
        BarrierMonitoring::Continuous { start_step } => start_step
            .checked_add(consumed)
            .filter(|step| *step <= maturity),
        BarrierMonitoring::Discrete { observation_steps } => {
            observation_steps.get(consumed).copied()
        }
    }
}

fn required(
    monitoring: &BarrierMonitoring,
    maturity: usize,
    consumed: usize,
    step: usize,
) -> Result<bool> {
    let due = next_observation(monitoring, maturity, consumed);
    if due.is_some_and(|next| step > next)
        || (consumed > 0
            && next_observation(monitoring, maturity, consumed - 1)
                .is_some_and(|last| step <= last))
    {
        return Err(Error::Validation(
            "skipped or repeated lookback observation".into(),
        ));
    }
    Ok(due == Some(step))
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
/// historical max/min. A fresh window has no extremum until its first fixing.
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
    option_type: OptionType,
    /// Strike price
    strike: f64,
    /// Notional amount
    notional: f64,
    /// Time step index for maturity
    maturity_step: usize,

    /// Steps at which the extremum is observed (every step by default).
    monitoring: BarrierMonitoring,
    bridge: Option<ContinuousExtremum>,
    consumed: usize,
    /// Extreme spot price observed (max for Call, min for Put)
    extreme_spot: Option<f64>,
    /// Initial extremum for reset (preserves seasoning across MC paths)
    initial_extreme: Option<f64>,
}

impl Lookback {
    observation_calendar!();

    /// Create a new fixed-strike lookback option.
    ///
    /// # Arguments
    ///
    /// * `option_type` - A call tracks the maximum and a put tracks the minimum.
    /// * `strike` - Finite fixed strike in the same price units as spot.
    /// * `notional` - Finite signed option quantity, positive for a long position.
    /// * `maturity_step` - Final model node, with zero denoting valuation.
    pub fn new(option_type: OptionType, strike: f64, notional: f64, maturity_step: usize) -> Self {
        Self {
            calendar: None,
            option_type,
            strike,
            notional,
            maturity_step,
            monitoring: BarrierMonitoring::Continuous { start_step: 0 },
            bridge: None,
            consumed: 0,
            extreme_spot: None,
            initial_extreme: None,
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
            extreme_spot: Some(initial_extremum),
            initial_extreme: Some(initial_extremum),
            ..Self::new(option_type, strike, notional, maturity_step)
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
        if matches!(self.monitoring, BarrierMonitoring::Discrete { .. }) {
            self.bridge = None;
        }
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
        if !matches!(self.monitoring, BarrierMonitoring::Continuous { .. }) {
            return Err(Error::Validation(
                "discrete lookback cannot use bridge".into(),
            ));
        }
        Ok(self)
    }
}

impl Payoff for Lookback {
    observation_methods!("lookback");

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
            let extreme = if let Some(bridge) = &self.bridge {
                let x = bridge.resolved(self.initial_extreme, maximum)?;
                scale_mul_exp(x.anchor, x.shift).ok()
            } else {
                self.extreme_spot
            };
            path.event(
                kind,
                crate::capture::PricingEvent {
                    step: state.step,
                    time: state.time,
                    value: extreme,
                    ..Default::default()
                },
            )?;
        }
        Ok(())
    }

    fn validate_events(
        &self,
        grid: &finstack_quant_core::math::time_grid::TimeGrid,
    ) -> finstack_quant_core::Result<()> {
        if !self.strike.is_finite()
            || !self.notional.is_finite()
            || self
                .initial_extreme
                .is_some_and(|x| !x.is_finite() || (self.bridge.is_some() && x <= 0.0))
        {
            return Err(Error::Validation(
                "invalid lookback quantity or history".into(),
            ));
        }
        self.monitoring
            .validate(self.maturity_step, grid, self.initial_extreme.is_some())
    }

    fn supports_lrm_greeks(&self) -> bool {
        self.bridge.is_none() && self.maturity_step > 0 && !self.monitoring.observes(0)
    }

    fn needs_uniform_random(&self) -> bool {
        self.bridge.is_some()
    }

    fn needs_uniform_at(&self, step: usize) -> bool {
        self.bridge.is_some()
            && matches!(self.monitoring, BarrierMonitoring::Continuous{start_step} if step > start_step && step <= self.maturity_step)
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
        if !self.needs_uniform_at(state.step) && state.uniform_random() != 0.0 {
            return Err(Error::Validation("unused lookback uniform".into()));
        }
        if required(
            &self.monitoring,
            self.maturity_step,
            self.consumed,
            state.step,
        )? {
            let spot = super::require_finite_state(state.spot(), "SPOT", state.step)?;
            match &mut self.bridge {
                Some(bridge) => {
                    bridge.observe(state, spot, self.option_type == OptionType::Call)?
                }
                None => {
                    self.extreme_spot = match self.option_type {
                        OptionType::Call => Some(self.extreme_spot.map_or(spot, |x| x.max(spot))),
                        OptionType::Put => Some(self.extreme_spot.map_or(spot, |x| x.min(spot))),
                    };
                }
            }
            self.consumed += 1;
        }
        Ok(())
    }

    fn value(&self, currency: Currency) -> Result<Money> {
        if next_observation(&self.monitoring, self.maturity_step, self.consumed).is_some() {
            return Err(Error::Validation("missing lookback observation".into()));
        }
        let maximum = self.option_type == OptionType::Call;
        let reference = self.strike;
        let amount = if let Some(bridge) = &self.bridge {
            bridge.resolved(self.initial_extreme, maximum)?.amount(
                reference,
                maximum,
                self.notional,
            )?
        } else {
            let extreme = self
                .extreme_spot
                .ok_or_else(|| Error::Validation("empty lookback window".into()))?;
            super::vanilla::option_amount(
                if maximum {
                    OptionType::Call
                } else {
                    OptionType::Put
                },
                extreme,
                reference,
                self.notional,
            )?
        };
        Money::from_model_value(amount, currency)
    }

    fn reset(&mut self) {
        self.consumed = 0;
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
    option_type: OptionType,
    /// Notional amount
    notional: f64,
    /// Time step index for maturity
    maturity_step: usize,

    /// Steps at which the extremum is observed (every step by default).
    monitoring: BarrierMonitoring,
    bridge: Option<ContinuousExtremum>,
    consumed: usize,
    terminal_spot: Option<f64>,
    /// Extreme spot price observed (min for Call, max for Put)
    extreme_spot: Option<f64>,
    /// Initial extremum for reset (preserves seasoning across MC paths)
    initial_extreme: Option<f64>,
}

impl FloatingStrikeLookback {
    observation_calendar!();

    /// Create a new floating-strike lookback option.
    ///
    /// # Arguments
    ///
    /// * `option_type` - A call tracks the minimum and a put tracks the maximum.
    /// * `notional` - Finite signed option quantity, positive for a long position.
    /// * `maturity_step` - Final model node supplying the terminal spot.
    pub fn new(option_type: OptionType, notional: f64, maturity_step: usize) -> Self {
        Self {
            calendar: None,
            option_type,
            notional,
            maturity_step,
            monitoring: BarrierMonitoring::Continuous { start_step: 0 },
            bridge: None,
            consumed: 0,
            terminal_spot: None,
            extreme_spot: None,
            initial_extreme: None,
        }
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
            extreme_spot: Some(initial_extremum),
            initial_extreme: Some(initial_extremum),
            ..Self::new(option_type, notional, maturity_step)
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
        if matches!(self.monitoring, BarrierMonitoring::Discrete { .. }) {
            self.bridge = None;
        }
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
        if !matches!(self.monitoring, BarrierMonitoring::Continuous { .. }) {
            return Err(Error::Validation(
                "discrete lookback cannot use bridge".into(),
            ));
        }
        Ok(self)
    }
}

impl Payoff for FloatingStrikeLookback {
    observation_methods!("lookback");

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
            let extreme = if let Some(bridge) = &self.bridge {
                let x = bridge.resolved(self.initial_extreme, maximum)?;
                scale_mul_exp(x.anchor, x.shift).ok()
            } else {
                self.extreme_spot
            };
            path.event(
                kind,
                crate::capture::PricingEvent {
                    step: state.step,
                    time: state.time,
                    value: extreme,
                    ..Default::default()
                },
            )?;
        }
        Ok(())
    }

    fn validate_events(
        &self,
        grid: &finstack_quant_core::math::time_grid::TimeGrid,
    ) -> finstack_quant_core::Result<()> {
        if !self.notional.is_finite()
            || self
                .initial_extreme
                .is_some_and(|x| !x.is_finite() || (self.bridge.is_some() && x <= 0.0))
        {
            return Err(Error::Validation(
                "invalid lookback quantity or history".into(),
            ));
        }
        self.monitoring
            .validate(self.maturity_step, grid, self.initial_extreme.is_some())
    }

    fn supports_lrm_greeks(&self) -> bool {
        self.bridge.is_none() && self.maturity_step > 0 && !self.monitoring.observes(0)
    }

    fn needs_uniform_random(&self) -> bool {
        self.bridge.is_some()
    }

    fn needs_uniform_at(&self, step: usize) -> bool {
        self.bridge.is_some()
            && matches!(self.monitoring, BarrierMonitoring::Continuous{start_step} if step > start_step && step <= self.maturity_step)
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
        if !self.needs_uniform_at(state.step) && state.uniform_random() != 0.0 {
            return Err(Error::Validation("unused lookback uniform".into()));
        }
        let observe = required(
            &self.monitoring,
            self.maturity_step,
            self.consumed,
            state.step,
        )?;
        if self.terminal_spot.is_some() && state.step <= self.maturity_step {
            return Err(Error::Validation("repeated terminal fixing".into()));
        }
        if observe || state.step == self.maturity_step {
            let spot = super::require_finite_state(state.spot(), "SPOT", state.step)?;
            if observe {
                match &mut self.bridge {
                    Some(bridge) => {
                        bridge.observe(state, spot, self.option_type == OptionType::Put)?
                    }
                    None => {
                        self.extreme_spot = match self.option_type {
                            OptionType::Call => {
                                Some(self.extreme_spot.map_or(spot, |x| x.min(spot)))
                            }
                            OptionType::Put => {
                                Some(self.extreme_spot.map_or(spot, |x| x.max(spot)))
                            }
                        };
                    }
                }
            }
            if observe {
                self.consumed += 1;
            }
            if state.step == self.maturity_step {
                self.terminal_spot = Some(spot);
            }
        }
        Ok(())
    }

    fn value(&self, currency: Currency) -> Result<Money> {
        if next_observation(&self.monitoring, self.maturity_step, self.consumed).is_some() {
            return Err(Error::Validation("missing lookback observation".into()));
        }
        let maximum = self.option_type == OptionType::Put;
        let reference = self
            .terminal_spot
            .ok_or_else(|| Error::Validation("missing terminal lookback fixing".into()))?;
        let amount = if let Some(bridge) = &self.bridge {
            bridge.resolved(self.initial_extreme, maximum)?.amount(
                reference,
                maximum,
                self.notional,
            )?
        } else {
            let extreme = self
                .extreme_spot
                .ok_or_else(|| Error::Validation("empty lookback window".into()))?;
            super::vanilla::option_amount(
                if maximum {
                    OptionType::Call
                } else {
                    OptionType::Put
                },
                extreme,
                reference,
                self.notional,
            )?
        };
        Money::from_model_value(amount, currency)
    }

    fn reset(&mut self) {
        self.terminal_spot = None;
        self.consumed = 0;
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
