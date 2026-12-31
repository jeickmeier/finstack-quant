//! Pricing and metric helpers for interest-rate instruments.
//!
use crate::irs::{InterestRateSwap, resolve_fixed_leg, resolve_float_leg};
use crate::{FixedLegSpec, FloatLegSpec};
use crate::{
    vol_resolution::QuoteSelection, vol_resolution::ResolvedVolatility,
    vol_resolution::VolatilityRequest, vol_resolution::resolve_volatility,
};
use finstack_quant_cashflows::builder::FloatingLegCompounding;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{
    BusinessDayConvention, Date, DayCount, DayCountContextState, StubKind, Tenor, VolatilityClock,
};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::Attributes;
use finstack_quant_core::types::{CalendarId, CurveId, InstrumentId};
use finstack_quant_core::validation;
use finstack_quant_core::{Error, Result};
use finstack_quant_models::types::OptionType;
use finstack_quant_models::volatility::VolatilityConvention;
use finstack_quant_models::volatility::sabr::SabrParameters;
use finstack_quant_valuations_core::impl_instrument_base;
use finstack_quant_valuations_core::instruments::PayReceive;
use finstack_quant_valuations_core::instruments::pricing::volatility::validate_sigma;
use finstack_quant_valuations_core::instruments::pricing_overrides::VolSurfaceExtrapolation;
use rust_decimal::Decimal;
use rust_decimal::prelude::ToPrimitive;

use super::definitions::CashSettlementMethod;
use crate::VolatilityModel;
use finstack_quant_valuations_core::instruments::SettlementType;

/// European swaption instrument
///
/// # Exercise lifecycle boundary
///
/// `Instrument::value` prices the option claim through expiry. At expiry it
/// returns model-free intrinsic value; after expiry it returns zero. For
/// physical settlement, trade lifecycle infrastructure must materialize the
/// delivered [`InterestRateSwap`] from `underlying_fixed_leg`,
/// `underlying_float_leg`, `notional`, and `option_type`. This instrument does
/// not retain an exercised swap position after expiry.
#[derive(
    Clone,
    Debug,
    serde::Serialize,
    serde::Deserialize,
    finstack_quant_valuations_macros::FinancialBuilder,
    schemars::JsonSchema,
)]
#[serde(deny_unknown_fields, remote = "Self")]
pub struct Swaption {
    /// Unique instrument identifier
    pub id: InstrumentId,
    /// Option type (payer or receiver swaption)
    pub option_type: OptionType,
    /// Notional amount of underlying swap
    pub notional: Money,
    /// Option expiry date
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub expiry: Date,
    /// Settlement method (physical or cash)
    pub settlement: SettlementType,
    /// Cash settlement annuity method (only used when settlement = Cash).
    ///
    /// - `CollateralizedCashPrice`: Actual collateral-discounted fixed-leg annuity
    /// - `ParYield`: Flat-yield cash annuity
    pub cash_settlement_method: CashSettlementMethod,
    /// Explicit annual quote family. Shifted Black uses the active source displacement.
    pub vol_model: VolatilityModel,
    /// Volatility source ID for option pricing. A dated SABR cube needs an
    /// ACT/365F expiry clock anchored at the valuation date.
    pub vol_surface_id: CurveId,
    /// Complete fixed leg of the underlying swap.
    pub underlying_fixed_leg: FixedLegSpec,
    /// Complete floating leg of the underlying swap.
    pub underlying_float_leg: FloatLegSpec,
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
    /// Optional SABR volatility model parameters
    pub sabr_params: Option<SabrParameters>,
    /// Attributes for scenario selection and grouping
    #[builder(default)]
    #[serde(default)]
    pub attributes: Attributes,
    /// Opening source date for the market-frozen theta reprice.
    #[serde(skip)]
    #[builder(skip)]
    pub(super) theta_vol_source_date: Option<Date>,
}

finstack_quant_valuations_core::validate_on_deserialize!(Swaption);

pub(super) struct VanillaSwaptionUnderlier {
    pub strike: Decimal,
    pub underlying_start_date: Date,
    pub underlying_maturity: Date,
    pub fixed_frequency: Tenor,
    pub float_frequency: Tenor,
    pub fixed_day_count: DayCount,
    pub float_day_count: DayCount,
    pub discount_curve_id: CurveId,
    pub forward_curve_id: CurveId,
    pub calendar_id: Option<CalendarId>,
}

/// Whether the swaption uses USD overnight swap conventions.
///
/// USD overnight swaps use the same adjusted periods for calibration, fixed
/// annuities and floating projection. Payment lags apply after adjustment.
///
/// # Arguments
///
/// * `currency` - Currency of the underlying swap.
/// * `compounding` - Floating coupon convention distinguishing overnight and term rates.
pub fn is_usd_overnight(currency: Currency, compounding: FloatingLegCompounding) -> bool {
    currency == Currency::USD && compounding.is_overnight()
}

impl VanillaSwaptionUnderlier {
    /// Vanilla underlier with the USD market-standard leg conventions:
    /// semi-annual 30/360 fixed leg versus quarterly ACT/360 floating leg,
    /// no holiday calendar.
    pub(super) fn standard(
        strike: Decimal,
        swap_start: Date,
        swap_end: Date,
        discount_curve_id: CurveId,
        forward_curve_id: CurveId,
    ) -> Self {
        Self {
            strike,
            underlying_start_date: swap_start,
            underlying_maturity: swap_end,
            fixed_frequency: Tenor::semi_annual(),
            float_frequency: Tenor::quarterly(),
            fixed_day_count: DayCount::Thirty360,
            float_day_count: DayCount::Act360,
            discount_curve_id,
            forward_curve_id,
            calendar_id: None,
        }
    }
}

