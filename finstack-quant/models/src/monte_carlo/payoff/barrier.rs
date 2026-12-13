//! Barrier option payoffs with explicit monitoring semantics.
//!
//! Continuous barriers use an exact log-Brownian-bridge crossing test between
//! simulation steps. Discrete barriers observe the simulated level only at
//! their contractual observation steps and never interpolate crossings between
//! observations.
//!
//! The crossing law is exact for GBM with constant log drift and volatility
//! over each cell. Heston uses the step's integrated variance as a constant
//! variance clock within the cell. This approximation omits within-cell
//! changes in leverage and variance. The same uniform selects a crossing and
//! the conditional first passage for an at-hit rebate.

use crate::monte_carlo::traits::Payoff;
use crate::monte_carlo::traits::{PathState, StateKey};
use crate::types::OptionType;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::math::special_functions::{erf, log_norm_cdf, norm_cdf, norm_pdf};
use finstack_quant_core::math::time_grid::TimeGrid;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::BarrierDirection;
use finstack_quant_core::types::BarrierType;
use finstack_quant_core::{Error, Result};

/// Continuity-correction coefficient `β = −ζ(1/2)/√(2π)`.
///
/// Under discrete monitoring with equal time steps, evaluating a *continuous*
/// barrier formula at the shifted barrier `B · exp(±β · σ · √Δt)` reproduces
/// the discretely-monitored price up to `o(1/√n)` error in the number of
/// monitoring points. The shift moves the barrier *away* from spot (down for
/// a down barrier, up for an up barrier), because discrete monitoring misses
/// crossings and so knocks out less often than continuous monitoring.
///
/// The adjusted barrier is `B' = B · exp(±β · σ · √Δt)`: `exp(−…)` for a
/// down barrier, `exp(+…)` for an up barrier.
///
/// # Numerical value
///
/// Using `ζ(1/2) = -1.4603545088095868…` and `√(2π) = 2.5066282746310002…`
/// gives `β ≈ 0.5825971579390106`, i.e. full f64 precision.
///
/// References:
/// - Broadie, Glasserman & Kou (1997). "A Continuity Correction for Discrete
///   Barrier Options." *Mathematical Finance*, 7(4), 325–349.
/// - Gobet & Miri (2001). "Weak approximation of averaged diffusion
///   processes" (extension to local-volatility models; same leading
///   coefficient β).
pub const GOBET_MIRI_BETA: f64 = 0.582_597_157_939_010_6;

/// Simulation-step representation of a barrier's monitoring contract.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BarrierMonitoring {
    /// Continuously monitor from `start_step` through maturity.
    Continuous {
        /// First simulation step at which monitoring is active.
        start_step: usize,
    },
    /// Observe only at the listed simulation steps.
    Discrete {
        /// Strictly increasing simulation steps corresponding to contractual dates.
        observation_steps: Vec<usize>,
    },
}

impl BarrierMonitoring {
    pub(super) fn validate(
        &self,
        maturity: usize,
        grid: &TimeGrid,
        has_observation: bool,
    ) -> Result<()> {
        let valid = match self {
            Self::Continuous { start_step } => *start_step <= maturity,
            Self::Discrete { observation_steps } => {
                observation_steps
                    .last()
                    .map_or(has_observation, |&step| step <= maturity)
                    && observation_steps
                        .windows(2)
                        .all(|steps| steps[0] < steps[1])
            }
        };
        if !valid || maturity > grid.num_steps() {
            return Err(Error::Validation("monitoring schedule requires ordered observations through maturity on the simulation grid".into()));
        }
        Ok(())
    }

    /// Return whether the path is observed at simulation step `step`.
    ///
    /// # Arguments
    ///
    /// * `step` - Zero-based simulation event step. Continuous monitoring
    ///   observes every step from `start_step` on; discrete monitoring observes
    ///   only the listed steps.
    #[inline]
    pub fn observes(&self, step: usize) -> bool {
        match self {
            Self::Continuous { start_step } => step >= *start_step,
            Self::Discrete { observation_steps } => observation_steps.binary_search(&step).is_ok(),
        }
    }
}

/// Variance law used for a continuously monitored cell. Discrete observations
/// use the node price directly.
#[derive(Debug, Clone, Copy)]
pub enum BarrierBridge {
    /// Constant relative volatility over the cell.
    Gbm {
        /// Annualized decimal volatility of the simulating GBM.
        sigma: f64,
    },
    /// Use the integrated variance published by the Heston QE step.
    Heston,
}

/// Contract and simulation terms of a [`BarrierOptionPayoff`], consumed by
/// [`BarrierOptionPayoff::new`].
#[derive(Debug, Clone)]
pub struct BarrierOptionParams<'a> {
    /// Option strike in the same units as the simulated spot.
    pub strike: f64,
    /// Knock-in or knock-out level in the same units as spot.
    pub barrier: f64,
    /// Up/down and in/out classification of the barrier.
    pub barrier_type: BarrierType,
    /// Call or put intrinsic evaluated at expiry when the option is active.
    pub option_type: OptionType,
    /// Total settlement cash paid when the option is inactive (knocked out, or a
    /// knock-in that never hits). Paid at expiry unless
    /// [`BarrierOptionPayoff::with_rebate_at_hit`] is chained.
    pub rebate: Option<Money>,
    /// Quantity applied to intrinsic value only. The rebate is total cash.
    pub notional: f64,
    /// Path step index at which the payoff observes `S_T`.
    pub maturity_step: usize,
    /// Cell variance source for continuous barrier crossings.
    pub bridge: BarrierBridge,
    /// Simulation grid whose step year-fractions size the continuous bridge
    /// intervals and the at-hit forward-compounding horizon.
    pub time_grid: &'a TimeGrid,
    /// Continuous start step or discrete contractual observation steps
    /// mapped onto `time_grid`.
    pub monitoring: BarrierMonitoring,
}

