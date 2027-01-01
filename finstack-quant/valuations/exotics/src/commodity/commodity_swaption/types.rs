//! Commodity swaption instrument definition and pricing logic.
//!
//! A commodity swaption is an option to enter into a commodity swap at a
//! predetermined fixed price. The holder has the right, but not the obligation,
//! to enter a fixed-for-floating commodity swap at expiry.
//!
//! # Pricing
//!
//! Uses the Black-76 model applied to the forward swap rate:
//! ```text
//! C = DF * annuity * [F * N(d1) - K * N(d2)]
//! P = DF * annuity * [K * N(-d2) - F * N(-d1)]
//! ```
//! where:
//! - F = forward swap rate (annuity-weighted average of forward prices over swap periods)
//! - K = fixed price (strike)
//! - annuity = sum of discount factors x period lengths
//! - d1 = [ln(F/K) + 0.5*sigma^2*T] / (sigma*sqrt(T))
//! - d2 = d1 - sigma*sqrt(T)

use crate::commodity::CommodityUnderlyingParams;
use finstack_quant_core::Result;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{
    BusinessDayConvention, Date, DayCount, DayCountContext, StubKind, Tenor, calendar_by_id_strict,
};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::Attributes;
use finstack_quant_core::types::{CalendarId, CurveId, InstrumentId};
use finstack_quant_models::types::OptionType;
use finstack_quant_valuations_core::impl_instrument_base;
use finstack_quant_valuations_core::instruments::{PaymentDisposition, Position};

/// Settlement model at exercise for a commodity swaption.
#[derive(
    Clone,
    Copy,
    Debug,
    Default,
    PartialEq,
    Eq,
    serde::Serialize,
    serde::Deserialize,
    schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum CommoditySwaptionSettlement {
    /// Physical entry into the underlying commodity averaging swap (handoff).
    #[default]
    SwapHandoff,
    /// Cash closeout equal to the positive exercise-date value of the underlying swap.
    CashCloseout,
}

/// Recorded exercise, assignment, or lapse of a commodity swaption.
#[derive(
    Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema,
)]
#[serde(deny_unknown_fields)]
pub struct CommoditySwaptionExercise {
    /// Exercise or lapse date (must equal contract `expiry`).
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub date: Date,
    /// True if exercised or assigned; false if lapsed unexercised.
    pub exercised: bool,
    /// Authorized non-negative closeout cash amount in contract currency for an
    /// exercised cash-closeout swaption (unsigned from long holder perspective;
    /// signed by `position`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cash_settlement_amount: Option<f64>,
    /// Optional actual payment date for cash closeout (on or after `date`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "Option<finstack_quant_core::wire::DateWire>")]
    pub payment_date: Option<Date>,
}

