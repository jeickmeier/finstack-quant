//! Commodity swap types and implementations.
//!
//! Defines the `CommoditySwap` instrument for fixed-for-floating commodity
//! price exchange contracts. One party pays a fixed price per unit while
//! the other pays a floating price based on an index.

use crate::commodity::CommodityUnderlyingParams;
use finstack_quant_cashflows::builder::CashFlowSchedule;
use finstack_quant_core::Result;
use finstack_quant_core::cashflow::{CFKind, CashFlowParams};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{
    BusinessDayConvention, Date, DayCount, StubKind, Tenor, calendar_by_id_strict,
};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::Attributes;
use finstack_quant_core::types::{CalendarId, CurveId, InstrumentId};
use finstack_quant_valuations_core::impl_instrument_base;
use finstack_quant_valuations_core::instruments::pricing::observations::hold_observations;
use finstack_quant_valuations_core::instruments::{PayReceive, PaymentDisposition};

/// Commodity swap (fixed-for-floating commodity price exchange).
///
/// One party pays a fixed price per unit, the other pays a floating price
/// determined by an index or average of spot prices over the period.
///
/// # Pricing
///
/// Fixed leg: ∑ Q × P_fixed × DF(t_i)
/// Floating leg: ∑ Q × E[P_float(t_i)] × DF(t_i)
///
/// For a payer of fixed:
/// NPV = Floating leg PV - Fixed leg PV
///
/// # Examples
///
/// ```rust
/// use finstack_quant_valuations_exotics::commodity::commodity_swap::CommoditySwap;
/// use finstack_quant_valuations_exotics::commodity::CommodityUnderlyingParams;
/// use finstack_quant_valuations_core::instruments::PayReceive;
/// use finstack_quant_core::currency::Currency;
/// use finstack_quant_core::dates::{Date, BusinessDayConvention, Tenor, TenorUnit};
/// use finstack_quant_core::types::{CurveId, InstrumentId};
/// use time::Month;
///
/// let swap = CommoditySwap::builder()
///     .id(InstrumentId::new("NG-SWAP-2025"))
///     .underlying(CommodityUnderlyingParams::new("Energy", "NG", "MMBTU", Currency::USD))
///     .quantity(10000.0)
///     .fixed_price(3.50)
///     .forward_curve_id(CurveId::new("NG-SPOT-AVG"))
///     .side(PayReceive::Pay)
///     .start_date(Date::from_calendar_date(2025, Month::January, 1).unwrap())
///     .maturity(Date::from_calendar_date(2025, Month::December, 31).unwrap())
///     .frequency(Tenor::new(1, TenorUnit::Months).expect("valid tenor fixture"))
///     .calendar_id_opt(Some("weekends_only".into()))
///     .business_day_convention(BusinessDayConvention::ModifiedFollowing)
///     .discount_curve_id(CurveId::new("USD-OIS"))
///     .build()
///     .expect("Valid swap");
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
pub struct CommoditySwap {
    /// Unique instrument identifier.
    pub id: InstrumentId,
    /// Underlying commodity parameters (type, ticker, unit, currency).
    #[serde(flatten)]
    pub underlying: CommodityUnderlyingParams,
    /// Notional quantity per period (used when `period_quantities` is not supplied).
    #[serde(
        serialize_with = "finstack_quant_core::wire::serialize_positive_f64",
        deserialize_with = "finstack_quant_core::wire::deserialize_positive_f64"
    )]
    #[schemars(with = "finstack_quant_core::wire::PositiveF64Wire")]
    pub quantity: f64,
    /// Optional explicit per-period (including stub) total quantities, one entry
    /// per generated contractual period.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub period_quantities: Option<Vec<f64>>,
    /// Fixed price per commodity unit, in the notional currency (finite).
    pub fixed_price: f64,
    /// Commodity forward `PriceCurve` that projects the floating-leg price observations.
    pub forward_curve_id: CurveId,
    /// Direction of the swap: Pay means paying the fixed price leg,
    /// Receive means receiving the fixed price leg.
    pub side: PayReceive,
    /// Start date of the swap.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub start_date: Date,
    /// End date of the swap.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub maturity: Date,
    /// Payment frequency as a Tenor.
    pub frequency: Tenor,
    /// Stub rule for non-integer tenor multiples (defaults to `ShortBack`).
    #[builder(default = StubKind::ShortBack)]
    #[serde(default = "default_stub")]
    pub stub: StubKind,
    /// Schedule metadata day-count convention (defaults to `Act365F`).
    #[builder(default = DayCount::Act365F)]
    #[serde(default = "default_day_count")]
    pub day_count: DayCount,
    /// Payment calendar ID for payment-date adjustments and payment lag.
    ///
    /// Also used for floating-leg observations when `observation_calendar_id`
    /// is omitted. At least one of `calendar_id` or `observation_calendar_id`
    /// must be supplied.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub calendar_id: Option<CalendarId>,
    /// Optional separate observation calendar ID for filtering floating-leg
    /// pricing dates. Falls back to `calendar_id` when omitted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub observation_calendar_id: Option<CalendarId>,
    /// Business day convention for payment-schedule date adjustments.
    pub business_day_convention: BusinessDayConvention,
    /// Non-negative business-day lag applied on the payment calendar after the
    /// adjusted period end date.
    #[builder(default)]
    #[serde(default)]
    pub payment_lag_days: u32,
    /// Whether the final shifted observation window includes its right endpoint.
    #[builder(default = true)]
    #[serde(default = "default_include_end")]
    pub include_end: bool,
    /// Discount curve ID.
    pub discount_curve_id: CurveId,
    /// Optional index lag in **calendar days**: the floating-leg averaging
    /// window is shifted back by exactly this many calendar days before applying
    /// the observation calendar.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub index_lag_days: Option<i32>,
    /// Realized floating-index fixings as `(date, price)` pairs.
    ///
    /// Observations strictly before the market information date must be present
    /// here; observations on the information date consume a supplied fixing if
    /// present and otherwise project from `forward_curve_id`.
    #[builder(default)]
    #[serde(default)]
    #[schemars(with = "Vec<(finstack_quant_core::wire::DateWire, f64)>")]
    pub past_fixings: Vec<(Date, f64)>,
    /// Optional per-payment-date settlement dispositions (`Pending` or `Discharged`).
    ///
    /// Confirmed discharged periods are skipped before inactive fixing or curve
    /// lookups.
    #[builder(default)]
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[schemars(with = "Vec<(finstack_quant_core::wire::DateWire, PaymentDisposition)>")]
    pub payment_dispositions: Vec<(Date, PaymentDisposition)>,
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
    /// Attributes for scenario selection and tagging
    #[serde(default)]
    #[builder(default)]
    pub attributes: Attributes,
    /// Rejects unknown JSON fields despite the flattened underlying.
    #[serde(flatten)]
    #[schemars(skip)]
    #[builder(default)]
    pub(crate) unknown_fields: finstack_quant_core::serde_guard::UnknownFieldGuard,
}