pub(super) fn vanilla_underlier(
    underlier: VanillaSwaptionUnderlier,
) -> Result<(FixedLegSpec, FloatLegSpec)> {
    let calendar = underlier.calendar_id.as_ref().map(ToString::to_string);
    let fixed = FixedLegSpec {
        discount_curve_id: underlier.discount_curve_id.clone(),
        rate: underlier.strike,
        frequency: underlier.fixed_frequency,
        day_count: underlier.fixed_day_count,
        business_day_convention: BusinessDayConvention::ModifiedFollowing,
        calendar_id: calendar.clone().map(Into::into),
        stub: StubKind::None,
        start: underlier.underlying_start_date,
        end: underlier.underlying_maturity,

        payment_lag_days: 0,
        end_of_month: false,
    };
    let compounding =
        finstack_quant_valuations_core::instruments::pricing::overnight_conventions::compounding_from_index_id(
            underlier.forward_curve_id.as_str(),
        )?
        .unwrap_or(FloatingLegCompounding::Simple);
    let float = FloatLegSpec {
        discount_curve_id: underlier.discount_curve_id,
        index_id: underlier.forward_curve_id.as_str().into(),
        forward_curve_id: underlier.forward_curve_id,
        spread_bp: Decimal::ZERO,
        frequency: underlier.float_frequency,
        // Floating accrual follows the referenced index and can differ from the
        // fixed-leg convention (for example SONIA uses ACT/365F).
        day_count: underlier.float_day_count,
        business_day_convention: BusinessDayConvention::ModifiedFollowing,
        calendar_id: calendar.clone().map(Into::into),
        stub: StubKind::None,
        reset_lag_days: 0,
        fixing_calendar_id: calendar.map(Into::into),
        start: underlier.underlying_start_date,
        end: underlier.underlying_maturity,
        compounding,
        payment_lag_days: 0,
        end_of_month: false,
    };
    Ok((fixed, float))
}

impl Swaption {
    /// Fixed rate of the underlying swap.
    pub fn get_strike(&self) -> Decimal {
        self.underlying_fixed_leg.rate
    }

    /// Start date shared by both underlying legs.
    pub fn get_underlying_start_date(&self) -> Date {
        self.underlying_fixed_leg.start
    }

    /// End date shared by both underlying legs.
    pub fn get_underlying_maturity(&self) -> Date {
        self.underlying_fixed_leg.end
    }

    /// Fixed-leg payment frequency.
    pub fn get_fixed_frequency(&self) -> Tenor {
        self.underlying_fixed_leg.frequency
    }

    /// Fixed-leg accrual convention.
    pub fn get_fixed_day_count(&self) -> DayCount {
        self.underlying_fixed_leg.day_count
    }

    /// Discount curve selected by the underlying legs.
    pub fn get_discount_curve_id(&self) -> &CurveId {
        &self.underlying_fixed_leg.discount_curve_id
    }

    /// Forward curve selected by the floating leg.
    pub fn get_forward_curve_id(&self) -> &CurveId {
        &self.underlying_float_leg.forward_curve_id
    }

    pub(crate) fn strike_f64(&self) -> Result<f64> {
        self.get_strike().to_f64().ok_or_else(|| {
            Error::Validation("Swaption strike could not be converted to f64".to_string())
        })
    }

    /// Validate structural invariants.
    ///
    /// Checks date ordering (expiry <= underlying_start_date < underlying_maturity), notional
    /// finiteness and positivity, and strike finiteness and magnitude.
    pub fn validate(&self) -> Result<()> {
        validation::validate_money_gt(self.notional, 0.into(), "swaption notional")?;

        validation::validate_date_range_non_strict(
            self.expiry,
            self.get_underlying_start_date(),
            "swaption expiry vs underlying_start_date",
        )?;
        validation::validate_date_range_strict(
            self.get_underlying_start_date(),
            self.get_underlying_maturity(),
            "swaption underlying_start_date vs underlying_maturity",
        )?;

        let strike = self.strike_f64()?;
        validation::validate_f64_finite(strike, "swaption strike")?;
        crate::rate_validation::validate_f64_abs_le(
            strike,
            2.0,
            "swaption strike",
            Some(" (rate)"),
        )?;

        self.underlying_fixed_leg.validate()?;
        self.underlying_float_leg.validate()?;
        if self.underlying_fixed_leg.start != self.underlying_float_leg.start
            || self.underlying_fixed_leg.end != self.underlying_float_leg.end
        {
            return Err(Error::Validation(
                "swaption fixed and floating leg spans must match".to_string(),
            ));
        }
        if self.underlying_fixed_leg.discount_curve_id
            != self.underlying_float_leg.discount_curve_id
        {
            return Err(Error::Validation(
                "swaption fixed and floating leg discount curves must match".to_string(),
            ));
        }

        Ok(())
    }

    /// Create a canonical example swaption for testing and documentation.
    ///
    /// Returns a 1Y x 5Y payer swaption (1 year to expiry, 5 year swap tenor).
    pub fn example() -> finstack_quant_core::Result<Self> {
        let strike = Decimal::try_from(0.03).map_err(|e: rust_decimal::Error| {
            finstack_quant_core::Error::Validation(e.to_string())
        })?;
        let swap_start = time::macros::date!(2027 - 01 - 17);
        let swap_end = time::macros::date!(2032 - 01 - 17);
        let discount_curve_id = CurveId::new("USD-OIS");
        let (underlying_fixed_leg, underlying_float_leg) =
            vanilla_underlier(VanillaSwaptionUnderlier::standard(
                strike,
                swap_start,
                swap_end,
                discount_curve_id,
                CurveId::new("USD-OIS"),
            ))?;
        Ok(Self {
            id: InstrumentId::new("SWPN-1Yx5Y-USD"),
            option_type: OptionType::Call,
            notional: Money::from((10_000_000_i64, Currency::USD)),
            expiry: time::macros::date!(2027 - 01 - 15),
            settlement: SettlementType::Cash,
            cash_settlement_method: CashSettlementMethod::CollateralizedCashPrice,
            vol_model: VolatilityModel::Black,
            vol_surface_id: CurveId::new("USD-SWPNVOL"),
            underlying_fixed_leg,
            underlying_float_leg,
            instrument_pricing_overrides: Default::default(),
            metric_pricing_overrides: Default::default(),
            scenario_pricing_overrides: Default::default(),
            sabr_params: None,
            attributes: Attributes::new(),
            theta_vol_source_date: None,
        })
    }

    pub(crate) fn is_usd_overnight(&self) -> bool {
        is_usd_overnight(
            self.notional.currency(),
            self.underlying_float_leg.compounding,
        )
    }

