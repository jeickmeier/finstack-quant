//! Autocallable structured product payoffs for Monte Carlo pricing.
//!
//! Autocallable products have early redemption features where the option
//! is automatically called (redeemed) if certain barrier conditions are met
//! at observation dates.

use crate::monte_carlo::traits::PathState;
use crate::monte_carlo::traits::Payoff;
use finstack_quant_core::Error;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::decimal::f64_to_decimal;
use finstack_quant_core::money::Money;
use rust_decimal::Decimal;
use std::sync::Arc;
use time::Date;

/// Calendar information for identifying the cash that contributes to an expiry-valued payoff.
#[derive(Debug)]
struct AutocallPayments {
    future_payments: Vec<Option<(Date, f64)>>,
    expiry: Date,
    pending_coupons: Vec<(Date, Decimal, f64)>,
}

/// Final payoff type for autocallable products.
#[derive(
    Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum FinalPayoffType {
    /// Capital protection: max(floor, participation_rate * min(S_T/S_0, cap_level))
    CapitalProtection {
        /// Minimum return floor (e.g., 1.0 for 100% protection)
        floor: f64,
        /// Decimal multiplier on the capped performance ratio (1.0 = 100%).
        participation_rate: f64,
        /// Maximum final performance ratio applied before participation.
        cap_level: f64,
    },
    /// Participation: 1 + participation_rate * max(0, min(S_T/S_0, cap_level) - 1)
    Participation {
        /// Decimal multiplier on the capped upside (1.0 = 100% participation).
        participation_rate: f64,
        /// Maximum final performance ratio applied before participation.
        cap_level: f64,
    },
    /// Knock-in put: Put option if barrier breached, otherwise return principal
    KnockInPut {
        /// Put strike as a ratio of the initial level (`1.0` = 100%, the same
        /// units as `final_barrier`); the put loss is
        /// `max(strike_ratio - S_T / S_0, 0)`.
        strike_ratio: f64,
        /// Inclusive discrete knock-in threshold as a multiple of the initial spot.
        final_barrier: f64,
    },
}

/// Independent call and coupon terms on one contractual observation.
#[derive(Debug, Clone, Copy)]
pub struct AutocallObservation {
    /// Inclusive call threshold as a nonnegative multiple of the strike-set level.
    pub call: Option<f64>,
    /// Optional inclusive coupon threshold and signed fraction of principal.
    /// A qualifying zero coupon releases memory. An absent coupon never does.
    pub coupon: Option<(f64, f64)>,
}

/// Result of one observed or simulated fixing, before dated discounting.
#[derive(Debug, Clone, Copy)]
pub struct AutocallDecision {
    /// Signed earned coupon fraction, including any released memory.
    pub earned: Option<Decimal>,
    /// Unreleased coupon fraction retained for the next observation.
    pub memory: Decimal,
    /// Whether this observation redeems the principal.
    pub called: bool,
}

/// Representation of the ratios used in contractual level comparisons.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TriggerConvention {
    /// Compare the exact binary64 inputs of the low-level simulation.
    Binary,
    /// Treat each contractual ratio as its shortest round-trip decimal.
    /// Spot and strike-set levels remain exact model levels.
    ContractDecimal,
}

impl TriggerConvention {
    fn validate(self, ratio: f64) -> finstack_quant_core::Result<()> {
        if self == Self::ContractDecimal {
            f64_to_decimal(ratio)?;
        }
        Ok(())
    }

    fn exact_ratio(self, ratio: f64) -> finstack_quant_core::Result<num_rational::BigRational> {
        match self {
            Self::Binary => finstack_quant_core::math::stats::exact::rational(ratio),
            Self::ContractDecimal => {
                let decimal = f64_to_decimal(ratio)?;
                Ok(num_rational::BigRational::new(
                    decimal.mantissa().into(),
                    10_i128.pow(decimal.scale()).into(),
                ))
            }
        }
    }

