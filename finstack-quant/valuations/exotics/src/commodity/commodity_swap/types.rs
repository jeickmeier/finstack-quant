//! Commodity swap types and implementations.
//!
//! Defines the `CommoditySwap` instrument for fixed-for-floating commodity
//! price exchange contracts. One party pays a fixed price per unit while
//! the other pays a floating price based on an index.

use crate::commodity::CommodityUnderlyingParams;
use finstack_quant_cashflows::builder::CashFlowSchedule;
use finstack_quant_core::Result;
use finstack_quant_core::cashflow::CashFlowAccrual;
use finstack_quant_core::cashflow::{CFKind, CashFlow, CashFlowParams};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{BusinessDayConvention, Date, Tenor, calendar_by_id_strict};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::Attributes;
use finstack_quant_core::types::{CalendarId, CurveId, InstrumentId};
use finstack_quant_valuations_core::impl_instrument_base;
use finstack_quant_valuations_core::instruments::PayReceive;
use finstack_quant_valuations_core::instruments::pricing::observations::hold_observations;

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
    /// Notional quantity per period.
    #[serde(
        serialize_with = "finstack_quant_core::wire::serialize_positive_f64",
        deserialize_with = "finstack_quant_core::wire::deserialize_positive_f64"
    )]
    #[schemars(with = "finstack_quant_core::wire::PositiveF64Wire")]
    pub quantity: f64,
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
    /// Optional calendar ID for date adjustments.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub calendar_id: Option<CalendarId>,
    /// Business day convention for payment-schedule date adjustments.
    ///
    /// Only applied when `calendar_id` is set and resolves to a registered
    /// holiday calendar; without a calendar the schedule dates are left
    /// unadjusted.
    pub business_day_convention: BusinessDayConvention,
    /// Discount curve ID.
    pub discount_curve_id: CurveId,
    /// Optional index lag in **calendar days**: the floating-leg averaging
    /// window is shifted back by exactly this many calendar days (no
    /// business-day adjustment of the shifted window endpoints).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub index_lag_days: Option<i32>,
    /// Realized floating-index fixings as `(date, price)` pairs.
    ///
    /// Floating-leg observations with date strictly before the valuation date
    /// read from this store; a missing past fixing is an error — no silent
    /// substitution of today's spot . Observations on or
    /// after the valuation date project from the price curve.
    #[builder(default)]
    #[serde(default)]
    #[schemars(with = "Vec<(finstack_quant_core::wire::DateWire, f64)>")]
    pub past_fixings: Vec<(Date, f64)>,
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

impl CommoditySwap {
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
        if let Some(calendar_id) = self.calendar_id.as_deref() {
            calendar_by_id_strict(calendar_id)?;
        }
        if let Some(lag_days) = self.index_lag_days
            && !(0..=3650).contains(&lag_days)
        {
            return Err(finstack_quant_core::Error::Validation(format!(
                "CommoditySwap index_lag_days must be in 0..=3650, got {lag_days}"
            )));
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
            .business_day_convention(BusinessDayConvention::ModifiedFollowing)
            .discount_curve_id(CurveId::new("USD-OIS"))
            .attributes(
                Attributes::new()
                    .with_tag("energy")
                    .with_meta("sector", "natural-gas"),
            )
            .build()
    }

