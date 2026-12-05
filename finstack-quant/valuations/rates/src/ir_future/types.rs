//! Interest Rate Future types and implementation.
//!
//! # Convexity Adjustment
//!
//! Interest rate futures (e.g., Eurodollar, SOFR futures) are margined daily,
//! creating a convexity bias between futures rates and forward rates. This
//! adjustment accounts for the correlation between rates and present values.
//!
//! ## When to Apply
//!
//! - **Short-dated contracts (< 1Y)**: Convexity adjustment is typically negligible
//!   (< 1bp) and can often be ignored
//! - **Medium-dated contracts (1-5Y)**: Adjustment is material (1-10bp) and should
//!   be included for pricing and curve building
//! - **Long-dated contracts (> 5Y)**: Adjustment can be significant (10-50bp+) and
//!   is essential for accurate pricing
//!
//! ## Methods
//!
//! 1. **Fixed adjustment**: Set `convexity_adjustment` in [`FutureContractSpecs`] to
//!    a pre-computed value (e.g., from broker quotes or historical analysis)
//! 2. **Model-based**: Provide a `vol_surface_id` to compute the adjustment using
//!    the Hull-White zero-mean-reversion approximation. See
//!    [`InterestRateFuture::calculate_convexity_adjusted_rate`] for the exact
//!    formula and references; in short the adjustment depends on the underlying
//!    period endpoints `[T_start, T_end]`, not the fixing date.
//!
//! For STIR futures on SOFR, adjustments are typically sourced from broker screens
//! or implied from listed options.
// Params-based constructor removed; build via builder instead.
use finstack_quant_core::dates::{Date, DateExt, DayCount, DayCountContext};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::surfaces::{VolQuoteType, VolSurfaceAxis};
use finstack_quant_core::money::Money;
use finstack_quant_core::types::Attributes;
use finstack_quant_core::types::{CurveId, IndexId, InstrumentId, Rate};
use finstack_quant_valuations_core::impl_instrument_base;
use finstack_quant_valuations_core::instruments::ListedFutureTerms;
use finstack_quant_valuations_core::instruments::MarketDependencies;
use time::macros::date;

use finstack_quant_cashflows::builder::FloatingLegCompounding;
use finstack_quant_valuations_core::instruments::Position;

/// Error for an IR future `compounding` outside the exchange reference-rate
/// methods (`simple`, `simple_average`, zero-lookback `compounded_in_arrears`).
fn unsupported_future_compounding(
    context: &str,
    compounding: &FloatingLegCompounding,
) -> finstack_quant_core::Error {
    finstack_quant_core::Error::Validation(format!(
        "{context} compounding = {compounding:?} is not an exchange reference-rate method; \
         use simple, simple_average or compounded_in_arrears with lookback_days = 0"
    ))
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct RateFutureProjection {
    pub(crate) rate: f64,
    pub(crate) parallel_forward_sensitivity: f64,
}

/// Interest Rate Future instrument.
///
/// Position size, multiplier, entry price and lifecycle dates live in the
/// shared [`ListedFutureTerms`]. `terms.multiplier` is the settlement-currency
/// value of one full price point per contract (`tick_value / tick_size`, e.g.
/// $2,500 for CME SR3), `terms.last_trading_date` is the last trading day and
/// `terms.settlement_date` is the date after which the position carries no
/// value (the last trading day for term-rate contracts, the reference-period
/// end for in-arrears overnight contracts).
#[derive(
    Clone,
    Debug,
    PartialEq,
    finstack_quant_valuations_macros::FinancialBuilder,
    serde::Serialize,
    serde::Deserialize,
)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields, remote = "Self")]
#[builder(validate = InterestRateFuture::validate)]
pub struct InterestRateFuture {
    /// Unique identifier
    pub id: InstrumentId,
    /// Standard listed position, multiplier, price and lifecycle terms.
    pub terms: ListedFutureTerms,
    /// Underlying rate fixing date.
    ///
    /// Defaults to `terms.last_trading_date` when omitted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "json-schema",
        schemars(with = "Option<finstack_quant_core::wire::DateWire>")
    )]
    pub fixing_date: Option<Date>,
    /// Rate period start date.
    ///
    /// Defaults to 2 calendar days after fixing date when omitted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "json-schema",
        schemars(with = "Option<finstack_quant_core::wire::DateWire>")
    )]
    pub period_start: Option<Date>,
    /// Rate period end date.
    ///
    /// Defaults to `period_start + contract_specs.delivery_months` months when omitted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "json-schema",
        schemars(with = "Option<finstack_quant_core::wire::DateWire>")
    )]
    pub period_end: Option<Date>,
    /// Day count convention
    pub day_count: DayCount,
    /// Contract specifications
    pub contract_specs: FutureContractSpecs,
    /// Discount curve identifier
    pub discount_curve_id: CurveId,
    /// Forward curve identifier
    pub forward_curve_id: CurveId,
    /// Reference-rate method defined by the exchange contract: `simple` (one
    /// term fixing, e.g. EURIBOR / 3M Term), `simple_average` (calendar-day
    /// weighted arithmetic average of overnight fixings, e.g. CME 1M SOFR /
    /// Fed Funds) or `compounded_in_arrears` with zero lookback (daily
    /// compounded overnight fixings, e.g. CME 3M SOFR). Other variants are
    /// rejected by validation.
    pub compounding: FloatingLegCompounding,
    /// Optional rate-index identity keying the historical fixing series.
    ///
    /// When omitted, historical fixings use `forward_curve_id`. Fixing series
    /// are looked up strictly as `FIXING:{id}` without alias fallback.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub index_id: Option<IndexId>,
    /// Optional overnight fixing calendar identifier.
    ///
    /// Required only when the contract currency has no registered standard
    /// overnight calendar. Otherwise the currency standard is used.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fixing_calendar_id: Option<finstack_quant_core::types::CalendarId>,
    /// Normal-rate volatility surface for automatic term-rate convexity only.
    /// Overnight automatic convexity instead requires explicit Hull-White
    /// mean reversion and short-rate sigma in `instrument_pricing_overrides.model_config`.
    pub vol_surface_id: Option<CurveId>,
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
}

finstack_quant_valuations_core::validate_on_deserialize!(InterestRateFuture);

/// Contract specifications for interest rate futures.
///
/// Encapsulates exchange-defined contract parameters and optional convexity
/// adjustment for pricing.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct FutureContractSpecs {
    /// Face value of one contract in currency units (e.g., $1,000,000 for
    /// Eurodollar/SOFR futures)
    pub face_value: f64,
    /// Tick size in price points (e.g., 0.0025 = 0.25bp for SOFR futures)
    pub tick_size: f64,
    /// Number of delivery months (e.g., 3 for quarterly contracts)
    pub delivery_months: u8,
    /// Optional pre-computed convexity adjustment (in rate terms).
    ///
    /// # Usage
    ///
    /// - `Some(0.0)`: Explicitly disable model-based adjustment (strict mode)
    /// - `Some(x)`: Use fixed adjustment of `x` (e.g., from broker quote)
    /// - `None`: Term futures use `vol_surface_id`; overnight futures use explicit
    ///   `hw1f_mean_reversion` and `hw1f_sigma` in instrument model configuration.
    ///
    /// # Market Practice
    ///
    /// For calibration, use `Some(0.0)` and let the curve fitting process
    /// implicitly absorb the convexity. For pricing with a pre-built curve,
    /// either:
    /// - Use a fixed adjustment from broker/vendor data
    /// - Provide a volatility surface for model-based calculation
    pub convexity_adjustment: Option<f64>,
}