finstack_quant_valuations_core::validate_on_deserialize!(CommoditySwap, CommoditySwap::validate);

fn default_stub() -> StubKind {
    StubKind::ShortBack
}

fn default_day_count() -> DayCount {
    DayCount::Act365F
}

fn default_include_end() -> bool {
    true
}

impl CommoditySwap {
    pub(crate) fn effective_observation_calendar_id(&self) -> Result<&str> {
        self.observation_calendar_id
            .as_deref()
            .or(self.calendar_id.as_deref())
            .ok_or_else(|| {
                finstack_quant_core::Error::Validation(format!(
                    "CommoditySwap '{}' requires an explicit observation_calendar_id or calendar_id",
                    self.id
                ))
            })
    }

    pub(crate) fn effective_payment_calendar_id(&self) -> Result<&str> {
        self.calendar_id
            .as_deref()
            .or(self.observation_calendar_id.as_deref())
            .ok_or_else(|| {
                finstack_quant_core::Error::Validation(format!(
                    "CommoditySwap '{}' requires an explicit calendar_id or observation_calendar_id",
                    self.id
                ))
            })
    }

    pub(crate) fn validate(&self) -> Result<()> {
        use finstack_quant_core::validation;

        self.underlying.validate("CommoditySwap")?;
        validation::validate_f64_positive(self.quantity, "CommoditySwap quantity")?;
        validation::validate_f64_finite(self.fixed_price, "CommoditySwap fixed_price")?;
        validation::validate_date_range_strict(self.start_date, self.maturity, "commodity swap")?;
        if self.frequency.count() == 0 {
            return Err(finstack_quant_core::Error::Validation(
                "CommoditySwap frequency must contain at least one tenor unit".to_string(),
            ));
        }
        let obs_cal = self.effective_observation_calendar_id()?;
        calendar_by_id_strict(obs_cal)?;
        let pay_cal = self.effective_payment_calendar_id()?;
        calendar_by_id_strict(pay_cal)?;
        let payment_lag = i32::try_from(self.payment_lag_days).map_err(|_| {
            finstack_quant_core::Error::Validation(
                "CommoditySwap payment_lag_days exceeds supported range".to_string(),
            )
        })?;
        if payment_lag > 3650 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "CommoditySwap payment_lag_days must be in 0..=3650, got {payment_lag}"
            )));
        }
        if let Some(lag_days) = self.index_lag_days
            && !(0..=3650).contains(&lag_days)
        {
            return Err(finstack_quant_core::Error::Validation(format!(
                "CommoditySwap index_lag_days must be in 0..=3650, got {lag_days}"
            )));
        }
        if let Some(quantities) = &self.period_quantities {
            for (idx, q) in quantities.iter().enumerate() {
                validation::validate_f64_positive(
                    *q,
                    &format!("CommoditySwap period_quantities[{idx}]"),
                )?;
            }
            let periods = self.build_raw_periods()?;
            if quantities.len() != periods.len() {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "CommoditySwap '{}' period_quantities length {} must match generated period count {}",
                    self.id,
                    quantities.len(),
                    periods.len()
                )));
            }
        }
        let mut seen = std::collections::BTreeSet::new();
        for (date, value) in &self.past_fixings {
            if !seen.insert(*date) {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "CommoditySwap '{}' has duplicate past fixing for date {date}",
                    self.id
                )));
            }
            validation::validate_f64_finite(*value, "CommoditySwap realized-fixing value")?;
        }
        let mut seen_disp = std::collections::BTreeSet::new();
        for (date, _) in &self.payment_dispositions {
            if !seen_disp.insert(*date) {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "CommoditySwap '{}' has duplicate payment disposition for date {date}",
                    self.id
                )));
            }
        }
        Ok(())
    }

    /// Create a canonical example commodity swap for testing and documentation.
    ///
    /// Returns a natural gas swap with monthly settlements.
    pub fn example() -> finstack_quant_core::Result<Self> {
        Self::builder()
            .id(InstrumentId::new("NG-SWAP-2025"))
            .underlying(CommodityUnderlyingParams::new(
                "Energy",
                "NG",
                "MMBTU",
                Currency::USD,
            ))
            .quantity(10000.0)
            .fixed_price(3.50)
            .forward_curve_id(CurveId::new("NG-SPOT-AVG"))
            .side(PayReceive::Pay)
            .start_date(time::macros::date!(2025 - 01 - 01))
            .maturity(time::macros::date!(2025 - 12 - 31))
            .frequency(Tenor::monthly())
            .calendar_id_opt(Some("weekends_only".into()))
            .business_day_convention(BusinessDayConvention::ModifiedFollowing)
            .discount_curve_id(CurveId::new("USD-OIS"))
            .attributes(
                Attributes::new()
                    .with_tag("energy")
                    .with_meta("sector", "natural-gas"),
            )
            .build()
    }

    fn build_raw_periods(&self) -> Result<Vec<finstack_quant_cashflows::builder::SchedulePeriod>> {
        let payment_lag_days = i32::try_from(self.payment_lag_days).map_err(|_| {
            finstack_quant_core::Error::Validation(
                "CommoditySwap payment_lag_days exceeds supported range".to_string(),
            )
        })?;
        super::super::averaging::commodity_periods(
            super::super::averaging::CommodityScheduleParams {
                start: self.start_date,
                maturity: self.maturity,
                frequency: self.frequency,
                stub: self.stub,
                day_count: self.day_count,
                payment_calendar_id: self.effective_payment_calendar_id()?,
                payment_business_day_convention: self.business_day_convention,
                payment_lag_days,
            },
        )
    }

    pub(crate) fn periods(&self) -> Result<Vec<finstack_quant_cashflows::builder::SchedulePeriod>> {
        self.validate()?;
        self.build_raw_periods()
    }

    pub(crate) fn period_quantity(&self, period_index: usize) -> f64 {
        self.period_quantities
            .as_ref()
            .map_or(self.quantity, |qs| qs[period_index])
    }

    pub(crate) fn period_is_open(&self, payment_date: Date, as_of: Date) -> Result<bool> {
        let disposition = self
            .payment_dispositions
            .iter()
            .find_map(|(date, status)| (*date == payment_date).then_some(*status));
        if disposition.is_some() {
            PaymentDisposition::payable(disposition, payment_date, as_of)
        } else {
            Ok(payment_date >= as_of)
        }
    }

    pub(crate) fn period_includes_end(
        &self,
        period: &finstack_quant_cashflows::builder::SchedulePeriod,
    ) -> bool {
        self.include_end && period.get_accrual_end() == self.maturity
    }

    pub(crate) fn shifted_observation_window(
        &self,
        period: &finstack_quant_cashflows::builder::SchedulePeriod,
    ) -> Result<(Date, Date)> {
        let lag = time::Duration::days(i64::from(self.index_lag_days.unwrap_or(0)));
        let obs_start = period.get_accrual_start().checked_sub(lag).ok_or_else(|| {
            finstack_quant_core::Error::Validation(format!(
                "CommoditySwap '{}' accrual_start {} underflows index_lag_days {}",
                self.id,
                period.get_accrual_start(),
                lag.whole_days()
            ))
        })?;
        let obs_end = period.get_accrual_end().checked_sub(lag).ok_or_else(|| {
            finstack_quant_core::Error::Validation(format!(
                "CommoditySwap '{}' accrual_end {} underflows index_lag_days {}",
                self.id,
                period.get_accrual_end(),
                lag.whole_days()
            ))
        })?;
        Ok((obs_start, obs_end))
    }

    // Prepare curve (lazily when any observation projects), calendar, and historical
    // fixings once for the open periods. Returns `(period, quantity, avg_price, has_projected)`.
    fn resolved_open_periods(
        &self,
        market: &MarketContext,
        as_of: Date,
    ) -> Result<
        Vec<(
            finstack_quant_cashflows::builder::SchedulePeriod,
            f64,
            f64,
            bool,
        )>,
    > {
        let periods = self.periods()?;
        let is_business_day = super::super::averaging::business_day_filter(
            self.effective_observation_calendar_id()?,
        )?;
        let fixings: std::collections::BTreeMap<Date, f64> =
            self.past_fixings.iter().copied().collect();
        let known = market.get_information_date(as_of);

        let mut open = Vec::new();
        for (idx, period) in periods.into_iter().enumerate() {
            if !self.period_is_open(period.get_payment_date(), as_of)? {
                continue;
            }
            open.push((period, self.period_quantity(idx)));
        }

        let mut cached_curve = None;
        let mut results = Vec::with_capacity(open.len());
        for (period, qty) in open {
            let (obs_start, obs_end) = self.shifted_observation_window(&period)?;
            let include_end = self.period_includes_end(&period);
            let mut has_projected = false;
            let avg_price = super::super::averaging::business_day_average_price(
                |date: Date| -> Result<f64> {
                    if date < known {
                        fixings.get(&date).copied().ok_or_else(|| {
                            finstack_quant_core::Error::Validation(format!(
                                "CommoditySwap '{}' is missing a past fixing for past observation date {date} (as_of {known}); past floating-leg observations must be supplied via past_fixings",
                                self.id
                            ))
                        })
                    } else if date == known
                        && let Some(&fixed) = fixings.get(&date)
                    {
                        Ok(fixed)
                    } else {
                        has_projected = true;
                        let curve = match &cached_curve {
                            Some(c) => c,
                            None => cached_curve
                                .insert(market.get_price_curve(self.forward_curve_id.as_str())?),
                        };
                        curve.price_on_date(date)
                    }
                },
                &is_business_day,
                obs_start,
                obs_end,
                include_end,
            )?;
            results.push((period, qty, avg_price, has_projected));
        }
        Ok(results)
    }
}