/// Barrier option payoff with bridge correction.
///
/// A generic barrier option (Call or Put) with a barrier that can knock in or out,
/// and an optional cash rebate at expiry or at the first qualifying knock-out.
#[derive(Debug, Clone)]
pub struct BarrierOptionPayoff {
    calendar: Option<std::sync::Arc<[Option<time::Date>]>>,
    /// Strike price
    strike: f64,
    /// Barrier level
    barrier: f64,
    /// Barrier type
    barrier_type: BarrierType,
    /// Option type (Call/Put)
    option_type: OptionType,
    /// Total rebate cash, independent of option quantity.
    rebate: Option<Money>,
    /// Notional
    notional: f64,
    /// Maturity step
    maturity_step: usize,
    /// Cell variance source.
    bridge: BarrierBridge,
    /// Stored model times. A rebate is timed on the same knots as the simulation.
    times: Vec<f64>,
    /// Contractual monitoring convention mapped onto the simulation grid.
    monitoring: BarrierMonitoring,
    /// When `Some(r)`, knock-out rebates are paid **at the hit time** τ and
    /// compounded forward to maturity at the continuously compounded rate
    /// `r`, so the engine's maturity discount factor `DF(T)` nets to the
    /// correct `DF(τ)`. `None` keeps the at-expiry convention. See
    /// [`Self::with_rebate_at_hit`].
    rebate_at_hit_rate: Option<f64>,

    last_step: Option<usize>,
    observations: usize,
    terminal_spot: f64,
    barrier_hit: bool,
    /// Barrier state restored by [`Self::reset`] before each simulated path.
    initial_barrier_hit: bool,
    previous_spot: f64,
    /// Cached `oriented log distance` carried across steps for the
    /// Brownian bridge, avoiding recomputing the previous step's log ratio.
    previous_ln_ratio: Option<f64>,
    /// Exact observation time or sampled first passage for a timed rebate.
    hit_time: f64,
}

impl BarrierOptionPayoff {
    observation_calendar!();

    /// Create a new barrier option payoff.
    ///
    /// Rebate timing is at-expiry unless [`Self::with_rebate_at_hit`] is
    /// chained. The product owner supplies the contractual timing.
    ///
    /// # Arguments
    ///
    /// * `params` - Strike, barrier level and type, call/put, optional
    ///   rebate, notional, maturity step, bridge variance source,
    ///   simulation grid and monitoring convention; see
    ///   [`BarrierOptionParams`].
    pub fn new(params: BarrierOptionParams<'_>) -> Self {
        let BarrierOptionParams {
            strike,
            barrier,
            barrier_type,
            option_type,
            rebate,
            notional,
            maturity_step,
            bridge,
            time_grid,
            monitoring,
        } = params;
        let times = time_grid.times().to_vec();

        Self {
            calendar: None,
            strike,
            barrier,
            barrier_type,
            option_type,
            rebate,
            notional,
            maturity_step,
            bridge,
            times,
            monitoring,
            rebate_at_hit_rate: None,
            last_step: None,
            observations: 0,
            terminal_spot: 0.0,
            barrier_hit: false,
            initial_barrier_hit: false,
            previous_spot: 0.0,
            previous_ln_ratio: None,
            hit_time: 0.0,
        }
    }

    /// Seed the payoff with an externally observed historical breach.
    /// A historical knock-out with hit cash requires settlement by the dated owner.
    ///
    /// # Arguments
    ///
    /// * `breached` - Whether an eligible observation before the modeled window hit the barrier.
    #[must_use]
    pub fn with_observed_barrier_breached(mut self, breached: bool) -> Self {
        self.barrier_hit = breached;
        self.initial_barrier_hit = breached;
        if breached {
            self.hit_time = 0.0;
        }
        self
    }

    /// Pay knock-out rebates at the hit time instead of at expiry.
    ///
    /// `rate` is the continuously compounded flat rate used to compound the
    /// rebate forward from the hit time τ to maturity T, so the engine's
    /// single maturity discount factor nets to `DF(τ)`:
    /// `DF(T) · R·e^{r(T−τ)} = R·DF(τ)`.
    /// Only a knock-out with an explicit rebate accepts this timing.
    ///
    /// # Arguments
    ///
    /// * `rate` - Continuously compounded flat rate (decimal, annualized) used
    ///   to compound a knock-out rebate from the hit time τ to maturity T so
    ///   the engine's maturity discount nets to `DF(τ)`. A knock-in can only pay at expiry.
    #[must_use]
    pub fn with_rebate_at_hit(mut self, rate: f64) -> Self {
        self.rebate_at_hit_rate = Some(rate);
        self
    }

    /// Signed distance, positive on the safe side. Preserve adjacent spots.
    fn distance(&self, spot: f64) -> Result<f64> {
        if !(spot > 0.0 && self.barrier.is_finite() && self.barrier > 0.0) {
            return Err(Error::Validation(
                "log bridge requires positive spots and barrier".into(),
            ));
        }
        let gap = spot - self.barrier;
        let log_ratio = if gap.abs() <= self.barrier * 0.5 {
            (gap / self.barrier).ln_1p()
        } else {
            spot.ln() - self.barrier.ln()
        };
        Ok(match self.barrier_type.direction() {
            BarrierDirection::Up => -log_ratio,
            BarrierDirection::Down => log_ratio,
        })
    }

    fn bridge_hit(&mut self, state: &PathState, spot: f64) -> Result<Option<f64>> {
        let step = state.step;
        let (Some(&left), Some(&right)) = (self.times.get(step - 1), self.times.get(step)) else {
            return Err(Error::Validation(
                "barrier monitoring step outside grid".into(),
            ));
        };
        let sd = match self.bridge {
            BarrierBridge::Gbm { sigma } => {
                let sd = sigma * (right - left).sqrt();
                if sd == 0.0 && sigma > 0.0 {
                    return Err(Error::Validation("unresolved GBM bridge deviation".into()));
                }
                sd
            }
            BarrierBridge::Heston => {
                let variance = state
                    .get_key(StateKey::HestonIntegratedVariance)
                    .ok_or_else(|| {
                        Error::Validation("missing Heston integrated variance for barrier".into())
                    })?;
                if !variance.is_finite() || variance < 0.0 {
                    return Err(invalid_barrier_variance_err(variance));
                }
                variance.sqrt()
            }
        };
        // Even a latched path must supply every scheduled model input.
        if !sd.is_finite() || sd < 0.0 {
            return Err(Error::Validation(
                "invalid barrier bridge volatility".into(),
            ));
        }
        if self.barrier_hit {
            return Ok(None);
        }
        let a = match self.previous_ln_ratio {
            Some(distance) => distance,
            None => self.distance(self.previous_spot)?,
        };
        let b = self.distance(spot)?;
        if a <= 0.0 {
            return Err(Error::Validation(
                "invalid barrier bridge start or volatility".into(),
            ));
        }
        let u = state.uniform_random();
        let cost = if b <= 0.0 {
            0.0
        } else if sd == 0.0 {
            self.previous_ln_ratio = Some(b);
            return Ok(None);
        } else {
            // Compare in log scale. The open uniform is shared with timing.
            (2.0 * a / sd) * (b / sd)
        };
        let log_target = cost + u.ln();
        if log_target >= 0.0 {
            self.previous_ln_ratio = Some(b);
            return Ok(None);
        }
        if self.rebate_at_hit_rate.is_none()
            || self.rebate.is_none_or(|m| m.amount_decimal().is_zero())
            || !self.barrier_type.is_knock_out()
        {
            return Ok(Some(right));
        }
        if sd == 0.0 {
            if b == 0.0 {
                return Ok(Some(right));
            }
            let hit = (a / (a - b)).mul_add(right - left, left);
            return interior_hit(left, right, hit).map(Some);
        }
        first_passage(left, right, a / sd, b.abs() / sd, log_target).map(Some)
    }