    /// Underlying swap with a zero fixed rate on the receive side, used to
    /// value the floating leg for the forward swap rate.
    fn underlier_irs(&self) -> Result<InterestRateSwap> {
        let mut fixed = self.underlying_fixed_leg.clone();
        fixed.rate = finstack_quant_core::decimal::f64_to_decimal(0.0)?;
        let irs = InterestRateSwap::builder()
            .id(InstrumentId::new(format!("{}:UNDERLIER", self.id.as_str())))
            .notional(self.notional)
            .side(PayReceive::Receive)
            .fixed_leg(fixed)
            .float_leg(self.underlying_float_leg.clone())
            .adjust_fixed_accrual_dates(self.is_usd_overnight())
            .adjust_float_accrual_dates(self.is_usd_overnight())
            .build()?;
        irs.validate()?;
        Ok(irs)
    }

    fn underlying_tenor_years(&self) -> Result<f64> {
        super::super::contractual_swap_tenor_years(
            self.get_underlying_start_date(),
            self.get_underlying_maturity(),
        )
    }

    // Pricing Methods (moved from engine for direct access)

    /// Calendar-year time reproduces the SWPM normal yield value across leap years.
    fn quote_clock(&self, as_of: Date, model: VolatilityModel) -> Result<VolatilityClock> {
        let basis = if model == VolatilityModel::Normal && self.is_usd_overnight() {
            DayCount::ActAct
        } else {
            DayCount::Act365F
        };
        VolatilityClock::new(as_of, basis, DayCountContextState::default())
    }

    fn normal_surface_clock(&self, market: &MarketContext) -> Option<VolatilityClock> {
        if self.vol_model != VolatilityModel::Normal || !self.is_usd_overnight() {
            return None;
        }
        market
            .get_surface(self.vol_surface_id.as_str())
            .ok()?
            .expiry_clock()
            .cloned()
    }

    /// Preserve calibrated SABR time and the anchor of an explicitly dated normal surface.
    fn source_clock(&self, market: &MarketContext, source_date: Date) -> Result<VolatilityClock> {
        if self
            .instrument_pricing_overrides
            .market_quotes
            .implied_volatility
            .is_some()
        {
            return self.quote_clock(source_date, self.vol_model);
        }
        if self.sabr_params.is_some() || market.get_vol_cube(self.vol_surface_id.as_str()).is_ok() {
            return VolatilityClock::new(
                source_date,
                DayCount::Act365F,
                DayCountContextState::default(),
            );
        }
        if let Some(clock) = self.normal_surface_clock(market) {
            if clock.get_reference_date() != source_date {
                return Err(Error::Validation(format!(
                    "Swaption volatility surface '{}' requires a reference date of {source_date}, got {}",
                    self.vol_surface_id,
                    clock.get_reference_date()
                )));
            }
            return Ok(clock);
        }
        self.quote_clock(source_date, self.vol_model)
    }

    /// Return the model-independent terminal value at or after expiry.
    ///
    /// Exactly at expiry this is the exercise-date intrinsic value. After
    /// expiry the option claim is zero. A physically delivered underlying swap
    /// is a separate post-exercise position and is not embedded in this value.
    ///
    /// # Arguments
    ///
    /// * `curves` - Market context used to resolve the forward swap rate and
    ///   settlement annuity exactly at expiry.
    /// * `as_of` - Valuation date compared with the contractual exercise date.
    ///
    /// # Returns
    ///
    /// `Ok(None)` before expiry, intrinsic value at expiry, or zero afterward.
    ///
    /// # Errors
    ///
    /// Returns an error when
    /// the forward rate or annuity required at exact expiry cannot be resolved.
    pub(crate) fn terminal_value(
        &self,
        curves: &MarketContext,
        as_of: Date,
    ) -> Result<Option<Money>> {
        match self.terminal_value_raw(curves, as_of)? {
            Some(pv) => Ok(Some(Money::from_model_value(pv, self.notional.currency())?)),
            None => Ok(None),
        }
    }

    pub(crate) fn terminal_value_raw(
        &self,
        curves: &MarketContext,
        as_of: Date,
    ) -> Result<Option<f64>> {
        if as_of < self.expiry {
            return Ok(None);
        }
        if as_of > self.expiry {
            return Ok(Some(0.0));
        }

        let (forward, annuity) = self.forward_and_annuity(curves, as_of)?;
        let strike = self.strike_f64()?;
        let intrinsic = match self.option_type {
            OptionType::Call => (forward - strike).max(0.0),
            OptionType::Put => (strike - forward).max(0.0),
        };

        Ok(Some(intrinsic * annuity * self.notional.amount()))
    }

    /// Price on the same settlement annuity and dated quote used for risk.
    pub(crate) fn price_quote_at_raw(&self, inputs: GreekInputs) -> Result<f64> {
        use finstack_quant_models::closed_form::{
            bachelier_price, black_shifted_price, black76_price,
        };
        let sigma = validate_sigma(inputs.sigma)?;
        let expiry = inputs.time_to_expiry;
        let forward = inputs.forward;
        let strike = self.strike_f64()?;
        let unit = match inputs.quote().convention {
            VolatilityConvention::Normal => {
                bachelier_price(forward, strike, sigma, expiry, self.option_type)
            }
            VolatilityConvention::Lognormal => {
                black76_price(forward, strike, sigma, expiry, self.option_type)
            }
            VolatilityConvention::ShiftedLognormal { shift } => {
                black_shifted_price(forward, strike, sigma, expiry, shift, self.option_type)
            }
        }?;
        Ok(unit * inputs.annuity * self.notional.amount())
    }

    /// Price a live swaption at the explicit quote's option time.
    fn price_resolved_quote(
        &self,
        curves: &MarketContext,
        quote: ResolvedVolatility,
        as_of: Date,
        time_to_expiry: f64,
    ) -> Result<Money> {
        let (forward, annuity) = self.forward_and_annuity(curves, as_of)?;
        let pv = self.price_quote_at_raw(GreekInputs {
            forward,
            annuity,
            sigma: quote.sigma,
            convention: quote.convention,
            time_to_expiry,
        })?;
        Money::from_model_value(pv, self.notional.currency())
    }

    /// A scalar or authored smile must carry its own shift. It cannot
    /// borrow a shift from an otherwise unused same-ID market source.
    fn authored_convention(&self) -> Result<VolatilityConvention> {
        let shift = self.sabr_params.as_ref().and_then(SabrParameters::shift);
        match (self.vol_model, shift) {
            (VolatilityModel::Normal, _) => Ok(VolatilityConvention::Normal),
            (VolatilityModel::Black, None) => Ok(VolatilityConvention::Lognormal),
            (VolatilityModel::ShiftedBlack, Some(shift)) => {
                Ok(VolatilityConvention::ShiftedLognormal { shift })
            }
            _ => Err(finstack_quant_core::Error::Validation(
                "swaption Black quote family and authored displacement disagree".into(),
            )),
        }
    }