    fn compare(
        self,
        level: f64,
        initial: f64,
        ratio: f64,
    ) -> finstack_quant_core::Result<std::cmp::Ordering> {
        use finstack_quant_core::math::stats::exact::rational;
        let threshold = initial * ratio;
        if ratio.to_bits() == 1.0_f64.to_bits() || ratio == 0.0 {
            return Ok(level.total_cmp(&threshold));
        }
        // The exact contract decimal rounds to the supplied binary ratio.
        // Multiplying its two adjacent floats and rounding outward encloses
        // the contractual threshold, even at the limits of binary64.
        // Only an exact rational comparison decides ambiguous cases.
        match self {
            Self::Binary if !level.total_cmp(&threshold).is_eq() => {
                return Ok(level.total_cmp(&threshold));
            }
            Self::ContractDecimal if level < (initial * ratio.next_down()).next_down() => {
                return Ok(std::cmp::Ordering::Less);
            }
            Self::ContractDecimal if level > (initial * ratio.next_up()).next_up() => {
                return Ok(std::cmp::Ordering::Greater);
            }
            _ => {}
        }
        Ok(rational(level)?.cmp(&(rational(initial)? * self.exact_ratio(ratio)?)))
    }
}

impl AutocallObservation {
    /// Check the independent trigger ratios and signed decimal coupon.
    ///
    /// # Arguments
    ///
    /// * `convention` - Representation of trigger ratios in units of the strike-set level.
    pub fn validate(self, convention: TriggerConvention) -> finstack_quant_core::Result<()> {
        if self.call.is_some_and(|b| !b.is_finite() || b < 0.0)
            || self
                .coupon
                .is_some_and(|(b, c)| !b.is_finite() || b < 0.0 || !c.is_finite())
        {
            return Err(Error::Validation(
                "invalid autocallable threshold or coupon".into(),
            ));
        }
        if let Some(trigger) = self.call {
            convention.validate(trigger)?;
        }
        if let Some((threshold, fraction)) = self.coupon {
            convention.validate(threshold)?;
            f64_to_decimal(fraction)?;
        }
        Ok(())
    }

    /// Resolve a contractual observation, releasing earned memory before testing the call.
    ///
    /// # Arguments
    ///
    /// * `spot` - Positive observed asset price in the reference units.
    /// * `initial` - Positive contractual strike-setting level.
    /// * `memory` - Carried signed coupon fraction, absent when memory is disabled.
    /// * `convention` - Exact binary model ratios or published decimal contract ratios.
    pub fn observe(
        self,
        spot: f64,
        initial: f64,
        memory: Option<Decimal>,
        convention: TriggerConvention,
    ) -> finstack_quant_core::Result<AutocallDecision> {
        self.validate(convention)?;
        if !spot.is_finite() || spot <= 0.0 || !initial.is_finite() || initial <= 0.0 {
            return Err(Error::Validation(
                "invalid autocallable observation or memory".into(),
            ));
        }
        let mut balance = memory.unwrap_or_default();
        let mut earned = None;
        if let Some((threshold, coupon)) = self.coupon {
            let due = balance
                .checked_add(f64_to_decimal(coupon)?)
                .ok_or_else(|| Error::Validation("autocallable coupon balance overflow".into()))?;
            if !convention.compare(spot, initial, threshold)?.is_lt() {
                earned = Some(due);
                balance = Decimal::ZERO;
            } else if memory.is_some() {
                balance = due;
            }
        }
        let called = match self.call {
            Some(threshold) => !convention.compare(spot, initial, threshold)?.is_lt(),
            None => false,
        };
        Ok(AutocallDecision {
            earned,
            memory: if called { Decimal::ZERO } else { balance },
            called,
        })
    }
}

/// Contract terms of an [`AutocallablePayoff`], consumed by
/// [`AutocallablePayoff::new`].
///
/// Every per-observation vector has one entry per `observation_dates` entry.
#[derive(Debug, Clone)]
pub struct AutocallableParams {
    /// Exact representation of contractual thresholds in level comparisons.
    pub trigger_convention: TriggerConvention,
    /// Positive observation times in model years, strictly increasing.
    pub observation_dates: Vec<f64>,
    /// One independently specified pair of coupon and call terms per observation.
    pub observations: Vec<AutocallObservation>,
    /// When `true`, coupons missing their coupon barrier accrue until a later
    /// coupon barrier is met; when `false`, missed coupons lapse.
    pub memory_coupons: bool,
    /// Final payoff structure applied when the product is not autocalled.
    pub final_payoff_type: FinalPayoffType,
    /// Notional amount in payoff currency units.
    pub notional: Money,
    /// Initial spot price `S_0`.
    pub initial_spot: f64,
    /// Ratios `DF(payment_date) / DF(expiry)` for each observation.
    pub payment_df_ratios: Vec<f64>,
}

