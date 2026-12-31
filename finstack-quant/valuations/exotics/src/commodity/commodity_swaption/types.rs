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
use finstack_quant_core::dates::{BusinessDayConvention, Date, DayCount, DayCountContext, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::Attributes;
use finstack_quant_core::types::{CalendarId, CurveId, InstrumentId};
use finstack_quant_models::types::OptionType;
use finstack_quant_valuations_core::impl_instrument_base;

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
    /// Option expiry date.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub expiry: Date,
    /// Underlying swap start date.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub underlying_start_date: Date,
    /// Underlying swap end date.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub underlying_maturity: Date,
    /// Underlying swap payment frequency.
    pub swap_frequency: Tenor,
    /// Fixed price (strike) of the underlying swap.
    #[serde(
        serialize_with = "finstack_quant_core::wire::serialize_positive_f64",
        deserialize_with = "finstack_quant_core::wire::deserialize_positive_f64"
    )]
    #[schemars(with = "finstack_quant_core::wire::PositiveF64Wire")]
    pub fixed_price: f64,
    /// Notional quantity per period.
    #[serde(
        serialize_with = "finstack_quant_core::wire::serialize_positive_f64",
        deserialize_with = "finstack_quant_core::wire::deserialize_positive_f64"
    )]
    #[schemars(with = "finstack_quant_core::wire::PositiveF64Wire")]
    pub quantity: f64,
    /// Forward/futures curve ID for commodity price interpolation.
    pub forward_curve_id: CurveId,
    /// Discount curve ID for present value.
    pub discount_curve_id: CurveId,
    /// Volatility surface ID for implied vol.
    pub vol_surface_id: CurveId,
    /// Optional calendar ID for date adjustments.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub calendar_id: Option<CalendarId>,
    /// Business day convention for date adjustments.
    #[builder(default = BusinessDayConvention::ModifiedFollowing)]
    #[serde(default = "finstack_quant_valuations_core::serde_defaults::bdc_modified_following")]
    pub business_day_convention: BusinessDayConvention,
    /// Day count convention for time to expiry.
    #[serde(default = "finstack_quant_valuations_core::serde_defaults::day_count_act365f")]
    #[builder(default = DayCount::Act365F)]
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