    /// Black PV in the elected Black family. Shifted Black requires the authored SABR displacement.
    ///
    /// # Arguments
    ///
    /// * `market` - Projection and discount curves. Explicit volatility bypasses market volatility sources.
    /// * `volatility` - Finite non-negative relative volatility as a decimal per square-root year.
    /// * `as_of` - Valuation date; past expiry has no remaining option value.
    ///
    /// # Errors
    ///
    /// Returns an error for missing curves, invalid volatility, or non-positive shifted forward/strike.
    pub fn price_black(
        &self,
        market: &MarketContext,
        volatility: f64,
        as_of: Date,
    ) -> Result<Money> {
        if let Some(value) = self.terminal_value(market, as_of)? {
            return Ok(value);
        }
        let expiry = self
            .quote_clock(as_of, VolatilityModel::Black)?
            .expiry_time(self.expiry)?;
        // The explicit Black pricer can also be called on a Normal ticket.
        // Only a shifted election can use an authored displacement.
        let convention = match self.vol_model {
            VolatilityModel::Normal => VolatilityConvention::Lognormal,
            VolatilityModel::Black | VolatilityModel::ShiftedBlack => self.authored_convention()?,
        };
        let quote = ResolvedVolatility {
            sigma: validate_sigma(volatility)?,
            convention,
        };
        self.price_resolved_quote(market, quote, as_of, expiry)
    }

    /// Bachelier PV in absolute normal-volatility units.
    ///
    /// # Arguments
    ///
    /// * `market` - Curves used to project the underlying swap and discount its annuity.
    /// * `volatility` - Finite non-negative normal volatility in decimal rate units per square-root year.
    /// * `as_of` - Valuation date; past expiry has no remaining option value.
    ///
    /// # Errors
    ///
    /// Returns an error for missing curves, invalid volatility, or invalid contractual cashflows.
    pub fn price_normal(
        &self,
        market: &MarketContext,
        volatility: f64,
        as_of: Date,
    ) -> Result<Money> {
        let sigma = validate_sigma(volatility)?;
        if let Some(value) = self.terminal_value(market, as_of)? {
            return Ok(value);
        }
        self.price_resolved_quote(
            market,
            ResolvedVolatility {
                sigma,
                convention: VolatilityConvention::Normal,
            },
            as_of,
            self.quote_clock(as_of, VolatilityModel::Normal)?
                .expiry_time(self.expiry)?,
        )
    }

    /// Calculate annuity based on settlement type and cash settlement method.
    ///
    /// # Settlement Types
    ///
    /// - **Physical**: Always uses `swap_annuity()` (actual PV01 from discount curve)
    /// - **Cash**: Uses the method specified by `cash_settlement_method`:
    ///   - `CollateralizedCashPrice`: Actual collateral-discounted fixed-leg annuity
    ///   - `ParYield`: Flat-yield cash annuity
    ///
    /// # Arguments
    ///
    /// * `disc` - Discounting callback or curve used to present-value path cashflows
    /// * `as_of` - Valuation or observation date that anchors discounting and schedule logic
    /// * `forward_rate` - Swap rate in decimal used only for `ParYield` cash settlement
    ///   (the closed-form flat-yield annuity). Ignored for physical settlement and
    ///   `CollateralizedCashPrice`.
    pub fn annuity(&self, disc: &dyn Discounting, as_of: Date, forward_rate: f64) -> Result<f64> {
        self.settlement_annuity(disc, as_of, forward_rate, None)
    }

    fn settlement_annuity(
        &self,
        disc: &dyn Discounting,
        as_of: Date,
        forward_rate: f64,
        physical: Option<f64>,
    ) -> Result<f64> {
        match (self.settlement, self.cash_settlement_method) {
            (SettlementType::Cash, CashSettlementMethod::ParYield) => {
                // The cash amount is paid on the underlying swap's effective date.
                let df =
                    Discounting::df_between_dates(disc, as_of, self.get_underlying_start_date())?;
                Ok(self.cash_annuity_par_yield(forward_rate)? * df)
            }
            (SettlementType::Physical, _)
            | (SettlementType::Cash, CashSettlementMethod::CollateralizedCashPrice) => {
                physical.map_or_else(|| self.swap_annuity(disc, as_of), Ok)
            }
        }
    }

    /// Discounted fixed-leg PV01 (annuity) of the underlying swap schedule (Physical Settlement).
    ///
    /// # Time Basis
    ///
    /// Uses curve-consistent relative discount factors via `Discounting::df_between_dates`:
    /// - DF from `as_of` to each payment date is computed using the discount curve's
    ///   own base_date and day_count (not the instrument's day_count).
    /// - Accrual fractions use the instrument's day_count (correct for coupon calculation).
    pub fn swap_annuity(&self, disc: &dyn Discounting, as_of: Date) -> Result<f64> {
        let periods = self.fixed_schedule_periods()?;
        crate::irs::cashflow::fixed_leg_annuity(&periods, disc, as_of, as_of)
    }

    /// Accrual periods of the underlying fixed leg.
    fn fixed_schedule_periods(
        &self,
    ) -> Result<Vec<finstack_quant_cashflows::builder::SchedulePeriod>> {
        #[cfg(test)]
        crate::swaption::metric_reuse::FIXED_BUILDS.with(|n| n.set(n.get() + 1));
        let fixed = resolve_fixed_leg(
            &self.underlying_fixed_leg,
            &self.underlying_float_leg.index_id,
            &format_args!("Swaption '{}'", self.id),
        )?;
        finstack_quant_cashflows::builder::build_periods(
            fixed.schedule_params(self.is_usd_overnight()),
        )
    }