/// Both amounts are checked before the terminal observation is committed.
#[derive(Debug, Clone, Copy)]
struct Redemption {
    /// Cash at the contractual principal payment date.
    principal: Money,
    /// Principal and coupons in equivalent maturity units.
    settlement: Money,
}

/// Autocallable structured product payoff.
///
/// At a fixing where the spot ratio reaches its autocall threshold, the
/// product redeems principal. Coupons use their own independent threshold.
///
/// If not autocalled, final payoff depends on FinalPayoffType and barriers.
#[derive(Debug, Clone)]
pub struct AutocallablePayoff {
    trigger_convention: TriggerConvention,
    calendar: Option<std::sync::Arc<[Option<time::Date>]>>,
    /// Observation dates (time in years from valuation)
    observation_dates: Vec<f64>,
    observations: Vec<AutocallObservation>,
    /// When `true`, coupons missing their independent coupon barrier accrue
    /// until a later coupon barrier is met. When `false`, missed coupons lapse.
    memory_coupons: bool,
    /// Final payoff structure
    final_payoff_type: FinalPayoffType,
    /// Notional amount
    notional: Money,
    /// Initial spot price
    initial_spot: f64,
    /// Ratios `DF(payment_date) / DF(expiry)` for each observation.
    payment_df_ratios: Vec<f64>,
    /// Seed for `min_spot_observed` from past (already observed) fixings of a
    /// seasoned trade. `None` for a new trade.
    seed_min_spot: Option<f64>,
    /// Seed memory-coupon balance from past missed observations.
    seed_memory_coupon_balance: Decimal,
    /// Equivalent cash of already fixed but unpaid coupons at `as_of`.
    seed_coupons: Money,

    payments: Option<Arc<AutocallPayments>>,
    // State variables (tracked during path simulation)
    /// Raw coupon awarded at the last observed fixing, including released memory.
    last_coupon: Option<Money>,
    /// Index of observation date when autocalled (None if not autocalled)
    autocalled_at: Option<usize>,
    /// Actual simulation step of a call, which need not equal its fixing index.
    call_step: Option<usize>,
    /// Minimum immediately before the most recent contractual observation.
    prior_min: Option<f64>,
    /// Index of next observation date to check (ensures each date is only checked once)
    next_obs_idx: usize,
    /// Minimum spot observed (for knock-in barriers)
    min_spot_observed: Option<f64>,
    /// Fixed on the first call or the final contractual observation.
    redemption: Option<Redemption>,
    /// Current accrued memory-coupon balance.
    memory_coupon_balance: Decimal,
    /// Coupon cash converted to expiry-value units.
    coupons: Money,
}

impl AutocallablePayoff {
    observation_calendar!();