/// Commodity swaption (option on a fixed-for-floating commodity swap).
///
/// The holder has the right to enter a commodity swap at expiry, paying
/// (or receiving) a fixed price in exchange for floating commodity prices.
///
/// # Pricing
///
/// Black-76 model on the forward swap rate:
/// - Forward swap rate is the weighted average of forward commodity prices
///   over the swap period
/// - Annuity factor captures the present value of a unit payment stream
///
/// Analytical delta measures currency per unit change in the annuity-weighted
/// forward price, holding rates and volatility fixed. The live Black-76 Greek
/// bundle is unavailable at zero volatility or zero time to expiry. The price
/// still reflects the intrinsic payoff scaled by the swap annuity.
///
/// # Examples
///
/// ```rust
/// use finstack_quant_valuations_exotics::commodity::commodity_swaption::CommoditySwaption;
/// use finstack_quant_valuations_exotics::commodity::CommodityUnderlyingParams;
/// use finstack_quant_models::types::OptionType;
/// use finstack_quant_core::currency::Currency;
/// use finstack_quant_core::dates::{Date, Tenor, TenorUnit};
/// use finstack_quant_core::types::{CurveId, InstrumentId};
/// use time::Month;
///
/// let swaption = CommoditySwaption::builder()
///     .id(InstrumentId::new("NG-SWAPTION-2025"))
///     .underlying(CommodityUnderlyingParams::new("Energy", "NG", "MMBTU", Currency::USD))
///     .option_type(OptionType::Call)
///     .expiry(Date::from_calendar_date(2025, Month::June, 15).unwrap())
///     .underlying_start_date(Date::from_calendar_date(2025, Month::July, 1).unwrap())
///     .underlying_maturity(Date::from_calendar_date(2026, Month::June, 30).unwrap())
///     .swap_frequency(Tenor::new(1, TenorUnit::Months).expect("valid tenor fixture"))
///     .fixed_price(3.50)
///     .quantity(10000.0)
///     .forward_curve_id(CurveId::new("NG-FORWARD"))
///     .discount_curve_id(CurveId::new("USD-OIS"))
///     .vol_surface_id(CurveId::new("NG-VOL"))
///     .calendar_id_opt(Some("weekends_only".into()))
///     .business_day_convention(finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing)
///     .day_count(finstack_quant_core::dates::DayCount::Act365F)
///     .position(finstack_quant_valuations_core::instruments::Position::Long)
///     .build()
///     .expect("Valid swaption");
/// ```
#[derive(
    Clone,
    Debug,
    finstack_quant_valuations_macros::FinancialBuilder,
    serde::Serialize,
    serde::Deserialize,
    schemars::JsonSchema,
)]
#[schemars(deny_unknown_fields)]
#[serde(remote = "Self")]
pub struct CommoditySwaption {
    /// Unique instrument identifier.
    pub id: InstrumentId,
    /// Commodity underlying parameters (commodity_type, underlying_ticker, unit, currency).
    #[serde(flatten)]
    pub underlying: CommodityUnderlyingParams,
    /// Option type (call = right to enter pay-fixed swap, put = right to enter receive-fixed swap).
    pub option_type: OptionType,
    /// Holder position direction (long or short); required on wire.
    pub position: Position,
    /// Option expiry date.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub expiry: Date,
    /// Settlement model at exercise (`swap_handoff` or `cash_closeout`).
    #[builder(default)]
    #[serde(default)]
    pub settlement: CommoditySwaptionSettlement,
    /// Optional explicit cash closeout payment date (on or after `expiry`).
    ///
    /// For live `cash_closeout` swaptions with `payment_date > expiry`,
    /// multiplies the live annuity price by the deterministic forward factor
    /// `D(expiry, payment_date)`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "Option<finstack_quant_core::wire::DateWire>")]
    pub payment_date: Option<Date>,
    /// Recorded exercise, assignment, or lapse state.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub observed_exercise: Option<CommoditySwaptionExercise>,
    /// Recorded disposition of a fixed cash-closeout payment.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub payment_status: Option<PaymentDisposition>,
    /// Underlying swap start date.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub underlying_start_date: Date,
    /// Underlying swap end date.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub underlying_maturity: Date,
    /// Underlying swap payment frequency.
    pub swap_frequency: Tenor,
    /// Underlying swap stub rule (defaults to `ShortBack`).
    #[builder(default = StubKind::ShortBack)]
    #[serde(default = "default_stub")]
    pub stub: StubKind,
    /// Fixed price (strike) of the underlying swap.
    #[serde(
        serialize_with = "finstack_quant_core::wire::serialize_positive_f64",
        deserialize_with = "finstack_quant_core::wire::deserialize_positive_f64"
    )]
    #[schemars(with = "finstack_quant_core::wire::PositiveF64Wire")]
    pub fixed_price: f64,
    /// Notional quantity per period (used when `period_quantities` is not supplied).
    #[serde(
        serialize_with = "finstack_quant_core::wire::serialize_positive_f64",
        deserialize_with = "finstack_quant_core::wire::deserialize_positive_f64"
    )]
    #[schemars(with = "finstack_quant_core::wire::PositiveF64Wire")]
    pub quantity: f64,
    /// Optional explicit per-period (including stub) quantities matching the
    /// underlying swap schedule.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub period_quantities: Option<Vec<f64>>,
    /// Forward/futures curve ID for commodity price interpolation.
    pub forward_curve_id: CurveId,
    /// Discount curve ID for present value.
    pub discount_curve_id: CurveId,
    /// Volatility surface ID for implied vol.
    pub vol_surface_id: CurveId,
    /// Payment calendar ID for underlying swap date adjustments and payment lag.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub calendar_id: Option<CalendarId>,
    /// Optional separate observation calendar ID for underlying swap averaging.
    /// Falls back to `calendar_id` when omitted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub observation_calendar_id: Option<CalendarId>,
    /// Business day convention for date adjustments.
    pub business_day_convention: BusinessDayConvention,
    /// Non-negative business-day payment lag applied on the payment calendar.
    #[builder(default)]
    #[serde(default)]
    pub payment_lag_days: u32,
    /// Optional index lookback in calendar days applied to underlying swap
    /// observation windows before calendar filtering.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub index_lag_days: Option<i32>,
    /// Whether the final shifted underlying observation window includes its right endpoint.
    #[builder(default = true)]
    #[serde(default = "default_include_end")]
    pub include_end: bool,
    /// Day count convention for time to expiry.
    pub day_count: DayCount,
    /// Instrument-owned pricing inputs.
    #[builder(default)]
    #[serde(
        default,
        skip_serializing_if = "finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides::is_empty"
    )]
    pub instrument_pricing_overrides:
        finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides,
    /// Metric-time pricing configuration.
    #[builder(default)]
    #[serde(
        default,
        skip_serializing_if = "finstack_quant_valuations_core::instruments::pricing_overrides::MetricPricingOverrides::is_empty"
    )]
    pub metric_pricing_overrides:
        finstack_quant_valuations_core::instruments::pricing_overrides::MetricPricingOverrides,
    /// Scenario-only pricing adjustments.
    #[builder(default)]
    #[serde(
        default,
        skip_serializing_if = "finstack_quant_valuations_core::instruments::pricing_overrides::ScenarioPricingOverrides::is_empty"
    )]
    pub scenario_pricing_overrides:
        finstack_quant_valuations_core::instruments::pricing_overrides::ScenarioPricingOverrides,
    /// Attributes for scenario selection and tagging.
    #[builder(default)]
    #[serde(default)]
    pub attributes: Attributes,
    /// Rejects unknown JSON fields (restores `deny_unknown_fields` despite the
    /// `#[serde(flatten)]` on `underlying`).
    #[serde(flatten)]
    #[schemars(skip)]
    #[builder(default)]
    pub(crate) unknown_fields: finstack_quant_core::serde_guard::UnknownFieldGuard,
}