    /// Cash settlement annuity using the par-yield method.
    ///
    /// Returns the **undiscounted** cash annuity as of the settlement date
    /// (the underlying swap's effective date). Callers pricing as of an earlier
    /// date must discount by `DF(as_of → settlement)`; [`Self::annuity`]
    /// applies that discounting in the `ParYield` arm.
    ///
    /// # Formula
    ///
    /// ```text
    /// A(S) = Σᵢ₌₁ⁿ (1/m) / (1 + S/m)ⁱ = (1 − (1 + S/m)^{−n}) / S
    /// ```
    ///
    /// where `S` is the settlement swap rate, `m` the fixed-leg payments per
    /// year and `n` the number of payment periods of the underlying fixed
    /// leg's schedule. `n` is counted from the schedule, not derived from a
    /// day-count year fraction: an annual ACT/360 leg over five years has five
    /// periods although its accruals sum to 5.07.
    ///
    /// The swap rate is used as a flat discount rate across all periods, which
    /// is the contractual definition of the method rather than a curve
    /// valuation. Confirmations that specify collateralized cash price should
    /// use [`CashSettlementMethod::CollateralizedCashPrice`].
    ///
    /// When `forward_rate ≈ 0` the annuity is `n/m`. Payments per year follow
    /// [`Tenor::payments_per_year`].
    ///
    /// # Arguments
    ///
    /// * `forward_rate` - Settlement swap rate `S` as a decimal.
    ///
    /// # Errors
    ///
    /// Returns an error when the fixed schedule cannot be built, the tenor
    /// frequency is invalid, or `1 + forward_rate / m <= 0`.
    pub fn cash_annuity_par_yield(&self, forward_rate: f64) -> Result<f64> {
        Ok(self
            .cash_annuity_par_yield_with_derivatives(forward_rate)?
            .0)
    }

    /// Undiscounted par-yield settlement annuity and its first two derivatives
    /// with respect to the settlement swap rate `F`.
    ///
    /// Evaluates `A(F) = Σᵢ₌₁ⁿ (1/m)(1 + F/m)⁻ⁱ`, `A'(F)`, and `A''(F)` with a
    /// fourth-order series expansion near `F = 0` to preserve accuracy across
    /// the zero-rate limit.
    pub(crate) fn cash_annuity_par_yield_with_derivatives(
        &self,
        forward_rate: f64,
    ) -> Result<(f64, f64, f64)> {
        let periods = self.fixed_schedule_periods()?;
        let m = self.get_fixed_frequency().payments_per_year()?;
        let n = periods.len() as f64;
        if !forward_rate.is_finite() || !m.is_finite() || m <= 0.0 {
            return Err(Error::Validation(format!(
                "par_yield_annuity requires finite rate and positive frequency m, got rate={forward_rate}, m={m}"
            )));
        }
        let x = forward_rate / m;
        if 1.0 + x <= 0.0 {
            return Err(Error::Validation(format!(
                "par_yield_annuity requires 1 + rate / m > 0, got rate={forward_rate}, m={m}"
            )));
        }
        let tenor_years = n / m;
        if x.abs() < 1e-3 && (n * x).abs() < 1e-3 {
            let c1 = -(n + 1.0) / 2.0;
            let c2 = (n + 1.0) * (n + 2.0) / 6.0;
            let c3 = -(n + 1.0) * (n + 2.0) * (n + 3.0) / 24.0;
            let c4 = (n + 1.0) * (n + 2.0) * (n + 3.0) * (n + 4.0) / 120.0;
            return Ok((
                crate::cms_common::par_annuity(forward_rate, tenor_years, m)?,
                tenor_years / m * (c1 + x * (2.0 * c2 + x * (3.0 * c3 + x * 4.0 * c4))),
                tenor_years / (m * m) * (2.0 * c2 + x * (6.0 * c3 + x * 12.0 * c4)),
            ));
        }
        let q = (-n * x.ln_1p()).exp();
        let b = -(-n * x.ln_1p()).exp_m1();
        let bp = n * q / (m + forward_rate);
        let bpp = -n * (n + 1.0) * q / (m + forward_rate).powi(2);
        Ok((
            crate::cms_common::par_annuity(forward_rate, tenor_years, m)?,
            bp / forward_rate - b / forward_rate.powi(2),
            bpp / forward_rate - 2.0 * bp / forward_rate.powi(2) + 2.0 * b / forward_rate.powi(3),
        ))
    }

    /// Invert a live gross European swaption premium on the selected quote law.
    ///
    /// Uses [`finstack_quant_models::closed_form::implied_vol`] with log-OTM
    /// Brent search and paired gross-PV and OTM time-value replay gates under
    /// `controls`, without consulting any market volatility surface, cube, or
    /// fitted model.
    ///
    /// # Arguments
    ///
    /// * `market` - Market context supplying the discount and projection curves
    ///   for the live forward swap rate and settlement annuity.
    /// * `as_of` - Valuation date; must be strictly before `self.expiry`.
    /// * `target_premium` - Finite non-negative gross option premium as a
    ///   [`Money`] in `self.notional.currency()`.
    /// * `controls` - Explicit annual-volatility bracket and paired currency
    ///   acceptance tolerances ([`finstack_quant_models::closed_form::IvControls`]).
    ///
    /// # Errors
    ///
    /// Returns a validation error at or after expiry, for currency mismatch,
    /// non-positive notional or annuity, invalid quote coordinates, premiums
    /// below intrinsic or at/above Black's exclusive upper bound, exhausted
    /// search budget, or failed gross/OTM replay tolerances.
    pub fn implied_vol(
        &self,
        market: &MarketContext,
        as_of: Date,
        target_premium: Money,
        controls: &finstack_quant_models::closed_form::IvControls,
    ) -> Result<f64> {
        use finstack_quant_models::closed_form::{IvControls, OptionModel, implied_vol};

        self.validate()?;
        if as_of >= self.expiry {
            return Err(Error::Validation(format!(
                "swaption implied vol is undefined at or after expiry ({as_of} >= {})",
                self.expiry
            )));
        }
        if target_premium.currency() != self.notional.currency() {
            return Err(Error::Validation(format!(
                "swaption implied vol target currency {} does not match notional currency {}",
                target_premium.currency(),
                self.notional.currency()
            )));
        }
        let target = target_premium.amount();
        validation::validate_f64_non_negative(target, "swaption target premium")?;
        let notional = self.notional.amount();
        validation::validate_f64_positive(notional, "swaption notional")?;

        let (forward, annuity) = self.forward_and_annuity(market, as_of)?;
        validation::validate_f64_positive(annuity, "swaption settlement annuity")?;
        let weight = validation::require_finite_f64(notional * annuity, "swaption annuity weight")?;
        validation::validate_f64_positive(weight, "swaption annuity weight")?;

        let convention = self.authored_convention()?;
        let expiry = self
            .quote_clock(as_of, self.vol_model)?
            .expiry_time(self.expiry)?;
        let strike = self.strike_f64()?;
        let is_call = self.option_type == OptionType::Call;
        let model = match convention {
            VolatilityConvention::Normal => OptionModel::Bachelier {
                forward,
                strike,
                expiry,
                is_call,
            },
            VolatilityConvention::Lognormal => OptionModel::Black76 {
                forward,
                strike,
                expiry,
                is_call,
            },
            VolatilityConvention::ShiftedLognormal { shift } => OptionModel::ShiftedBlack {
                forward,
                strike,
                expiry,
                shift,
                is_call,
            },
        };
        let unit_price = target / weight;
        let unit_abs_tol = controls.get_price_abs_tol() / weight;
        if controls.get_price_abs_tol() > 0.0 && unit_abs_tol == 0.0 {
            return Err(Error::Validation(
                "swaption implied vol price_abs_tol underflows when normalized by notional * annuity"
                    .into(),
            ));
        }
        let unit_controls = IvControls::new(
            controls.get_max_vol(),
            controls.get_vol_tol(),
            controls.get_max_iterations(),
            unit_abs_tol,
            controls.get_price_rel_tol(),
        )?;
        implied_vol(&model, unit_price, &unit_controls)
    }

