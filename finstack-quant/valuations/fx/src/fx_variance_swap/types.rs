//! FX variance swap type definitions and pricing logic.

use super::pricer;
use finstack_quant_core::Result;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{BusinessDayConvention, Date, DayCount, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::math::stats::RealizedVarMethod;
use finstack_quant_core::money::Money;
use finstack_quant_core::money::fx::FxQuery;
use finstack_quant_core::types::Attributes;
use finstack_quant_core::types::{CurveId, InstrumentId, PriceId};
use finstack_quant_valuations_core::impl_instrument_base;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::instruments::PayReceive;

fn default_observation_business_day_convention() -> BusinessDayConvention {
    BusinessDayConvention::Following
}

fn default_trading_days_per_year() -> f64 {
    finstack_quant_valuations_core::constants::TRADING_DAYS_PER_YEAR
}

/// FX variance swap instrument.
///
/// Payoff: Notional * (Realized Variance - Strike Variance).
///
/// Before the final observation, close-to-close pricing projects Gaussian
/// independent log-return increments using deterministic domestic/foreign
/// rates and smile-replicated cumulative quadratic variation. It includes
/// each return's conditional-mean square and applies the contractual
/// annualization factor divided by the full scheduled return count. This
/// projection is exact for deterministic instantaneous variance in the
/// limit of exact smile integration; it does not model general stochastic
/// volatility/rate joint dynamics. OHLC estimators support fully observed
/// settlement only, because their future path statistics need a separate
/// estimator-specific forecast model.
#[derive(
    PartialEq,
    Clone,
    Debug,
    finstack_quant_valuations_macros::FinancialBuilder,
    serde::Serialize,
    serde::Deserialize,
    schemars::JsonSchema,
)]
#[serde(deny_unknown_fields, remote = "Self")]
#[builder(validate = FxVarianceSwap::validate)]
pub struct FxVarianceSwap {
    /// Unique instrument identifier
    pub id: InstrumentId,
    /// Base currency (foreign)
    pub base_currency: Currency,
    /// Quote currency (domestic)
    pub quote_currency: Currency,
    /// Optional spot identifier used to look up historical series.
    pub spot_id: Option<PriceId>,
    /// Amount in quote currency per 1.0 of annualized decimal variance.
    pub notional: Money,
    /// Annualized strike variance in squared decimal units. A 20% volatility strike is 0.04.
    pub strike_variance: f64,
    /// Start date of observation period
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub start_date: Date,
    /// Contractual end of the observation period.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub maturity: Date,
    /// Optional cash-settlement date. Defaults to the adjusted final observation date.
    #[serde(default)]
    #[schemars(with = "Option<finstack_quant_core::wire::DateWire>")]
    pub settlement_date: Option<Date>,
    /// Observation frequency
    pub observation_frequency: Tenor,
    /// Base-currency calendar used in the joint observation calendar.
    pub base_calendar_id: finstack_quant_core::types::CalendarId,
    /// Quote-currency calendar used in the joint observation calendar.
    pub quote_calendar_id: finstack_quant_core::types::CalendarId,
    /// Business-day convention applied to observation dates.
    #[serde(default = "default_observation_business_day_convention")]
    #[builder(default = BusinessDayConvention::Following)]
    pub observation_business_day_convention: BusinessDayConvention,
    /// Preserve month-end rolls for month/year observation frequencies.
    #[serde(default)]
    #[builder(default)]
    pub observation_end_of_month: bool,
    /// Method for calculating realized variance (defaults to CloseToClose)
    #[serde(default)]
    #[builder(default)]
    pub realized_var_method: RealizedVarMethod,
    /// Trading days per year used to annualise daily realized variance.
    ///
    /// A contract term of the variance-swap confirmation: daily observations
    /// are annualised by `trading_days_per_year / observation_frequency.count()`.
    /// Must be finite and positive. Defaults to
    /// [`finstack_quant_valuations_core::constants::TRADING_DAYS_PER_YEAR`] (252).
    #[serde(default = "default_trading_days_per_year")]
    #[builder(default = finstack_quant_valuations_core::constants::TRADING_DAYS_PER_YEAR)]
    pub trading_days_per_year: f64,
    /// Series ID for open prices (required for Parkinson, GarmanKlass, RogersSatchell, YangZhang).
    /// Defaults to `spot_id` (or currency-pair string) when absent.
    #[serde(default)]
    pub open_series_id: Option<String>,
    /// Series ID for high prices (required for Parkinson, GarmanKlass, RogersSatchell, YangZhang).
    /// Defaults to `spot_id` (or currency-pair string) when absent.
    #[serde(default)]
    pub high_series_id: Option<String>,
    /// Series ID for low prices (required for Parkinson, GarmanKlass, RogersSatchell, YangZhang).
    /// Defaults to `spot_id` (or currency-pair string) when absent.
    #[serde(default)]
    pub low_series_id: Option<String>,
    /// Series ID for close prices. Defaults to `spot_id` (or currency-pair string) when absent.
    #[serde(default)]
    pub close_series_id: Option<String>,
    /// Contractual closing fixing immediately before the first Yang–Zhang target bar.
    /// Resolved exactly in the same close series as the target bars.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "Option<finstack_quant_core::wire::DateWire>")]
    pub previous_close_date: Option<Date>,
    /// Pay/receive variance
    pub side: PayReceive,
    /// Domestic currency discount curve ID
    pub domestic_discount_curve_id: CurveId,
    /// Foreign currency discount curve ID
    pub foreign_discount_curve_id: CurveId,
    /// FX volatility surface ID
    pub vol_surface_id: CurveId,
    /// Day count convention for time calculations (defaults to ACT/365F).
    #[serde(default = "finstack_quant_valuations_core::serde_defaults::day_count_act365f")]
    #[builder(default = finstack_quant_core::dates::DayCount::Act365F)]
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
    /// Attributes for scenario selection and tagging
    pub attributes: Attributes,
    /// Held opening FX spot levels for scheduled close observations crossed during a horizon roll.
    #[serde(skip)]
    #[builder(skip)]
    pub(crate) theta_observations: Vec<(Date, f64)>,
}

