//! Pricing and metric helpers for interest-rate instruments.
//!
use crate::irs::InterestRateSwap;
use crate::{FixedLegSpec, FloatLegSpec};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, Tenor};
use finstack_quant_core::money::Money;
use finstack_quant_core::types::Attributes;
use finstack_quant_core::types::{CurveId, InstrumentId};
use finstack_quant_core::{Error, Result};
use finstack_quant_models::types::OptionType;
use finstack_quant_valuations_core::impl_instrument_base;
use finstack_quant_valuations_core::instruments::PayReceive;
use rust_decimal::Decimal;
use rust_decimal::prelude::ToPrimitive;

use super::definitions::BermudanSchedule;
use super::swaption::{VanillaSwaptionUnderlier, vanilla_underlier};
use finstack_quant_valuations_core::instruments::SettlementType;

// Bermudan Swaption Instrument

/// Bermudan swaption with multiple exercise dates.
///
/// A Bermudan swaption gives the holder the right to enter into an interest rate
/// swap at any of a set of predetermined exercise dates. This is the most common
/// type of exotic swaption in the market, used extensively for:
///
/// - Callable bond hedging
/// - Mortgage prepayment risk management
/// - Structured product hedging
///
/// # Pricing Methods
///
/// Bermudan swaptions require numerical methods for pricing:
/// - **Hull-White Tree** (default): Industry standard, calibrated to swaption
///   volatility. Official PV and risk use this path unless a caller selects
///   [`finstack_quant_valuations_core::pricer::ModelKey::MonteCarloHullWhite1F`].
/// - **LSMC**: Longstaff-Schwartz Monte Carlo, opt-in for path-dependent
///   validation and model comparison.
///
/// # Example
///
/// ```
/// use finstack_quant_valuations_rates::swaption::{
///     BermudanSwaption, BermudanSchedule,
/// };
/// use finstack_quant_valuations_core::instruments::SettlementType;
///
/// // Create a 10NC2 (10-year swap, callable after 2 years)
/// let swaption = BermudanSwaption::example().expect("example");
/// ```
#[derive(
    finstack_quant_valuations_macros::FinancialBuilder,
    Debug,
    Clone,
    serde::Serialize,
    serde::Deserialize,
    schemars::JsonSchema,
)]
#[serde(deny_unknown_fields, remote = "Self")]
pub struct BermudanSwaption {
    /// Unique instrument identifier
    pub id: InstrumentId,
    /// Option type (payer = Call, receiver = Put)
    pub option_type: OptionType,
    /// Notional amount of underlying swap
    pub notional: Money,
    /// Settlement method (physical or cash)
    pub settlement: SettlementType,
    /// Volatility surface ID for calibration
    pub vol_surface_id: CurveId,
    /// Bermudan exercise schedule
    pub exercise_schedule: BermudanSchedule,
    /// Complete fixed leg of the underlying swap.
    pub underlying_fixed_leg: FixedLegSpec,
    /// Complete floating leg of the underlying swap.
    pub underlying_float_leg: FloatLegSpec,
    /// Instrument-owned pricing inputs.
    #[serde(
        default,
        skip_serializing_if = "finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides::is_empty"
    )]
    #[builder(default)]
    pub instrument_pricing_overrides:
        finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides,
    /// Metric-time pricing configuration.
    #[serde(
        default,
        skip_serializing_if = "finstack_quant_valuations_core::instruments::pricing_overrides::MetricPricingOverrides::is_empty"
    )]
    #[builder(default)]
    pub metric_pricing_overrides:
        finstack_quant_valuations_core::instruments::pricing_overrides::MetricPricingOverrides,
    /// Scenario-only pricing adjustments.
    #[serde(
        default,
        skip_serializing_if = "finstack_quant_valuations_core::instruments::pricing_overrides::ScenarioPricingOverrides::is_empty"
    )]
    #[builder(default)]
    pub scenario_pricing_overrides:
        finstack_quant_valuations_core::instruments::pricing_overrides::ScenarioPricingOverrides,
    /// Attributes for scenario selection and tagging
    #[builder(default)]
    #[serde(default)]
    pub attributes: Attributes,
}

finstack_quant_valuations_core::validate_on_deserialize!(BermudanSwaption);