    /// Whether the discount-factor telescoping shortcut exactly reproduces the
    /// configured underlying swap.
    fn can_use_single_curve_forward_shortcut(&self, as_of: Date) -> bool {
        let fixed = &self.underlying_fixed_leg;
        let float = &self.underlying_float_leg;
        let supported_compounding = matches!(
            float.compounding,
            FloatingLegCompounding::Simple
                | FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 }
        );

        as_of <= fixed.start
            && float.forward_curve_id == fixed.discount_curve_id
            && float.spread_bp.is_zero()
            && fixed.payment_lag_days == 0
            && float.payment_lag_days == 0
            && fixed.frequency == float.frequency
            && fixed.day_count == float.day_count
            && fixed.business_day_convention == float.business_day_convention
            && fixed.calendar_id == float.calendar_id
            && fixed.stub == float.stub
            && fixed.end_of_month == float.end_of_month
            && supported_compounding
    }

    /// Forward par swap rate implied by float-leg PV and fixed-leg annuity.
    ///
    /// For a single discount-backed projection, matching legs can use the fixed
    /// schedule, while simple coupons with different schedules use the floating
    /// leg's own periods. Other configurations use the underlying IRS pricer.
    ///
    /// # Arguments
    ///
    /// * `market` - Discount and projection curves for the underlying swap. A
    ///   linked overnight projection must supply the floating leg's contractual index.
    /// * `as_of` - Valuation date for discounting future coupon cash flows.
    pub fn forward_swap_rate(&self, market: &MarketContext, as_of: Date) -> Result<f64> {
        let disc = market.get_discounting(self.get_discount_curve_id().as_ref())?;
        Ok(self
            .forward_and_physical_annuity(market, as_of, disc.as_ref())?
            .0)
    }

    pub(crate) fn forward_and_annuity(
        &self,
        market: &MarketContext,
        as_of: Date,
    ) -> Result<(f64, f64)> {
        let disc = market.get_discounting(self.get_discount_curve_id().as_ref())?;
        let (forward, physical) =
            self.forward_and_physical_annuity(market, as_of, disc.as_ref())?;
        let annuity = self.settlement_annuity(disc.as_ref(), as_of, forward, Some(physical))?;
        Ok((forward, annuity))
    }

    fn forward_and_physical_annuity(
        &self,
        market: &MarketContext,
        as_of: Date,
        disc: &dyn Discounting,
    ) -> Result<(f64, f64)> {
        let float = &self.underlying_float_leg;
        market.validate_projection_index(&float.forward_curve_id, &float.index_id)?;
        if self.can_use_single_curve_forward_shortcut(as_of) {
            let periods = self.fixed_schedule_periods()?;
            let (float_pv, annuity) = single_curve_float_leg_pv(disc, as_of, &periods, 0.0)?;
            let forward = if annuity.abs() < 1e-10 {
                0.0
            } else {
                float_pv / annuity
            };
            return Ok((forward, annuity));
        }

        let annuity = self.swap_annuity(disc, as_of)?;
        if annuity.abs() < 1e-10 {
            return Ok((0.0, annuity));
        }
        if as_of <= float.start
            && float.forward_curve_id == self.underlying_fixed_leg.discount_curve_id
            && matches!(float.compounding, FloatingLegCompounding::Simple)
            && market.get_forward(float.forward_curve_id.as_ref()).is_err()
        {
            let forward = self.single_curve_forward_from_float_schedule(disc, as_of, annuity)?;
            return Ok((forward, annuity));
        }

        let underlier = self.underlier_irs()?;
        #[cfg(test)]
        crate::swaption::metric_reuse::FLOAT_PROJECTIONS.with(|n| n.set(n.get() + 1));
        let pv_float = underlier.pv_float_leg(market, as_of)?;
        Ok((pv_float / (self.notional.amount() * annuity), annuity))
    }

    fn single_curve_forward_from_float_schedule(
        &self,
        disc: &dyn Discounting,
        as_of: Date,
        fixed_annuity: f64,
    ) -> Result<f64> {
        let float = resolve_float_leg(
            &self.underlying_float_leg,
            &format_args!("Swaption '{}'", self.id),
        )?;
        let periods = finstack_quant_cashflows::builder::build_periods(float.schedule_params(
            float.calendar_or_weekends(),
            Some(float.reset_lag_days),
            false,
        )?)?;
        let spread = float.spread_bp.as_f64() / 10_000.0;
        let (float_pv, _) = single_curve_float_leg_pv(disc, as_of, &periods, spread)?;
        Ok(float_pv / fixed_annuity)
    }

    /// Resolve the active volatility in the configured pricing convention.
    ///
    /// Scalar overrides precede SABR parameters, which precede the market source.
    /// Normal volatility is in decimal rate units; Black volatility is relative.
    ///
    /// # Arguments
    ///
    /// * `market` - Market context containing the configured volatility source.
    /// * `forward` - Unshifted forward swap rate as a decimal.
    /// * `time_to_expiry` - Finite positive expiry in years on the source's
    ///   numeric axis. Dated pricing separately qualifies the calibration clock.
    ///
    /// # Errors
    ///
    /// Returns an error for missing inputs, incompatible quote conventions, or invalid volatility.
    pub fn resolve_volatility(
        &self,
        market: &MarketContext,
        forward: f64,
        time_to_expiry: f64,
    ) -> Result<f64> {
        Ok(self
            .resolve_volatility_quote(market, forward, time_to_expiry, None)?
            .sigma)
    }

    pub(crate) fn resolve_volatility_quote_on_date(
        &self,
        market: &MarketContext,
        forward: f64,
        as_of: Date,
    ) -> Result<(ResolvedVolatility, f64)> {
        let source_date = self.theta_vol_source_date.unwrap_or(as_of);
        let source_clock = self.source_clock(market, source_date)?;
        let source_expiry = source_clock.expiry_time(self.expiry)?;
        let time_to_expiry = if source_date == as_of {
            source_expiry
        } else {
            VolatilityClock::new(
                as_of,
                source_clock.get_day_count(),
                source_clock.get_context().clone(),
            )?
            .expiry_time(self.expiry)?
        };
        let quote =
            self.resolve_volatility_quote(market, forward, source_expiry, Some(source_clock))?;
        Ok((quote, time_to_expiry))
    }

    fn resolve_volatility_quote(
        &self,
        curves: &MarketContext,
        forward: f64,
        time_to_expiry: f64,
        required_cube_clock: Option<VolatilityClock>,
    ) -> Result<ResolvedVolatility> {
        let strike = self.strike_f64()?;
        let overrides = &self.instrument_pricing_overrides.market_quotes;
        let quote = if let Some(sigma) = overrides.implied_volatility {
            ResolvedVolatility {
                sigma: validate_sigma(sigma)?,
                convention: self.authored_convention()?,
            }
        } else if let Some(params) = &self.sabr_params {
            let convention = self.authored_convention()?;
            let sigma = params.implied_vol(forward, strike, time_to_expiry, convention)?;
            ResolvedVolatility {
                sigma: validate_sigma(sigma)?,
                convention,
            }
        } else {
            let convention = match self.vol_model {
                VolatilityModel::Normal => QuoteSelection::Exact(VolatilityConvention::Normal),
                VolatilityModel::Black => QuoteSelection::Exact(VolatilityConvention::Lognormal),
                VolatilityModel::ShiftedBlack => QuoteSelection::ShiftedBlack,
            };
            resolve_volatility(
                overrides,
                curves,
                self.vol_surface_id.as_str(),
                VolatilityRequest {
                    expiry: time_to_expiry,
                    tenor: Some(self.underlying_tenor_years()?),
                    strike,
                    convention,
                    clamp: !matches!(
                        self.instrument_pricing_overrides
                            .model_config
                            .vol_surface_extrapolation,
                        VolSurfaceExtrapolation::Error
                    ),
                    required_cube_clock,
                },
            )?
        };
        quote.model_rates(forward, strike)?;
        Ok(quote)
    }

    /// Pre-compute common Greek calculation inputs.
    ///
    /// Returns `None` if the option has expired (time_to_expiry <= 0).
    /// This consolidates the setup logic shared across delta, gamma, vega, and rho calculators.
    ///
    /// # Arguments
    /// * `market` - Market context containing curves and surfaces
    /// * `as_of` - Valuation date
    ///
    /// # Returns
    /// `Some(GreekInputs)` containing forward, annuity, sigma, and time to expiry,
    /// or `None` if the option has expired.
    pub fn greek_inputs(&self, market: &MarketContext, as_of: Date) -> Result<Option<GreekInputs>> {
        if as_of >= self.expiry {
            return Ok(None);
        }
        let (forward, annuity) = self.forward_and_annuity(market, as_of)?;
        self.resolve_inputs(market, as_of, forward, annuity)
            .map(Some)
    }

    pub(crate) fn resolve_inputs(
        &self,
        market: &MarketContext,
        as_of: Date,
        forward: f64,
        annuity: f64,
    ) -> Result<GreekInputs> {
        let (quote, time_to_expiry) =
            self.resolve_volatility_quote_on_date(market, forward, as_of)?;
        Ok(GreekInputs {
            forward,
            annuity,
            sigma: quote.sigma,
            convention: quote.convention,
            time_to_expiry,
        })
    }
}