finstack_quant_valuations_core::validate_on_deserialize!(FxVarianceSwap);

impl FxVarianceSwap {
    /// Validate static contract invariants shared by builders, JSON, and direct
    /// instrument pricing.
    pub fn validate(&self) -> Result<()> {
        if self.base_currency == self.quote_currency {
            return Err(finstack_quant_core::Error::Validation(
                "FxVarianceSwap base and quote currencies must differ".to_string(),
            ));
        }
        if self.notional.currency() != self.quote_currency
            || !self.notional.amount().is_finite()
            || self.notional.amount() <= 0.0
        {
            return Err(finstack_quant_core::Error::Validation(
                "FxVarianceSwap notional must be positive, finite, and in quote currency"
                    .to_string(),
            ));
        }
        if !self.strike_variance.is_finite() || self.strike_variance < 0.0 {
            return Err(finstack_quant_core::Error::Validation(
                "FxVarianceSwap strike_variance must be finite and non-negative".to_string(),
            ));
        }
        if self.start_date >= self.maturity {
            return Err(finstack_quant_core::Error::Validation(
                "FxVarianceSwap start_date must precede maturity".to_string(),
            ));
        }
        if self.observation_frequency.count() == 0 {
            return Err(finstack_quant_core::Error::Validation(
                "FxVarianceSwap observation frequency must be positive".to_string(),
            ));
        }
        if !self.trading_days_per_year.is_finite() || self.trading_days_per_year <= 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "FxVarianceSwap trading_days_per_year must be finite and positive, got {}",
                self.trading_days_per_year
            )));
        }
        Ok(())
    }

    /// Create a canonical example FX variance swap (EUR/USD, 1Y).
    pub fn example() -> finstack_quant_core::Result<Self> {
        FxVarianceSwap::builder()
            .id(InstrumentId::new("FXVAR-EURUSD-1Y"))
            .base_currency(Currency::EUR)
            .quote_currency(Currency::USD)
            .spot_id(PriceId::new("EURUSD"))
            .notional(Money::from((1_000_000_i64, Currency::USD)))
            .strike_variance(0.04)
            .start_date(time::macros::date!(2024 - 01 - 02))
            .maturity(time::macros::date!(2025 - 01 - 02))
            .observation_frequency(Tenor::daily())
            .base_calendar_id("TARGET2".into())
            .quote_calendar_id("USNY".into())
            .observation_business_day_convention(BusinessDayConvention::Following)
            .observation_end_of_month(false)
            .realized_var_method(RealizedVarMethod::CloseToClose)
            .side(PayReceive::Receive)
            .domestic_discount_curve_id(CurveId::new("USD-OIS"))
            .foreign_discount_curve_id(CurveId::new("EUR-OIS"))
            .vol_surface_id(CurveId::new("EURUSD-VOL"))
            .day_count(DayCount::Act365F)
            .attributes(Attributes::new())
            .build()
    }

    pub(crate) fn validate_as_of_with_dates(
        &self,
        context: &MarketContext,
        as_of: Date,
        final_observation: Date,
        settlement: Date,
    ) -> Result<()> {
        let dom = context.get_discount(self.domestic_discount_curve_id.as_str())?;
        let dom_base = dom.base_date();
        if as_of < dom_base {
            return Err(finstack_quant_core::Error::Validation(format!(
                "FxVarianceSwap valuation as_of date ({as_of}) precedes domestic curve base date ({dom_base})."
            )));
        }
        if as_of < final_observation {
            let for_curve = context.get_discount(self.foreign_discount_curve_id.as_str())?;
            let for_base = for_curve.base_date();
            if as_of < for_base {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "FxVarianceSwap valuation as_of date ({}) precedes curve base date (dom {}, for {}).",
                    as_of, dom_base, for_base
                )));
            }
        }
        if settlement < final_observation {
            return Err(finstack_quant_core::Error::Validation(format!(
                "FxVarianceSwap '{}' settlement date ({settlement}) precedes final observation ({final_observation})",
                self.id
            )));
        }
        Ok(())
    }

    /// Adjusted final observation/fixing date.
    pub fn final_observation_date(&self) -> Result<Date> {
        Ok(self
            .observation_dates()?
            .last()
            .copied()
            .unwrap_or(self.maturity))
    }

    /// Cash-settlement date, defaulting to the final adjusted observation.
    pub fn effective_settlement_date(&self) -> Result<Date> {
        Ok(self
            .settlement_date
            .unwrap_or(self.final_observation_date()?))
    }

    pub(crate) fn series_id(&self) -> String {
        if let Some(id) = &self.spot_id {
            id.to_string()
        } else {
            format!("{}{}", self.base_currency, self.quote_currency)
        }
    }

    pub(crate) fn close_series_or_pair_id(&self) -> String {
        self.close_series_id
            .clone()
            .unwrap_or_else(|| self.series_id())
    }

    pub(crate) fn spot_rate(&self, context: &MarketContext, as_of: Date) -> Result<f64> {
        if let Some(fx) = context.fx() {
            let rate = fx
                .rate(FxQuery::new(
                    self.base_currency,
                    self.quote_currency,
                    as_of,
                    finstack_quant_core::money::fx::FxConversionPolicy::CashflowDate,
                ))?
                .rate;
            return Ok(rate);
        }
        let spot_id = self.series_id();
        let scalar = context.get_price(&spot_id).map_err(|_| {
            finstack_quant_core::Error::Input(finstack_quant_core::InputError::NotFound {
                id: spot_id,
            })
        })?;
        Ok(finstack_quant_valuations_core::metrics::scalar_numeric_value(scalar))
    }

    /// Calculate payoff given realized variance.
    pub fn payoff(&self, realized_variance: f64) -> finstack_quant_core::Result<Money> {
        let variance_diff = realized_variance - self.strike_variance;
        Money::from_model_value(
            self.notional.amount() * variance_diff * self.side.sign(),
            self.notional.currency(),
        )
    }

    /// Get observation dates based on frequency.
    ///
    /// # Weekday-Aware Daily Observations
    ///
    /// For day-tenor observations, dates advance in business-day steps. The
    /// calendar is read from `attributes.meta["observation_calendar_id"]`
    /// (or `calendar_id`) and defaults to weekends-only. Non-business start
    /// and maturity dates adjust following and preceding, respectively.
    /// This is consistent with:
    /// - Market data availability (FX spot rates published on weekdays)
    /// - Annualization factor of 252 (trading days per year)
    ///
    /// For other frequencies (weekly, monthly), contractual calendar dates are included and
    /// the caller should ensure alignment with market data.
    pub fn observation_dates(&self) -> Result<Vec<Date>> {
        pricer::observation_dates(self)
    }

    /// Calculate annualization factor based on observation frequency.
    ///
    /// # Daily Observations
    ///
    /// For daily observations, returns 252 (standard trading days per year).
    /// This is consistent with `observation_dates()` which skips weekends.
    ///
    /// # Other Frequencies
    ///
    /// | Frequency | Factor |
    /// |-----------|--------|
    /// | Monthly   | 12     |
    /// | Quarterly | 4      |
    /// | Semi-annual | 2    |
    /// | Annual    | 1      |
    /// | Weekly    | 52     |
    /// | Bi-weekly | 26     |
    pub fn annualization_factor(&self) -> f64 {
        pricer::annualization_factor(self)
    }

    /// Fraction of contractual samples already observed: return intervals
    /// for close-to-close and Yang-Zhang, independent bars for Parkinson,
    /// Garman-Klass and Rogers-Satchell. Yang-Zhang excludes its anchor bar.
    ///
    /// # Arguments
    ///
    /// * `as_of` - Valuation date; observations on this date are included.
    pub fn realized_fraction_by_observations(&self, as_of: Date) -> Result<f64> {
        pricer::realized_fraction_by_observations(self, as_of)
    }

    /// Calculate partial realized variance for the elapsed period, returning `None`
    /// before the elected estimator reaches its minimum required sample count.
    ///
    /// # Arguments
    ///
    /// * `market` - Market context holding exact historical fixings or OHLC bars.
    /// * `as_of` - Valuation date; observations on or before `as_of` count as completed.
    ///
    /// # Returns
    ///
    /// Annualized realized variance on completed contractual samples, or `None` when the
    /// swap has fewer completed observations than the estimator requires.
    ///
    /// # Errors
    ///
    /// Returns an error if required historical series or exact fixings are missing or invalid.
    pub fn partial_realized_variance(
        &self,
        market: &MarketContext,
        as_of: Date,
    ) -> Result<Option<f64>> {
        pricer::partial_realized_variance(self, market, as_of)
    }

    /// Expected annualized variance of the still-unfixed return samples.
    /// Uses the same Gaussian projection and annualization convention as PV,
    /// including a known partial return since the most recent fixing. Returns
    /// `None` once the final observation is fixed; unsupported OHLC forecasts
    /// return a validation error before that date.
    ///
    /// # Arguments
    ///
    /// * `market` - FX spot, exact historical fixings, domestic and foreign
    ///   discount curves, and the strike-smile surface used for replication.
    /// * `as_of` - Valuation date, which must not precede the curves' base dates.
    ///
    /// # Returns
    ///
    /// Annualized forward variance over still-unfixed return intervals, or `None` when all
    /// scheduled observations are complete.
    pub fn remaining_forward_variance(
        &self,
        market: &MarketContext,
        as_of: Date,
    ) -> Result<Option<f64>> {
        pricer::remaining_forward_variance(self, market, as_of)
    }
}