finstack_quant_valuations_core::validate_on_deserialize!(
    CommoditySwaption,
    CommoditySwaption::validate
);

fn default_stub() -> StubKind {
    StubKind::ShortBack
}

fn default_include_end() -> bool {
    true
}

impl CommoditySwaption {
    fn effective_observation_calendar_id(&self) -> Result<&str> {
        self.observation_calendar_id
            .as_deref()
            .or(self.calendar_id.as_deref())
            .ok_or_else(|| {
                finstack_quant_core::Error::Validation(format!(
                    "CommoditySwaption '{}' requires an explicit observation_calendar_id or calendar_id",
                    self.id
                ))
            })
    }

    fn effective_payment_calendar_id(&self) -> Result<&str> {
        self.calendar_id
            .as_deref()
            .or(self.observation_calendar_id.as_deref())
            .ok_or_else(|| {
                finstack_quant_core::Error::Validation(format!(
                    "CommoditySwaption '{}' requires an explicit calendar_id or observation_calendar_id",
                    self.id
                ))
            })
    }

    fn build_raw_periods(&self) -> Result<Vec<finstack_quant_cashflows::builder::SchedulePeriod>> {
        let payment_lag_days = i32::try_from(self.payment_lag_days).map_err(|_| {
            finstack_quant_core::Error::Validation(
                "CommoditySwaption payment_lag_days exceeds supported range".to_string(),
            )
        })?;
        crate::commodity::averaging::commodity_periods(
            crate::commodity::averaging::CommodityScheduleParams {
                start: self.underlying_start_date,
                maturity: self.underlying_maturity,
                frequency: self.swap_frequency,
                stub: self.stub,
                day_count: self.day_count,
                payment_calendar_id: self.effective_payment_calendar_id()?,
                payment_business_day_convention: self.business_day_convention,
                payment_lag_days,
            },
        )
    }

    fn period_quantity(&self, period_index: usize) -> f64 {
        self.period_quantities
            .as_ref()
            .map_or(self.quantity, |qs| qs[period_index])
    }

    fn shifted_observation_window(
        &self,
        period: &finstack_quant_cashflows::builder::SchedulePeriod,
    ) -> Result<(Date, Date)> {
        let lag = time::Duration::days(i64::from(self.index_lag_days.unwrap_or(0)));
        let obs_start = period.get_accrual_start().checked_sub(lag).ok_or_else(|| {
            finstack_quant_core::Error::Validation(format!(
                "CommoditySwaption '{}' accrual_start {} underflows index_lag_days {}",
                self.id,
                period.get_accrual_start(),
                lag.whole_days()
            ))
        })?;
        let obs_end = period.get_accrual_end().checked_sub(lag).ok_or_else(|| {
            finstack_quant_core::Error::Validation(format!(
                "CommoditySwaption '{}' accrual_end {} underflows index_lag_days {}",
                self.id,
                period.get_accrual_end(),
                lag.whole_days()
            ))
        })?;
        Ok((obs_start, obs_end))
    }