/// Single-curve floating-leg PV per unit notional and the fixed-style annuity
/// over the same periods, from discount-factor telescoping:
/// `Σ (DF(start)/DF(end) − 1 + spread·τ) · DF(pay)` and `Σ τ · DF(pay)`.
///
/// # Arguments
///
/// * `disc` - Discount curve used for both projection and discounting.
/// * `as_of` - Valuation date.
/// * `periods` - Accrual periods; those paid on or before `as_of` or with a
///   zero accrual fraction are skipped.
/// * `spread` - Floating spread as a decimal added to each period's forward.
fn single_curve_float_leg_pv(
    disc: &dyn Discounting,
    as_of: Date,
    periods: &[finstack_quant_cashflows::builder::SchedulePeriod],
    spread: f64,
) -> Result<(f64, f64)> {
    use finstack_quant_core::math::summation::NeumaierAccumulator;

    let mut float_leg = NeumaierAccumulator::new();
    let mut annuity = NeumaierAccumulator::new();
    for period in periods {
        if period.get_payment_date() <= as_of {
            continue;
        }
        let tau = period.get_accrual_year_fraction();
        if tau.abs() <= f64::EPSILON {
            continue;
        }
        let df_start = finstack_quant_core::market_data::traits::Discounting::df_between_dates(
            disc,
            as_of,
            period.get_accrual_start(),
        )?;
        let df_end = finstack_quant_core::market_data::traits::Discounting::df_between_dates(
            disc,
            as_of,
            period.get_accrual_end(),
        )?;
        let df_pay = finstack_quant_core::market_data::traits::Discounting::df_between_dates(
            disc,
            as_of,
            period.get_payment_date(),
        )?;
        float_leg.add(((df_start - df_end) / df_end + spread * tau) * df_pay)?;
        annuity.add(tau * df_pay)?;
    }
    Ok((float_leg.get_total()?, annuity.get_total()?))
}