    /// Create a new autocallable payoff.
    ///
    /// # Arguments
    ///
    /// * `params` - Observation schedule, barriers, coupons, final payoff,
    ///   cap, notional, initial spot and payment discount ratios; see
    ///   [`AutocallableParams`].
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`] when a per-observation vector length
    /// differs from `observation_dates` or the schedule is empty or contains times that are not positive, finite and strictly increasing.
    pub fn new(params: AutocallableParams) -> finstack_quant_core::Result<Self> {
        let AutocallableParams {
            trigger_convention,
            observation_dates,
            observations,
            memory_coupons,
            final_payoff_type,
            notional,
            initial_spot,
            payment_df_ratios,
        } = params;
        if observation_dates.is_empty()
            || observation_dates
                .iter()
                .any(|t| !t.is_finite() || *t <= 0.0)
        {
            return Err(Error::Validation(
                "autocallable observations require positive finite times".into(),
            ));
        }
        if observation_dates.len() != observations.len()
            || !initial_spot.is_finite()
            || initial_spot <= 0.0
            || payment_df_ratios
                .iter()
                .any(|df| !df.is_finite() || *df <= 0.0)
        {
            return Err(Error::Validation("autocallable requires a positive reference and payment ratio for every observation".into()));
        }
        for row in &observations {
            row.validate(trigger_convention)?;
        }
        final_payoff_type.validate(trigger_convention)?;
        if observation_dates.len() != payment_df_ratios.len() {
            return Err(Error::Validation(format!(
                "AutocallablePayoff: observation_dates ({}) and payment_df_ratios ({}) must have the same length",
                observation_dates.len(),
                payment_df_ratios.len()
            )));
        }
        for i in 1..observation_dates.len() {
            if observation_dates[i - 1] >= observation_dates[i] {
                return Err(Error::Validation(format!(
                    "AutocallablePayoff: observation_dates must be strictly increasing (index {} = {} >= index {} = {})",
                    i - 1,
                    observation_dates[i - 1],
                    i,
                    observation_dates[i]
                )));
            }
        }

        Ok(Self {
            calendar: None,
            trigger_convention,
            observation_dates,
            observations,
            memory_coupons,
            final_payoff_type,
            notional,
            initial_spot,
            payment_df_ratios,
            seed_min_spot: None,
            seed_memory_coupon_balance: Decimal::ZERO,
            seed_coupons: Money::zero(notional.currency()),
            payments: None,
            last_coupon: None,
            autocalled_at: None,
            call_step: None,
            prior_min: None,
            next_obs_idx: 0,
            min_spot_observed: None,
            redemption: None,
            memory_coupon_balance: Decimal::ZERO,
            coupons: Money::zero(notional.currency()),
        })
    }

    /// Seed the payoff with the deterministic state of a seasoned trade.
    ///
    /// # Arguments
    ///
    /// * `prior_min_spot` — minimum of the observed past
    ///   fixings (discrete knock-in monitoring carries across `as_of`).
    /// * `prior_memory_coupons` — missed coupon balance carried into simulation.
    /// * `coupons` — fixed unpaid coupon cash in expiry-value units, in principal currency.
    pub fn with_seasoned_state(
        mut self,
        prior_min_spot: Option<f64>,
        prior_memory_coupons: Decimal,
        coupons: Money,
    ) -> finstack_quant_core::Result<Self> {
        if self.next_obs_idx != 0
            || prior_min_spot.is_some_and(|x| !x.is_finite() || x <= 0.0)
            || coupons.currency() != self.notional.currency()
            || (!self.memory_coupons && !prior_memory_coupons.is_zero())
        {
            return Err(Error::Validation("invalid autocallable history".into()));
        }
        self.seed_min_spot = prior_min_spot;
        self.seed_memory_coupon_balance = prior_memory_coupons;
        self.seed_coupons = coupons;
        self.min_spot_observed = prior_min_spot;
        self.memory_coupon_balance = prior_memory_coupons;
        self.coupons = coupons;
        Ok(self)
    }

    /// Supply calendar payment information for cashflow capture.
    ///
    /// # Arguments
    ///
    /// * `future_payments` - Contractual payment date and valuation-date discount
    ///   factor for each remaining observation, in fixing order. Observation-only rows use None.
    /// * `expiry` - Uncalled principal redemption date.
    /// * `pending_coupons` - Unpaid coupons already fixed at valuation, in
    ///   observation order as payment date, fraction of original notional and
    ///   valuation-date discount factor.
    pub fn with_payment_schedule(
        mut self,
        future_payments: Vec<Option<(Date, f64)>>,
        expiry: Date,
        pending_coupons: Vec<(Date, Decimal, f64)>,
    ) -> finstack_quant_core::Result<Self> {
        if future_payments.len() != self.observation_dates.len()
            || future_payments
                .iter()
                .zip(&self.observations)
                .any(|(payment, row)| {
                    payment.is_some() != (row.coupon.is_some() || row.call.is_some())
                })
            || future_payments
                .iter()
                .flatten()
                .any(|&(date, df)| date > expiry || !df.is_finite() || df <= 0.0)
            || !future_payments
                .iter()
                .flatten()
                .map(|(date, _)| date)
                .is_sorted()
            || pending_coupons
                .iter()
                .any(|&(date, _, df)| date > expiry || !df.is_finite() || df <= 0.0)
        {
            return Err(Error::Validation(
                "autocallable requires one ordered payment date per payable fixing".into(),
            ));
        }
        self.payments = Some(Arc::new(AutocallPayments {
            future_payments,
            expiry,
            pending_coupons,
        }));
        Ok(self)
    }

    fn record_payment(
        &self,
        path: &mut crate::monte_carlo::traits::PayoffCapture<'_>,
        state: &PathState,
        component: &str,
        amount: Money,
        (payment_date, discount_factor): (Option<Date>, Option<f64>),
    ) -> finstack_quant_core::Result<()> {
        if !path.request().cashflows {
            return Ok(());
        }
        path.cashflow(
            component,
            crate::capture::CapturedCashflow {
                step: state.step,
                time: state.time,
                payment_date,
                payment_time: None,
                amount,
                discount_factor,
                component: String::new(),
            },
        )
    }

    fn amount(&self, currency: Currency) -> finstack_quant_core::Result<Money> {
        super::check_currency(self.notional, currency)?;
        self.redemption
            .map(|cash| cash.settlement)
            .ok_or_else(|| Error::Validation("missing final autocallable observation".into()))
    }
}

impl FinalPayoffType {
    /// Check the parameters used by this redemption rule.
    ///
    /// # Arguments
    ///
    /// * `convention` - Representation of trigger ratios in units of the strike-set level.
    pub fn validate(self, convention: TriggerConvention) -> finstack_quant_core::Result<()> {
        match self {
            Self::CapitalProtection { cap_level, .. } | Self::Participation { cap_level, .. } => {
                convention.validate(cap_level)?
            }
            Self::KnockInPut {
                strike_ratio,
                final_barrier,
            } => {
                convention.validate(strike_ratio)?;
                convention.validate(final_barrier)?;
            }
        }
        let valid = match self {
            Self::CapitalProtection {
                floor,
                participation_rate,
                cap_level,
            } => {
                floor.is_finite()
                    && floor >= 0.0
                    && participation_rate.is_finite()
                    && cap_level.is_finite()
                    && cap_level > 0.0
            }
            Self::Participation {
                participation_rate,
                cap_level,
            } => {
                participation_rate.is_finite()
                    && participation_rate >= 0.0
                    && cap_level.is_finite()
                    && cap_level > 0.0
            }
            Self::KnockInPut {
                strike_ratio,
                final_barrier,
            } => {
                strike_ratio.is_finite()
                    && strike_ratio > 0.0
                    && final_barrier.is_finite()
                    && final_barrier >= 0.0
            }
        };
        if !valid {
            return Err(Error::Validation(
                "invalid uncalled redemption terms".into(),
            ));
        }
        Ok(())
    }
    /// Compute uncalled redemption as a fraction of principal.
    ///
    /// # Arguments
    ///
    /// * `final_spot` - Positive spot at the last contractual fixing.
    /// * `min_spot_observed` - Minimum of the qualified discrete fixing levels.
    /// * `initial_spot` - Positive strike-setting reference in the same spot units.
    /// * `convention` - Representation of performance cap, strike and knock-in threshold ratios.
    pub fn redemption_ratio(
        self,
        final_spot: f64,
        min_spot_observed: Option<f64>,
        initial_spot: f64,
        convention: TriggerConvention,
    ) -> finstack_quant_core::Result<f64> {
        self.validate(convention)?;
        let min_spot_observed = min_spot_observed
            .ok_or_else(|| Error::Validation("missing downside observation".into()))?;
        if ![initial_spot, final_spot, min_spot_observed]
            .iter()
            .all(|x| x.is_finite() && *x > 0.0)
            || min_spot_observed > final_spot
        {
            return Err(Error::Validation("invalid redemption levels".into()));
        }
        use finstack_quant_core::math::scaled::ScaledFloat;
        let scaled = ScaledFloat::new;
        let capped = |cap| {
            convention
                .compare(final_spot, initial_spot, cap)
                .map(|cmp| !cmp.is_lt())
        };
        let ratio = match self {
            Self::CapitalProtection {
                floor,
                participation_rate,
                cap_level,
            } => {
                if participation_rate <= 0. {
                    return Ok(floor);
                }
                let performance = if capped(cap_level)? {
                    scaled(cap_level)
                } else {
                    scaled(final_spot).div_scaled(scaled(initial_spot))
                };
                let paid = performance.mul_scaled(scaled(participation_rate));
                if floor > 0.0 {
                    paid.to_f64()?.max(floor)
                } else {
                    paid.checked_value()?
                }
            }
            Self::Participation {
                participation_rate,
                cap_level,
            } => {
                if participation_rate == 0.0 || final_spot <= initial_spot || cap_level <= 1.0 {
                    return Ok(1.);
                }
                let upside = if capped(cap_level)? {
                    scaled(cap_level - 1.)
                } else {
                    scaled(final_spot - initial_spot).div_scaled(scaled(initial_spot))
                };
                scaled(participation_rate)
                    .mul_scaled(upside)
                    .add_scaled(scaled(1.))
                    .checked_value()?
            }
            Self::KnockInPut {
                strike_ratio,
                final_barrier,
            } => {
                if convention
                    .compare(min_spot_observed, initial_spot, final_barrier)?
                    .is_gt()
                    || !convention
                        .compare(final_spot, initial_spot, strike_ratio)?
                        .is_lt()
                {
                    return Ok(1.);
                }
                if strike_ratio <= 1. {
                    scaled(final_spot)
                        .div_scaled(scaled(initial_spot))
                        .add_scaled(scaled(1. - strike_ratio))
                        .checked_value()?
                } else {
                    // Above par a cap on put losses can be arbitrarily close
                    // to the fixing. Resolve cancellation before rounding.
                    use finstack_quant_core::math::stats::exact::rational;
                    use num_traits::ToPrimitive;
                    let paid = rational(final_spot)? / rational(initial_spot)? + rational(1.)?
                        - convention.exact_ratio(strike_ratio)?;
                    if paid <= rational(0.)? {
                        return Ok(0.);
                    }
                    paid.to_f64().filter(|v| *v > 0.).ok_or_else(|| {
                        Error::Validation("autocallable redemption underflow".into())
                    })?
                }
            }
        };
        Ok(ratio)
    }
}

impl Payoff for AutocallablePayoff {
    observation_methods!();

    fn validate_settlement(
        &self,
        currency: Currency,
        discount_factor: f64,
    ) -> finstack_quant_core::Result<()> {
        super::check_currency(self.notional, currency)?;
        if let Some(schedule) = &self.payments
            && schedule
                .future_payments
                .iter()
                .zip(&self.payment_df_ratios)
                .any(|(payment, &ratio)| {
                    payment
                        .is_some_and(|(_, df)| (df / discount_factor).to_bits() != ratio.to_bits())
                })
        {
            return Err(Error::Validation(
                "autocall cashflows and settlement use inconsistent discounts".into(),
            ));
        }
        Ok(())
    }

    fn economic_end(&self) -> Option<usize> {
        self.call_step
    }

    fn capture(
        &self,
        state: &PathState,
        currency: Currency,
        path: &mut crate::monte_carlo::traits::PayoffCapture<'_>,
    ) -> finstack_quant_core::Result<()> {
        super::check_currency(self.notional, currency)?;
        let payments = self.payments.as_deref();
        let touched = |level| match self.final_payoff_type {
            FinalPayoffType::KnockInPut { final_barrier, .. } => self
                .trigger_convention
                .compare(level, self.initial_spot, final_barrier)
                .map(|cmp| !cmp.is_gt()),
            _ => Ok(false),
        };
        if state.step == 0 {
            if let Some(level) = self.seed_min_spot
                && touched(level)?
            {
                super::record_event(path, state, "previous_knock_in", level)?;
            }
            if path.request().cashflows
                && let Some(schedule) = payments
            {
                for &(date, ratio, df) in &schedule.pending_coupons {
                    self.record_payment(
                        path,
                        state,
                        "pending_coupon",
                        self.notional.checked_mul(ratio)?,
                        (Some(date), Some(df)),
                    )?;
                }
            }
            return Ok(());
        }
        let Some(idx) = self.next_obs_idx.checked_sub(1) else {
            return Ok(());
        };
        if self.observation_dates.get(idx) != Some(&state.time) {
            return Ok(());
        }
        if let Some(level) = self.min_spot_observed
            && touched(level)?
            && !self.prior_min.map(touched).transpose()?.unwrap_or(false)
        {
            super::record_event(path, state, "knock_in", level)?;
        }

        // The actual coupon and early principal use the fixing's payment
        // discount, not the generic expiry multiplier. Direct model callers
        // can instead supply the ratio to expiry without a calendar.
        let payment =
            if let Some((date, df)) = payments.and_then(|schedule| schedule.future_payments[idx]) {
                (Some(date), Some(df))
            } else {
                (
                    None,
                    path.discount_factor()
                        .map(|df| self.payment_df_ratios[idx] * df),
                )
            };
        if let Some(coupon) = self.last_coupon {
            super::record_event(path, state, "coupon", coupon.amount())?;
            self.record_payment(path, state, "coupon", coupon, payment)?;
        } else if self.observations[idx].coupon.is_some() {
            super::record_event(
                path,
                state,
                "missed_coupon",
                self.notional
                    .checked_mul(self.memory_coupon_balance)?
                    .amount(),
            )?;
        }
        if self.autocalled_at == Some(idx) {
            super::record_event(path, state, "autocall", self.notional.amount())?;
            self.record_payment(path, state, "principal", self.notional, payment)?;
        } else if let Some(Redemption { principal, .. }) = self.redemption {
            super::record_event(path, state, "maturity", principal.amount())?;
            self.record_payment(
                path,
                state,
                "principal",
                principal,
                (payments.map(|p| p.expiry), path.discount_factor()),
            )?;
        } else {
            super::record_event(
                path,
                state,
                "continue",
                self.notional
                    .checked_mul(self.memory_coupon_balance)?
                    .amount(),
            )?;
        }
        Ok(())
    }

    fn event_times(&self) -> &[f64] {
        &self.observation_dates
    }

    #[inline]
    fn on_event(&mut self, state: &mut PathState) -> finstack_quant_core::Result<()> {
        let idx = self.next_obs_idx;
        if self.autocalled_at.is_some()
            || !super::event_due(&self.observation_dates, idx, state.time)?
        {
            return Ok(());
        }
        let spot = state.spot().ok_or_else(|| {
            Error::Validation(format!(
                "AutocallablePayoff requires SPOT at step {}",
                state.step
            ))
        })?;
        if !spot.is_finite() || spot <= 0.0 {
            return Err(Error::Validation(format!(
                "AutocallablePayoff SPOT must be finite and positive at step {}, got {spot}",
                state.step
            )));
        }

        let decision = self.observations[idx].observe(
            spot,
            self.initial_spot,
            self.memory_coupons.then_some(self.memory_coupon_balance),
            self.trigger_convention,
        )?;
        let coupon = decision
            .earned
            .map(|c| self.notional.checked_mul(c))
            .transpose()?;
        let coupons = match coupon {
            Some(cash) => self
                .coupons
                .checked_add(cash.checked_mul_f64(self.payment_df_ratios[idx])?)?,
            None => self.coupons,
        };
        let minimum = Some(self.min_spot_observed.map_or(spot, |min| min.min(spot)));
        let redemption = if decision.called {
            let principal = self.notional;
            let equivalent = principal.checked_mul_f64(self.payment_df_ratios[idx])?;
            Some(Redemption {
                principal,
                settlement: equivalent.checked_add(coupons)?,
            })
        } else if idx + 1 == self.observations.len() {
            let ratio = self.final_payoff_type.redemption_ratio(
                spot,
                minimum,
                self.initial_spot,
                self.trigger_convention,
            )?;
            let principal = self.notional.checked_mul_f64(ratio)?;
            Some(Redemption {
                principal,
                settlement: principal.checked_add(coupons)?,
            })
        } else {
            None
        };
        self.next_obs_idx += 1;
        self.prior_min = self.min_spot_observed;
        self.min_spot_observed = minimum;
        self.redemption = redemption;
        self.last_coupon = coupon;
        self.coupons = coupons;
        self.memory_coupon_balance = if redemption.is_some() {
            Decimal::ZERO
        } else {
            decision.memory
        };
        if decision.called {
            self.autocalled_at = Some(idx);
            self.call_step = Some(state.step);
        }
        Ok(())
    }

    fn value(&self, currency: Currency) -> finstack_quant_core::Result<Money> {
        self.amount(currency)
    }

    fn snapshot(&self, currency: Currency) -> finstack_quant_core::Result<Option<f64>> {
        if self.redemption.is_some() {
            return self.value_amount(currency).map(Some);
        }
        Ok(None)
    }

    fn reset(&mut self) {
        self.last_coupon = None;
        self.autocalled_at = None;
        self.call_step = None;
        self.prior_min = self.seed_min_spot;
        self.next_obs_idx = 0;
        // Restore deterministic seasoned state for every path.
        self.min_spot_observed = self.seed_min_spot;
        self.memory_coupon_balance = self.seed_memory_coupon_balance;
        self.coupons = self.seed_coupons;
        self.redemption = None;
    }
}

#[cfg(test)]
#[path = "tests/autocallable.rs"]
mod tests;