impl FutureContractSpecs {
    /// Standard CME 3-month SOFR future (`CME:SR3`) contract specifications.
    ///
    /// These are exchange-defined, well-known constants and mirror the
    /// `CME:SR3` entry in the embedded IR-future conventions registry. They are
    /// hardcoded here so that [`FutureContractSpecs::default`] is infallible and
    /// can never panic — a `Default` impl must always succeed.
    pub const CME_SR3: FutureContractSpecs = FutureContractSpecs {
        face_value: 1_000_000.0,
        tick_size: 0.0025,
        delivery_months: 3,
        convexity_adjustment: None,
    };

    fn validate(&self, context: &str) -> finstack_quant_core::Result<()> {
        for (field, value) in [
            ("face_value", self.face_value),
            ("tick_size", self.tick_size),
        ] {
            if !value.is_finite() || value <= 0.0 {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "{context} {field} must be positive and finite"
                )));
            }
        }
        if self.delivery_months == 0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "{context} delivery_months must be positive"
            )));
        }
        if self
            .convexity_adjustment
            .is_some_and(|adjustment| !adjustment.is_finite())
        {
            return Err(finstack_quant_core::Error::Validation(format!(
                "{context} convexity_adjustment must be finite"
            )));
        }
        Ok(())
    }
}

impl Default for FutureContractSpecs {
    /// Returns the standard CME 3-month SOFR future ([`FutureContractSpecs::CME_SR3`]).
    ///
    /// This is infallible: it returns hardcoded exchange constants rather than
    /// looking them up in a registry, so it cannot panic.
    fn default() -> Self {
        Self::CME_SR3
    }
}