    /// Check if option is active based on barrier status.
    #[inline]
    fn is_active(&self) -> bool {
        if self.barrier_type.is_knock_out() {
            !self.barrier_hit
        } else {
            self.barrier_hit
        }
    }

    #[inline]
    fn settlement_rebate(&self, currency: Currency) -> Result<Option<Money>> {
        if self.last_step != Some(self.maturity_step) {
            return Err(Error::Validation("missing terminal barrier event".into()));
        }
        if self.rebate.is_some_and(|m| m.currency() != currency) {
            return Err(Error::Validation(
                "barrier rebate must use settlement currency".into(),
            ));
        }
        if self.is_active() {
            return Ok(None);
        }
        let Some(rebate) = self.rebate else {
            return Ok(Some(Money::zero(currency)));
        };
        if let Some(rate) = self.rebate_at_hit_rate
            && !rebate.amount_decimal().is_zero()
        {
            let growth = (rate * (self.times[self.maturity_step] - self.hit_time)).exp();
            if !growth.is_finite() || growth == 0.0 {
                return Err(Error::Validation(
                    "unrepresentable rebate carry factor".into(),
                ));
            }
            return Ok(Some(rebate.checked_mul_f64(growth)?));
        }
        Ok(Some(rebate))
    }

    fn intrinsic_amount(&self) -> f64 {
        self.option_type.intrinsic(self.terminal_spot, self.strike) * self.notional
    }
}

#[cold]
#[inline(never)]
fn invalid_barrier_variance_err(v: f64) -> finstack_quant_core::Error {
    finstack_quant_core::Error::Validation(format!(
        "Barrier path variance must be finite and non-negative, got {v}"
    ))
}

fn interior_hit(left: f64, right: f64, time: f64) -> Result<f64> {
    if left < time && time < right {
        Ok(time)
    } else {
        Err(Error::Validation(
            "barrier first passage cannot be resolved within interval".into(),
        ))
    }
}

// Phi(-x) / phi(x). The continued fraction avoids cancellation of
// x²/2 against log Phi(-x) when the reflected argument is large.
fn mills_ratio(x: f64) -> Result<f64> {
    if x < 8.0 {
        return Ok(norm_cdf(-x)? / norm_pdf(x)?);
    }
    let mut tail = 0.0;
    for k in (1..=18).rev() {
        tail = f64::from(k) / (x + tail);
    }
    Ok(1.0 / (x + tail))
}

// Invert the conditional first-passage CDF in the ordered nonnegative
// binary64 times. The distance pair is scaled by the bridge standard deviation.
fn first_passage(left: f64, right: f64, a: f64, c: f64, log_target: f64) -> Result<f64> {
    if !a.is_finite() || !c.is_finite() || a <= 0.0 || !log_target.is_finite() {
        return Err(Error::Validation(
            "unresolved first-passage geometry".into(),
        ));
    }
    let mut lo = left.abs().to_bits();
    let mut hi = right.to_bits();
    let upper = log_target > -std::f64::consts::LN_2;
    let survival = -log_target.exp_m1();
    while hi - lo > 1 {
        let mid = lo + (hi - lo) / 2;
        let time = f64::from_bits(mid);
        let root = (time - left).sqrt() / (right - time).sqrt();
        let x = a / root;
        let y = c * root;
        let z = y - x;
        // exp(2ac) phi(x+y) = phi(y-x). No large exponential.
        let reached = if c == 0.0 && upper {
            erf(x * std::f64::consts::FRAC_1_SQRT_2)? <= survival
        } else if z < -(-2.0 * log_target).sqrt() {
            // F <= 2 Phi(z) <= exp(-z² / 2) is below this draw.
            false
        } else if upper {
            let tail = if x <= 1e-4 && y < 32.0 {
                // S = φ(y-x)[R(y-x)-R(y+x)] for the normal Mills ratio R.
                // The two terms can round together for an adjacent starting
                // spot. Expand their odd difference through the cubic term
                // using R'(y) = y R(y) - 1.
                let derivative = (-y).mul_add(mills_ratio(y)?, 1.0);
                let cubic = (y * y + 3.0).mul_add(derivative, -1.0);
                2.0 * x * norm_pdf(z)? * (derivative + (x * x / 6.0) * cubic)
            } else {
                norm_cdf(-z)? - norm_pdf(z)? * mills_ratio(x + y)?
            };
            if tail < 0.0 || !tail.is_finite() {
                return Err(Error::Validation(
                    "unresolved first-passage survival".into(),
                ));
            }
            tail <= survival
        } else if z >= 0.0 {
            true
        } else {
            let log_cdf = log_norm_cdf(z)? + (mills_ratio(x + y)? / mills_ratio(-z)?).ln_1p();
            log_cdf >= log_target
        };
        if reached {
            hi = mid;
        } else {
            lo = mid;
        }
    }
    interior_hit(left, right, f64::from_bits(hi))
}