/// Inputs of [`BermudanSwaption::new`].
///
/// The underlying swap uses the USD-standard legs: semi-annual 30/360 fixed
/// versus quarterly ACT/360 floating, with no holiday calendar; settlement is
/// physical.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BermudanSwaptionParams {
    /// Unique instrument identifier.
    pub id: InstrumentId,
    /// `call` for a payer (right to pay fixed), `put` for a receiver (right
    /// to receive fixed).
    pub option_type: OptionType,
    /// Swap notional; its currency is the payment currency.
    pub notional: Money,
    /// Fixed rate of the underlying swap as a decimal (0.03 = 3%).
    pub strike: f64,
    /// Effective date of the underlying swap.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub underlying_start_date: Date,
    /// Maturity of the underlying swap (co-terminal for every exercise).
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub underlying_maturity: Date,
    /// Exercise dates.
    pub exercise_schedule: BermudanSchedule,
    /// Discount curve for both legs.
    pub discount_curve_id: CurveId,
    /// Projection curve of the floating leg.
    pub forward_curve_id: CurveId,
    /// Swaption volatility cube.
    pub vol_surface_id: CurveId,
}

impl BermudanSwaption {
    /// Parse a persisted `bermudan_swaption` instrument envelope.
    ///
    /// Accepts exactly the wire form the umbrella crate writes for this
    /// instrument — `{"schema": "finstack_quant.instrument/1", "instrument":
    /// {"type": "bermudan_swaption", "spec": { ... }}}` — under the same
    /// input-size, depth and strict-structure policy as the closed-world
    /// loader, then runs the instrument's pricing validation. Consumers that
    /// only need this instrument (the LMM base-vol calibration) read it here
    /// without depending on the full `InstrumentJson` union.
    ///
    /// # Arguments
    ///
    /// * `json` - Complete UTF-8 JSON text of one instrument envelope, at most
    ///   `MAX_JSON_BYTES` (16 MiB) long. Unknown fields anywhere in the
    ///   envelope are rejected.
    ///
    /// # Errors
    ///
    /// Returns `Error::Validation` when the text exceeds the size cap, is
    /// malformed, carries a schema marker other than
    /// `finstack_quant.instrument/1`, names any instrument `type` other than
    /// `bermudan_swaption`, or when the parsed swaption fails
    /// [`validate`](Self::validate).
    pub fn from_envelope_json(json: &str) -> Result<Self> {
        use finstack_quant_core::contract::{LoadLimits, deserialize_json_value, parse_json_value};
        use finstack_quant_valuations_core::instruments::Instrument;
        use finstack_quant_valuations_core::instruments::envelope::{
            InstrumentSchema, MAX_JSON_BYTES, instrument_load_error,
        };

        #[derive(serde::Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Envelope {
            schema: InstrumentSchema,
            instrument: Tagged,
        }
        #[derive(serde::Deserialize)]
        #[serde(
            tag = "type",
            content = "spec",
            rename_all = "snake_case",
            deny_unknown_fields
        )]
        enum Tagged {
            BermudanSwaption(BermudanSwaption),
        }

        let limits = LoadLimits::default().with_max_bytes(MAX_JSON_BYTES);
        let value = parse_json_value(json.as_bytes(), &limits).map_err(instrument_load_error)?;
        let Envelope {
            schema,
            instrument: Tagged::BermudanSwaption(swaption),
        } = deserialize_json_value(value, &limits).map_err(instrument_load_error)?;
        debug_assert_eq!(schema, InstrumentSchema::CURRENT);
        swaption.validate_for_pricing()?;
        Ok(swaption)
    }

    /// Validate the underlying swap and the complete exercise schedule.
    pub fn validate(&self) -> Result<()> {
        let context = format!("Bermudan swaption '{}'", self.id.as_str());
        if !self.notional.amount().is_finite() || self.notional.amount() <= 0.0 {
            return Err(Error::Validation(format!(
                "{context} notional must be positive and finite"
            )));
        }
        if self.vol_surface_id.as_str().trim().is_empty() {
            return Err(Error::Validation(format!(
                "{context} requires a non-empty vol_surface_id"
            )));
        }
        self.underlying_fixed_leg.validate()?;
        self.underlying_float_leg.validate()?;
        if self.underlying_fixed_leg.start != self.underlying_float_leg.start
            || self.underlying_fixed_leg.end != self.underlying_float_leg.end
        {
            return Err(Error::Validation(format!(
                "{context} underlying fixed and floating leg dates must match"
            )));
        }
        if self.underlying_fixed_leg.discount_curve_id
            != self.underlying_float_leg.discount_curve_id
        {
            return Err(Error::Validation(format!(
                "{context} underlying legs must use the same discount curve"
            )));
        }
        if self.exercise_schedule.exercise_dates.is_empty() {
            return Err(Error::Validation(format!(
                "{context} requires at least one exercise date"
            )));
        }
        for dates in self.exercise_schedule.exercise_dates.windows(2) {
            if dates[0] >= dates[1] {
                return Err(Error::Validation(format!(
                    "{context} exercise dates must be strictly increasing"
                )));
            }
        }
        let swap_start = self.get_underlying_start_date();
        let swap_end = self.get_underlying_maturity();
        if self
            .exercise_schedule
            .exercise_dates
            .iter()
            .any(|date| *date < swap_start || *date >= swap_end)
        {
            return Err(Error::Validation(format!(
                "{context} exercise dates must lie in [{swap_start}, {swap_end})"
            )));
        }
        if self
            .exercise_schedule
            .lockout_end
            .is_some_and(|lockout| lockout >= swap_end)
        {
            return Err(Error::Validation(format!(
                "{context} lockout_end must precede swap maturity"
            )));
        }
        if self.exercise_schedule.effective_dates().is_empty() {
            return Err(Error::Validation(format!(
                "{context} lockout removes every exercise opportunity"
            )));
        }
        self.strike_f64()?;
        Ok(())
    }

    /// Create a canonical example Bermudan swaption for testing.
    ///
    /// Returns a 10NC2 payer swaption (10-year swap, callable quarterly after 2 years).
    pub fn example() -> finstack_quant_core::Result<Self> {
        let swap_start = time::macros::date!(2027 - 01 - 17);
        let swap_end = time::macros::date!(2037 - 01 - 17);
        let first_exercise = time::macros::date!(2029 - 01 - 17);
        let strike = Decimal::try_from(0.03).map_err(|e: rust_decimal::Error| {
            finstack_quant_core::Error::Validation(e.to_string())
        })?;
        let (underlying_fixed_leg, underlying_float_leg) =
            vanilla_underlier(VanillaSwaptionUnderlier::standard(
                strike,
                swap_start,
                swap_end,
                CurveId::new("USD-OIS"),
                CurveId::new("USD-OIS"),
            ))?;

        Ok(Self {
            id: InstrumentId::new("BERM-10NC2-USD"),
            option_type: OptionType::Call,
            notional: Money::from((10_000_000_i64, Currency::USD)),
            settlement: SettlementType::Physical,
            vol_surface_id: CurveId::new("USD-SWPNVOL"),
            exercise_schedule: BermudanSchedule::co_terminal(
                first_exercise,
                swap_end,
                Tenor::semi_annual(),
            )?,
            underlying_fixed_leg,
            underlying_float_leg,
            instrument_pricing_overrides: Default::default(),
            metric_pricing_overrides: Default::default(),
            scenario_pricing_overrides: Default::default(),
            attributes: Attributes::new(),
        })
    }

    /// Create a co-terminal Bermudan swaption with USD-standard leg conventions
    /// (semi-annual 30/360 fixed versus quarterly ACT/360 floating).
    ///
    /// # Arguments
    ///
    /// * `params` - Identifier, payer/receiver type, notional, strike,
    ///   underlying swap dates, exercise schedule and curve ids; see
    ///   [`BermudanSwaptionParams`].
    ///
    /// # Errors
    ///
    /// Returns an error if `strike` is not representable as `Decimal` (NaN or
    /// infinite) or the resulting instrument fails [`BermudanSwaption::validate`].
    pub fn new(params: BermudanSwaptionParams) -> finstack_quant_core::Result<Self> {
        let BermudanSwaptionParams {
            id,
            option_type,
            notional,
            strike,
            underlying_start_date: swap_start,
            underlying_maturity: swap_end,
            exercise_schedule,
            discount_curve_id,
            forward_curve_id,
            vol_surface_id,
        } = params;
        let strike = finstack_quant_core::decimal::f64_to_decimal(strike)?;
        let (underlying_fixed_leg, underlying_float_leg) =
            vanilla_underlier(VanillaSwaptionUnderlier::standard(
                strike,
                swap_start,
                swap_end,
                discount_curve_id,
                forward_curve_id,
            ))?;
        let swaption = Self {
            id,
            option_type,
            notional,
            settlement: SettlementType::Physical,
            vol_surface_id,
            exercise_schedule,
            underlying_fixed_leg,
            underlying_float_leg,
            instrument_pricing_overrides: Default::default(),
            metric_pricing_overrides: Default::default(),
            scenario_pricing_overrides: Default::default(),
            attributes: Attributes::default(),
        };
        swaption.validate()?;
        Ok(swaption)
    }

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

    /// Discount curve selected by the underlying legs.
    pub fn get_discount_curve_id(&self) -> &CurveId {
        &self.underlying_fixed_leg.discount_curve_id
    }

    /// Forward curve selected by the floating leg.
    pub fn get_forward_curve_id(&self) -> &CurveId {
        &self.underlying_float_leg.forward_curve_id
    }

    /// Get the first exercise date.
    pub fn first_exercise(&self) -> Option<Date> {
        self.exercise_schedule.effective_dates().first().copied()
    }

    /// Calculate the ACT/365F model horizon covering remaining contractual payments.
    ///
    /// # Arguments
    ///
    /// * `as_of` - Valuation date defining model time zero; matured swaps return zero.
    pub fn time_to_maturity(&self, as_of: Date) -> Result<f64> {
        if as_of >= self.get_underlying_maturity() {
            return Ok(0.0);
        }
        let flows = crate::swaption::pricing::hw_cashflows::HwSwaptionCashflows::bermudan(
            self, as_of, as_of,
        )?;
        Ok(flows.horizon())
    }

    /// Get future exercise dates as ACT/365F model times.
    ///
    /// # Arguments
    ///
    /// * `as_of` - Valuation date defining model time zero; past exercises are excluded.
    pub fn exercise_times(&self, as_of: Date) -> Result<Vec<f64>> {
        self.exercise_schedule
            .exercise_times(as_of, finstack_quant_core::dates::DayCount::Act365F)
    }

    /// Build the canonical fixed-leg periods used by Bermudan pricing paths.
    pub(crate) fn fixed_schedule_periods(
        &self,
    ) -> Result<Vec<finstack_quant_cashflows::builder::SchedulePeriod>> {
        self.fixed_schedule_periods_at(self.get_underlying_start_date())
    }

    fn fixed_schedule_periods_at(
        &self,
        start: Date,
    ) -> Result<Vec<finstack_quant_cashflows::builder::SchedulePeriod>> {
        let underlier = self.underlying_irs_at(start)?;
        let fixed = underlier.resolved_fixed_leg()?;
        finstack_quant_cashflows::builder::build_periods(fixed.schedule_params(false))
    }

    fn underlying_irs_at(&self, start: Date) -> Result<InterestRateSwap> {
        let mut fixed = self.underlying_fixed_leg.clone();
        fixed.start = start;
        fixed.rate = Decimal::ZERO;
        let mut float = self.underlying_float_leg.clone();
        float.start = start;
        let underlier = InterestRateSwap::builder()
            .id(InstrumentId::new(format!("{}:UNDERLIER", self.id.as_str())))
            .notional(self.notional)
            .side(PayReceive::Pay)
            .fixed_leg(fixed)
            .float_leg(float)
            .build()?;
        underlier.validate()?;
        Ok(underlier)
    }

    pub(crate) fn strike_f64(&self) -> Result<f64> {
        self.get_strike().to_f64().ok_or_else(|| {
            Error::Validation("BermudanSwaption strike could not be converted to f64".into())
        })
    }
}