    /// Validate commodity swaption input invariants.
    pub fn validate(&self) -> finstack_quant_core::Result<()> {
        self.underlying.validate("CommoditySwaption")?;
        // expiry <= underlying_start_date < underlying_maturity
        finstack_quant_core::validation::validate_date_range_non_strict(
            self.expiry,
            self.underlying_start_date,
            "CommoditySwaption expiry/underlying_start_date",
        )?;
        finstack_quant_core::validation::validate_date_range_strict(
            self.underlying_start_date,
            self.underlying_maturity,
            "CommoditySwaption underlying_start_date/underlying_maturity",
        )?;
        if self.swap_frequency.count() == 0 {
            return Err(finstack_quant_core::Error::Validation(
                "CommoditySwaption swap_frequency must contain at least one tenor unit".to_string(),
            ));
        }
        // quantity > 0
        finstack_quant_core::validation::validate_f64_positive(
            self.quantity,
            "CommoditySwaption quantity",
        )?;
        // This instrument is dispatched to unshifted Black-76, whose logarithm
        // requires a strictly positive strike.
        finstack_quant_core::validation::validate_f64_positive(
            self.fixed_price,
            "CommoditySwaption fixed_price",
        )?;
        let obs_cal = self.effective_observation_calendar_id()?;
        calendar_by_id_strict(obs_cal)?;
        let pay_cal = self.effective_payment_calendar_id()?;
        calendar_by_id_strict(pay_cal)?;
        if self.payment_lag_days > 3650 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "CommoditySwaption payment_lag_days must be in 0..=3650, got {}",
                self.payment_lag_days
            )));
        }
        if let Some(lag_days) = self.index_lag_days {
            if !(0..=3650).contains(&lag_days) {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "CommoditySwaption index_lag_days must be in 0..=3650, got {lag_days}"
                )));
            }
            let first_obs = self
                .underlying_start_date
                .checked_sub(time::Duration::days(i64::from(lag_days)))
                .ok_or_else(|| {
                    finstack_quant_core::Error::Validation(
                        "CommoditySwaption index_lag_days underflows underlying_start_date"
                            .to_string(),
                    )
                })?;
            if first_obs < self.expiry {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "CommoditySwaption '{}' lookback shifts first observation to {first_obs} before expiry {}; all-projected swaption requires observations on or after expiry",
                    self.id, self.expiry
                )));
            }
        }
        if let Some(pay_date) = self.payment_date
            && pay_date < self.expiry
        {
            return Err(finstack_quant_core::Error::Validation(format!(
                "CommoditySwaption '{}' payment_date {pay_date} cannot precede expiry {}",
                self.id, self.expiry
            )));
        }
        if let Some(ex) = &self.observed_exercise {
            if ex.date != self.expiry {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "CommoditySwaption '{}' observed_exercise date {} must equal expiry {}",
                    self.id, ex.date, self.expiry
                )));
            }
            if let Some(pay_date) = ex.payment_date
                && pay_date < ex.date
            {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "CommoditySwaption '{}' observed_exercise payment_date {pay_date} cannot precede exercise date {}",
                    self.id, ex.date
                )));
            }
            if let Some(amt) = ex.cash_settlement_amount
                && (!amt.is_finite() || amt < 0.0)
            {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "CommoditySwaption '{}' observed_exercise cash_settlement_amount must be finite and non-negative, got {amt}",
                    self.id
                )));
            }
            if !ex.exercised && ex.cash_settlement_amount.is_some_and(|amt| amt > 0.0) {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "CommoditySwaption '{}' unexercised lapse cannot carry positive cash_settlement_amount",
                    self.id
                )));
            }
        }
        if let Some(quantities) = &self.period_quantities {
            for (idx, q) in quantities.iter().enumerate() {
                finstack_quant_core::validation::validate_f64_positive(
                    *q,
                    &format!("CommoditySwaption period_quantities[{idx}]"),
                )?;
            }
            let periods = self.build_raw_periods()?;
            if quantities.len() != periods.len() {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "CommoditySwaption '{}' period_quantities length {} must match generated period count {}",
                    self.id,
                    quantities.len(),
                    periods.len()
                )));
            }
        }
        Ok(())
    }

    /// Create a canonical example commodity swaption for testing and documentation.
    ///
    /// Returns a natural gas European call swaption.
    pub fn example() -> finstack_quant_core::Result<Self> {
        Self::builder()
            .id(InstrumentId::new("NG-SWAPTION-2025"))
            .underlying(CommodityUnderlyingParams::new(
                "Energy",
                "NG",
                "MMBTU",
                Currency::USD,
            ))
            .option_type(OptionType::Call)
            .position(Position::Long)
            .expiry(time::macros::date!(2025 - 06 - 15))
            .underlying_start_date(time::macros::date!(2025 - 07 - 01))
            .underlying_maturity(time::macros::date!(2026 - 06 - 30))
            .swap_frequency(Tenor::monthly())
            .fixed_price(3.50)
            .quantity(10000.0)
            .forward_curve_id(CurveId::new("NG-FORWARD"))
            .discount_curve_id(CurveId::new("USD-OIS"))
            .vol_surface_id(CurveId::new("NG-VOL"))
            .calendar_id_opt(Some("weekends_only".into()))
            .day_count(DayCount::Act365F)
            .business_day_convention(BusinessDayConvention::ModifiedFollowing)
            .attributes(Attributes::new())
            .build()
    }

    fn swap_periods(&self) -> Result<Vec<finstack_quant_cashflows::builder::SchedulePeriod>> {
        self.validate()?;
        self.build_raw_periods()
    }

    fn effective_cash_payment_date(&self, exercise: Option<&CommoditySwaptionExercise>) -> Date {
        exercise
            .and_then(|ex| ex.payment_date)
            .or(self.payment_date)
            .unwrap_or(self.expiry)
    }

    fn cash_is_payable(&self, due: Date, as_of: Date) -> Result<bool> {
        if self.payment_status.is_some() {
            PaymentDisposition::payable(self.payment_status, due, as_of)
        } else {
            Ok(as_of <= due)
        }
    }

    fn exercise_to_payment_df(&self, market: &MarketContext, as_of: Date) -> Result<f64> {
        if self.settlement != CommoditySwaptionSettlement::CashCloseout {
            return Ok(1.0);
        }
        let Some(pay_date) = self.payment_date else {
            return Ok(1.0);
        };
        if pay_date == self.expiry {
            return Ok(1.0);
        }
        let disc = market.get_discount(self.discount_curve_id.as_str())?;
        let df_expiry = if as_of == self.expiry {
            1.0
        } else {
            disc.df_between_dates(as_of, self.expiry)?
        };
        let df_pay = if as_of == pay_date {
            1.0
        } else {
            disc.df_between_dates(as_of, pay_date)?
        };
        if !df_expiry.is_finite() || df_expiry <= 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "CommoditySwaption '{}' requires positive discount factor at expiry, got {df_expiry}",
                self.id
            )));
        }
        Ok(df_pay / df_expiry)
    }

    /// Generate the adjusted underlying swap payment dates.
    pub fn swap_payment_schedule(&self) -> Result<Vec<Date>> {
        Ok(self
            .swap_periods()?
            .into_iter()
            .map(|period| period.get_payment_date())
            .collect())
    }

    /// Compute the forward swap rate from the commodity forward curve.
    ///
    /// The forward swap rate is the **annuity-weighted** average of the
    /// **period-average** forward prices over each settlement period:
    /// ```text
    /// F_swap = Σ (F̄_i · DF_i) / Σ DF_i
    /// ```
    /// where `F̄_i` is the business-day average of the forward curve over the
    /// half-open period `[T_{i-1}, T_i)` (the final period also observes the
    /// swap end date) — exactly the quantity the underlying
    /// [`crate::commodity::commodity_swap::CommoditySwap`] floating leg settles on
    /// — and `DF_i = DF(as_of, payment_date_i)`.
    ///
    /// Sampling `F(payment_date_i)` instead of the period average moves the
    /// swaption by ~half a period of carry per period on a sloped
    /// (contango/backwardation) curve, because the underlying floats on the
    /// business-day average, not the end-of-period print. On a flat curve the
    /// two coincide.
    ///
    /// This is the fair fixed price consistent with the `annuity · Black76`
    /// pricing identity: the swaption is priced as `annuity · Black76(F_swap, K)`
    /// where `annuity = Σ DF_i`, so the fair swap rate must be averaged with
    /// the same `DF_i` weights. The underlying swap pays `quantity × price`
    /// per period with **no** year-fraction accrual, so the weights carry no
    /// `τ_i` factor. The rate reduces to the equal-weighted mean when `DF_i`
    /// is constant across periods. A non-positive or non-finite annuity
    /// denominator returns a validation error.
    ///
    /// A forward-curve coverage failure on any observation date is propagated
    /// as a hard error — never silently substituted with spot (W-11 policy,
    /// matching the underlying swap).
    ///
    /// # Arguments
    /// * `market` - Market snapshot containing the commodity price curve and quote-currency discount curve.
    /// * `as_of` - Valuation date used to discount adjusted payments; contractual observation dates remain unchanged.
    pub fn forward_swap_rate(&self, market: &MarketContext, as_of: Date) -> Result<f64> {
        self.forward_and_annuity(market, as_of)
            .map(|inputs| inputs.0)
    }

    /// Compute `(forward_swap_rate, quantity_weighted_annuity)` where
    /// `A = Σ Q_i * D_i` and `F = Σ (Q_i * D_i * F_i) / A`.
    fn forward_and_annuity(&self, market: &MarketContext, as_of: Date) -> Result<(f64, f64)> {
        let price_curve = market.get_price_curve(self.forward_curve_id.as_str())?;
        let disc = market.get_discount(self.discount_curve_id.as_str())?;
        let periods = self.swap_periods()?;

        if periods.is_empty() {
            return Err(finstack_quant_core::Error::Validation(
                "CommoditySwaption: underlying swap has no payment dates".to_string(),
            ));
        }

        let is_business_day = crate::commodity::averaging::business_day_filter(
            self.effective_observation_calendar_id()?,
        )?;
        let get_price = |date: Date| -> Result<f64> { price_curve.price_on_date(date) };

        let mut weighted_fwd = 0.0;
        let mut weight_total = 0.0;
        for (idx, period) in periods.iter().enumerate() {
            let (obs_start, obs_end) = self.shifted_observation_window(period)?;
            let include_end =
                self.include_end && period.get_accrual_end() == self.underlying_maturity;
            let fwd = crate::commodity::averaging::business_day_average_price(
                get_price,
                &is_business_day,
                obs_start,
                obs_end,
                include_end,
            )?;

            let df = disc.df_between_dates(as_of, period.get_payment_date())?;
            if !df.is_finite() || df <= 0.0 {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "CommoditySwaption '{}': period payment discount factor must be finite and positive, got {df}",
                    self.id
                )));
            }
            let weight = self.period_quantity(idx) * df;
            weighted_fwd += fwd * weight;
            weight_total += weight;
        }

        weighted_average_forward(&self.id, weighted_fwd, weight_total)
            .map(|fwd| (fwd, weight_total))
    }

    /// Compute the quantity-weighted annuity `A = Σ Q_i * D_i` for the underlying swap.
    ///
    /// # Arguments
    /// * `market` - Market snapshot containing the quote-currency discount curve.
    /// * `as_of` - Valuation date from which each adjusted payment is discounted.
    pub fn quantity_weighted_annuity(&self, market: &MarketContext, as_of: Date) -> Result<f64> {
        let disc = market.get_discount(self.discount_curve_id.as_str())?;
        let periods = self.swap_periods()?;
        let mut total = 0.0;
        for (idx, period) in periods.iter().enumerate() {
            let df = disc.df_between_dates(as_of, period.get_payment_date())?;
            total += self.period_quantity(idx) * df;
        }
        Ok(total)
    }

    /// Compute the unit annuity factor `Σ D_i` (or `quantity_weighted_annuity / quantity`
    /// when `period_quantities` is supplied) for the underlying swap.
    ///
    /// # Arguments
    /// * `market` - Market snapshot containing the quote-currency discount curve.
    /// * `as_of` - Valuation date from which each adjusted payment is discounted.
    pub fn annuity(&self, market: &MarketContext, as_of: Date) -> Result<f64> {
        let disc = market.get_discount(self.discount_curve_id.as_str())?;
        if self.period_quantities.is_some() {
            return Ok(self.quantity_weighted_annuity(market, as_of)? / self.quantity);
        }
        let schedule = self.swap_payment_schedule()?;
        let mut annuity = 0.0;
        for &payment_date in &schedule {
            annuity += disc.df_between_dates(as_of, payment_date)?;
        }
        Ok(annuity)
    }

    fn time_to_expiry(&self, as_of: Date) -> Result<f64> {
        self.day_count
            .year_fraction(as_of, self.expiry, DayCountContext::default())
            .map(|t| t.max(0.0))
    }
}