/// Pre-computed inputs for Greek calculations.
///
/// This struct contains the common values needed by delta, gamma, vega,
/// and other Greek calculators, avoiding redundant computation.
#[derive(Debug, Clone, Copy)]
pub struct GreekInputs {
    /// Forward swap rate
    pub forward: f64,
    /// Swap annuity (PV01 or cash annuity depending on settlement)
    pub annuity: f64,
    /// Resolved volatility (from SABR, override, or surface)
    pub sigma: f64,
    /// Quote convention and displacement used by both pricing and Greek inputs.
    pub convention: VolatilityConvention,
    /// Time to option expiry in years
    pub time_to_expiry: f64,
}

impl GreekInputs {
    pub(crate) fn quote(self) -> ResolvedVolatility {
        ResolvedVolatility {
            sigma: self.sigma,
            convention: self.convention,
        }
    }
}

impl finstack_quant_valuations_core::instruments::Instrument for Swaption {
    fn includes_valuation_date_cashflows(&self) -> bool {
        true
    }
    impl_instrument_base!(
        finstack_quant_valuations_core::pricer::InstrumentType::Swaption,
        crate::RATES
    );

    fn default_model(&self) -> finstack_quant_valuations_core::pricer::ModelKey {
        match self.vol_model {
            VolatilityModel::Black | VolatilityModel::ShiftedBlack => {
                finstack_quant_valuations_core::pricer::ModelKey::Black76
            }
            VolatilityModel::Normal => finstack_quant_valuations_core::pricer::ModelKey::Normal,
        }
    }

    fn default_rate_bump_bp(
        &self,
        model: finstack_quant_valuations_core::pricer::ModelKey,
    ) -> Option<f64> {
        // SWPM Key Rate Risk uses a 10 bp curve-instrument shift for DV01 and KRR.
        (model == finstack_quant_valuations_core::pricer::ModelKey::Normal
            && self.is_usd_overnight())
        .then_some(10.0)
    }

    fn validate_invariants(&self) -> finstack_quant_core::Result<()> {
        self.validate()
    }

    fn base_value(
        &self,
        curves: &finstack_quant_core::market_data::context::MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> finstack_quant_core::Result<finstack_quant_core::money::Money> {
        let pv = self.base_value_raw(curves, as_of)?;
        Money::from_model_value(pv, self.notional.currency())
    }

    fn base_value_raw(
        &self,
        curves: &finstack_quant_core::market_data::context::MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> finstack_quant_core::Result<f64> {
        // `validate_invariants` already ran at the lifecycle boundary.
        if let Some(value) = self.terminal_value_raw(curves, as_of)? {
            return Ok(value);
        }

        let (forward, annuity) = self.forward_and_annuity(curves, as_of)?;
        let inputs = self.resolve_inputs(curves, as_of, forward, annuity)?;
        self.price_quote_at_raw(inputs)
    }

    fn theta_observed_state(
        &self,
        _market: &MarketContext,
        as_of: Date,
        rolled_date: Date,
        _model: finstack_quant_valuations_core::pricer::ModelKey,
    ) -> Result<Option<Box<dyn finstack_quant_valuations_core::instruments::Instrument>>> {
        // Hold dated volatility at its opening coordinates while model time rolls.
        if rolled_date >= self.expiry
            || self
                .instrument_pricing_overrides
                .market_quotes
                .implied_volatility
                .is_some()
            || self.sabr_params.is_some()
        {
            return Ok(None);
        }
        let mut rolled = self.clone();
        rolled.theta_vol_source_date = Some(as_of);
        Ok(Some(Box::new(rolled)))
    }

    fn horizon_observed_state(
        &self,
        market: &MarketContext,
        as_of: Date,
        rolled_date: Date,
        model: finstack_quant_valuations_core::pricer::ModelKey,
        hold: finstack_quant_valuations_core::instruments::HorizonHold,
    ) -> Result<Option<Box<dyn finstack_quant_valuations_core::instruments::Instrument>>> {
        if !hold.volatility {
            return Ok(None);
        }
        self.theta_observed_state(market, as_of, rolled_date, model)
    }

    fn market_dependencies(
        &self,
    ) -> finstack_quant_core::Result<finstack_quant_valuations_core::instruments::MarketDependencies>
    {
        let mut deps = finstack_quant_valuations_core::instruments::MarketDependencies::new();
        deps.add_discount_curve(self.get_discount_curve_id().clone());
        if self.get_forward_curve_id() != self.get_discount_curve_id() {
            deps.add_forward_curve(self.get_forward_curve_id().clone());
        }
        deps.add_volatility_dependency(
            finstack_quant_valuations_core::instruments::VolatilityDependency::new(
                self.vol_surface_id.clone(),
                None,
                Some(self.strike_f64()?),
            ),
        );
        Ok(deps)
    }

    fn expiry(&self) -> Option<finstack_quant_core::dates::Date> {
        Some(self.expiry)
    }

    finstack_quant_valuations_core::impl_focused_pricing_overrides!();
}

impl finstack_quant_cashflows::CashflowScheduleSource for Swaption {
    fn notional(&self) -> Result<Option<Money>> {
        Ok(Some(self.notional))
    }

    fn raw_cashflow_schedule(
        &self,
        _curves: &MarketContext,
        _as_of: Date,
    ) -> Result<finstack_quant_cashflows::builder::CashFlowSchedule> {
        Err(Error::Validation(
            "European swaption has no fixed contractual cashflow schedule before exercise and settlement determination"
                .into(),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use finstack_quant_core::market_data::term_structures::{DiscountCurve, ForwardCurve};
    use time::macros::date;

    #[test]
    fn price_black_returns_zero_post_expiry_and_serde_validates_discount_curves() {
        let swaption = Swaption::example().expect("example");
        let after_expiry = date!(2028 - 01 - 17);
        let market = MarketContext::new()
            .insert(
                DiscountCurve::flat("USD-OIS", after_expiry, 0.03, DayCount::Act365F)
                    .expect("disc"),
            )
            .expect("insert disc")
            .insert(
                ForwardCurve::flat("USD-SOFR-3M", after_expiry, 0.03, DayCount::Act360)
                    .expect("fwd"),
            )
            .expect("insert fwd");
        let pv = swaption
            .price_black(&market, 0.25, after_expiry)
            .expect("post-expiry price_black should settle to zero");
        assert_eq!(pv.amount(), 0.0);

        let mut mismatched = serde_json::to_value(&swaption).expect("serialize");
        mismatched["underlying_float_leg"]["discount_curve_id"] = serde_json::json!("USD-OTHER");
        assert!(serde_json::from_value::<Swaption>(mismatched).is_err());
    }
}