    pub(crate) fn periods(&self) -> Result<Vec<finstack_quant_cashflows::builder::SchedulePeriod>> {
        self.validate()?;
        super::super::averaging::commodity_periods(
            self.start_date,
            self.maturity,
            self.frequency,
            self.calendar_id.as_deref(),
            self.business_day_convention,
        )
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

    // Prepare curve, calendar and historical fixings once for the requested periods.
    fn projected_period_prices(
        &self,
        market: &MarketContext,
        as_of: Date,
        periods: impl IntoIterator<Item = finstack_quant_cashflows::builder::SchedulePeriod>,
    ) -> Result<Vec<(finstack_quant_cashflows::builder::SchedulePeriod, f64)>> {
        let price_curve = market.get_price_curve(self.forward_curve_id.as_str())?;
        let is_business_day =
            super::super::averaging::business_day_filter(self.calendar_id.as_deref())?;
        let fixings: std::collections::BTreeMap<Date, f64> =
            self.past_fixings.iter().copied().collect();
        let known = market.get_information_date(as_of);
        let get_price = |date: Date| -> Result<f64> {
            if date < known {
                fixings.get(&date).copied().ok_or_else(|| {
                    finstack_quant_core::Error::Validation(format!(
                        "CommoditySwap '{}' is missing a past fixing for past observation date {date} (as_of {known}); past floating-leg observations must be supplied via past_fixings",
                        self.id
                    ))
                })
            } else {
                price_curve.price_on_date(date)
            }
        };
        periods
            .into_iter()
            .map(|period| {
                let (obs_start, obs_end) = self.shifted_observation_window(&period)?;
                let price = super::super::averaging::business_day_average_price(
                    get_price,
                    &is_business_day,
                    obs_start,
                    obs_end,
                    period.get_accrual_end() == self.maturity,
                )?;
                Ok((period, price))
            })
            .collect()
    }

    fn classified_flow(
        &self,
        period: &finstack_quant_cashflows::builder::SchedulePeriod,
        amount: f64,
        kind: CFKind,
    ) -> Result<CashFlow> {
        CashFlowParams::new(
            period.get_payment_date(),
            (kind == CFKind::Floating).then_some(period.get_accrual_start()),
            Money::new(amount, self.underlying.currency)?,
            kind,
            period.get_accrual_year_fraction(),
            None,
        )
        .with_accrual(CashFlowAccrual::new(
            period.get_accrual_start(),
            period.get_accrual_end(),
            finstack_quant_core::dates::DayCount::Act365F,
            None,
            finstack_quant_core::dates::DayCountContextState::new(
                self.calendar_id.as_deref().map(str::to_owned),
                None,
                None,
                None,
                Some(period.get_accrual_end() == self.maturity),
            )?,
        )?)
        .build()
    }
}

impl finstack_quant_valuations_core::instruments::Instrument for CommoditySwap {
    fn cashflow_discount_curve(&self) -> Option<&finstack_quant_core::types::CurveId> {
        Some(&self.discount_curve_id)
    }

    fn includes_valuation_date_cashflows(&self) -> bool {
        true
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
        let disc = market.get_discount(self.discount_curve_id.as_str())?;
        let periods = self
            .periods()?
            .into_iter()
            .filter(|p| p.get_payment_date() >= as_of);
        let mut fixed_pv = 0.0;
        let mut floating_pv = 0.0;
        for (period, floating_price) in self.projected_period_prices(market, as_of, periods)? {
            let df = disc.df_between_dates(as_of, period.get_payment_date())?;
            fixed_pv += self.quantity * self.fixed_price * df;
            floating_pv += self.quantity * floating_price * df;
        }
        let npv = match self.side {
            PayReceive::Pay => floating_pv - fixed_pv,
            PayReceive::Receive => fixed_pv - floating_pv,
        };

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
        let is_business_day =
            super::super::averaging::business_day_filter(self.calendar_id.as_deref())?;
        let mut crossed = Vec::new();
        for period in self.periods()? {
            let (obs_start, obs_end) = self.shifted_observation_window(&period)?;
            let last = if period.get_accrual_end() == self.maturity {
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
        let periods = self
            .periods()?
            .into_iter()
            .filter(|p| p.get_payment_date() >= as_of);
        let mut flows = Vec::new();
        let fixed_sign = self.side.sign();
        for (period, floating_price) in self.projected_period_prices(market, as_of, periods)? {
            flows.push(self.classified_flow(
                &period,
                fixed_sign * self.quantity * self.fixed_price,
                CFKind::Fixed,
            )?);
            flows.push(self.classified_flow(
                &period,
                -fixed_sign * self.quantity * floating_price,
                CFKind::Floating,
            )?);
        }
        finstack_quant_cashflows::builder::CashFlowSchedule::from_flows(
            flows,
            None,
            finstack_quant_cashflows::builder::CashFlowMeta::new(
                finstack_quant_cashflows::builder::CashflowRepresentation::Projected,
            ),
        )
    }
}