impl Instrument for FxVarianceSwap {
    fn includes_valuation_date_cashflows(&self) -> bool {
        true
    }
    impl_instrument_base!(
        finstack_quant_valuations_core::pricer::InstrumentType::FxVarianceSwap,
        crate::FX
    );

    fn validate_invariants(&self) -> Result<()> {
        self.validate()
    }

    fn expiry(&self) -> Option<Date> {
        self.effective_settlement_date().ok()
    }

    fn theta_observed_state(
        &self,
        market: &MarketContext,
        as_of: Date,
        rolled_date: Date,
        _model: finstack_quant_valuations_core::pricer::ModelKey,
    ) -> Result<Option<Box<dyn Instrument>>> {
        if self.realized_var_method.requires_ohlc() {
            return Ok(None);
        }
        let rolled_schedule = pricer::prepare_schedule(self, rolled_date)?;
        let close_id = self.close_series_or_pair_id();
        let series = market.get_series(&close_id).ok();
        let missing: Vec<Date> = rolled_schedule
            .completed_dates()
            .iter()
            .copied()
            .filter(|&date| {
                date >= as_of
                    && date <= rolled_date
                    && !self.theta_observations.iter().any(|&(d, _)| d == date)
                    && series.is_none_or(|s| s.get_value_exact(date).is_err())
            })
            .collect();
        if missing.is_empty() {
            return Ok(None);
        }
        let spot = self.spot_rate(market, as_of)?;
        let mut observed = self.clone();
        observed
            .theta_observations
            .extend(missing.into_iter().map(|date| (date, spot)));
        observed.theta_observations.sort_by_key(|(date, _)| *date);
        Ok(Some(Box::new(observed)))
    }