impl CommoditySwaption {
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
            .expiry(time::macros::date!(2025 - 06 - 15))
            .underlying_start_date(time::macros::date!(2025 - 07 - 01))
            .underlying_maturity(time::macros::date!(2026 - 06 - 30))
            .swap_frequency(Tenor::monthly())
            .fixed_price(3.50)
            .quantity(10000.0)
            .forward_curve_id(CurveId::new("NG-FORWARD"))
            .discount_curve_id(CurveId::new("USD-OIS"))
            .vol_surface_id(CurveId::new("NG-VOL"))
            .day_count(DayCount::Act365F)
            .attributes(Attributes::new())
            .build()
    }

    fn swap_periods(&self) -> Result<Vec<finstack_quant_cashflows::builder::SchedulePeriod>> {
        self.validate()?;
        crate::commodity::averaging::commodity_periods(
            self.underlying_start_date,
            self.underlying_maturity,
            self.swap_frequency,
            self.calendar_id.as_deref(),
            self.business_day_convention,
        )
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
    /// `τ_i` factor . The rate reduces to the
    /// equal-weighted mean when `DF_i` is constant across periods. If the
    /// annuity denominator is zero (degenerate schedule), the equal-weighted
    /// mean is returned.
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

    fn forward_and_annuity(&self, market: &MarketContext, as_of: Date) -> Result<(f64, f64)> {
        let price_curve = market.get_price_curve(self.forward_curve_id.as_str())?;
        let disc = market.get_discount(self.discount_curve_id.as_str())?;
        let periods = self.swap_periods()?;

        if periods.is_empty() {
            return Err(finstack_quant_core::Error::Validation(
                "CommoditySwaption: underlying swap has no payment dates".to_string(),
            ));
        }

        // Business-day filter consistent with the underlying swap's
        // averaging: weekends out, plus exchange holidays when a calendar
        // is configured.
        let is_business_day =
            crate::commodity::averaging::business_day_filter(self.calendar_id.as_deref())?;
        // The swap underlying a swaption is forward-starting (underlying_start_date ≥
        // expiry ≥ as_of), so every observation projects from the curve;
        // coverage failures propagate (W-11).
        let get_price = |date: Date| -> Result<f64> { price_curve.price_on_date(date) };

        let mut weighted_fwd = 0.0;
        let mut weight_total = 0.0;
        for period in &periods {
            let include_end = period.get_accrual_end() == self.underlying_maturity;
            let fwd = crate::commodity::averaging::business_day_average_price(
                get_price,
                &is_business_day,
                period.get_accrual_start(),
                period.get_accrual_end(),
                include_end,
            )?;

            // Annuity weight DF_i — identical to the per-period term
            // accumulated in `annuity()`.
            let weight = disc.df_between_dates(as_of, period.get_payment_date())?;

            weighted_fwd += fwd * weight;
            weight_total += weight;
        }

        weighted_average_forward(&self.id, weighted_fwd, weight_total)
            .map(|fwd| (fwd, weight_total))
    }

    /// Compute the annuity factor for the underlying swap.
    ///
    /// The annuity is the sum of discount factors to each payment date — the
    /// PV of receiving 1 unit per period. The underlying `CommoditySwap` pays
    /// `quantity × price` per period with no year-fraction accrual, and
    /// `quantity` is a per-period quantity, so the annuity must not carry a
    /// `τ_i` factor (the IR-swaption `Σ DF·τ` convention
    /// understated a monthly-settling swaption ~12×).
    ///
    /// # Arguments
    /// * `market` - Market snapshot containing the quote-currency discount curve.
    /// * `as_of` - Valuation date from which each adjusted payment is discounted.
    pub fn annuity(&self, market: &MarketContext, as_of: Date) -> Result<f64> {
        let disc = market.get_discount(self.discount_curve_id.as_str())?;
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
    fn includes_valuation_date_cashflows(&self) -> bool {
        true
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
        // Post-expiry: option is fully settled, value is 0
        if as_of > self.expiry {
            return Ok(Money::from((0_i64, self.underlying.currency)));
        }

        let inputs = self.black76_inputs(market, as_of)?;

        // At or past expiry: return intrinsic value
        if inputs.time <= 0.0 {
            let intrinsic = match self.option_type {
                OptionType::Call => (inputs.forward - self.fixed_price).max(0.0),
                OptionType::Put => (self.fixed_price - inputs.forward).max(0.0),
            };
            return Money::from_model_value(
                intrinsic * inputs.annuity * self.quantity,
                self.underlying.currency,
            );
        }

        // Black-76 on the forward swap rate; the annuity carries the discounting.
        let unit_price = finstack_quant_models::closed_form::black76_price(
            inputs.forward,
            self.fixed_price,
            inputs.sigma,
            inputs.time,
            self.option_type,
        )?;

        Money::from_model_value(
            inputs.annuity * unit_price * self.quantity,
            self.underlying.currency,
        )
    }

    fn expiry(&self) -> Option<Date> {
        Some(self.expiry)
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
        if as_of > self.expiry {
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
        crate::commodity::black76_greeks::black76_option_greeks(
            inputs.forward,
            self.fixed_price,
            inputs.annuity,
            inputs.sigma,
            inputs.time,
            self.option_type,
            self.quantity,
        )
    }
}

impl finstack_quant_cashflows::CashflowScheduleSource for CommoditySwaption {
    fn raw_cashflow_schedule(
        &self,
        _market: &MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<finstack_quant_cashflows::builder::CashFlowSchedule> {
        use finstack_quant_cashflows::builder::{
            CashFlowMeta, CashFlowSchedule, CashflowRepresentation,
        };

        self.validate()?;
        if as_of > self.expiry {
            return CashFlowSchedule::from_flows(
                Vec::new(),
                None,
                CashFlowMeta::new(CashflowRepresentation::NoResidual),
            );
        }
        Err(finstack_quant_core::Error::Validation(
            "CommoditySwaption complete contractual cashflow schedule is unavailable before expiry exercise"
                .into(),
        ))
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
