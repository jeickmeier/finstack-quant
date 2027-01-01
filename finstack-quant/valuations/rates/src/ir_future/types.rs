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
    schemars::JsonSchema,
)]
#[serde(deny_unknown_fields, remote = "Self")]
pub struct InterestRateFuture {
    /// Unique identifier
    pub id: InstrumentId,
    /// Standard listed position, multiplier, price and lifecycle terms.
    pub terms: ListedFutureTerms,
    /// Underlying rate fixing date.
    ///
    /// Defaults to `terms.last_trading_date` when omitted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "Option<finstack_quant_core::wire::DateWire>")]
    pub fixing_date: Option<Date>,
    /// Rate period start date.
    ///
    /// Defaults to 2 calendar days after fixing date when omitted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "Option<finstack_quant_core::wire::DateWire>")]
    pub period_start: Option<Date>,
    /// Rate period end date.
    ///
    /// Defaults to `period_start + contract_specs.delivery_months` months when omitted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "Option<finstack_quant_core::wire::DateWire>")]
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
    #[builder(default)]
    #[serde(default)]
    pub attributes: Attributes,
}

finstack_quant_valuations_core::validate_on_deserialize!(InterestRateFuture);

/// Contract specifications for interest rate futures.
///
/// Encapsulates exchange-defined contract parameters and optional convexity
/// adjustment for pricing.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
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
                    self.resolved_index_id(),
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
                    self.resolved_index_id(),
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
    ///
    /// An explicit `contract_specs.convexity_adjustment` is added once to the
    /// final annualized settlement rate (never multiplied by the live quote
    /// derivative). Automatic convexity requires explicit scalar Hull-White
    /// parameters (`hw1f_mean_reversion`, `hw1f_sigma`, no sigma schedule) for
    /// both term futures (exact fixing time `f <= S < E`) and overnight futures
    /// (full-block `w_i == alpha_i` gate for compounded contracts).
    fn convexity_adjustment_for(
        &self,
        context: &MarketContext,
        as_of: Date,
        projection: &RateFutureProjection,
    ) -> finstack_quant_core::Result<f64> {
        let (fixing_date, period_start, period_end) = self.resolve_dates()?;
        if projection.parallel_forward_sensitivity == 0.0 {
            return Ok(0.0);
        }
        if let Some(adjustment) = self.contract_specs.convexity_adjustment {
            return Ok(adjustment);
        }
        if !matches!(self.compounding, FloatingLegCompounding::Simple) {
            return self.overnight_convexity_adjustment(context, as_of, projection.rate);
        }
        self.term_hw_convexity_adjustment(
            as_of,
            fixing_date,
            period_start,
            period_end,
            projection.rate,
        )
    }

    /// Exact Hull-White term-rate convexity adjustment using the actual fixing
    /// date `v <= f <= S < E` (Rec 10 cl. 5).
    ///
    /// With `G_0 = 1 + tau * F > 0`, `L = B(f, E) - B(f, S) = exp(-k(S-f)) * B(S, E)`,
    /// `V(v, f) = Var[x_f]`, and `J(v, f) = 0.5 * sigma^2 * B(v, f)^2`,
    /// `z = L * (J + B(f, E) * V)` and the rate increment is `G_0 * expm1(z) / tau`.
    fn term_hw_convexity_adjustment(
        &self,
        as_of: Date,
        fixing_date: Date,
        period_start: Date,
        period_end: Date,
        projected_rate: f64,
    ) -> finstack_quant_core::Result<f64> {
        use finstack_quant_models::rates::hull_white::{HullWhiteParams, hw_b};

        let config = &self.instrument_pricing_overrides.model_config;
        let (kappa, sigma) = match (config.hw1f_mean_reversion, config.hw1f_sigma) {
            (Some(kappa), Some(sigma)) if config.hw1f_sigma_schedule.is_none() => (kappa, sigma),
            _ => {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "IR future '{}' automatic term convexity requires explicit hw1f_mean_reversion and hw1f_sigma (no sigma schedule) or an explicit convexity_adjustment",
                    self.id
                )));
            }
        };
        let model = HullWhiteParams::constant(kappa, sigma)?;
        if fixing_date < as_of {
            return Err(finstack_quant_core::Error::Validation(format!(
                "IR future '{}' unpublished term fixing date {fixing_date} precedes valuation date {as_of}; Hull-White stochastic convexity cannot clip negative fixing times",
                self.id
            )));
        }
        let tau =
            self.day_count
                .year_fraction(period_start, period_end, DayCountContext::default())?;
        if !tau.is_finite() || tau <= 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "IR future '{}' requires positive finite accrual tau, got {tau}",
                self.id
            )));
        }
        let gross = 1.0 + tau * projected_rate;
        if !gross.is_finite() || gross <= 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "IR future '{}' requires positive finite gross accumulation 1 + tau*F, got {gross}",
                self.id
            )));
        }
        let f = DayCount::Act365F.year_fraction(as_of, fixing_date, DayCountContext::default())?;
        let s = DayCount::Act365F.year_fraction(as_of, period_start, DayCountContext::default())?;
        let e = DayCount::Act365F.year_fraction(as_of, period_end, DayCountContext::default())?;
        if f == 0.0 || sigma == 0.0 {
            return Ok(0.0);
        }
        let b_fe = hw_b(kappa, f, e)?;
        let b_se = hw_b(kappa, s, e)?;
        // Factored form of B(f, E) - B(f, S) avoids cancellation for small (E - S).
        let l = (-kappa * (s - f)).exp() * b_se;
        let variance = model.state_variance(f)?;
        let cov_integral = 0.5 * sigma * sigma * hw_b(kappa, 0.0, f)?.powi(2);
        let z = l * (cov_integral + b_fe * variance);
        let adjustment = gross * z.exp_m1() / tau;
        if !adjustment.is_finite() {
            return Err(finstack_quant_core::Error::Validation(
                "Term futures Hull-White convexity overflow".into(),
            ));
        }
        Ok(adjustment)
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
            self.resolved_index_id(),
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
        let is_compounded = matches!(
            self.compounding,
            FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 }
        );
        for observation in observation_exposures
            .iter()
            .filter(|o| o.observation_start >= as_of)
        {
            if is_compounded
                && (observation.factor_accrual_year_fraction
                    - observation.rate_accrual_year_fraction)
                    .abs()
                    > 0.0
            {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "Overnight compounded futures automatic Hull-White convexity requires full-block weights (w_i == alpha_i) for every stochastic observation; observation {} has w_i={} != alpha_i={}. Supply an explicit convexity_adjustment for clipped periods",
                    observation.observation_start,
                    observation.factor_accrual_year_fraction,
                    observation.rate_accrual_year_fraction,
                )));
            }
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
            let b = hw_b(kappa, t, u)?;
            let variance = model.state_variance(t)?;
            let cov_integral = 0.5 * sigma * sigma * hw_b(kappa, 0.0, t)?.powi(2);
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
    /// Live contracts use `terms.quoted_price` when supplied and otherwise the
    /// model price `100 × (1 − R − CA)`, where `R` is the exchange-defined
    /// settlement rate over the reference period and `CA` the convexity
    /// adjustment; after `terms.last_trading_date` the official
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

    /// Model futures price `100 × (1 − R − CA)` in price points for an
    /// already-validated contract.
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

    /// `true` when the model can price the future without a quote: an explicit
    /// `convexity_adjustment` or a scalar Hull-White `(kappa, sigma)` pair is
    /// supplied (with no sigma schedule).
    pub(crate) fn can_price_from_model(&self) -> bool {
        if self.contract_specs.convexity_adjustment.is_some() {
            return true;
        }
        let cfg = &self.instrument_pricing_overrides.model_config;
        cfg.hw1f_mean_reversion.is_some()
            && cfg.hw1f_sigma.is_some()
            && cfg.hw1f_sigma_schedule.is_none()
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

    fn default_model(&self) -> finstack_quant_valuations_core::pricer::ModelKey {
        finstack_quant_valuations_core::pricer::ModelKey::Discounting
    }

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
                "IR future '{}' requires either an explicit convexity_adjustment or Hull-White (hw1f_mean_reversion, hw1f_sigma) parameters",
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

    fn last_payment_date(
        &self,
        _curves: &finstack_quant_core::market_data::context::MarketContext,
        _as_of: finstack_quant_core::dates::Date,
    ) -> finstack_quant_core::Result<Option<finstack_quant_core::dates::Date>> {
        Ok(Some(self.terms.settlement_date))
    }

    fn has_settlement_record(&self) -> bool {
        self.terms.settlement_price.is_some()
    }

    fn theta_observed_state(
        &self,
        market: &finstack_quant_core::market_data::context::MarketContext,
        as_of: finstack_quant_core::dates::Date,
        rolled_date: finstack_quant_core::dates::Date,
        _model: finstack_quant_valuations_core::pricer::ModelKey,
    ) -> finstack_quant_core::Result<
        Option<Box<dyn finstack_quant_valuations_core::instruments::Instrument>>,
    > {
        if as_of > self.terms.last_trading_date
            || rolled_date <= self.terms.last_trading_date
            || rolled_date > self.terms.settlement_date
        {
            return Ok(None);
        }
        let mark = if let Some(q) = self.terms.quoted_price {
            q
        } else {
            let ltd_market = market.condition_from(as_of, self.terms.last_trading_date)?;
            self.model_price(&ltd_market, self.terms.last_trading_date)?
        };
        let mut observed = self.clone();
        observed.terms.settlement_price = Some(mark);
        Ok(Some(Box::new(observed)))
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
        finstack_quant_cashflows::builder::CashFlowSchedule::from_flows(
            Vec::new(),
            None,
            finstack_quant_cashflows::builder::CashFlowMeta::new(
                finstack_quant_cashflows::builder::CashflowRepresentation::NoResidual,
            ),
        )
    }
}

#[cfg(test)]
#[path = "tests/types.rs"]
mod tests;