#[derive(Debug, Clone, Copy)]
struct Black76SwaptionInputs {
    time: f64,
    forward: f64,
    annuity: f64,
    sigma: f64,
}

fn validate_black76_domain(
    instrument_id: &InstrumentId,
    forward: f64,
    strike: f64,
    time: f64,
    sigma: Option<f64>,
    annuity: Option<f64>,
) -> Result<()> {
    if !forward.is_finite() || forward <= 0.0 {
        return Err(finstack_quant_core::Error::Validation(format!(
            "CommoditySwaption '{instrument_id}' Black-76 forward must be finite and positive, \
             got {forward}; use a normal or shifted model for nonpositive forwards"
        )));
    }
    if !strike.is_finite() || strike <= 0.0 {
        return Err(finstack_quant_core::Error::Validation(format!(
            "CommoditySwaption '{instrument_id}' Black-76 strike must be finite and positive, \
             got {strike}"
        )));
    }
    if !time.is_finite() || time < 0.0 {
        return Err(finstack_quant_core::Error::Validation(format!(
            "CommoditySwaption '{instrument_id}' Black-76 time must be finite and non-negative, \
             got {time}"
        )));
    }
    if let Some(sigma) = sigma
        && (!sigma.is_finite() || sigma < 0.0)
    {
        return Err(finstack_quant_core::Error::Validation(format!(
            "CommoditySwaption '{instrument_id}' Black-76 sigma must be finite and \
                 non-negative, got {sigma}"
        )));
    }
    if let Some(annuity) = annuity
        && (!annuity.is_finite() || annuity <= 0.0)
    {
        return Err(finstack_quant_core::Error::Validation(format!(
            "CommoditySwaption '{instrument_id}' Black-76 annuity must be finite and \
                 positive, got {annuity}"
        )));
    }
    Ok(())
}