impl InterestRateFuture {
    /// Validate contract scaling, dates, quotes, and convexity inputs.
    pub fn validate(&self) -> finstack_quant_core::Result<()> {
        let context = format!("IR future '{}'", self.id.as_str());
        self.terms.validate()?;
        self.contract_specs.validate(&context)?;
        let (fixing, period_start, period_end) = self.resolve_dates()?;
        match self.compounding {
            FloatingLegCompounding::Simple if period_start < fixing => {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "{context} term-rate period_start cannot precede fixing_date"
                )));
            }
            FloatingLegCompounding::SimpleAverage
            | FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 }
                if fixing < period_start || fixing > period_end =>
            {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "{context} overnight final fixing date must lie within the reference period"
                )));
            }
            FloatingLegCompounding::Simple
            | FloatingLegCompounding::SimpleAverage
            | FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 } => {}
            other => return Err(unsupported_future_compounding(&context, &other)),
        }
        if period_end <= period_start {
            return Err(finstack_quant_core::Error::Validation(format!(
                "{context} period_end must follow period_start"
            )));
        }
        if self.discount_curve_id.as_str().trim().is_empty()
            || self.forward_curve_id.as_str().trim().is_empty()
        {
            return Err(finstack_quant_core::Error::Validation(format!(
                "{context} curve identifiers cannot be empty"
            )));
        }
        if self
            .index_id
            .as_ref()
            .is_some_and(|id| id.as_str().trim().is_empty())
        {
            return Err(finstack_quant_core::Error::Validation(format!(
                "{context} index_id cannot be empty"
            )));
        }
        if self
            .fixing_calendar_id
            .as_ref()
            .is_some_and(|id| id.trim().is_empty())
        {
            return Err(finstack_quant_core::Error::Validation(format!(
                "{context} fixing_calendar_id cannot be blank"
            )));
        }
        if self
            .vol_surface_id
            .as_ref()
            .is_some_and(|id| id.as_str().trim().is_empty())
        {
            return Err(finstack_quant_core::Error::Validation(format!(
                "{context} vol_surface_id cannot be empty"
            )));
        }
        Ok(())
    }

    /// Resolve the fixing, reference-period start, and reference-period end dates.
    ///
    /// # Errors
    ///
    /// Returns an invalid-date-range error when the resolved end is not after
    /// the resolved start.
    pub fn resolve_dates(&self) -> finstack_quant_core::Result<(Date, Date, Date)> {
        let fixing = self.fixing_date.unwrap_or(self.terms.last_trading_date);
        let period_start = self
            .period_start
            .unwrap_or(fixing + time::Duration::days(2));
        let period_end = if let Some(end) = self.period_end {
            end
        } else {
            period_start.add_months(self.contract_specs.delivery_months as i32)?
        };
        if period_end <= period_start {
            return Err(finstack_quant_core::InputError::InvalidDateRange.into());
        }
        Ok((fixing, period_start, period_end))
    }

    // Note: use the builder (FinancialBuilder) for construction.

    /// Create a canonical example 3M Eurodollar-style interest rate future.
    pub fn example() -> finstack_quant_core::Result<Self> {
        use finstack_quant_core::currency::Currency;
        InterestRateFuture::builder()
            .id(InstrumentId::new("IRF-ED-3M-MAR25"))
            .terms(ListedFutureTerms::new(
                1.0,
                2_500.0,
                Currency::USD,
                95.50,
                date!(2025 - 03 - 17),
                date!(2025 - 03 - 17),
                Position::Long,
            )?)
            .fixing_date_opt(Some(date!(2025 - 03 - 17)))
            .period_start_opt(Some(date!(2025 - 03 - 19)))
            .period_end_opt(Some(date!(2025 - 06 - 18)))
            .day_count(finstack_quant_core::dates::DayCount::Act360)
            .contract_specs(FutureContractSpecs {
                convexity_adjustment: Some(0.0), // Strict mode requires explicit adjustment or vol surface
                ..FutureContractSpecs::default()
            })
            .discount_curve_id(CurveId::new("USD-OIS"))
            .forward_curve_id(CurveId::new("USD-SOFR-3M"))
            .compounding(FloatingLegCompounding::Simple)
            .attributes(Attributes::new())
            .build()
    }

    /// Get the rate implied by the entry price `terms.entry_price`.
    ///
    /// Interest rate futures quote as 100 minus the rate, i.e., a price of 97.50
    /// implies a 2.50% rate.
    ///
    /// # Errors
    ///
    /// Returns an error when the entry price produces a non-finite rate.
    pub fn implied_rate(&self) -> finstack_quant_core::Result<Rate> {
        Rate::from_percent(100.0 - self.terms.entry_price)
    }

    fn resolved_index_id(&self) -> &str {
        self.index_id
            .as_ref()
            .map_or(self.forward_curve_id.as_str(), IndexId::as_str)
    }

    /// Calculate the exchange-defined settlement rate over the reference period.
    ///
    /// Historical observations strictly before the valuation date are read from
    /// the canonical fixing series. Future and same-day observations are projected
    /// from the configured forward curve.
    ///
    /// # Arguments
    ///
    /// * `market` - Market context containing the forward curve and any required
    ///   `FIXING:{index}` historical series.
    /// * `as_of` - Valuation date separating published fixings from projected
    ///   observations; valuation is assumed to occur before the same-day fixing.
    pub fn model_settlement_rate(
        &self,
        market: &MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<f64> {
        Ok(self.rate_projection(market, as_of)?.rate)
    }

    /// Return the raw annualized decimal index rates projected for this contract.
    /// Overnight contracts return each distinct contractual observation; realized
    /// rates and the futures convexity adjustment are excluded.
    ///
    /// # Arguments
    ///
    /// * `market` - Market snapshot supplying the contract projection curve and any historical fixings.
    /// * `as_of` - Valuation date. Observations strictly before this date are realized.
    pub fn projected_index_rates(
        &self,
        market: &MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<Vec<(Date, f64)>> {
        let mut rates = Vec::new();
        self.project_rates(market, as_of, |date, rate| rates.push((date, rate)))?;
        Ok(rates)
    }

    pub(crate) fn rate_projection(
        &self,
        context: &MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<RateFutureProjection> {
        self.project_rates(context, as_of, |_, _| {})
    }

    fn project_rates(
        &self,
        context: &MarketContext,
        as_of: Date,
        mut record: impl FnMut(Date, f64),
    ) -> finstack_quant_core::Result<RateFutureProjection> {
        use crate::overnight::{
            OvernightArithmeticProjectionInput, project_arithmetic_overnight_rate,
        };
        use finstack_quant_cashflows::builder::FloatingLegCompounding;
        use finstack_quant_valuations_core::instruments::pricing::overnight::{
            OvernightCouponProjectionInput, project_overnight_coupon,
            resolve_overnight_fixing_calendar,
        };

        let (fixing_date, period_start, period_end) = self.resolve_dates()?;
        context.validate_projection_index(
            &self.forward_curve_id,
            &IndexId::new(self.resolved_index_id()),
        )?;
        let fwd = crate::swap_legs::ResolvedProjectionCurve::resolve(
            context,
            &self.forward_curve_id,
            &self.discount_curve_id,
        )?;
        let fixing_id = self.resolved_index_id();
        let fixings = crate::swap_legs::optional_fixing_series(context, fixing_id)?;

        match self.compounding {
            FloatingLegCompounding::Simple => {
                if let Some(rate) = finstack_quant_cashflows::builder::observed_index_fixing(
                    fixing_date,
                    fixings,
                    fixing_id,
                    as_of,
                    context.get_fixing_published(fixing_id, as_of),
                )? {
                    Ok(RateFutureProjection {
                        rate,
                        parallel_forward_sensitivity: 0.0,
                    })
                } else {
                    let rate = fwd.rate_between_dates(
                        period_start,
                        period_end,
                        self.day_count.year_fraction(
                            period_start,
                            period_end,
                            DayCountContext::default(),
                        )?,
                    )?;
                    record(fixing_date, rate);
                    Ok(RateFutureProjection {
                        rate,
                        parallel_forward_sensitivity: 1.0,
                    })
                }
            }
            FloatingLegCompounding::SimpleAverage => {
                let calendar = resolve_overnight_fixing_calendar(
                    self.fixing_calendar_id.as_deref(),
                    self.terms.currency,
                    &format!("IR future '{}'", self.id),
                )?;
                let projection =
                    project_arithmetic_overnight_rate(OvernightArithmeticProjectionInput {
                        published_today: context
                            .get_fixing_published(self.resolved_index_id(), as_of),
                        curve: fwd.as_overnight(),
                        fixings,
                        fixing_id,
                        as_of,
                        accrual_start: period_start,
                        accrual_end: period_end,
                        end_is_termination_date: None,
                        day_count: self.day_count,
                        fixing_calendar: calendar,
                    })?;
                for observation in &projection.observation_exposures {
                    if observation.observation_start >= as_of {
                        record(observation.observation_start, observation.projected_rate);
                    }
                }
                Ok(RateFutureProjection {
                    rate: projection.rate,
                    parallel_forward_sensitivity: projection.parallel_forward_sensitivity,
                })
            }
            compounding @ FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 } => {
                let calendar = resolve_overnight_fixing_calendar(
                    self.fixing_calendar_id.as_deref(),
                    self.terms.currency,
                    &format!("IR future '{}'", self.id),
                )?;
                let projection = project_overnight_coupon(OvernightCouponProjectionInput {
                    published_today: context.get_fixing_published(self.resolved_index_id(), as_of),
                    curve: fwd.as_overnight(),
                    fixings,
                    fixing_id,
                    as_of,
                    accrual_start: period_start,
                    accrual_end: period_end,
                    end_is_termination_date: None,
                    day_count: self.day_count,
                    coupon_frequency: None,
                    coupon_period: (period_start, period_end),
                    compounding: &compounding,
                    fixing_calendar: calendar,
                    compounded_spread: 0.0,
                    need_observation_exposures: true,
                })?;
                for observation in &projection.observation_exposures {
                    if observation.observation_start >= as_of {
                        record(observation.observation_start, observation.projected_rate);
                    }
                }
                Ok(RateFutureProjection {
                    rate: projection.rate,
                    parallel_forward_sensitivity: projection.parallel_forward_sensitivity,
                })
            }
            other => Err(unsupported_future_compounding(
                &format!("IR future '{}'", self.id.as_str()),
                &other,
            )),
        }
    }

    /// Convexity adjustment applied to the model forward rate.
    pub(crate) fn convexity_adjustment(
        &self,
        context: &MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<f64> {
        let projection = self.rate_projection(context, as_of)?;
        self.convexity_adjustment_for(context, as_of, &projection)
    }

    /// Convexity adjustment for the already-computed rate `projection`.
    fn convexity_adjustment_for(
        &self,
        context: &MarketContext,
        as_of: Date,
        projection: &RateFutureProjection,
    ) -> finstack_quant_core::Result<f64> {
        use finstack_quant_core::dates::DayCountContext;
        let (_fixing_date, period_start, period_end) = self.resolve_dates()?;
        if projection.parallel_forward_sensitivity == 0.0 {
            return Ok(0.0);
        }
        if let Some(adjustment) = self.contract_specs.convexity_adjustment {
            return Ok(adjustment * projection.parallel_forward_sensitivity);
        }
        if !matches!(self.compounding, FloatingLegCompounding::Simple) {
            return self.overnight_convexity_adjustment(context, as_of, projection.rate);
        }
        let fwd = context.get_forward(&self.forward_curve_id)?;
        let fwd_day_count = fwd.day_count();
        let t_start = if period_start <= as_of {
            0.0
        } else {
            fwd_day_count.year_fraction(as_of, period_start, DayCountContext::default())?
        };
        let t_end = if period_end <= as_of {
            t_start
        } else {
            fwd_day_count
                .year_fraction(as_of, period_end, DayCountContext::default())?
                .max(t_start)
        };
        let adjustment =
            self.calculate_convexity_adjusted_rate(context, projection.rate, t_start, t_end)?
                - projection.rate;
        Ok(adjustment * projection.parallel_forward_sensitivity)
    }

    /// Exact Gaussian moments of the daily HW bond-ratio factors. The
    /// deterministic index/discount basis is retained in each projected factor.
    fn overnight_convexity_adjustment(
        &self,
        context: &MarketContext,
        as_of: Date,
        projected_rate: f64,
    ) -> finstack_quant_core::Result<f64> {
        use crate::overnight::{
            OvernightArithmeticProjectionInput, project_arithmetic_overnight_rate,
        };
        use finstack_quant_models::rates::hull_white::{HullWhiteParams, hw_b};
        use finstack_quant_valuations_core::instruments::pricing::overnight::{
            OvernightCouponProjectionInput, project_overnight_coupon,
            resolve_overnight_fixing_calendar,
        };
        let config = &self.instrument_pricing_overrides.model_config;
        let (kappa, sigma) = match (config.hw1f_mean_reversion, config.hw1f_sigma) {
            (Some(kappa), Some(sigma)) if config.hw1f_sigma_schedule.is_none() => (kappa, sigma),
            _ => return Err(finstack_quant_core::Error::Validation(
                "Overnight futures automatic convexity requires explicit hw1f_mean_reversion and hw1f_sigma; volatility surfaces and sigma schedules are not short-rate parameter pairs".into())),
        };
        let model = HullWhiteParams::constant(kappa, sigma)?;
        let (_, start, end) = self.resolve_dates()?;
        let tau = self
            .day_count
            .year_fraction(start, end, DayCountContext::default())?;
        let forward = crate::swap_legs::ResolvedProjectionCurve::resolve(
            context,
            &self.forward_curve_id,
            &self.discount_curve_id,
        )?;
        let calendar = resolve_overnight_fixing_calendar(
            self.fixing_calendar_id.as_deref(),
            self.terms.currency,
            "IR future",
        )?;
        let fixings = crate::swap_legs::optional_fixing_series(context, self.resolved_index_id())?;
        let observation_exposures = match self.compounding {
            FloatingLegCompounding::SimpleAverage => {
                project_arithmetic_overnight_rate(OvernightArithmeticProjectionInput {
                    published_today: context.get_fixing_published(self.resolved_index_id(), as_of),
                    curve: forward.as_overnight(),
                    fixings,
                    fixing_id: self.resolved_index_id(),
                    as_of,
                    accrual_start: start,
                    accrual_end: end,
                    end_is_termination_date: None,
                    day_count: self.day_count,
                    fixing_calendar: calendar,
                })?
                .observation_exposures
            }
            compounding @ FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 } => {
                project_overnight_coupon(OvernightCouponProjectionInput {
                    published_today: context.get_fixing_published(self.resolved_index_id(), as_of),
                    curve: forward.as_overnight(),
                    fixings,
                    fixing_id: self.resolved_index_id(),
                    as_of,
                    accrual_start: start,
                    accrual_end: end,
                    end_is_termination_date: None,
                    day_count: self.day_count,
                    coupon_frequency: None,
                    coupon_period: (start, end),
                    compounding: &compounding,
                    fixing_calendar: calendar,
                    compounded_spread: 0.0,
                    need_observation_exposures: true,
                })?
                .observation_exposures
            }
            ref other => {
                return Err(unsupported_future_compounding(
                    &format!("IR future '{}'", self.id.as_str()),
                    other,
                ));
            }
        };
        let mut log_moment = 0.0;
        let mut previous = Vec::<(f64, f64)>::new();
        let mut arithmetic_adjustment = 0.0;
        for observation in observation_exposures
            .iter()
            .filter(|o| o.observation_start >= as_of)
        {
            let t = DayCount::Act365F.year_fraction(
                as_of,
                observation.observation_start,
                DayCountContext::default(),
            )?;
            let u = DayCount::Act365F.year_fraction(
                as_of,
                observation.observation_end,
                DayCountContext::default(),
            )?;
            let b = hw_b(kappa, t, u);
            let variance = model.state_variance(t)?;
            let cov_integral = 0.5 * sigma * sigma * hw_b(kappa, 0.0, t).powi(2);
            // c is the deterministic shift in 1/P(t,u); another half of
            // its Gaussian variance appears when taking the Q expectation.
            let marginal_exponent = b * cov_integral + b * b * variance;
            log_moment += marginal_exponent;
            for &(earlier, loading) in &previous {
                log_moment += b * loading * model.state_covariance(t, earlier)?;
            }
            previous.push((t, b));
            let factor = 1.0 + observation.projected_rate * observation.rate_accrual_year_fraction;
            arithmetic_adjustment +=
                factor * marginal_exponent.exp_m1() * observation.factor_accrual_year_fraction
                    / observation.rate_accrual_year_fraction
                    / tau;
        }
        let adjustment = match self.compounding {
            FloatingLegCompounding::SimpleAverage => arithmetic_adjustment,
            _ => (1.0 + projected_rate * tau) * log_moment.exp_m1() / tau,
        };
        if !adjustment.is_finite() {
            return Err(finstack_quant_core::Error::Validation(
                "Overnight futures convexity overflow".into(),
            ));
        }
        Ok(adjustment)
    }

    /// Return the live quote, model price, or official final settlement price.
    ///
    /// Live contracts use `terms.quoted_price` when supplied and otherwise
    /// [`Self::fair_price`]; after `terms.last_trading_date` the official
    /// `terms.settlement_price` is required.
    ///
    /// # Arguments
    ///
    /// * `market` - Market context containing the projection, discount, fixing, and volatility inputs.
    /// * `as_of` - Valuation date controlling live versus final-settlement state.
    pub fn mark_price(
        &self,
        market: &MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<f64> {
        self.validate()?;
        self.terms
            .resolve_mark(self.id.as_str(), as_of, || self.model_price(market, as_of))
    }

    /// Model futures price `100 × (1 − R − CA)` in price points, where `R` is
    /// the exchange-defined settlement rate over the reference period and
    /// `CA` the convexity adjustment.
    ///
    /// # Arguments
    ///
    /// * `market` - Market context containing the projection, discount, fixing, and volatility inputs.
    /// * `as_of` - Valuation date separating published fixings from projected observations.
    pub fn fair_price(
        &self,
        market: &MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<f64> {
        self.validate()?;
        self.model_price(market, as_of)
    }

    /// [`Self::fair_price`] for an already-validated contract.
    fn model_price(&self, market: &MarketContext, as_of: Date) -> finstack_quant_core::Result<f64> {
        // The discount curve is a declared market dependency even though the
        // daily-margined price does not discount.
        let _disc = market.get_discounting(&self.discount_curve_id)?;
        let projection = self.rate_projection(market, as_of)?;
        let effective_adjustment = self.convexity_adjustment_for(market, as_of, &projection)?;
        Ok(100.0 * (1.0 - projection.rate - effective_adjustment))
    }

    /// Calculates the raw present value of the interest rate future (f64).
    ///
    /// PV = sign × contracts × multiplier × (mark − entry_price), and zero
    /// after `terms.settlement_date`.
    ///
    /// # Day Count Conventions
    ///
    /// This method intentionally uses two different day count bases:
    /// - **Forward curve projection**: Uses the forward curve's own day count to compute
    ///   time-to-fixing and forward rate period. This ensures consistency with how the
    ///   curve was bootstrapped.
    /// - **Accrual calculation**: Uses the instrument's day count (`self.day_count`) for
    ///   the accrual period `tau`. This matches the contract's settlement convention.
    ///
    /// This is standard market practice: curves are interpolated in their native basis,
    /// while cashflow accruals use the instrument's contractual basis.
    ///
    /// # No Discounting
    ///
    /// Futures are marked-to-market daily with variation margin, so no discounting is
    /// applied. The PV represents the current mark-to-market gain/loss versus the
    /// entry price.
    ///
    /// # Arguments
    ///
    /// * `market` - Market context containing the projection, discount, fixing, and volatility inputs.
    /// * `as_of` - Valuation date controlling the contract lifecycle.
    pub fn npv_raw(&self, market: &MarketContext, as_of: Date) -> finstack_quant_core::Result<f64> {
        self.validate()?;
        self.terms
            .npv_from_model_price(self.id.as_str(), as_of, || self.model_price(market, as_of))
    }

    /// Calculate convexity adjusted rate using volatility surface.
    ///
    /// Uses the Hull-White 1-factor model approximation in the zero-mean-reversion
    /// limit (a → 0):
    /// ```text
    /// Convexity Adjustment ≈ 0.5 × σ² × T_start × T_end
    /// ```
    ///
    /// This is Hull (10th ed., eq. 6.3) for the difference between futures-implied
    /// and forward rates of the underlying interest-rate period `[T_start, T_end]`.
    /// The convexity formula depends on the underlying period endpoints
    /// `(T_start, T_end)`, not the reset date `T_fixing`. The volatility used is
    /// sampled on the **same** time axis — at `T_start` — for consistency: a
    /// `T_fixing`-axis lookup mis-pairs the formula for SOFR-style
    /// backward-looking futures whose fixing date sits at the period end.
    /// Previous versions used `T_fixing × (T_fixing + τ)`, which silently
    /// embedded an error proportional to the reset lag (≈ 2 business days for
    /// IBOR, an entire accrual period for SOFR-style futures).
    ///
    /// The full HW formula is:
    /// ```text
    /// CA = σ² × B(0,T_start) × B(0,T_end), B(0,T) = (1 - exp(-aT)) / a
    /// ```
    /// which reduces to `0.5 σ² T_start T_end` as a → 0.
    ///
    /// # Arguments
    /// * `forward_rate` - The unadjusted forward rate from the curve
    /// * `t_start` - Time to period start in years
    /// * `t_end` - Time to period end in years (must be >= t_start)
    ///
    /// # Vol-axis consistency (audit item 8)
    ///
    /// The convexity formula `0.5·σ²·T_start·T_end` is built from the rate
    /// variance accumulated over the underlying interest-rate period, paired
    /// `(T_start, T_end)`. The vol used must be sampled on the **same**
    /// time axis. Sampling the surface at the fixing date is inconsistent: for
    /// SOFR-style backward-looking futures the fixing date sits at the *period
    /// end* (`T_fixing ≈ T_end`), so the surface lookup and the
    /// `(T_start, T_end)` formula disagree by an entire accrual period. The
    /// convexity adjustment accrues until the rate locks in at the period
    /// start, so the consistent expiry-axis value is `T_start`.
    ///
    /// # Volatility units (normal / Bachelier contract)
    ///
    /// `σ` in `0.5·σ²·T_start·T_end` is an **absolute (normal) rate vol** in
    /// decimal rate units per √year — e.g. `0.012` for 120 bp/yr. Feeding a
    /// lognormal (Black) vol such as `0.20` inflates the adjustment by
    /// `(σ_LN/σ_N)² ≈ (σ_LN/(σ_N))²` — typically hundreds×. A sanity bound
    /// supplements the required Normal quote metadata and Strike axis; it
    /// does not infer the convention from the volatility's magnitude. The bound
    /// rejects vols above `MAX_NORMAL_RATE_VOL` (5% absolute, ≈500 bp/yr):
    /// genuine normal rate vols sit far below it while lognormal quotes sit
    /// far above it.
    fn calculate_convexity_adjusted_rate(
        &self,
        context: &MarketContext,
        forward_rate: f64,
        t_start: f64,
        t_end: f64,
    ) -> finstack_quant_core::Result<f64> {
        /// Upper sanity bound for an absolute (normal) rate vol in decimal
        /// units per √year. 500 bp/yr is far beyond any observed G10/EM normal
        /// rate vol; values above it are almost certainly lognormal quotes.
        const MAX_NORMAL_RATE_VOL: f64 = 0.05;

        // Hull-White zero-mean-reversion convexity adjustment: 0.5 σ² T_start T_end.
        let t1 = t_start.max(0.0);
        let t2 = t_end.max(t1);

        let vol_estimate = if let Some(vol_id) = &self.vol_surface_id {
            let surface = context.get_surface(vol_id)?;
            surface.require_quote_type(VolQuoteType::Normal)?;
            surface.require_secondary_axis(VolSurfaceAxis::Strike)?;
            // Vol-axis consistency: sample at `T_start` (the time over which the
            // convexity variance accumulates), NOT at the fixing date — the
            // latter mis-pairs the `(T_start, T_end)` formula for SOFR-style
            // futures whose fixing date is at the period end.
            finstack_quant_models::volatility::get_surface_vol(&surface, t1, forward_rate)?
        } else {
            return Err(finstack_quant_core::Error::Input(
                finstack_quant_core::InputError::NotFound {
                    id: format!(
                        "IR Future {}: Missing vol_surface_id or fixed convexity_adjustment",
                        self.id
                    ),
                },
            ));
        };

        if !(0.0..=MAX_NORMAL_RATE_VOL).contains(&vol_estimate) {
            return Err(finstack_quant_core::Error::Validation(format!(
                "IR Future {}: convexity-adjustment vol {vol_estimate} from surface '{}' is \
                 outside the normal-vol sanity range [0, {MAX_NORMAL_RATE_VOL}]. The \
                 0.5·σ²·T₁·T₂ formula requires an absolute (normal/Bachelier) rate vol in \
                 decimal units (e.g. 0.012 = 120 bp/yr); a lognormal (Black) vol here \
                 inflates the adjustment by hundreds of times.",
                self.id,
                self.vol_surface_id.as_ref().map_or("", |v| v.as_str()),
            )));
        }

        let convexity = 0.5 * vol_estimate * vol_estimate * t1 * t2;
        Ok(forward_rate + convexity)
    }

    /// `true` when the model can price the future without a quote: a fixed
    /// convexity adjustment or a vol surface is supplied for term futures, or
    /// explicit HW1F parameters are configured for overnight futures.
    pub(crate) fn can_price_from_model(&self) -> bool {
        if self.contract_specs.convexity_adjustment.is_some() {
            return true;
        }
        match self.compounding {
            FloatingLegCompounding::Simple => self.vol_surface_id.is_some(),
            _ => {
                let cfg = &self.instrument_pricing_overrides.model_config;
                cfg.hw1f_mean_reversion.is_some()
                    && cfg.hw1f_sigma.is_some()
                    && cfg.hw1f_sigma_schedule.is_none()
            }
        }
    }
}

impl finstack_quant_valuations_core::instruments::Instrument for InterestRateFuture {
    fn includes_valuation_date_cashflows(&self) -> bool {
        true
    }
    impl_instrument_base!(
        finstack_quant_valuations_core::pricer::InstrumentType::InterestRateFuture,
        crate::RATES
    );

    fn validate_invariants(&self) -> finstack_quant_core::Result<()> {
        self.validate()
    }

    fn validate_for_pricing(&self) -> finstack_quant_core::Result<()> {
        self.validate()?;
        if !self.can_price_from_model()
            && self.terms.quoted_price.is_none()
            && self.terms.settlement_price.is_none()
        {
            return Err(finstack_quant_core::Error::Validation(format!(
                "Missing vol_surface_id: IR future '{}' requires either a volatility surface or a fixed convexity_adjustment",
                self.id.as_str()
            )));
        }
        self.instrument_pricing_overrides.validate()?;
        self.metric_pricing_overrides.validate()?;
        self.scenario_pricing_overrides.validate()
    }

    fn market_dependencies(&self) -> finstack_quant_core::Result<MarketDependencies> {
        let mut deps = MarketDependencies::new();
        deps.add_discount_curve(self.discount_curve_id.clone());
        if self.compounding == FloatingLegCompounding::Simple
            || self.forward_curve_id != self.discount_curve_id
        {
            deps.add_forward_curve(self.forward_curve_id.clone());
        }
        if let Some(vol_surface_id) = &self.vol_surface_id {
            deps.add_volatility_dependency(
                finstack_quant_valuations_core::instruments::VolatilityDependency::new(
                    vol_surface_id.clone(),
                    None,
                    None,
                ),
            );
        }
        deps.add_series_id(finstack_quant_core::market_data::fixings::fixing_series_id(
            self.resolved_index_id(),
        ));
        Ok(deps)
    }

    fn base_value(
        &self,
        curves: &finstack_quant_core::market_data::context::MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> finstack_quant_core::Result<finstack_quant_core::money::Money> {
        let pv = self.npv_raw(curves, as_of)?;
        finstack_quant_core::money::Money::from_model_value(pv, self.terms.currency)
    }

    fn base_value_raw(
        &self,
        curves: &finstack_quant_core::market_data::context::MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> finstack_quant_core::Result<f64> {
        self.npv_raw(curves, as_of)
    }

    fn base_value_raw_with_currency(
        &self,
        curves: &finstack_quant_core::market_data::context::MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> finstack_quant_core::Result<(f64, finstack_quant_core::currency::Currency)> {
        Ok((self.npv_raw(curves, as_of)?, self.terms.currency))
    }

    fn expiry(&self) -> Option<finstack_quant_core::dates::Date> {
        Some(self.terms.last_trading_date)
    }

    finstack_quant_valuations_core::impl_focused_pricing_overrides!();
}

impl finstack_quant_cashflows::CashflowScheduleSource for InterestRateFuture {
    /// Face exposure `terms.contracts × contract_specs.face_value` in `terms.currency`.
    fn notional(&self) -> finstack_quant_core::Result<Option<Money>> {
        Ok(Some(Money::new(
            self.terms.contracts * self.contract_specs.face_value,
            self.terms.currency,
        )?))
    }

    fn raw_cashflow_schedule(
        &self,
        _curves: &MarketContext,
        _as_of: Date,
    ) -> finstack_quant_core::Result<finstack_quant_cashflows::builder::CashFlowSchedule> {
        finstack_quant_cashflows::schedule_from_classified_flows(
            Vec::new(),
            self.day_count,
            finstack_quant_cashflows::ScheduleBuildOpts {
                notional_hint: self.notional()?,
                meta: finstack_quant_cashflows::builder::CashFlowMeta {
                    representation:
                        finstack_quant_cashflows::builder::CashflowRepresentation::NoResidual,
                    ..Default::default()
                },
            },
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::market_data::term_structures::ForwardCurve;
    use time::macros::date;

    #[test]
    fn overnight_hw_convexity_retains_future_observations_during_accrual() {
        use finstack_quant_core::market_data::scalars::ScalarTimeSeries;
        use finstack_quant_core::market_data::term_structures::{DiscountCurve, ForwardCurve};
        let start = date!(2025 - 01 - 06);
        let end = date!(2025 - 01 - 09);
        let base = date!(2025 - 01 - 03);
        let mut future = InterestRateFuture::example().expect("future");
        future.terms = listed_terms(end, 95.0);
        future.fixing_date = Some(end);
        future.period_start = Some(start);
        future.period_end = Some(end);
        future.index_id = Some(IndexId::new("TEST"));
        future.fixing_calendar_id = Some("weekends_only".into());
        future.contract_specs.convexity_adjustment = None;
        future
            .instrument_pricing_overrides
            .model_config
            .hw1f_mean_reversion = Some(0.1);
        future.instrument_pricing_overrides.model_config.hw1f_sigma = Some(0.02);
        let market = MarketContext::new()
            .insert(
                DiscountCurve::builder(future.discount_curve_id.clone())
                    .base_date(base)
                    .knots([(0.0, 1.0), (1.0, 0.96)])
                    .day_count(finstack_quant_core::dates::DayCount::Act365F)
                    .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
                    .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                    .build()
                    .expect("discount"),
            )
            .expect("insert market curve")
            .insert(
                ForwardCurve::flat(
                    future.forward_curve_id.clone(),
                    base,
                    0.04,
                    DayCount::Act360,
                )
                .expect("forward"),
            )
            .expect("insert market curve")
            .insert_series(
                ScalarTimeSeries::new(
                    "FIXING:TEST",
                    (0..3)
                        .map(|day| (start + time::Duration::days(day), 0.06))
                        .collect(),
                    None,
                    finstack_quant_core::market_data::scalars::SeriesInterpolation::Step,
                    finstack_quant_core::market_data::scalars::SeriesExtrapolation::Error,
                )
                .expect("fixings"),
            );
        // Independent numerical integration of OU impulse responses. These
        // variances use neither HW model primitives nor the pricing projector.
        let variance_integral = |horizon: f64| {
            let n = 1000;
            let h = horizon / n as f64;
            let mut sum = 0.0;
            for i in 0..=n {
                let u = i as f64 * h;
                let response = (1.0 - (-0.1 * (horizon - u)).exp()) / 0.1;
                let w = if i == 0 || i == n {
                    1.0
                } else if i % 2 == 0 {
                    2.0
                } else {
                    4.0
                };
                sum += w * 0.02_f64.powi(2) * response * response;
            }
            sum * h / 3.0
        };
        let tau = 3.0 / 360.0;
        for method in [
            FloatingLegCompounding::SimpleAverage,
            FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 },
        ] {
            future.compounding = method;
            for as_of in [base, start, start + time::Duration::days(1), end] {
                let mut means = Vec::new();
                let mut expected_product = 1.0;
                let mut expected_sum = 0.0;
                let mut total_shift = 0.0;
                for day in 0..3 {
                    let observation = start + time::Duration::days(day);
                    if observation < as_of {
                        expected_product *= 1.0 + 0.06 / 360.0;
                        expected_sum += 0.06 / 360.0;
                        continue;
                    }
                    let t = (observation - as_of).whole_days() as f64 / 365.0;
                    let u = t + 1.0 / 365.0;
                    let b = (1.0 - (-0.1_f64 / 365.0).exp()) / 0.1;
                    let variance = 0.02_f64.powi(2) * (1.0 - (-0.2 * t).exp()) / 0.2;
                    let shift = 0.5
                        * (variance_integral(u) - variance_integral(t) - variance_integral(u - t));
                    let factor = (0.04_f64 / 360.0).exp();
                    expected_sum += factor * (shift + 0.5 * b * b * variance).exp() - 1.0;
                    expected_product *= factor;
                    total_shift += shift;
                    means.push((t, b));
                }
                let mut covariance_sum = 0.0;
                for &(t, b) in &means {
                    for &(u, c) in &means {
                        let variance = 0.02_f64.powi(2) * (1.0 - (-0.2 * t.min(u)).exp()) / 0.2;
                        covariance_sum += b * c * variance * (-0.1 * (t - u).abs()).exp();
                    }
                }
                let expected_rate = if matches!(method, FloatingLegCompounding::SimpleAverage) {
                    expected_sum / tau
                } else {
                    (expected_product * (total_shift + 0.5 * covariance_sum).exp() - 1.0) / tau
                };
                let quote = future.fair_price(&market, as_of).expect("HW quote");
                assert!(
                    (quote - 100.0 * (1.0 - expected_rate)).abs() < 1e-9,
                    "{method:?} {as_of}: {quote} vs {}",
                    100.0 * (1.0 - expected_rate)
                );
                let adjustment = future
                    .convexity_adjustment(&market, as_of)
                    .expect("adjustment");
                if as_of < end {
                    assert!(adjustment > 0.0);
                } else {
                    assert_eq!(adjustment, 0.0);
                }
                let mut zero = future.clone();
                zero.instrument_pricing_overrides.model_config.hw1f_sigma = Some(0.0);
                assert_eq!(
                    zero.convexity_adjustment(&market, as_of)
                        .expect("zero volatility"),
                    0.0
                );
            }
        }
    }

    #[test]
    fn convexity_requires_normal_quote_metadata_even_below_sanity_bound() {
        use finstack_quant_core::market_data::surfaces::{
            VolGridOpts, VolInterpolationMode, VolSurface,
        };
        let mut future = InterestRateFuture::example().expect("future");
        future.vol_surface_id = Some(CurveId::new("VOL"));
        let base = VolSurface::builder("VOL")
            .secondary_axis(VolSurfaceAxis::Strike)
            .quote_type(VolQuoteType::BlackLognormal)
            .interpolation_mode(VolInterpolationMode::Vol)
            .expiries(&[1.0])
            .secondary_values(&[0.04])
            .row(&[0.01])
            .build()
            .unwrap();
        for surface in [
            base.clone(),
            VolSurface::from_grid(
                base.id(),
                base.expiries(),
                base.secondary_values(),
                base.vols(),
                VolGridOpts {
                    secondary_axis: base.secondary_axis(),
                    quote_type: VolQuoteType::ShiftedBlackLognormal,
                    interpolation_mode: base.interpolation_mode(),
                },
                Some(&[0.02]),
            )
            .unwrap(),
            VolSurface::from_grid(
                base.id(),
                base.expiries(),
                base.secondary_values(),
                base.vols(),
                VolGridOpts {
                    secondary_axis: VolSurfaceAxis::Tenor,
                    quote_type: VolQuoteType::Normal,
                    interpolation_mode: VolInterpolationMode::Vol,
                },
                None,
            )
            .expect("tenor surface"),
        ] {
            assert!(
                future
                    .calculate_convexity_adjusted_rate(
                        &MarketContext::new().insert_surface(surface),
                        0.04,
                        1.0,
                        1.25
                    )
                    .is_err()
            );
        }
        let normal = finstack_quant_valuations_test_support::volatility::relabel_quote_type(
            &base,
            VolQuoteType::Normal,
        )
        .unwrap();
        let adjusted = future
            .calculate_convexity_adjusted_rate(
                &MarketContext::new().insert_surface(normal),
                0.04,
                1.0,
                1.25,
            )
            .unwrap();
        assert!((adjusted - (0.04 + 0.5 * 0.01 * 0.01 * 1.25)).abs() < 1e-14);
    }

    /// One CME SR3-style contract ($2,500 per point) whose last trading day is
    /// also its settlement date.
    fn listed_terms(last_trading_date: Date, entry_price: f64) -> ListedFutureTerms {
        ListedFutureTerms::new(
            1.0,
            2_500.0,
            Currency::USD,
            entry_price,
            last_trading_date,
            last_trading_date,
            Position::Long,
        )
        .expect("terms")
    }

    #[test]
    fn market_dependencies_include_optional_convexity_volatility() {
        let mut future = InterestRateFuture::example().expect("example future");
        let vol_surface_id = CurveId::new("USD-SR3-NORMAL-VOL");
        future.vol_surface_id = Some(vol_surface_id.clone());

        let deps =
            finstack_quant_valuations_core::instruments::Instrument::market_dependencies(&future)
                .expect("dependencies");
        assert_eq!(deps.volatility_dependencies.len(), 1);
        let dependency = &deps.volatility_dependencies[0];
        assert_eq!(dependency.vol_surface_id, vol_surface_id);
        assert_eq!(dependency.spot_id, None);
        assert_eq!(dependency.reference_strike, None);
    }

    #[test]
    fn ir_future_defaults_dates_from_last_trading_date_and_contract_specs() {
        let irf = InterestRateFuture::builder()
            .id(InstrumentId::new("IRF-DEFAULT-DATES"))
            .terms(listed_terms(date!(2025 - 03 - 17), 95.50))
            .day_count(DayCount::Act360)
            .contract_specs(FutureContractSpecs::default())
            .discount_curve_id(CurveId::new("USD-OIS"))
            .forward_curve_id(CurveId::new("USD-SOFR-3M"))
            .compounding(FloatingLegCompounding::Simple)
            .attributes(Attributes::new())
            .build()
            .expect("build");

        assert_eq!(irf.fixing_date, None);
        assert_eq!(irf.period_start, None);
        assert_eq!(irf.period_end, None);
        let (_fixing, period_start, period_end) = irf.resolve_dates().expect("resolve dates");
        assert_eq!(period_start, date!(2025 - 03 - 19));
        assert_eq!(period_end, date!(2025 - 06 - 19));
    }

    #[test]
    fn ir_future_respects_explicit_date_overrides() {
        let irf = InterestRateFuture::builder()
            .id(InstrumentId::new("IRF-EXPLICIT-DATES"))
            .terms(listed_terms(date!(2025 - 03 - 17), 95.50))
            .fixing_date_opt(Some(date!(2025 - 03 - 18)))
            .period_start_opt(Some(date!(2025 - 03 - 20)))
            .period_end_opt(Some(date!(2025 - 06 - 20)))
            .day_count(DayCount::Act360)
            .contract_specs(FutureContractSpecs::default())
            .discount_curve_id(CurveId::new("USD-OIS"))
            .forward_curve_id(CurveId::new("USD-SOFR-3M"))
            .compounding(FloatingLegCompounding::Simple)
            .attributes(Attributes::new())
            .build()
            .expect("build");

        let (_fixing, period_start, period_end) = irf.resolve_dates().expect("resolve dates");
        assert_eq!(period_start, date!(2025 - 03 - 20));
        assert_eq!(period_end, date!(2025 - 06 - 20));
    }

    #[test]
    fn term_future_has_no_value_after_settlement_even_before_reference_period_end() {
        let future = InterestRateFuture::example().expect("example future");
        let value = future
            .npv_raw(&MarketContext::new(), date!(2025 - 03 - 18))
            .expect("expired term future");
        assert_eq!(value, 0.0);
    }

    #[test]
    fn in_arrears_future_uses_official_settlement_after_last_trading_date() {
        let mut future = InterestRateFuture::example().expect("example future");
        future.compounding = FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 };
        future.fixing_date = future.period_end;
        future.terms.settlement_date = future.period_end.expect("period end");
        future.terms.settlement_price = Some(96.0);

        let mark = future
            .mark_price(&MarketContext::new(), date!(2025 - 03 - 18))
            .expect("official settlement mark");
        assert_eq!(mark, 96.0);
        let expected = (96.0 - 95.50) * future.terms.multiplier;
        let value = future
            .npv_raw(&MarketContext::new(), date!(2025 - 03 - 18))
            .expect("post-expiry in-arrears value");
        assert!((value - expected).abs() < 1.0e-12);
    }

    #[test]
    fn fixed_convexity_metric_matches_partially_fixed_mark_adjustment() {
        use finstack_quant_core::market_data::scalars::ScalarTimeSeries;
        use finstack_quant_core::market_data::term_structures::DiscountCurve;

        let as_of = date!(2025 - 01 - 03);
        let future = InterestRateFuture::builder()
            .id(InstrumentId::new("SR1-PARTIAL-CONVEXITY"))
            .terms(listed_terms(date!(2025 - 01 - 07), 95.0))
            .fixing_date_opt(Some(date!(2025 - 01 - 07)))
            .period_start_opt(Some(date!(2025 - 01 - 02)))
            .period_end_opt(Some(date!(2025 - 01 - 07)))
            .day_count(DayCount::Act360)
            .contract_specs(FutureContractSpecs {
                convexity_adjustment: Some(0.001),
                ..FutureContractSpecs::default()
            })
            .discount_curve_id(CurveId::new("USD-OIS"))
            .forward_curve_id(CurveId::new("USD-SOFR"))
            .compounding(FloatingLegCompounding::SimpleAverage)
            .index_id_opt(Some(IndexId::new("USD-SOFR")))
            .attributes(Attributes::new())
            .build()
            .expect("future");
        let market = MarketContext::new()
            .insert(
                DiscountCurve::builder("USD-OIS")
                    .base_date(as_of)
                    .knots([(0.0, 1.0), (1.0, 0.97)])
                    .day_count(finstack_quant_core::dates::DayCount::Act365F)
                    .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
                    .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                    .build()
                    .expect("discount curve"),
            )
            .expect("insert market curve")
            .insert(
                ForwardCurve::flat("USD-SOFR", as_of, 0.05, DayCount::Act360)
                    .expect("forward curve"),
            )
            .expect("insert market curve")
            .insert_series(
                ScalarTimeSeries::new(
                    "FIXING:USD-SOFR",
                    vec![(date!(2025 - 01 - 02), 0.04)],
                    None,
                    finstack_quant_core::market_data::scalars::SeriesInterpolation::Step,
                    finstack_quant_core::market_data::scalars::SeriesExtrapolation::Error,
                )
                .expect("fixings"),
            );

        // At the opening cutoff Thursday's SOFR is still unpublished on Friday.
        assert!(
            (future
                .convexity_adjustment(&market, as_of)
                .expect("pre-release adjustment")
                - 0.001)
                .abs()
                < 1e-12
        );
        let market = market
            .with_published_fixings(as_of, vec!["USD-SOFR".into()])
            .expect("Friday release");
        let projected_rate = future
            .model_settlement_rate(&market, as_of)
            .expect("partially fixed rate");
        let effective_adjustment = future
            .convexity_adjustment(&market, as_of)
            .expect("effective convexity");
        let mark = future.mark_price(&market, as_of).expect("model mark");

        assert!((effective_adjustment - 0.0008).abs() < 1.0e-12);
        assert!((mark - 100.0 * (1.0 - projected_rate - effective_adjustment)).abs() < 1.0e-12);
    }

    #[test]
    fn future_contract_specs_default_is_infallible_and_matches_registry() {
        // `Default` must never panic; it returns hardcoded CME:SR3 constants.
        let specs = FutureContractSpecs::default();
        assert_eq!(specs.face_value, 1_000_000.0);
        assert_eq!(specs.tick_size, 0.0025);
        assert_eq!(specs.delivery_months, 3);
        assert_eq!(specs.convexity_adjustment, None);

        // Hardcoded constants must stay in sync with the embedded registry.
        let conventions = finstack_quant_valuations_core::market::conventions::ConventionRegistry::try_global()
            .and_then(|registry| {
                registry.require_ir_future(
                    &finstack_quant_valuations_core::market::conventions::ids::IrFutureContractId::new("CME:SR3"),
                )
            })
            .expect("embedded registry should contain CME:SR3");
        assert_eq!(specs.face_value, conventions.face_value);
        assert_eq!(specs.tick_size, conventions.tick_size);
        assert_eq!(specs.delivery_months, conventions.delivery_months);
        assert_eq!(specs.convexity_adjustment, conventions.convexity_adjustment);
    }

    #[test]
    fn convexity_adjustment_rolls_with_valuation_date_not_curve_base() {
        use finstack_quant_core::market_data::surfaces::{VolInterpolationMode, VolSurface};
        use finstack_quant_core::market_data::term_structures::{DiscountCurve, ForwardCurve};

        let curve_base = date!(2025 - 01 - 02);
        let later_as_of = date!(2025 - 02 - 03);
        let mut future = InterestRateFuture::example().expect("example future");
        future.contract_specs.convexity_adjustment = None;
        future.vol_surface_id = Some(CurveId::new("USD-SR3-NORMAL-VOL"));

        let normal_vol = 0.01;
        let market = MarketContext::new()
            .insert(
                DiscountCurve::builder("USD-OIS")
                    .base_date(curve_base)
                    .knots(vec![(0.0, 1.0), (2.0, (-0.03_f64 * 2.0).exp())])
                    .day_count(finstack_quant_core::dates::DayCount::Act365F)
                    .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
                    .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                    .build()
                    .expect("discount curve"),
            )
            .expect("insert market curve")
            .insert(
                ForwardCurve::flat("USD-SOFR-3M", curve_base, 0.04, DayCount::Act360)
                    .expect("forward curve"),
            )
            .expect("insert market curve")
            .insert_surface(
                VolSurface::builder("USD-SR3-NORMAL-VOL")
                    .secondary_axis(VolSurfaceAxis::Strike)
                    .quote_type(VolQuoteType::Normal)
                    .interpolation_mode(VolInterpolationMode::Vol)
                    .expiries(&[0.1, 0.25, 0.5, 1.0])
                    .secondary_values(&[0.0, 0.04, 0.10])
                    .row(&[normal_vol; 3])
                    .row(&[normal_vol; 3])
                    .row(&[normal_vol; 3])
                    .row(&[normal_vol; 3])
                    .build()
                    .expect("vol surface"),
            );

        let base_adjustment = future
            .convexity_adjustment(&market, curve_base)
            .expect("base adjustment");
        let later_adjustment = future
            .convexity_adjustment(&market, later_as_of)
            .expect("rolled adjustment");

        assert!(later_adjustment < base_adjustment);
        let (_, period_start, period_end) = future.resolve_dates().expect("dates");
        let t1 = future
            .day_count
            .year_fraction(
                later_as_of,
                period_start,
                finstack_quant_core::dates::DayCountContext::default(),
            )
            .expect("t1")
            .max(0.0);
        let t2 = future
            .day_count
            .year_fraction(
                later_as_of,
                period_end,
                finstack_quant_core::dates::DayCountContext::default(),
            )
            .expect("t2")
            .max(t1);
        assert!((later_adjustment - 0.5 * normal_vol * normal_vol * t1 * t2).abs() < 1e-12);
    }

    #[test]
    fn ir_future_rejects_pre_curve_or_straddling_projection_period() {
        let future = InterestRateFuture::builder()
            .id(InstrumentId::new("IRF-PRE-BASE"))
            .terms(listed_terms(date!(2025 - 01 - 15), 95.0))
            .fixing_date_opt(Some(date!(2025 - 01 - 15)))
            .period_start_opt(Some(date!(2025 - 01 - 17)))
            .period_end_opt(Some(date!(2025 - 04 - 17)))
            .day_count(DayCount::Act360)
            .contract_specs(FutureContractSpecs {
                convexity_adjustment: Some(0.0),
                ..FutureContractSpecs::default()
            })
            .discount_curve_id(CurveId::new("USD-OIS"))
            .forward_curve_id(CurveId::new("USD-SOFR-3M"))
            .compounding(FloatingLegCompounding::Simple)
            .attributes(Attributes::new())
            .build()
            .expect("future");
        let market = MarketContext::new()
            .insert(
                ForwardCurve::flat(
                    "USD-SOFR-3M",
                    date!(2025 - 02 - 01),
                    0.04,
                    finstack_quant_core::dates::DayCount::Act365F,
                )
                .expect("forward curve"),
            )
            .expect("insert market curve");

        let error = future
            .model_settlement_rate(&market, date!(2025 - 02 - 01))
            .expect_err("pre-base futures period must not be clamped");
        let message = error.to_string();
        assert!(
            message.contains("FIXING:USD-SOFR-3M") && message.contains("2025-01-15"),
            "{message}"
        );
    }

    #[test]
    fn quoted_overnight_future_without_hw1f_computes_dv01_without_crashing() {
        use finstack_quant_core::market_data::term_structures::DiscountCurve;
        use finstack_quant_valuations_core::instruments::{Instrument, PricingOptions};
        use finstack_quant_valuations_core::metrics::MetricId;

        let as_of = date!(2025 - 01 - 02);
        let mut future = InterestRateFuture::builder()
            .id(InstrumentId::new("SR3-QUOTED"))
            .terms(listed_terms(date!(2025 - 06 - 18), 95.5))
            .fixing_date_opt(Some(date!(2025 - 06 - 18)))
            .period_start_opt(Some(date!(2025 - 03 - 19)))
            .period_end_opt(Some(date!(2025 - 06 - 18)))
            .day_count(DayCount::Act360)
            .contract_specs(FutureContractSpecs::CME_SR3)
            .discount_curve_id(CurveId::new("USD-OIS"))
            .forward_curve_id(CurveId::new("USD-OIS"))
            .compounding(FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 })
            .index_id_opt(Some(IndexId::new("USD-SOFR-OIS")))
            .attributes(Attributes::new())
            .build()
            .expect("quoted overnight future");
        future.terms.quoted_price = Some(95.5);
        assert!(!future.can_price_from_model());
        let disc = DiscountCurve::builder("USD-OIS")
            .base_date(as_of)
            .knots([(0.0, 1.0), (1.0, 0.96)])
            .day_count(DayCount::Act365F)
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("disc");
        let market = MarketContext::new().insert(disc).expect("insert");
        let res = future
            .price_with_metrics(&market, as_of, &[MetricId::Dv01], PricingOptions::default())
            .expect("DV01 on quoted overnight future without HW1F must succeed");
        assert!(res.measures[&MetricId::Dv01].is_finite());
    }
}