impl finstack_quant_valuations_core::instruments::Instrument for BermudanSwaption {
    fn includes_valuation_date_cashflows(&self) -> bool {
        true
    }
    impl_instrument_base!(
        finstack_quant_valuations_core::pricer::InstrumentType::BermudanSwaption,
        crate::RATES
    );

    fn validate_invariants(&self) -> Result<()> {
        self.validate()
    }

    fn default_model(&self) -> finstack_quant_valuations_core::pricer::ModelKey {
        finstack_quant_valuations_core::pricer::ModelKey::HullWhite1F
    }

    fn price_with_metrics(
        &self,
        market: &finstack_quant_core::market_data::context::MarketContext,
        as_of: finstack_quant_core::dates::Date,
        metrics: &[finstack_quant_valuations_core::metrics::MetricId],
        mut options: finstack_quant_valuations_core::instruments::PricingOptions,
    ) -> std::result::Result<
        finstack_quant_valuations_core::results::ValuationResult,
        finstack_quant_valuations_core::pricer::PricingError,
    > {
        let model = match options.model.take() {
            Some(model) => model,
            None if self
                .exercise_times(as_of)
                .is_ok_and(|times| times.is_empty()) =>
            {
                // Origin-only or expired Bermudan swaptions resolve purely deterministically
                // without constructing a tree or stochastic simulation (Rec 08 Cl. 1 / Rec 09 Cl. 2).
                finstack_quant_valuations_core::pricer::ModelKey::HullWhite1F
            }
            None => {
                return Err(
                    finstack_quant_valuations_core::pricer::PricingError::model_failure_with_context(
                        format!(
                            "BermudanSwaption '{}' requires an explicit pricing model via \
                             PricingOptions::with_model (HullWhite1F, MonteCarloHullWhite1F, or \
                             LmmMonteCarlo); implicit Bermudan tree selection is retired (VALUATIONS-RATES-08 Cl. 1)",
                            self.id
                        ),
                        finstack_quant_valuations_core::pricer::PricingErrorContext::from_instrument(
                            self,
                        ),
                    ),
                );
            }
        };
        let registry = options
            .registry
            .take()
            .unwrap_or_else(|| self.family().shared_pricers());
        registry.price_with_metrics(self, model, market, as_of, metrics, options)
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

    fn base_value(
        &self,
        _curves: &finstack_quant_core::market_data::context::MarketContext,
        _as_of: finstack_quant_core::dates::Date,
    ) -> finstack_quant_core::Result<finstack_quant_core::money::Money> {
        Err(Error::Validation(
            "BermudanSwaption requires tree or LSMC pricing via BermudanSwaptionPricer".into(),
        ))
    }

    fn last_payment_date(
        &self,
        _curves: &finstack_quant_core::market_data::context::MarketContext,
        _as_of: finstack_quant_core::dates::Date,
    ) -> finstack_quant_core::Result<Option<finstack_quant_core::dates::Date>> {
        Ok(self.exercise_schedule.effective_dates().last().copied())
    }

    finstack_quant_valuations_core::impl_focused_pricing_overrides!();
}

impl finstack_quant_cashflows::CashflowScheduleSource for BermudanSwaption {
    fn notional(&self) -> Result<Option<Money>> {
        Ok(Some(self.notional))
    }

    fn raw_cashflow_schedule(
        &self,
        _curves: &finstack_quant_core::market_data::context::MarketContext,
        _as_of: Date,
    ) -> Result<finstack_quant_cashflows::builder::CashFlowSchedule> {
        Err(Error::Validation(
            "Bermudan swaption has no fixed contractual cashflow schedule before exercise and settlement determination"
                .into(),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use finstack_quant_valuations_core::instruments::Instrument;
    use finstack_quant_valuations_core::pricer::ModelKey;

    #[test]
    fn default_model_is_hull_white_tree() {
        let swaption = BermudanSwaption::example().expect("example");
        assert_eq!(swaption.default_model(), ModelKey::HullWhite1F);
    }

    #[test]
    fn value_requires_explicit_pricer() {
        use finstack_quant_core::market_data::context::MarketContext;
        use time::macros::date;

        let swaption = BermudanSwaption::example().expect("example");
        let market = MarketContext::default();
        let as_of = date!(2025 - 01 - 01);
        let err = swaption
            .value(&market, as_of)
            .expect_err("value must require BermudanSwaptionPricer");
        let msg = err.to_string();
        assert!(
            msg.contains("BermudanSwaptionPricer"),
            "expected explicit pricer in error message, got: {msg}"
        );
    }
}