impl CommoditySwaption {
    fn black76_inputs(&self, market: &MarketContext, as_of: Date) -> Result<Black76SwaptionInputs> {
        let time = self.time_to_expiry(as_of)?;
        let (forward, annuity) = self.forward_and_annuity(market, as_of)?;
        validate_black76_domain(&self.id, forward, self.fixed_price, time, None, None)?;
        let sigma = if time > 0.0 {
            finstack_quant_valuations_core::instruments::pricing::volatility::resolve_sigma_at(
                &self.instrument_pricing_overrides.market_quotes,
                market,
                self.vol_surface_id.as_str(),
                time,
                self.fixed_price,
                self.instrument_pricing_overrides
                    .model_config
                    .vol_surface_extrapolation,
                Some((as_of, self.expiry)),
            )?
        } else {
            0.0
        };
        validate_black76_domain(
            &self.id,
            forward,
            self.fixed_price,
            time,
            Some(sigma),
            Some(annuity),
        )?;
        Ok(Black76SwaptionInputs {
            time,
            forward,
            annuity,
            sigma,
        })
    }
}

impl finstack_quant_valuations_core::instruments::Instrument for CommoditySwaption {
    fn cashflow_discount_curve(&self) -> Option<&finstack_quant_core::types::CurveId> {
        Some(&self.discount_curve_id)
    }

    fn includes_valuation_date_cashflows(&self) -> bool {
        self.payment_status != Some(PaymentDisposition::Discharged)
    }
    impl_instrument_base!(
        finstack_quant_valuations_core::pricer::InstrumentType::CommoditySwaption,
        crate::EXOTICS
    );

    fn validate_invariants(&self) -> finstack_quant_core::Result<()> {
        self.validate()
    }

    fn default_model(&self) -> finstack_quant_valuations_core::pricer::ModelKey {
        finstack_quant_valuations_core::pricer::ModelKey::Black76
    }

    fn market_dependencies(
        &self,
    ) -> finstack_quant_core::Result<finstack_quant_valuations_core::instruments::MarketDependencies>
    {
        let mut deps = finstack_quant_valuations_core::instruments::MarketDependencies::new();
        deps.add_discount_curve(self.discount_curve_id.clone());
        deps.add_forward_curve(self.forward_curve_id.clone());
        deps.add_volatility_dependency(
            finstack_quant_valuations_core::instruments::VolatilityDependency::new(
                self.vol_surface_id.clone(),
                None,
                Some(self.fixed_price),
            ),
        );
        Ok(deps)
    }