    fn market_dependencies(
        &self,
    ) -> finstack_quant_core::Result<finstack_quant_valuations_core::instruments::MarketDependencies>
    {
        let mut deps = finstack_quant_valuations_core::instruments::MarketDependencies::new();
        deps.add_discount_curve(self.domestic_discount_curve_id.clone());
        deps.add_discount_curve(self.foreign_discount_curve_id.clone());
        let underlying_id = self.spot_id.clone();
        if let Some(spot_id) = self.spot_id.as_deref() {
            deps.add_market_scalar_id(spot_id);
        }
        if self.realized_var_method.requires_ohlc() {
            for series_id in [
                self.open_series_id.as_deref(),
                self.high_series_id.as_deref(),
                self.low_series_id.as_deref(),
                self.close_series_id.as_deref(),
            ]
            .into_iter()
            .flatten()
            {
                deps.add_series_id(series_id);
            }
        } else {
            deps.add_series_id(self.close_series_or_pair_id());
        }
        deps.add_volatility_dependency(
            finstack_quant_valuations_core::instruments::VolatilityDependency::new(
                self.vol_surface_id.clone(),
                underlying_id,
                None,
            ),
        );
        deps.add_fx_pair(self.base_currency, self.quote_currency);
        Ok(deps)
    }

    #[tracing::instrument(
        name = "fx_variance_swap.base_value",
        level = "debug",
        skip(self, context),
        fields(inst_id = %self.id(), as_of = %as_of),
        err,
    )]
    fn base_value(&self, context: &MarketContext, as_of: Date) -> Result<Money> {
        pricer::compute_pv(self, context, as_of)
    }

    fn valuation_details(
        &self,
        market: &MarketContext,
        as_of: Date,
    ) -> Option<finstack_quant_valuations_core::results::ValuationDetails> {
        Some(crate::market_inputs::fx_valuation_details(
            market,
            self.base_currency,
            self.quote_currency,
            as_of,
            market.fx().is_none(),
        ))
    }

    finstack_quant_valuations_core::impl_focused_pricing_overrides!();
}