impl Payoff for BarrierOptionPayoff {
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
        let component = if self.is_active() {
            "option"
        } else if self.rebate_at_hit_rate.is_none() && self.rebate.is_some() {
            "rebate"
        } else {
            // A timed rebate has already been emitted at its original cash amount.
            return Ok(());
        };
        super::record_settlement(
            path,
            step,
            time,
            Some(self.times[self.maturity_step]),
            amount,
            component,
        )
    }

    fn capture(
        &self,
        state: &PathState,
        _currency: Currency,
        path: &mut crate::monte_carlo::traits::PayoffCapture<'_>,
    ) -> finstack_quant_core::Result<()> {
        if state.step > self.maturity_step {
            return Ok(());
        }
        let new_hit = self.barrier_hit
            && self.hit_time <= state.time
            && (state.step == 0 || self.hit_time > self.times[state.step - 1]);
        if new_hit {
            let kind = match (self.initial_barrier_hit, self.barrier_type.is_knock_out()) {
                (true, true) => "previous_knock_out",
                (true, false) => "previous_knock_in",
                (false, true) => "knock_out",
                (false, false) => "knock_in",
            };
            // The engine samples interior first passage only for timed rebates.
            // With cell-level detection its recorded time is the receiving knot.
            path.event(
                kind,
                crate::capture::PricingEvent {
                    step: state.step,
                    time: self.hit_time,
                    value: Some(self.barrier),
                    ..Default::default()
                },
            )?;
            if path.request().cashflows
                && let Some(rate) = self.rebate_at_hit_rate
                && let Some(rebate) = self.rebate
            {
                // At-hit cash is carried forward to maturity inside the
                // payoff before the engine applies its pricing multiplier.
                let discount_factor = path
                    .discount_factor()
                    .map(|df| df * (rate * (self.times[self.maturity_step] - self.hit_time)).exp());
                let payment_date = if self.hit_time.to_bits() == state.time.to_bits() {
                    self.observation_dates().get(state.step).copied().flatten()
                } else {
                    None
                };
                path.cashflow(
                    "rebate",
                    crate::capture::CapturedCashflow {
                        step: state.step,
                        time: state.time,
                        payment_time: Some(self.hit_time),
                        payment_date,
                        discount_factor,
                        amount: rebate,
                        component: String::new(),
                    },
                )?;
            }
        }
        if state.step == self.maturity_step && self.is_active() {
            let kind = if self.option_type.intrinsic(self.terminal_spot, self.strike) > 0.0 {
                "exercise"
            } else {
                "expire"
            };
            super::record_event(path, state, kind, self.terminal_spot)?;
        }
        Ok(())
    }

    fn supports_lrm_greeks(&self) -> bool {
        self.maturity_step > 0
            && matches!(self.monitoring, BarrierMonitoring::Discrete { .. })
            && !self.monitoring.observes(0)
    }

    fn needs_uniform_random(&self) -> bool {
        matches!(self.monitoring, BarrierMonitoring::Continuous { start_step } if start_step < self.maturity_step)
    }

    fn needs_uniform_at(&self, step: usize) -> bool {
        matches!(self.monitoring, BarrierMonitoring::Continuous { start_step } if step > start_step && step <= self.maturity_step)
    }

    fn validate_events(&self, grid: &TimeGrid) -> Result<()> {
        self.monitoring
            .validate(self.maturity_step, grid, self.initial_barrier_hit)?;
        if (matches!(self.monitoring, BarrierMonitoring::Continuous { .. }) && self.barrier <= 0.0)
            || self.times != grid.times()
            || matches!(self.bridge, BarrierBridge::Gbm{ sigma } if !sigma.is_finite() || sigma < 0.0)
            || !self.barrier.is_finite()
            || !self.strike.is_finite()
            || !self.notional.is_finite()
            || self
                .rebate
                .is_some_and(|v| v.amount_decimal().is_sign_negative())
            || self.rebate_at_hit_rate.is_some_and(|r| {
                !r.is_finite()
                    || self.initial_barrier_hit
                    || self.rebate.is_none()
                    || !self.barrier_type.is_knock_out()
            })
        {
            return Err(Error::Validation(
                "invalid barrier terms or observation grid".into(),
            ));
        }
        Ok(())
    }

    #[inline]
    fn on_event(&mut self, state: &mut PathState) -> finstack_quant_core::Result<()> {
        if state.step > self.maturity_step {
            return Ok(());
        }

        let next = match &self.monitoring {
            BarrierMonitoring::Continuous { start_step } => Some(*start_step + self.observations),
            BarrierMonitoring::Discrete { observation_steps } => {
                observation_steps.get(self.observations).copied()
            }
        };
        if self.last_step.is_some_and(|step| state.step <= step)
            || next.is_some_and(|step| state.step > step)
            || self.times.get(state.step) != Some(&state.time)
        {
            return Err(Error::Validation(
                "missing, repeated or mistimed barrier event".into(),
            ));
        }
        let observed = next == Some(state.step);
        let bridge = self.needs_uniform_at(state.step);
        let u = state.uniform_random();
        if (bridge && !(u > 0.0 && u < 1.0)) || (!bridge && u != 0.0) {
            return Err(Error::Validation(
                "bridge requires one open uniform per monitored cell only".into(),
            ));
        }
        let terminal = state.step == self.maturity_step;
        if observed || (terminal && self.is_active()) {
            let spot = super::require_finite_state(state.spot(), "SPOT", state.step)?;
            if observed {
                if matches!(self.monitoring, BarrierMonitoring::Continuous { .. }) && spot <= 0.0 {
                    return Err(Error::Validation(
                        "continuous monitoring requires positive spot".into(),
                    ));
                }
                let hit = if bridge {
                    self.bridge_hit(state, spot)?
                } else {
                    let touched = match self.barrier_type.direction() {
                        BarrierDirection::Up => spot >= self.barrier,
                        BarrierDirection::Down => spot <= self.barrier,
                    };
                    (!self.barrier_hit && touched).then_some(state.time)
                };
                if let Some(time) = hit {
                    self.hit_time = time;
                    self.barrier_hit = true;
                }
                self.previous_spot = spot;
                self.observations += 1;
            }
            if terminal {
                self.terminal_spot = spot;
            }
        }
        self.last_step = Some(state.step);
        Ok(())
    }

    fn value(&self, currency: Currency) -> finstack_quant_core::Result<Money> {
        match self.settlement_rebate(currency)? {
            Some(rebate) => Ok(rebate),
            None => Money::from_model_value(self.intrinsic_amount(), currency),
        }
    }

    #[inline]
    fn value_amount(&self, currency: Currency) -> finstack_quant_core::Result<f64> {
        match self.settlement_rebate(currency)? {
            Some(rebate) => Ok(rebate.amount()),
            None => super::model_value_amount(self.intrinsic_amount(), currency),
        }
    }

    fn reset(&mut self) {
        self.last_step = None;
        self.observations = 0;
        self.terminal_spot = 0.0;
        self.barrier_hit = self.initial_barrier_hit;
        self.previous_spot = 0.0;
        self.previous_ln_ratio = None;
        self.hit_time = 0.0;
    }

    fn max_event_step(&self) -> Option<usize> {
        Some(self.maturity_step)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::monte_carlo::traits::state_keys;
    use finstack_quant_core::math::time_grid::TimeGrid;

    fn create_path_state(step: usize, time: f64, spot: f64, uniform_random: f64) -> PathState {
        let mut state = PathState::new(step, time);
        state.set(state_keys::SPOT, spot);
        state.set_uniform_random(uniform_random);
        state
    }

    fn up_out_cell(
        left: f64,
        right: f64,
        sigma: f64,
        u: f64,
    ) -> finstack_quant_core::Result<BarrierOptionPayoff> {
        let grid = TimeGrid::uniform(1.0, 1)?;
        let mut payoff = BarrierOptionPayoff::new(BarrierOptionParams {
            barrier: 100.0,
            strike: 50.0,
            notional: 1.0,
            rebate: Some(Money::new(1.0, Currency::USD).unwrap()),
            option_type: OptionType::Call,
            barrier_type: BarrierType::UpAndOut,
            bridge: BarrierBridge::Gbm { sigma },
            time_grid: &grid,
            maturity_step: 1,
            monitoring: BarrierMonitoring::Continuous { start_step: 0 },
        })
        .with_rebate_at_hit(0.10);
        payoff.on_event(&mut create_path_state(0, 0.0, left, 0.0))?;
        payoff.on_event(&mut create_path_state(1, 1.0, right, u))?;
        Ok(payoff)
    }

    #[test]
    fn capture_preserves_interior_passage_and_original_rebate() {
        let payoff = up_out_cell(96.0, 106.0, 0.20, 0.50).unwrap();
        let node = create_path_state(1, 1.0, 106.0, 0.50);
        let mut path = crate::capture::CapturedPath::new(7);
        let request = crate::capture::PathRequest::all();
        let budget = std::sync::atomic::AtomicUsize::new(8192);
        let mut writer = crate::monte_carlo::traits::PayoffCapture::new(
            &mut path,
            &request,
            &budget,
            Some(0.93),
        );
        payoff.capture(&node, Currency::USD, &mut writer).unwrap();
        let settlement = payoff.value(Currency::USD).unwrap();
        payoff
            .capture_settlement(node.step, node.time, settlement, &mut writer)
            .unwrap();
        assert!(
            (path.cashflows[0].discount_factor.unwrap() - settlement.amount() * 0.93).abs() < 1e-12
        );
        assert_eq!(path.events.len(), 1);
        assert_eq!(path.events[0].kind, "knock_out");
        assert_eq!(path.events[0].time, payoff.hit_time);
        assert!(payoff.hit_time > 0.0 && payoff.hit_time < node.time);
        assert_eq!(path.cashflows.len(), 1);
        assert_eq!(path.cashflows[0].time, node.time);
        assert_eq!(path.cashflows[0].payment_time, Some(payoff.hit_time));
        assert_eq!(path.cashflows[0].amount.amount(), 1.0);
        assert!(settlement.amount() > path.cashflows[0].amount.amount());
    }

    #[test]
    fn adjacent_start_and_last_open_draw_resolve_passage_survival() {
        // Scaled log gaps a=2^-53 and c=1/2. At this precision, solving
        // 2[φ(r/2) - (r/2)Φ(-r/2)] / r = 1 with r²=t/(1-t)
        // gives the upper quantile to better than a part in 10^12.
        let payoff = up_out_cell(
            100.0_f64.next_down(),
            100.0 * 0.64_f64.exp(),
            1.28,
            1.0_f64.next_down(),
        )
        .unwrap();
        assert!((payoff.hit_time - 0.233_581_287_378_600_23).abs() < 1e-12);
    }

    #[test]
    fn observation_order_and_rebate_cash_are_preserved_on_reset() -> Result<()> {
        let grid = TimeGrid::uniform(1.0, 3)?;
        let rebate = Money::from_decimal_str("3.000000000000000001", Currency::USD)?;
        let mut payoff = BarrierOptionPayoff::new(BarrierOptionParams {
            strike: 110.0,
            barrier: 100.0,
            notional: 20.0,
            rebate: Some(rebate),
            option_type: OptionType::Put,
            barrier_type: BarrierType::UpAndOut,
            bridge: BarrierBridge::Heston,
            time_grid: &grid,
            maturity_step: 3,
            monitoring: BarrierMonitoring::Discrete {
                observation_steps: vec![1, 2],
            },
        });
        payoff.validate_events(&grid)?;
        assert!(payoff.value(Currency::USD).is_err());
        payoff.on_event(&mut PathState::new(0, 0.0))?;
        assert!(
            payoff
                .on_event(&mut create_path_state(2, grid.time(2), 90.0, 0.0))
                .is_err()
        );
        assert!(
            payoff
                .on_event(&mut create_path_state(1, grid.time(1).next_up(), 90.0, 0.0))
                .is_err()
        );
        assert!(
            payoff
                .on_event(&mut create_path_state(1, grid.time(1), 90.0, 0.5))
                .is_err()
        );
        payoff.on_event(&mut create_path_state(1, grid.time(1), 100.0, 0.0))?;
        assert!(
            payoff
                .on_event(&mut create_path_state(1, grid.time(1), 90.0, 0.0))
                .is_err()
        );
        assert!(payoff.on_event(&mut PathState::new(3, 1.0)).is_err());
        payoff.on_event(&mut create_path_state(2, grid.time(2), 90.0, 0.0))?;
        assert!(payoff.value_amount(Currency::USD).is_err());
        payoff.on_event(&mut PathState::new(3, 1.0))?;
        assert_eq!(payoff.value(Currency::USD)?, rebate);
        payoff.reset();
        for step in 1..=3 {
            payoff.on_event(&mut create_path_state(step, grid.time(step), 90.0, 0.0))?;
        }
        assert_eq!(payoff.value_amount(Currency::USD)?, 400.0);
        Ok(())
    }

    #[test]
    fn bridge_checks_start_and_every_cell_even_after_a_hit() -> Result<()> {
        let mut p = up_out_cell(100.0, 100.0, 0.2, 0.5)?;
        p.reset();
        p.bridge = BarrierBridge::Heston;
        assert!(
            p.on_event(&mut create_path_state(0, 0.0, 0.0, 0.0))
                .is_err()
        );
        p.on_event(&mut create_path_state(0, 0.0, 100.0, 0.0))?;
        let mut end = create_path_state(1, 1.0, 105.0, 0.5);
        assert!(p.on_event(&mut end).is_err());
        end.set_key(StateKey::HestonIntegratedVariance, 0.0);
        end.set_uniform_random(0.0);
        assert!(p.on_event(&mut end).is_err());
        end.set_uniform_random(0.5);
        p.on_event(&mut end)?;
        assert_eq!(p.hit_time, 0.0);
        assert!(
            p.with_observed_barrier_breached(true)
                .validate_events(&TimeGrid::uniform(1.0, 1)?)
                .is_err()
        );
        Ok(())
    }

    #[test]
    fn remediation_bridge_retains_rare_hits() {
        let s = 100.0 * (-0.65_f64).exp();
        // Independent crossing probability exp(-21.125) lies between these draws.
        assert!(up_out_cell(s, s, 0.2, 2f64.powi(-53)).unwrap().barrier_hit);
        assert!(!up_out_cell(s, s, 0.2, 1e-8).unwrap().barrier_hit);
        let mut payout = up_out_cell(s, s, 0.2, 2f64.powi(-53)).unwrap();
        payout.notional = 500.0;
        assert!(payout.value(Currency::EUR).is_err());
        assert!(payout.value_amount(Currency::USD).unwrap() < 1.11);
        // A uniform exactly at the crossing probability is a miss.
        let tie = up_out_cell(50.0, 50.0, std::f64::consts::LN_2, (-2.0f64).exp()).unwrap();
        assert!(!tie.barrier_hit);
        for invalid in [0.0, 1.0, f64::NAN] {
            assert!(up_out_cell(s, s, 0.2, invalid).is_err());
        }
    }

    #[test]
    fn remediation_first_passage_rebate() {
        // With a/sqrt(V)=1 and a right touch, F(1/2) = 2 Phi(-1).
        let left = 100.0 * (-0.2_f64).exp();
        let stochastic = up_out_cell(left, 100.0, 0.2, 0.3173105078629141).unwrap();
        let deterministic = up_out_cell(80.0, 125.0, 0.0, 0.5).unwrap();
        // Opposite endpoint gives c=1, so F(1/2)=1/2 + exp(2) Φ(-2).
        let crossed = up_out_cell(left, 100.0 * 0.2f64.exp(), 0.2, 0.6681020012231706).unwrap();
        for payoff in [stochastic, deterministic, crossed] {
            assert!((payoff.hit_time - 0.5).abs() < 1e-13);
            assert!((payoff.value_amount(Currency::USD).unwrap() - 0.05f64.exp()).abs() < 1e-13);
        }
    }

    fn barrier_hit_at_initial_spot(barrier_type: BarrierType, spot: f64) -> bool {
        let grid = TimeGrid::uniform(1.0, 1).expect("grid should build");
        let mut payoff = BarrierOptionPayoff::new(BarrierOptionParams {
            strike: 100.0,
            barrier: 100.0,
            barrier_type,
            option_type: OptionType::Call,
            rebate: None,
            notional: 1.0,
            maturity_step: 1,
            bridge: BarrierBridge::Gbm { sigma: 0.2 },
            time_grid: &grid,
            monitoring: BarrierMonitoring::Continuous { start_step: 0 },
        });
        payoff
            .on_event(&mut create_path_state(0, 0.0, spot, 0.0))
            .expect("valid payoff event");
        payoff.barrier_hit
    }

    #[test]
    fn barrier_type_serde_accepts_only_canonical_snake_case() {
        let barrier_type: BarrierType =
            serde_json::from_str("\"up_and_out\"").expect("canonical spelling should deserialize");
        assert_eq!(barrier_type, BarrierType::UpAndOut);
        assert_eq!(
            serde_json::to_string(&barrier_type).expect("barrier type should serialize"),
            "\"up_and_out\""
        );
        assert!(serde_json::from_str::<BarrierType>("\"UpAndOut\"").is_err());
    }

    #[test]
    fn initial_barrier_touch_uses_non_strict_inequalities_for_all_variants() {
        for barrier_type in [BarrierType::UpAndOut, BarrierType::UpAndIn] {
            assert!(barrier_hit_at_initial_spot(barrier_type, 100.0));
            assert!(!barrier_hit_at_initial_spot(barrier_type, 99.99));
        }
        for barrier_type in [BarrierType::DownAndOut, BarrierType::DownAndIn] {
            assert!(barrier_hit_at_initial_spot(barrier_type, 100.0));
            assert!(!barrier_hit_at_initial_spot(barrier_type, 100.01));
        }
    }

    /// At-hit knock-out rebates are compounded forward from the hit time τ
    /// to maturity at the configured rate, so the engine's DF(T) nets to
    /// DF(τ): value = R·e^{r(T−τ)}.
    #[test]
    fn test_rebate_at_hit_grows_forward_from_hit_time() {
        let rate = 0.05;
        let rebate = 5.0;
        let grid = TimeGrid::uniform(1.0, 10).expect("grid should build");
        let mut payoff = BarrierOptionPayoff::new(BarrierOptionParams {
            strike: 100.0,
            barrier: 120.0,
            barrier_type: BarrierType::UpAndOut,
            option_type: OptionType::Call,
            rebate: Some(Money::new(rebate, Currency::USD).unwrap()),
            notional: 1.0,
            maturity_step: 10,
            bridge: BarrierBridge::Gbm { sigma: 0.2 },
            time_grid: &grid,
            monitoring: BarrierMonitoring::Discrete {
                observation_steps: (1..=10).collect(),
            },
        })
        .with_rebate_at_hit(rate);

        // Discrete breach at step 4 ⇒ τ = 0.4 on the uniform 0.1 grid.
        payoff
            .on_event(&mut create_path_state(0, 0.0, 100.0, 0.0))
            .expect("valid payoff event");
        for step in 1..=10usize {
            let spot = if step >= 4 { 125.0 } else { 100.0 };
            payoff
                .on_event(&mut create_path_state(step, grid.time(step), spot, 0.0))
                .expect("valid payoff event");
        }

        let expected = rebate * (rate * (1.0 - 0.4)).exp();
        let value = payoff.value(Currency::USD).expect("valid payoff").amount();
        assert!(
            (value - expected).abs() < 1e-10,
            "at-hit rebate should compound forward: got {value}, expected {expected}"
        );

        // Without at-hit timing the same path pays the flat rebate.
        let mut payoff_expiry = BarrierOptionPayoff::new(BarrierOptionParams {
            strike: 100.0,
            barrier: 120.0,
            barrier_type: BarrierType::UpAndOut,
            option_type: OptionType::Call,
            rebate: Some(Money::new(rebate, Currency::USD).unwrap()),
            notional: 1.0,
            maturity_step: 10,
            bridge: BarrierBridge::Gbm { sigma: 0.2 },
            time_grid: &grid,
            monitoring: BarrierMonitoring::Continuous { start_step: 0 },
        });
        payoff_expiry
            .on_event(&mut create_path_state(0, 0.0, 100.0, 0.0))
            .expect("valid payoff event");
        for step in 1..=10usize {
            let spot = if step >= 4 { 125.0 } else { 100.0 };
            payoff_expiry
                .on_event(&mut create_path_state(step, step as f64 / 10.0, spot, 0.5))
                .expect("valid payoff event");
        }
        assert!(
            (payoff_expiry
                .value(Currency::USD)
                .expect("valid payoff")
                .amount()
                - rebate)
                .abs()
                < 1e-10
        );
    }

    /// A knock-in has no hit-conditioned cash entitlement.
    #[test]
    fn knock_in_rebate_requires_expiry_timing() {
        let rebate = 5.0;
        let grid = TimeGrid::uniform(1.0, 10).expect("grid should build");
        let mut payoff = BarrierOptionPayoff::new(BarrierOptionParams {
            strike: 100.0,
            barrier: 120.0,
            barrier_type: BarrierType::UpAndIn,
            option_type: OptionType::Call,
            rebate: Some(Money::new(rebate, Currency::USD).unwrap()),
            notional: 1.0,
            maturity_step: 10,
            bridge: BarrierBridge::Gbm { sigma: 0.2 },
            time_grid: &grid,
            monitoring: BarrierMonitoring::Continuous { start_step: 0 },
        });
        assert!(
            payoff
                .clone()
                .with_rebate_at_hit(0.05)
                .validate_events(&grid)
                .is_err()
        );

        payoff
            .on_event(&mut create_path_state(0, 0.0, 100.0, 0.0))
            .expect("valid payoff event");
        for step in 1..=10usize {
            payoff
                .on_event(&mut create_path_state(step, step as f64 / 10.0, 100.0, 0.5))
                .expect("valid payoff event");
        }
        assert!(
            (payoff.value(Currency::USD).expect("valid payoff").amount() - rebate).abs() < 1e-10
        );
    }

    #[test]
    fn test_barrier_put_payoff() {
        let mut barrier_put = BarrierOptionPayoff::new(BarrierOptionParams {
            strike: 100.0,
            barrier: 120.0,
            barrier_type: BarrierType::UpAndOut,
            option_type: OptionType::Put,
            rebate: None,
            notional: 1.0,
            maturity_step: 10,
            bridge: BarrierBridge::Gbm { sigma: 0.2 },
            time_grid: &TimeGrid::uniform(1.0, 10).expect("grid should build"),
            monitoring: BarrierMonitoring::Continuous { start_step: 0 },
        });

        // Path that never hits barrier (active)
        for step in 0..=10 {
            let spot = 90.0; // Below barrier, below strike (ITM put)
            let mut state = create_path_state(
                step,
                step as f64 / 10.0,
                spot,
                if step == 0 { 0.0 } else { 0.5 },
            );
            barrier_put
                .on_event(&mut state)
                .expect("valid payoff event");
        }

        // Should get put payoff (100 - 90 = 10)
        let value = barrier_put.value(Currency::USD).expect("valid payoff");
        assert_eq!(value.amount(), 10.0);
    }

    #[test]
    fn test_barrier_rebate() {
        let rebate = 5.0;
        let mut barrier_call = BarrierOptionPayoff::new(BarrierOptionParams {
            strike: 100.0,
            barrier: 120.0,
            barrier_type: BarrierType::UpAndOut,
            option_type: OptionType::Call,
            rebate: Some(Money::new(rebate, Currency::USD).unwrap()),
            notional: 1.0,
            maturity_step: 10,
            bridge: BarrierBridge::Gbm { sigma: 0.2 },
            time_grid: &TimeGrid::uniform(1.0, 10).expect("grid should build"),
            monitoring: BarrierMonitoring::Continuous { start_step: 0 },
        });

        // Hit barrier
        let mut s1 = create_path_state(0, 0.0, 105.0, 0.0);
        barrier_call.on_event(&mut s1).expect("valid payoff event");
        let mut s2 = create_path_state(1, 0.1, 125.0, 0.5); // Hit
        barrier_call.on_event(&mut s2).expect("valid payoff event");
        for step in 2..=10 {
            let mut state = create_path_state(step, step as f64 / 10.0, 130.0, 0.5);
            barrier_call
                .on_event(&mut state)
                .expect("valid payoff event");
        }

        let value = barrier_call.value(Currency::USD).expect("valid payoff");
        assert_eq!(value.amount(), 5.0);
    }

    #[test]
    fn heston_crossing_uses_only_qe_integrated_variance() {
        let grid = TimeGrid::uniform(1.0, 1).expect("grid");
        let run = |variance: Option<f64>| -> Result<f64> {
            let mut payoff = BarrierOptionPayoff::new(BarrierOptionParams {
                strike: 100.0,
                barrier: 120.0,
                barrier_type: BarrierType::UpAndOut,
                option_type: OptionType::Call,
                rebate: None,
                notional: 1.0,
                maturity_step: 1,
                bridge: BarrierBridge::Heston,
                time_grid: &grid,
                monitoring: BarrierMonitoring::Continuous { start_step: 0 },
            });
            payoff.on_event(&mut create_path_state(0, 0.0, 110.0, 0.0))?;
            let mut end = create_path_state(1, 1.0, 115.0, 0.5);
            end.set_key(StateKey::Variance, 2.0);
            if let Some(v) = variance {
                end.set_key(StateKey::HestonIntegratedVariance, v);
            }
            payoff.on_event(&mut end)?;
            payoff.value_amount(Currency::USD)
        };
        for invalid in [None, Some(-1.0), Some(f64::NAN)] {
            assert!(run(invalid).is_err());
        }
        assert_eq!(run(Some(0.0)).unwrap(), 15.0);
        assert_eq!(run(Some(0.1)).unwrap(), 0.0);
    }

    #[test]
    fn gbm_crossing_uses_the_declared_volatility() {
        let time_grid = TimeGrid::uniform(1.0, 4).expect("grid should build");

        let build = |flat_sigma: f64| {
            BarrierOptionPayoff::new(BarrierOptionParams {
                strike: 100.0,
                barrier: 120.0,
                barrier_type: BarrierType::UpAndOut,
                option_type: OptionType::Call,
                rebate: None,
                notional: 1.0,
                maturity_step: 4,
                bridge: BarrierBridge::Gbm { sigma: flat_sigma },
                time_grid: &time_grid,
                monitoring: BarrierMonitoring::Continuous { start_step: 0 },
            })
        };

        let mut p_low = build(0.01);
        let mut p_high = build(1.0);

        let feed = |payoff: &mut BarrierOptionPayoff| {
            for (step, spot) in [
                (0usize, 95.0),
                (1, 105.0),
                (2, 115.0),
                (3, 110.0),
                (4, 118.0),
            ] {
                let mut state = PathState::new(step, step as f64 * 0.25);
                state.set(state_keys::SPOT, spot);
                if step > 0 {
                    state.set_uniform_random(0.5);
                }
                payoff.on_event(&mut state).expect("valid payoff event");
            }
        };

        feed(&mut p_low);
        feed(&mut p_high);

        let v_low = p_low.value(Currency::USD).expect("valid payoff").amount();
        let v_high = p_high.value(Currency::USD).expect("valid payoff").amount();
        // At sigma 0.01 even the narrowest gap has probability below 1/2.
        // At sigma 1 the first interval alone crosses with probability above 1/2.
        assert_eq!(v_low, 18.0);
        assert_eq!(v_high, 0.0);
    }

    #[test]
    fn test_bridge_uses_unshifted_barrier_no_double_correction() {
        // W-43: when the Brownian bridge is active (it always is inside
        // `bridge_hit`), the barrier passed to it must be the TRUE,
        // unshifted barrier. Layering the BGK `exp(±βσ√Δt)` shift on top of
        // the exact bridge crossing law over-corrects.
        //
        // Construct a down-and-out path whose closing spot is strictly
        // *below* the true barrier — that is an unconditional discrete
        // knockout. A BGK-shifted barrier would move the
        // barrier DOWN (away from spot) so the close lands *above* the
        // shifted barrier, turning a definite hit into a mere bridge
        // probability that a high uniform draw rejects.
        let time_grid = TimeGrid::uniform(1.0, 4).expect("grid should build");
        let mut payoff = BarrierOptionPayoff::new(BarrierOptionParams {
            strike: 110.0,
            barrier: 100.0,
            barrier_type: BarrierType::DownAndOut,
            option_type: OptionType::Put,
            rebate: None,
            notional: 1.0,
            maturity_step: 4,
            bridge: BarrierBridge::Gbm { sigma: 0.2 },
            time_grid: &time_grid,
            monitoring: BarrierMonitoring::Continuous { start_step: 0 },
        });

        // step 0: spot 105, above barrier (no initial breach).
        let mut s0 = PathState::new(0, 0.0);
        s0.set(state_keys::SPOT, 105.0);
        payoff.on_event(&mut s0).expect("valid payoff event");

        // step 1: spot 95 — strictly below the true barrier of 100, so the
        // option must knock out unconditionally. A high uniform draw of
        // 0.999 ensures the bridge probability path cannot register the hit
        // if the (wrongly) shifted barrier were used.
        let mut s1 = PathState::new(1, 0.25);
        s1.set(state_keys::SPOT, 95.0);
        s1.set_uniform_random(0.999);
        payoff.on_event(&mut s1).expect("valid payoff event");

        // Remaining steps stay below barrier; terminal spot 95.
        for (step, spot) in [(2usize, 96.0), (3, 97.0), (4, 95.0)] {
            let mut s = PathState::new(step, step as f64 * 0.25);
            s.set(state_keys::SPOT, spot);
            s.set_uniform_random(0.999);
            payoff.on_event(&mut s).expect("valid payoff event");
        }

        // The option is knocked out: value must be 0 (no rebate).
        let value = payoff.value(Currency::USD).expect("valid payoff").amount();
        assert_eq!(
            value, 0.0,
            "a down-and-out path closing below the true barrier must knock \
             out; a non-zero value means the BGK shift was applied on top of \
             the bridge and moved the barrier away from spot (W-43)",
        );
    }
    #[test]
    fn discrete_monitoring_ignores_between_observation_crossings() {
        let time_grid = TimeGrid::from_times(vec![0.0, 0.5, 1.0]).expect("grid should build");
        let mut payoff = BarrierOptionPayoff::new(BarrierOptionParams {
            strike: 80.0,
            barrier: 100.0,
            barrier_type: BarrierType::UpAndOut,
            option_type: OptionType::Call,
            rebate: None,
            notional: 1.0,
            maturity_step: 2,
            bridge: BarrierBridge::Gbm { sigma: 0.2 },
            time_grid: &time_grid,
            monitoring: BarrierMonitoring::Discrete {
                observation_steps: vec![2],
            },
        });

        let mut initial = create_path_state(0, 0.0, 90.0, 0.0);
        payoff
            .on_event(&mut initial)
            .expect("initial state should be valid");
        let mut between_observations = create_path_state(1, 0.5, 110.0, 0.0);
        payoff
            .on_event(&mut between_observations)
            .expect("unobserved crossing should be ignored");
        let mut observation = create_path_state(2, 1.0, 90.0, 0.0);
        payoff
            .on_event(&mut observation)
            .expect("contractual observation should be valid");

        assert_eq!(
            payoff.value(Currency::USD).expect("valid payoff").amount(),
            10.0
        );
        assert!(!payoff.needs_uniform_random());
    }

    #[test]
    fn test_barrier_uses_step_dt_for_irregular_grid() {
        let time_grid = TimeGrid::from_times(vec![0.0, 0.2, 1.0]).expect("grid should build");
        let mut barrier_call = BarrierOptionPayoff::new(BarrierOptionParams {
            strike: 80.0,
            barrier: 100.0,
            barrier_type: BarrierType::UpAndOut,
            option_type: OptionType::Call,
            rebate: None,
            notional: 1.0,
            maturity_step: 2,
            bridge: BarrierBridge::Gbm { sigma: 0.2 },
            time_grid: &time_grid,
            monitoring: BarrierMonitoring::Continuous { start_step: 0 },
        });

        let mut s0 = create_path_state(0, 0.0, 90.0, 0.0);
        barrier_call.on_event(&mut s0).expect("valid payoff event");
        let mut s1 = create_path_state(1, 0.2, 95.0, 0.65);
        barrier_call.on_event(&mut s1).expect("valid payoff event");
        let mut s2 = create_path_state(2, 1.0, 90.0, 0.65);
        barrier_call.on_event(&mut s2).expect("valid payoff event");

        assert_eq!(
            barrier_call
                .value(Currency::USD)
                .expect("valid payoff")
                .amount(),
            0.0
        );
    }
}