    #[tracing::instrument(
        name = "commodity_swaption.base_value",
        level = "debug",
        skip(self, market),
        fields(inst_id = %self.id(), as_of = %as_of),
        err,
    )]
    fn base_value(&self, market: &MarketContext, as_of: Date) -> Result<Money> {
        let (pv, ccy) = self.base_value_raw_with_currency(market, as_of)?;
        Money::from_model_value(pv, ccy)
    }

    fn base_value_raw_with_currency(
        &self,
        market: &MarketContext,
        as_of: Date,
    ) -> Result<(f64, Currency)> {
        self.validate()?;
        if as_of >= self.expiry {
            if let Some(ex) = &self.observed_exercise {
                if !ex.exercised || self.settlement == CommoditySwaptionSettlement::SwapHandoff {
                    return Ok((0.0, self.underlying.currency));
                }
                let due = self.effective_cash_payment_date(Some(ex));
                if !self.cash_is_payable(due, as_of)? {
                    return Ok((0.0, self.underlying.currency));
                }
                let closeout = match ex.cash_settlement_amount {
                    Some(amt) => amt,
                    None if as_of == self.expiry => {
                        let inputs = self.black76_inputs(market, as_of)?;
                        let intrinsic = match self.option_type {
                            OptionType::Call => (inputs.forward - self.fixed_price).max(0.0),
                            OptionType::Put => (self.fixed_price - inputs.forward).max(0.0),
                        };
                        intrinsic * inputs.annuity
                    }
                    None => {
                        return Err(finstack_quant_core::Error::Validation(format!(
                            "CommoditySwaption '{}' requires cash_settlement_amount after expiry for exercised cash closeout",
                            self.id
                        )));
                    }
                };
                let df = if as_of == due {
                    1.0
                } else {
                    market
                        .get_discount(self.discount_curve_id.as_str())?
                        .df_between_dates(as_of, due)?
                };
                return Ok((
                    self.position.sign() * closeout * df,
                    self.underlying.currency,
                ));
            }
            if as_of > self.expiry {
                let due = self.effective_cash_payment_date(None);
                if self.payment_status == Some(PaymentDisposition::Pending)
                    || (self.payment_date.is_some() && due >= as_of)
                {
                    return Err(finstack_quant_core::Error::Validation(format!(
                        "CommoditySwaption '{}' requires observed_exercise after expiry while settlement remains open",
                        self.id
                    )));
                }
                return Ok((0.0, self.underlying.currency));
            }
        }

        let inputs = self.black76_inputs(market, as_of)?;
        let df_ep = self.exercise_to_payment_df(market, as_of)?;

        // At expiry (no observed_exercise recorded yet): return intrinsic value.
        if inputs.time <= 0.0 {
            let intrinsic = match self.option_type {
                OptionType::Call => (inputs.forward - self.fixed_price).max(0.0),
                OptionType::Put => (self.fixed_price - inputs.forward).max(0.0),
            };
            return Ok((
                self.position.sign() * intrinsic * inputs.annuity * df_ep,
                self.underlying.currency,
            ));
        }

        // Black-76 on the forward swap rate; the quantity-weighted annuity carries
        // discounting and notional scaling.
        let unit_price = finstack_quant_models::closed_form::black76_price(
            inputs.forward,
            self.fixed_price,
            inputs.sigma,
            inputs.time,
            self.option_type,
        )?;

        Ok((
            self.position.sign() * inputs.annuity * unit_price * df_ep,
            self.underlying.currency,
        ))
    }

    fn expiry(&self) -> Option<Date> {
        Some(self.expiry)
    }

    fn last_payment_date(&self, _market: &MarketContext, _as_of: Date) -> Result<Option<Date>> {
        match self.settlement {
            CommoditySwaptionSettlement::CashCloseout => Ok(Some(
                self.effective_cash_payment_date(self.observed_exercise.as_ref()),
            )),
            CommoditySwaptionSettlement::SwapHandoff => Ok(Some(self.expiry)),
        }
    }

    finstack_quant_valuations_core::impl_focused_pricing_overrides!();
}

impl finstack_quant_valuations_core::instruments::OptionGreeksProvider for CommoditySwaption {
    fn option_greeks(
        &self,
        market: &finstack_quant_core::market_data::context::MarketContext,
        as_of: finstack_quant_core::dates::Date,
        _request: &finstack_quant_valuations_core::instruments::OptionGreeksRequest,
    ) -> finstack_quant_core::Result<finstack_quant_valuations_core::instruments::OptionGreeks>
    {
        self.validate()?;
        if as_of > self.expiry || (as_of >= self.expiry && self.observed_exercise.is_some()) {
            return Ok(finstack_quant_valuations_core::instruments::OptionGreeks {
                delta: Some(0.0),
                gamma: Some(0.0),
                vega: Some(0.0),
                theta: None,
                rho_bp: None,
                foreign_rho_bp: None,
                vanna: Some(0.0),
                volga: Some(0.0),
            });
        }
        let inputs = self.black76_inputs(market, as_of)?;
        let df_ep = self.exercise_to_payment_df(market, as_of)?;
        crate::commodity::black76_greeks::black76_option_greeks(
            inputs.forward,
            self.fixed_price,
            inputs.annuity * df_ep,
            inputs.sigma,
            inputs.time,
            self.option_type,
            self.position.sign(),
        )
    }
}