// FxVarianceSwap uses both domestic and foreign curves for forward construction
impl finstack_quant_cashflows::CashflowScheduleSource for FxVarianceSwap {
    fn notional(&self) -> finstack_quant_core::Result<Option<Money>> {
        Ok(Some(self.notional))
    }

    fn raw_cashflow_schedule(
        &self,
        _context: &MarketContext,
        _as_of: Date,
    ) -> Result<finstack_quant_cashflows::builder::CashFlowSchedule> {
        finstack_quant_cashflows::schedule_from_classified_flows(
            Vec::new(),
            self.day_count,
            finstack_quant_cashflows::ScheduleBuildOpts {
                notional_hint: self.notional()?,
                meta: finstack_quant_cashflows::builder::CashFlowMeta {
                    representation:
                        finstack_quant_cashflows::builder::CashflowRepresentation::Placeholder,
                    ..Default::default()
                },
            },
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use finstack_quant_core::dates::TenorUnit;
    use time::Month;

    fn date(year: i32, month: Month, day: u8) -> Date {
        Date::from_calendar_date(year, month, day).expect("valid test date")
    }

    #[test]
    fn test_fx_variance_swap_curve_dependencies_includes_both_curves() {
        let swap = FxVarianceSwap::example().expect("example");
        let deps = swap
            .market_dependencies()
            .expect("market_dependencies")
            .curves;

        // Should include both domestic and foreign discount curves
        assert_eq!(
            deps.discount_curves.len(),
            2,
            "FxVarianceSwap should depend on both domestic and foreign curves"
        );
        assert!(
            deps.discount_curves.iter().any(|c| c.as_str() == "USD-OIS"),
            "Should include domestic curve"
        );
        assert!(
            deps.discount_curves.iter().any(|c| c.as_str() == "EUR-OIS"),
            "Should include foreign curve"
        );
    }

    #[test]
    fn test_fx_variance_swap_daily_observations_skip_weekends() {
        // Create a swap with daily observations over 1 week
        // Monday 2025-01-06 to Friday 2025-01-10 = 5 weekdays
        let swap = FxVarianceSwap::builder()
            .id(InstrumentId::new("TEST-VARSWAP"))
            .base_currency(Currency::EUR)
            .quote_currency(Currency::USD)
            .notional(Money::from((100_000_i64, Currency::USD)))
            .strike_variance(0.01)
            .start_date(date(2025, Month::January, 6)) // Monday
            .maturity(date(2025, Month::January, 10)) // Friday
            .observation_frequency(Tenor::new(1, TenorUnit::Days).expect("valid tenor fixture"))
            .base_calendar_id("TARGET2".into())
            .quote_calendar_id("USNY".into())
            .realized_var_method(RealizedVarMethod::CloseToClose)
            .side(PayReceive::Receive)
            .domestic_discount_curve_id(CurveId::new("USD-OIS"))
            .foreign_discount_curve_id(CurveId::new("EUR-OIS"))
            .vol_surface_id(CurveId::new("EURUSD-VOL"))
            .day_count(DayCount::Act365F)
            .attributes(Attributes::new())
            .build()
            .expect("should build");

        let dates = swap.observation_dates().expect("observation schedule");

        // Should be exactly 5 weekdays (Mon-Fri)
        assert_eq!(
            dates.len(),
            5,
            "Should have 5 weekday observations: {:?}",
            dates
        );

        // Verify no weekends
        for d in &dates {
            assert!(
                d.weekday() != time::Weekday::Saturday && d.weekday() != time::Weekday::Sunday,
                "Should not include weekend: {:?}",
                d
            );
        }
    }

    #[test]
    fn test_fx_variance_swap_annualization_consistency() {
        // Create a swap with daily observations
        let swap = FxVarianceSwap::builder()
            .id(InstrumentId::new("TEST-VARSWAP"))
            .base_currency(Currency::EUR)
            .quote_currency(Currency::USD)
            .notional(Money::from((100_000_i64, Currency::USD)))
            .strike_variance(0.01)
            .start_date(date(2025, Month::January, 2))
            .maturity(date(2025, Month::December, 31))
            .observation_frequency(Tenor::new(1, TenorUnit::Days).expect("valid tenor fixture"))
            .base_calendar_id("TARGET2".into())
            .quote_calendar_id("USNY".into())
            .realized_var_method(RealizedVarMethod::CloseToClose)
            .side(PayReceive::Receive)
            .domestic_discount_curve_id(CurveId::new("USD-OIS"))
            .foreign_discount_curve_id(CurveId::new("EUR-OIS"))
            .vol_surface_id(CurveId::new("EURUSD-VOL"))
            .day_count(DayCount::Act365F)
            .attributes(Attributes::new())
            .build()
            .expect("should build");

        let dates = swap.observation_dates().expect("observation schedule");
        let annualization = swap.annualization_factor();

        // Daily observations should use 252 annualization
        assert_eq!(annualization, 252.0);

        // A joint TARGET2/USNY schedule is smaller than the 252-day
        // annualization convention because either market's holidays are excluded.
        assert!(
            dates.len() >= 240 && dates.len() <= 252,
            "Daily joint-calendar observations should be plausible: got {}",
            dates.len()
        );
    }

    #[test]
    fn test_fx_variance_swap_weekly_observations_include_all_dates() {
        // Weekly observations should NOT skip weekends (week boundaries may fall on any day)
        let swap = FxVarianceSwap::builder()
            .id(InstrumentId::new("TEST-VARSWAP"))
            .base_currency(Currency::EUR)
            .quote_currency(Currency::USD)
            .notional(Money::from((100_000_i64, Currency::USD)))
            .strike_variance(0.01)
            .start_date(date(2025, Month::January, 4)) // Saturday
            .maturity(date(2025, Month::January, 25)) // Saturday
            .observation_frequency(Tenor::new(1, TenorUnit::Weeks).expect("valid tenor fixture"))
            .base_calendar_id("TARGET2".into())
            .quote_calendar_id("USNY".into())
            .realized_var_method(RealizedVarMethod::CloseToClose)
            .side(PayReceive::Receive)
            .domestic_discount_curve_id(CurveId::new("USD-OIS"))
            .foreign_discount_curve_id(CurveId::new("EUR-OIS"))
            .vol_surface_id(CurveId::new("EURUSD-VOL"))
            .day_count(DayCount::Act365F)
            .attributes(Attributes::new())
            .build()
            .expect("should build");

        let dates = swap.observation_dates().expect("observation schedule");
        let annualization = swap.annualization_factor();

        // Weekly should use 52 annualization
        assert_eq!(annualization, 52.0);

        // Weekly observations: Jan 4, 11, 18, 25 = 4 dates
        assert_eq!(dates.len(), 4, "Weekly over 3 weeks should have 4 dates");
    }

    #[test]
    fn test_fx_variance_swap_realized_fraction_monotonic() {
        let swap = FxVarianceSwap::example().expect("example");

        let start_frac = swap
            .realized_fraction_by_observations(swap.start_date)
            .expect("start fraction");
        let mid_date = swap.start_date + time::Duration::days(90);
        let mid_frac = swap
            .realized_fraction_by_observations(mid_date)
            .expect("mid fraction");
        let end_frac = swap
            .realized_fraction_by_observations(swap.maturity)
            .expect("end fraction");

        assert_eq!(start_frac, 0.0, "Should be 0 at start");
        assert!(
            mid_frac > 0.0 && mid_frac < 1.0,
            "Should be between 0 and 1 mid-way"
        );
        assert_eq!(end_frac, 1.0, "Should be 1 at maturity");
        assert!(
            mid_frac > start_frac && end_frac > mid_frac,
            "Realized fraction should be monotonically increasing"
        );
    }
}