impl finstack_quant_valuations_core::instruments::Instrument for CommoditySwap {
    fn cashflow_discount_curve(&self) -> Option<&finstack_quant_core::types::CurveId> {
        Some(&self.discount_curve_id)
    }

    fn includes_valuation_date_cashflows(&self) -> bool {
        let final_payment_date = self
            .periods()
            .ok()
            .and_then(|periods| periods.last().map(|period| period.get_payment_date()))
            .unwrap_or(self.maturity);
        self.includes_cashflows_on(final_payment_date)
            .unwrap_or(true)
    }

    fn includes_cashflows_on(&self, as_of: Date) -> Result<bool> {
        Ok(self
            .payment_dispositions
            .iter()
            .find_map(|(date, status)| (*date == as_of).then_some(*status))
            != Some(PaymentDisposition::Discharged))
    }
    impl_instrument_base!(
        finstack_quant_valuations_core::pricer::InstrumentType::CommoditySwap,
        crate::EXOTICS
    );

    fn validate_invariants(&self) -> Result<()> {
        self.validate()
    }

    fn default_model(&self) -> finstack_quant_valuations_core::pricer::ModelKey {
        finstack_quant_valuations_core::pricer::ModelKey::Discounting
    }

    fn market_dependencies(
        &self,
    ) -> finstack_quant_core::Result<finstack_quant_valuations_core::instruments::MarketDependencies>
    {
        let mut deps = finstack_quant_valuations_core::instruments::MarketDependencies::new();
        deps.add_discount_curve(self.discount_curve_id.clone());
        deps.add_forward_curve(self.forward_curve_id.clone());
        Ok(deps)
    }