impl finstack_quant_cashflows::CashflowScheduleSource for CommoditySwaption {
    fn raw_cashflow_schedule(
        &self,
        market: &MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<finstack_quant_cashflows::builder::CashFlowSchedule> {
        use finstack_quant_cashflows::builder::{
            CashFlowMeta, CashFlowSchedule, CashflowRepresentation,
        };
        use finstack_quant_core::cashflow::{CFKind, CashFlowParams};

        self.validate()?;
        let empty = || {
            CashFlowSchedule::from_flows(
                Vec::new(),
                None,
                CashFlowMeta::new(CashflowRepresentation::NoResidual),
            )
        };
        if as_of < self.expiry {
            return Err(finstack_quant_core::Error::Validation(
                "CommoditySwaption complete contractual cashflow schedule is unavailable before expiry exercise"
                    .into(),
            ));
        }
        if let Some(ex) = &self.observed_exercise {
            if !ex.exercised || self.settlement == CommoditySwaptionSettlement::SwapHandoff {
                return empty();
            }
            let due = self.effective_cash_payment_date(Some(ex));
            if !self.cash_is_payable(due, as_of)? {
                return empty();
            }
            let closeout = match ex.cash_settlement_amount {
                Some(amt) => amt,
                None if as_of == self.expiry => {
                    let inputs = self.black76_inputs(market, as_of)?;
                    let intrinsic = match self.option_type {
                        OptionType::Call => (inputs.forward - self.fixed_price).max(0.0),
                        OptionType::Put => (self.fixed_price - inputs.forward).max(0.0),
                    };
                    intrinsic * inputs.annuity
                }
                None => {
                    return Err(finstack_quant_core::Error::Validation(format!(
                        "CommoditySwaption '{}' requires cash_settlement_amount after expiry for exercised cash closeout",
                        self.id
                    )));
                }
            };
            let signed_cash = self.position.sign() * closeout;
            if signed_cash == 0.0 {
                return empty();
            }
            return CashFlowSchedule::from_flows(
                vec![
                    CashFlowParams::new(
                        due,
                        None,
                        Money::from_model_value(signed_cash, self.underlying.currency)?,
                        CFKind::DerivativeSettlement,
                        0.0,
                        None,
                    )
                    .build()?,
                ],
                None,
                CashFlowMeta::new(CashflowRepresentation::Contractual),
            );
        }
        if as_of == self.expiry {
            if self.settlement == CommoditySwaptionSettlement::CashCloseout {
                let due = self.effective_cash_payment_date(None);
                if !self.cash_is_payable(due, as_of)? {
                    return empty();
                }
                let inputs = self.black76_inputs(market, as_of)?;
                let intrinsic = match self.option_type {
                    OptionType::Call => (inputs.forward - self.fixed_price).max(0.0),
                    OptionType::Put => (self.fixed_price - inputs.forward).max(0.0),
                };
                let signed_cash = self.position.sign() * intrinsic * inputs.annuity;
                if signed_cash == 0.0 {
                    return empty();
                }
                return CashFlowSchedule::from_flows(
                    vec![
                        CashFlowParams::new(
                            due,
                            None,
                            Money::from_model_value(signed_cash, self.underlying.currency)?,
                            CFKind::DerivativeSettlement,
                            0.0,
                            None,
                        )
                        .build()?,
                    ],
                    None,
                    CashFlowMeta::new(CashflowRepresentation::Contractual),
                );
            }
            return Err(finstack_quant_core::Error::Validation(
                "CommoditySwaption complete contractual cashflow schedule is unavailable before expiry exercise"
                    .into(),
            ));
        }
        let due = self.effective_cash_payment_date(None);
        if self.payment_status == Some(PaymentDisposition::Pending)
            || (self.payment_date.is_some() && due >= as_of)
        {
            return Err(finstack_quant_core::Error::Validation(format!(
                "CommoditySwaption '{}' requires observed_exercise after expiry while settlement remains open",
                self.id
            )));
        }
        empty()
    }
}

fn weighted_average_forward(
    id: &InstrumentId,
    weighted_fwd: f64,
    weight_total: f64,
) -> Result<f64> {
    if !weight_total.is_finite() || weight_total <= 0.0 {
        return Err(finstack_quant_core::Error::Validation(format!(
            "CommoditySwaption '{id}': annuity must be finite and positive, got {weight_total}"
        )));
    }
    Ok(weighted_fwd / weight_total)
}

#[cfg(test)]
mod annuity_guard_tests {
    use super::*;

    #[test]
    fn non_positive_or_non_finite_annuity_is_rejected() {
        let id = InstrumentId::new("TEST-SWAPTION");
        for bad in [0.0, -0.5, f64::NAN, f64::INFINITY] {
            let err = weighted_average_forward(&id, 10.0, bad)
                .expect_err("degenerate annuity must error");
            assert!(
                err.to_string()
                    .contains("annuity must be finite and positive"),
                "unexpected error for {bad}: {err}"
            );
        }
        assert!((weighted_average_forward(&id, 15.0, 3.0).expect("valid") - 5.0).abs() < 1e-15);
    }
}
