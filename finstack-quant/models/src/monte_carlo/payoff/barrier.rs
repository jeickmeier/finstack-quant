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
        if !valid || maturity > grid.get_num_steps() {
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

#[derive(Debug, Clone)]
enum HitDiscount {
    Flat(f64),
    Grid(std::sync::Arc<[f64]>),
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
    /// An early rebate requires the discount law on the monitoring clock.
    hit_discount: Option<HitDiscount>,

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
        let times = time_grid.get_times().to_vec();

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
            hit_discount: None,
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
        self.hit_discount = Some(HitDiscount::Flat(rate));
        self
    }

    /// Pay a knock-out rebate at first passage using log-linear discount factors.
    ///
    /// # Arguments
    ///
    /// * `factors` - Positive finite discount factors from valuation to every
    ///   stored model knot, starting at one. The last factor must be the one
    ///   used for engine settlement. Discrete hits use the exact stored value.
    pub fn with_rebate_discounts(mut self, factors: Vec<f64>) -> Result<Self> {
        if factors.len() != self.times.len()
            || factors.first() != Some(&1.0)
            || factors.iter().any(|x| !x.is_finite() || *x <= 0.0)
            || self.rebate.is_none()
            || !self.barrier_type.is_knock_out()
            || self.initial_barrier_hit
        {
            return Err(Error::Validation(
                "invalid knock-out rebate discounts".into(),
            ));
        }
        self.hit_discount = Some(HitDiscount::Grid(factors.into()));
        Ok(self)
    }

    fn hit_factor(&self, factors: &[f64]) -> f64 {
        let i = self.times.partition_point(|&t| t < self.hit_time);
        if self.times[i].to_bits() == self.hit_time.to_bits() {
            return factors[i];
        }
        let left = self.times[i - 1];
        let w = (self.hit_time - left) / (self.times[i] - left);
        ((1.0 - w) * factors[i - 1].ln() + w * factors[i].ln()).exp()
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
                    .get(StateKey::HestonIntegratedVariance)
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
        if self.hit_discount.is_none()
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
        if let Some(law) = &self.hit_discount
            && !rebate.amount_decimal().is_zero()
        {
            let growth = match law {
                HitDiscount::Flat(rate) => {
                    (rate * (self.times[self.maturity_step] - self.hit_time)).exp()
                }
                HitDiscount::Grid(factors) => {
                    self.hit_factor(factors) / factors[self.maturity_step]
                }
            };
            if !growth.is_finite() || growth == 0.0 {
                return Err(Error::Validation(
                    "unrepresentable rebate carry factor".into(),
                ));
            }
            return Ok(Some(rebate.checked_mul_f64(growth)?));
        }
        Ok(Some(rebate))
    }

    fn intrinsic_amount(&self) -> Result<f64> {
        super::vanilla::option_amount(
            self.option_type,
            self.terminal_spot,
            self.strike,
            self.notional,
        )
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
    observation_methods!();

    fn validate_settlement(&self, currency: Currency, discount_factor: f64) -> Result<()> {
        if let Some(rebate) = self.rebate {
            super::check_currency(rebate, currency)?;
        }
        if let Some(law) = &self.hit_discount {
            let invalid = || Error::Validation("at-hit discount missing maturity node".into());
            let expected = match law {
                HitDiscount::Flat(rate) => {
                    (-rate * self.times.get(self.maturity_step).ok_or_else(invalid)?).exp()
                }
                HitDiscount::Grid(factors) => {
                    *factors.get(self.maturity_step).ok_or_else(invalid)?
                }
            };
            if expected.to_bits() != discount_factor.to_bits() {
                return Err(Error::Validation(
                    "at-hit and maturity discounts must share one discount law".into(),
                ));
            }
        }
        Ok(())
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
        } else if self.hit_discount.is_none() && self.rebate.is_some() {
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
                && let Some(law) = &self.hit_discount
                && let Some(rebate) = self.rebate
            {
                // At-hit cash is carried forward to maturity inside the
                // payoff before the engine applies its pricing multiplier.
                let discount_factor = match law {
                    HitDiscount::Flat(rate) => path.discount_factor().map(|df| {
                        df * (rate * (self.times[self.maturity_step] - self.hit_time)).exp()
                    }),
                    HitDiscount::Grid(factors) => Some(self.hit_factor(factors)),
                };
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
            || self.times != grid.get_times()
            || matches!(self.bridge, BarrierBridge::Gbm{ sigma } if !sigma.is_finite() || sigma < 0.0)
            || !self.barrier.is_finite()
            || !self.strike.is_finite()
            || !self.notional.is_finite()
            || self
                .rebate
                .is_some_and(|v| v.amount_decimal().is_sign_negative())
            || self.hit_discount.as_ref().is_some_and(|law| {
                matches!(law, HitDiscount::Flat(rate) if !rate.is_finite())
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
            None => Money::from_model_value(self.intrinsic_amount()?, currency),
        }
    }

    #[inline]
    fn value_amount(&self, currency: Currency) -> finstack_quant_core::Result<f64> {
        match self.settlement_rebate(currency)? {
            Some(rebate) => Ok(rebate.amount()),
            None => super::model_value_amount(self.intrinsic_amount()?, currency),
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
#[path = "tests/barrier.rs"]
mod tests;