    #[tracing::instrument(
        name = "commodity_swap.base_value",
        level = "debug",
        skip(self, market),
        fields(inst_id = %self.id(), as_of = %as_of),
        err,
    )]
    fn base_value(
        &self,
        market: &finstack_quant_core::market_data::context::MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> finstack_quant_core::Result<finstack_quant_core::money::Money> {
        let (pv, ccy) = self.base_value_raw_with_currency(market, as_of)?;
        finstack_quant_core::money::Money::from_model_value(pv, ccy)
    }

    fn base_value_raw_with_currency(
        &self,
        market: &finstack_quant_core::market_data::context::MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> finstack_quant_core::Result<(f64, finstack_quant_core::currency::Currency)> {
        let open = self.resolved_open_periods(market, as_of)?;
        if open.is_empty() {
            return Ok((0.0, self.underlying.currency));
        }
        let mut cached_disc = None;
        let float_sign = match self.side {
            PayReceive::Pay => 1.0,
            PayReceive::Receive => -1.0,
        };
        let mut npv = 0.0;
        for (period, qty, floating_price, _) in open {
            let pay_date = period.get_payment_date();
            let df = if pay_date == as_of {
                1.0
            } else {
                let disc = match &cached_disc {
                    Some(d) => d,
                    None => {
                        cached_disc.insert(market.get_discount(self.discount_curve_id.as_str())?)
                    }
                };
                disc.df_between_dates(as_of, pay_date)?
            };
            npv += float_sign * qty * (floating_price - self.fixed_price) * df;
        }

        Ok((npv, self.underlying.currency))
    }

    fn last_payment_date(&self, _curves: &MarketContext, _as_of: Date) -> Result<Option<Date>> {
        Ok(self
            .periods()?
            .last()
            .map(|period| period.get_payment_date()))
    }

    fn expiry(&self) -> Option<Date> {
        Some(self.maturity)
    }

    /// Record the floating-leg observations a theta roll passes.
    ///
    /// Theta holds the market fixed and the price curve is dated, so each
    /// averaging date in `[as_of, rolled_date)` with no recorded fixing
    /// observes the `as_of` curve's price for that date.
    ///
    /// # Arguments
    /// * `market` - Market at `as_of` supplying the `forward_curve_id` price curve.
    /// * `as_of` - Valuation date the roll starts from.
    /// * `rolled_date` - Date theta reprices at.
    /// * `_model` - Selected pricing model. This observation rule uses the instrument's lifecycle terms.
    fn theta_observed_state(
        &self,
        market: &MarketContext,
        as_of: Date,
        rolled_date: Date,
        _model: finstack_quant_valuations_core::pricer::ModelKey,
    ) -> finstack_quant_core::Result<
        Option<Box<dyn finstack_quant_valuations_core::instruments::Instrument>>,
    > {
        let price_curve = market.get_price_curve(self.forward_curve_id.as_str())?;
        let is_business_day = super::super::averaging::business_day_filter(
            self.effective_observation_calendar_id()?,
        )?;
        let mut crossed = Vec::new();
        for period in self.periods()? {
            let (obs_start, obs_end) = self.shifted_observation_window(&period)?;
            let last = if self.period_includes_end(&period) {
                obs_end
            } else {
                obs_end - time::Duration::days(1)
            };
            let mut date = obs_start.max(as_of);
            while date <= last && date < rolled_date {
                if is_business_day(date)? {
                    crossed.push(date);
                }
                date += time::Duration::days(1);
            }
        }
        let mut past_fixings = self.past_fixings.clone();
        let changed = hold_observations(&mut past_fixings, crossed, as_of, |date| {
            price_curve.price_on_date(date)
        })?;
        Ok(changed.then(|| {
            Box::new(Self {
                past_fixings,
                ..self.clone()
            }) as Box<dyn finstack_quant_valuations_core::instruments::Instrument>
        }))
    }

    finstack_quant_valuations_core::impl_focused_pricing_overrides!();
}

impl finstack_quant_cashflows::CashflowScheduleSource for CommoditySwap {
    fn raw_cashflow_schedule(
        &self,
        market: &MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<CashFlowSchedule> {
        use finstack_quant_cashflows::builder::{CashFlowMeta, CashflowRepresentation};

        let open = self.resolved_open_periods(market, as_of)?;
        if open.is_empty() {
            return CashFlowSchedule::from_flows(
                Vec::new(),
                None,
                CashFlowMeta::new(CashflowRepresentation::NoResidual),
            );
        }
        let float_sign = match self.side {
            PayReceive::Pay => 1.0,
            PayReceive::Receive => -1.0,
        };
        let mut flows = Vec::with_capacity(open.len());
        let mut any_projected = false;
        for (period, qty, floating_price, has_projected) in open {
            any_projected |= has_projected;
            let net_amount = float_sign * qty * (floating_price - self.fixed_price);
            flows.push(
                CashFlowParams::new(
                    period.get_payment_date(),
                    None,
                    Money::from_model_value(net_amount, self.underlying.currency)?,
                    CFKind::DerivativeSettlement,
                    0.0,
                    None,
                )
                .build()?,
            );
        }
        let representation = if any_projected {
            CashflowRepresentation::Projected
        } else {
            CashflowRepresentation::Contractual
        };
        CashFlowSchedule::from_flows(flows, None, CashFlowMeta::new(representation))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use finstack_quant_valuations_core::instruments::Instrument;

    #[test]
    fn includes_valuation_date_cashflows_matches_maturity_when_earlier_period_is_discharged() {
        let mut swap = CommoditySwap::example().expect("example");
        let periods = swap.periods().expect("periods");
        assert!(periods.len() >= 2);
        let first_pay = periods[0].get_payment_date();
        let last_pay = periods.last().expect("last period").get_payment_date();

        // Marking only an earlier period Discharged leaves the final period open.
        swap.payment_dispositions = vec![(first_pay, PaymentDisposition::Discharged)];
        assert!(swap.includes_cashflows_on(last_pay).expect("last pay open"));
        assert!(swap.includes_valuation_date_cashflows());

        // Marking the final period Discharged flips both to false.
        swap.payment_dispositions
            .push((last_pay, PaymentDisposition::Discharged));
        assert!(
            !swap
                .includes_cashflows_on(last_pay)
                .expect("last pay discharged")
        );
        assert!(!swap.includes_valuation_date_cashflows());
    }
}
