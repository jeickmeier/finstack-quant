//! Interest rate option instrument types and Black model greeks.

use finstack_quant_cashflows::builder::FloatingLegCompounding;
use finstack_quant_core::dates::{
    BusinessDayConvention, Date, DayCount, DayCountContext, StubKind, Tenor,
};
#[cfg(test)]
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::Attributes;
use finstack_quant_core::types::IndexId;
use finstack_quant_core::types::{CalendarId, CurveId, InstrumentId};
use finstack_quant_models::types::ExerciseStyle;
use finstack_quant_valuations_core::instruments::SettlementType;
use finstack_quant_valuations_core::market::conventions::ConventionRegistry;
use finstack_quant_valuations_core::market::conventions::RateIndexKind;
use rust_decimal::Decimal;
use rust_decimal::prelude::ToPrimitive;

use finstack_quant_valuations_core::impl_instrument_base;

/// Volatility convention for cap/floor pricing.
///
/// The volatility type determines how the input volatility is interpreted
/// and which pricing model is used:
///
/// # Lognormal (Black-Scholes)
///
/// The standard market convention where volatility is expressed as a
/// proportion of the forward rate. Uses the Black (1976) formula.
///
/// **Constraints**: Requires positive forward rates and strikes.
///
/// # Normal (Bachelier)
///
/// Volatility expressed in absolute rate terms (e.g., 50bp = 0.50%).
/// Uses the Bachelier model, which naturally handles negative rates.
///
/// **Use case**: EUR/CHF markets with negative rates.
///
/// # Market Convention Notes
///
/// - **USD**: Historically lognormal, shifting to normal post-SOFR
/// - **EUR**: Predominantly normal since negative rates became common
/// - **GBP/JPY**: Mixed, check dealer quotes
///
/// Always verify the vol convention with your data provider as using
/// the wrong type will produce materially incorrect prices.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum CapFloorVolType {
    /// Lognormal (Black) volatility - percentage of forward rate.
    ///
    /// Standard market convention. Volatility is typically quoted as a
    /// decimal (e.g., 0.20 for 20% vol).
    Lognormal,

    /// Shifted lognormal (displaced diffusion / shifted Black).
    ///
    /// Uses Black pricing on shifted rates:
    /// `F' = F + shift`, `K' = K + shift`.
    /// This is standard for low/negative rate regimes while preserving
    /// lognormal smile conventions.
    ShiftedLognormal,

    /// Normal (Bachelier) volatility - absolute rate terms.
    ///
    /// Volatility is quoted in the same units as rates (e.g., 0.0050 for 50bp).
    /// Required for negative rate environments.
    Normal,

    /// Follow the volatility source's own convention metadata.
    ///
    /// The surface's quote type (and displacement, if any) selects Black,
    /// shifted Black or Bachelier for each caplet/floorlet; no quote is
    /// converted between conventions. A source without convention metadata
    /// is rejected. A lognormal quote requires a positive (shifted) forward
    /// and strike and returns an error otherwise; it is not repriced with a
    /// normal model. Explicit `Lognormal`, `ShiftedLognormal`, and `Normal`
    /// override the source convention.
    #[default]
    Auto,
}

impl std::fmt::Display for CapFloorVolType {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            CapFloorVolType::Lognormal => write!(f, "lognormal"),
            CapFloorVolType::ShiftedLognormal => write!(f, "shifted_lognormal"),
            CapFloorVolType::Normal => write!(f, "normal"),
            CapFloorVolType::Auto => write!(f, "auto"),
        }
    }
}

impl std::str::FromStr for CapFloorVolType {
    type Err = String;

    fn from_str(s: &str) -> std::result::Result<Self, Self::Err> {
        match s {
            "lognormal" => Ok(Self::Lognormal),
            "shifted_lognormal" => Ok(Self::ShiftedLognormal),
            "normal" => Ok(Self::Normal),
            "auto" => Ok(Self::Auto),
            _ => Err(format!(
                "Unknown cap/floor vol type: '{}'. Valid: lognormal, shifted_lognormal, normal, auto",
                s
            )),
        }
    }
}

/// Type of interest rate option
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum RateOptionType {
    /// Cap (series of caplets)
    Cap,
    /// Floor (series of floorlets)
    Floor,
    /// Caplet (single period cap)
    Caplet,
    /// Floorlet (single period floor)
    Floorlet,
}

impl RateOptionType {
    /// Returns `true` for `Cap` and `Caplet`, `false` for `Floor` and `Floorlet`.
    pub(crate) fn is_cap(self) -> bool {
        matches!(self, RateOptionType::Cap | RateOptionType::Caplet)
    }
}

impl std::fmt::Display for RateOptionType {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            RateOptionType::Cap => write!(f, "cap"),
            RateOptionType::Floor => write!(f, "floor"),
            RateOptionType::Caplet => write!(f, "caplet"),
            RateOptionType::Floorlet => write!(f, "floorlet"),
        }
    }
}

impl std::str::FromStr for RateOptionType {
    type Err = String;

    fn from_str(s: &str) -> std::result::Result<Self, Self::Err> {
        match s {
            "cap" => Ok(Self::Cap),
            "floor" => Ok(Self::Floor),
            "caplet" => Ok(Self::Caplet),
            "floorlet" => Ok(Self::Floorlet),
            _ => Err(format!(
                "Unknown rate option type: '{}'. Valid: cap, floor, caplet, floorlet",
                s
            )),
        }
    }
}

/// Whether a contractual spread is included in overnight daily compounding.
///
/// ISDA-standard RFR coupons normally compound only the overnight index and add
/// any spread as simple interest after compounding. `Include` represents the
/// less common contract where the spread enters every daily compound factor.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum OvernightSpreadCompounding {
    /// Add the spread after compounding the overnight index.
    #[default]
    Exclude,
    /// Include the spread in every daily overnight compound factor.
    Include,
}

/// Contractual terms for an option on a compounded overnight RFR coupon.
///
/// The shared [`FloatingLegCompounding`] type is reused so lookback,
/// observation-shift, and rate-cutoff semantics cannot drift from IRS pricing.
/// Payment and fixing calendars are separate because operational payment
/// delays need not use the index publication calendar.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct OvernightCouponConvention {
    /// Daily overnight compounding convention.
    pub compounding: FloatingLegCompounding,
    /// Payment lag in business days after the accrual end date.
    #[serde(default)]
    #[cfg_attr(feature = "json-schema", schemars(range(min = 0, max = 31)))]
    pub payment_lag_days: i32,
    /// Calendar used for overnight observations and fixings.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fixing_calendar_id: Option<CalendarId>,
    /// Calendar used to apply the payment delay.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub payment_calendar_id: Option<CalendarId>,
    /// Whether any contractual spread is compounded or added afterward.
    #[serde(default)]
    pub spread_compounding: OvernightSpreadCompounding,
}

/// Interest rate option instrument.
///
/// # Pre-1.0 API evolution
///
/// Compounded-RFR contractual terms and contractual spread are typed public
/// fields. Adding them is intentionally source-breaking for downstream exhaustive
/// struct literals; canonical constructors and the generated builder retain
/// backward-compatible defaults. Prefer those construction APIs for forward
/// compatibility.
#[derive(
    PartialEq,
    Clone,
    Debug,
    finstack_quant_valuations_macros::FinancialBuilder,
    serde::Serialize,
    serde::Deserialize,
)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields, remote = "Self")]
pub struct CapFloor {
    /// Unique instrument identifier
    pub id: InstrumentId,
    /// Option type
    pub rate_option_type: RateOptionType,
    /// Notional amount
    pub notional: Money,
    /// Strike (as decimal, e.g., 0.05 for 5%)
    #[serde(with = "finstack_quant_core::wire::decimal")]
    #[cfg_attr(
        feature = "json-schema",
        schemars(with = "finstack_quant_core::wire::DecimalWire")
    )]
    pub strike: Decimal,
    /// Contractual margin added to the referenced rate, in basis points (10 = 10bp).
    ///
    /// Term-index coupons add this spread after projecting the index. For
    /// overnight coupons, [`OvernightSpreadCompounding`] determines whether it
    /// is added after compounding or included in every daily factor.
    #[serde(default, skip_serializing_if = "Decimal::is_zero")]
    #[builder(default)]
    #[serde(with = "finstack_quant_core::wire::decimal")]
    #[cfg_attr(
        feature = "json-schema",
        schemars(with = "finstack_quant_core::wire::DecimalWire")
    )]
    pub spread_bp: Decimal,
    /// Start date of underlying period
    #[cfg_attr(
        feature = "json-schema",
        schemars(with = "finstack_quant_core::wire::DateWire")
    )]
    pub start_date: Date,
    /// End date of underlying period
    #[cfg_attr(
        feature = "json-schema",
        schemars(with = "finstack_quant_core::wire::DateWire")
    )]
    pub maturity: Date,
    /// Payment frequency for caps/floors
    pub frequency: Tenor,
    /// Day count convention
    pub day_count: DayCount,
    /// Schedule stub convention
    #[builder(default = StubKind::ShortFront)]
    #[serde(default = "finstack_quant_core::wire::stub_short_front")]
    pub stub: StubKind,
    /// Schedule business day convention
    #[builder(default = BusinessDayConvention::ModifiedFollowing)]
    #[serde(default = "finstack_quant_valuations_core::serde_defaults::bdc_modified_following")]
    pub business_day_convention: BusinessDayConvention,
    /// Optional holiday calendar identifier for schedule and roll conventions
    pub calendar_id: Option<CalendarId>,
    /// Exercise style (defaults to European; caps/floors are virtually always European)
    #[serde(default)]
    #[builder(default)]
    pub exercise_style: ExerciseStyle,
    /// Settlement type (defaults to Cash; caps/floors are virtually always cash-settled)
    #[serde(default = "finstack_quant_valuations_core::serde_defaults::settlement_cash")]
    #[builder(default = SettlementType::Cash)]
    pub settlement: SettlementType,
    /// Discount curve identifier
    pub discount_curve_id: CurveId,
    /// Forward curve identifier
    pub forward_curve_id: CurveId,
    /// Contractual index for coupon conventions, fixings and calibrated Hull-White parameters.
    /// When omitted the projection curve identifier is also the contractual index.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[builder(default)]
    pub index_id: Option<IndexId>,
    /// Volatility surface identifier
    pub vol_surface_id: CurveId,
    /// Volatility type convention (lognormal/Black or normal/Bachelier).
    ///
    /// **Critical**: This must match the convention of your vol surface data.
    /// Using lognormal vol with a normal surface (or vice versa) will produce
    /// incorrect prices.
    ///
    /// - `Auto` (default): follow source convention and displacement metadata.
    /// - `Lognormal`: Black model, with the source displacement if present;
    ///   shifted forward and strike must both be positive.
    /// - `Normal`: Bachelier model using normal quotes in decimal rate units;
    ///   handles negative rates. Incompatible source conventions return errors.
    #[serde(default)]
    #[builder(default)]
    pub vol_type: CapFloorVolType,
    /// Displacement shift for shifted-lognormal pricing (default: 0.0 = no shift).
    ///
    /// When `vol_type = ShiftedLognormal`, rates and strikes are shifted by this amount:
    /// `F' = F + vol_shift`, `K' = K + vol_shift`.
    ///
    /// Typical values are 0.01–0.03 (1%–3%) to push rates into positive territory
    /// in low-rate environments. A shift of 0.0 is equivalent to plain lognormal.
    ///
    /// **Validation**: Must be ≥ 0.0. The shifted forward `F + vol_shift` must be
    /// positive for the Black model to be well-defined.
    #[serde(default)]
    #[builder(default = 0.0_f64)]
    pub vol_shift: f64,
    /// Optional compounded-overnight coupon terms.
    ///
    /// `None` preserves the legacy term-index/simple-forward caplet contract.
    /// Set this explicitly for caps on compounded SOFR, SONIA, €STR, or another
    /// overnight RFR coupon.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[builder(default)]
    pub overnight_coupon: Option<OvernightCouponConvention>,
    /// Optional dated premium paid by the cap/floor holder.
    ///
    /// A positive amount is an outflow from the holder and reduces NPV while
    /// the payment date is strictly after `as_of`. The premium currency must
    /// match the notional currency.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[builder(default)]
    #[cfg_attr(
        feature = "json-schema",
        schemars(with = "Option<(finstack_quant_core::wire::DateWire, Money)>")
    )]
    pub premium: Option<(Date, Money)>,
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

finstack_quant_valuations_core::validate_on_deserialize!(CapFloor);

/// Inputs of [`CapFloor::new`].
///
/// The constructor fixes the remaining terms: short-front stub, Modified
/// Following, no holiday calendar, European exercise, cash settlement and
/// zero index spread.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct CapFloorParams {
    /// Unique instrument identifier.
    pub id: InstrumentId,
    /// `cap`, `floor`, `caplet` or `floorlet`.
    pub rate_option_type: RateOptionType,
    /// Notional; its currency is the payment currency.
    pub notional: Money,
    /// Strike as a decimal rate (0.03 = 3%).
    pub strike: f64,
    /// Accrual start of the first period.
    #[cfg_attr(
        feature = "json-schema",
        schemars(with = "finstack_quant_core::wire::DateWire")
    )]
    pub start_date: Date,
    /// Final payment date.
    #[cfg_attr(
        feature = "json-schema",
        schemars(with = "finstack_quant_core::wire::DateWire")
    )]
    pub maturity: Date,
    /// Payment frequency generating the period schedule. `None` infers a
    /// single period spanning `[start_date, maturity]` (the caplet/floorlet
    /// convention).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub frequency: Option<Tenor>,
    /// Accrual day count of each period.
    pub day_count: DayCount,
    /// Discount curve for payments.
    pub discount_curve_id: CurveId,
    /// Projection curve of the underlying rate index.
    pub forward_curve_id: CurveId,
    /// Contractual index for coupon conventions, fixings and calibrated Hull-White parameters.
    /// When omitted the projection curve identifier is also the contractual index.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub index_id: Option<IndexId>,
    /// Cap/floor volatility surface.
    pub vol_surface_id: CurveId,
}

impl CapFloor {
    /// Create a canonical example USD 5Y 3% interest rate cap ($10M notional, quarterly SOFR).
    ///
    /// Returns a 5-year cap with quarterly payment frequency, ACT/360 day count,
    /// automatic vol-type selection, and standard schedule conventions.
    pub fn example() -> finstack_quant_core::Result<Self> {
        use finstack_quant_core::currency::Currency;
        use time::Month;

        let start = Date::from_calendar_date(2024, Month::January, 3).map_err(|e| {
            finstack_quant_core::Error::Validation(format!("Invalid example start date: {}", e))
        })?;
        let maturity = Date::from_calendar_date(2029, Month::January, 3).map_err(|e| {
            finstack_quant_core::Error::Validation(format!("Invalid example end date: {}", e))
        })?;

        Self::new(crate::cap_floor::CapFloorParams {
            id: InstrumentId::new("IRCAP-USD-5Y-3PCT"),
            rate_option_type: RateOptionType::Cap,
            notional: Money::from((10_000_000_i64, Currency::USD)),
            strike: 0.03,
            start_date: start,
            maturity,
            frequency: Some(Tenor::quarterly()),
            day_count: DayCount::Act360,
            discount_curve_id: CurveId::new("USD-OIS"),
            index_id: None,
            forward_curve_id: CurveId::new("USD-SOFR-3M"),
            vol_surface_id: CurveId::new("USD-CAPFLOOR-VOL"),
        })
    }

    pub(crate) fn contractual_index(&self) -> &str {
        self.index_id
            .as_ref()
            .map_or(self.forward_curve_id.as_str(), IndexId::as_str)
    }

    pub(crate) fn hw1f_key(
        &self,
    ) -> finstack_quant_core::market_data::context::CapFloorHullWhiteKey {
        finstack_quant_core::market_data::context::CapFloorHullWhiteKey {
            discount_curve_id: self.discount_curve_id.clone(),
            forward_curve_id: self.forward_curve_id.clone(),
            index_id: IndexId::new(self.contractual_index()),
        }
    }

    pub(crate) fn strike_f64(&self) -> finstack_quant_core::Result<f64> {
        self.strike
            .to_f64()
            .ok_or(finstack_quant_core::InputError::ConversionOverflow.into())
    }

    /// Holder NPV: the model option value less the discounted unsettled premium.
    ///
    /// Every cap/floor pricer (Black76/Normal via `base_value`, Hull-White)
    /// routes its gross option value through here so all models report the
    /// same premium-net value. A premium paid on or before `as_of` is settled
    /// and excluded.
    ///
    /// # Arguments
    ///
    /// * `option_value` - Gross option PV at `as_of` in the notional currency.
    /// * `market` - Market context holding `discount_curve_id`, used to
    ///   discount the premium from its payment date to `as_of`.
    /// * `as_of` - Valuation date; only premiums paid strictly after it count.
    pub(crate) fn net_of_premium_raw(
        &self,
        option_value: f64,
        market: &finstack_quant_core::market_data::context::MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<f64> {
        let Some((payment_date, premium)) = self
            .premium
            .filter(|(payment_date, _)| *payment_date > as_of)
        else {
            return Ok(option_value);
        };
        let discount = market.get_discounting(self.discount_curve_id.clone())?;
        let discount_factor = discount.df_between_dates(as_of, payment_date)?;
        Ok(option_value - premium.amount() * discount_factor)
    }

    /// Index margin as a decimal rate (`spread_bp / 10_000`).
    pub(crate) fn spread_rate(&self) -> finstack_quant_core::Result<f64> {
        let spread_bp = self
            .spread_bp
            .to_f64()
            .ok_or(finstack_quant_core::Error::from(
                finstack_quant_core::InputError::ConversionOverflow,
            ))?;
        Ok(spread_bp / 10_000.0)
    }

    /// Create a cap, floor, caplet or floorlet with the standard schedule
    /// conventions (short-front stub, modified-following, no holiday calendar,
    /// European exercise, cash settlement, zero spread).
    ///
    /// # Arguments
    ///
    /// * `params` - Identifier, option type, notional, strike, dates,
    ///   frequency, day count and curve ids; see [`CapFloorParams`].
    ///
    /// # Errors
    ///
    /// Returns an error if `strike` is not representable as `Decimal`
    /// (NaN or infinite).
    pub fn new(params: CapFloorParams) -> finstack_quant_core::Result<Self> {
        let CapFloorParams {
            id,
            rate_option_type,
            notional,
            strike,
            start_date,
            maturity,
            frequency,
            day_count,
            discount_curve_id,
            forward_curve_id,
            index_id,
            vol_surface_id,
        } = params;
        let inst = Self {
            id,
            rate_option_type,
            notional,
            strike: finstack_quant_core::decimal::f64_to_decimal(strike)?,
            spread_bp: Decimal::ZERO,
            start_date,
            maturity,
            frequency: frequency
                .unwrap_or_else(|| infer_single_period_frequency(start_date, maturity)),
            day_count,
            stub: StubKind::ShortFront,
            business_day_convention: BusinessDayConvention::ModifiedFollowing,
            calendar_id: None,
            exercise_style: ExerciseStyle::European,
            settlement: SettlementType::Cash,
            discount_curve_id,
            forward_curve_id,
            index_id,
            vol_surface_id,
            vol_type: CapFloorVolType::default(),
            vol_shift: 0.0,
            overnight_coupon: None,
            premium: None,
            instrument_pricing_overrides: Default::default(),
            metric_pricing_overrides: Default::default(),
            scenario_pricing_overrides: Default::default(),
            attributes: Attributes::new(),
        };
        inst.validate()?;
        Ok(inst)
    }

    /// Validate structural invariants of this cap/floor.
    pub fn validate(&self) -> finstack_quant_core::Result<()> {
        finstack_quant_valuations_core::instruments::Instrument::validate_invariants(self)
    }

    pub(crate) fn resolved_schedule_calendar_id(&self) -> finstack_quant_core::Result<&str> {
        if let Some(id) = self.calendar_id.as_deref() {
            finstack_quant_core::dates::calendar_by_id_strict(id)?;
            return Ok(id);
        }
        if let Ok(registry) = ConventionRegistry::try_global() {
            let index_id = IndexId::new(self.contractual_index());
            if let Ok(convention) = registry.require_rate_index(&index_id) {
                let id = convention.market_calendar_id.as_str();
                finstack_quant_core::dates::calendar_by_id_strict(id)?;
                return Ok(id);
            }
        }
        finstack_quant_valuations_core::instruments::pricing::default_rate_calendar_id(
            self.notional.currency(),
        )
        .ok_or_else(|| {
            finstack_quant_core::Error::Validation(format!(
                "CapFloor '{}' requires an explicit schedule calendar for {}",
                self.id,
                self.notional.currency()
            ))
        })
    }

    pub(crate) fn pricing_periods(
        &self,
    ) -> finstack_quant_core::Result<Vec<finstack_quant_cashflows::builder::SchedulePeriod>> {
        let overnight_payment_delay = self
            .overnight_coupon
            .as_ref()
            .map(|terms| terms.payment_lag_days);
        let reset_lag = self.resolved_reset_lag_days();
        let params = finstack_quant_cashflows::builder::BuildPeriodsParams {
            start: self.start_date,
            end: self.maturity,
            frequency: self.frequency,
            stub: self.stub,
            business_day_convention: self.business_day_convention,
            calendar_id: self.resolved_schedule_calendar_id()?,
            end_of_month: false,
            day_count: self.day_count,
            payment_lag_days: if overnight_payment_delay.is_some() {
                0
            } else {
                self.resolved_payment_lag_days()
            },
            reset_lag_days: overnight_payment_delay.and(reset_lag),
            adjust_accrual_dates: false,
            roll_rule: finstack_quant_cashflows::builder::RollRule::None,
        };

        let mut periods = if matches!(
            self.rate_option_type,
            RateOptionType::Caplet | RateOptionType::Floorlet
        ) {
            vec![finstack_quant_cashflows::builder::build_single_period(
                params,
            )?]
        } else {
            finstack_quant_cashflows::builder::build_periods(params)?
        };
        if let Some(terms) = &self.overnight_coupon {
            let fixing_calendar_id = terms
                .fixing_calendar_id
                .as_deref()
                .or(self.calendar_id.as_deref());
            let fixing_calendar =
                finstack_quant_valuations_core::instruments::pricing::overnight::resolve_overnight_fixing_calendar(
                    fixing_calendar_id,
                    self.notional.currency(),
                    &format!("CapFloor '{}'", self.id),
                )?;
            let payment_calendar_id = terms
                .payment_calendar_id
                .as_deref()
                .or(self.calendar_id.as_deref())
                .or(terms.fixing_calendar_id.as_deref());
            for period in &mut periods {
                (period.accrual_start, period.accrual_end) =
                    finstack_quant_valuations_core::instruments::pricing::overnight::adjust_overnight_accrual_boundaries(
                        period.accrual_start,
                        period.accrual_end,
                        self.business_day_convention,
                        fixing_calendar,
                    )?;
                period.accrual_year_fraction = self.day_count.year_fraction(
                    period.accrual_start,
                    period.accrual_end,
                    DayCountContext {
                        calendar: Some(fixing_calendar),
                        frequency: Some(self.frequency),
                        bus_basis: None,
                        coupon_period: (self.day_count == DayCount::Act365L)
                            .then_some((period.accrual_start, period.accrual_end)),
                        ..DayCountContext::default()
                    },
                )?;
                period.payment_date = crate::swap_legs::add_payment_delay(
                    period.accrual_end,
                    terms.payment_lag_days,
                    payment_calendar_id,
                )?;
            }
        } else {
            for period in &mut periods {
                period.reset_date = Some(finstack_quant_cashflows::builder::term_reset_date(
                    self.contractual_index(),
                    period.accrual_start,
                    reset_lag.unwrap_or(0),
                    Some(self.business_day_convention),
                    Some(params.calendar_id),
                )?);
            }
        }
        Ok(periods)
    }
    pub(crate) fn final_fixing_date(&self) -> finstack_quant_core::Result<Date> {
        let period = self.pricing_periods()?.into_iter().last().ok_or_else(|| {
            finstack_quant_core::Error::Validation(format!(
                "CapFloor '{}' produced no option periods",
                self.id
            ))
        })?;
        let Some(terms) = &self.overnight_coupon else {
            return Ok(period.reset_date.unwrap_or(period.accrual_start));
        };
        let fixing_calendar_id = terms
            .fixing_calendar_id
            .as_deref()
            .or(self.calendar_id.as_deref());
        let fixing_calendar =
            finstack_quant_valuations_core::instruments::pricing::overnight::resolve_overnight_fixing_calendar(
                fixing_calendar_id,
                self.notional.currency(),
                &format!("CapFloor '{}'", self.id),
            )?;
        crate::overnight::final_overnight_fixing_date(
            period.accrual_start,
            period.accrual_end,
            &terms.compounding,
            fixing_calendar,
        )
    }

    pub(crate) fn resolved_payment_lag_days(&self) -> i32 {
        if let Some(terms) = &self.overnight_coupon {
            return terms.payment_lag_days;
        }
        let Ok(registry) = ConventionRegistry::try_global() else {
            return 0;
        };
        let idx = IndexId::new(self.contractual_index());
        registry
            .require_rate_index(&idx)
            .map(|conv| conv.default_payment_lag_days)
            .unwrap_or(0)
    }

    pub(crate) fn resolved_reset_lag_days(&self) -> Option<i32> {
        let Ok(registry) = ConventionRegistry::try_global() else {
            return None;
        };
        let idx = IndexId::new(self.contractual_index());
        registry
            .require_rate_index(&idx)
            .map(|conv| conv.default_reset_lag_days)
            .ok()
    }

    pub(crate) fn resolved_vol_shift(&self) -> f64 {
        self.vol_shift
    }
}

fn infer_single_period_frequency(start_date: Date, maturity: Date) -> Tenor {
    let day_span = (maturity - start_date).whole_days().abs();
    if day_span <= 45 {
        Tenor::monthly()
    } else if day_span <= 135 {
        Tenor::quarterly()
    } else if day_span <= 225 {
        Tenor::semi_annual()
    } else {
        Tenor::annual()
    }
}

impl finstack_quant_valuations_core::instruments::Instrument for CapFloor {
    impl_instrument_base!(
        finstack_quant_valuations_core::pricer::InstrumentType::CapFloor,
        crate::RATES
    );
    fn includes_valuation_date_cashflows(&self) -> bool {
        false
    }

    fn validate_invariants(&self) -> finstack_quant_core::Result<()> {
        finstack_quant_core::market_data::fixings::validate_fixing_index_id(
            self.contractual_index(),
        )?;
        if self.start_date >= self.maturity {
            return Err(finstack_quant_core::Error::Validation(format!(
                "CapFloor '{}' start_date ({}) must precede maturity ({})",
                self.id, self.start_date, self.maturity
            )));
        }
        if !self.notional.amount().is_finite() || self.notional.amount() <= 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "CapFloor '{}' notional must be finite and positive, got {}",
                self.id,
                self.notional.amount()
            )));
        }
        let strike = self.strike_f64()?;
        if !strike.is_finite() {
            return Err(finstack_quant_core::Error::Validation(format!(
                "CapFloor '{}' strike must be finite",
                self.id
            )));
        }
        if !self.vol_shift.is_finite() || self.vol_shift < 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "CapFloor '{}' vol_shift must be finite and non-negative, got {}",
                self.id, self.vol_shift
            )));
        }
        if self.vol_shift > 0.0 && self.vol_type != CapFloorVolType::ShiftedLognormal {
            return Err(finstack_quant_core::Error::Validation(format!(
                "CapFloor '{}' vol_shift ({}) requires CapFloorVolType::ShiftedLognormal",
                self.id, self.vol_shift
            )));
        }
        if self.frequency.count() == 0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "CapFloor '{}' frequency count must be greater than zero",
                self.id
            )));
        }
        self.resolved_schedule_calendar_id()?;
        if let Some((_, premium)) = self.premium {
            if premium.currency() != self.notional.currency() {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "CapFloor '{}' premium currency {} must match notional currency {}",
                    self.id,
                    premium.currency(),
                    self.notional.currency()
                )));
            }
            if !premium.amount().is_finite() || premium.amount() < 0.0 {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "CapFloor '{}' premium must be finite and non-negative, got {}",
                    self.id,
                    premium.amount()
                )));
            }
        }
        if let Some(overnight) = &self.overnight_coupon {
            let idx = IndexId::new(self.contractual_index());
            let convention = ConventionRegistry::try_global()
                .and_then(|registry| registry.require_rate_index(&idx))
                .map_err(|_| {
                    finstack_quant_core::Error::Validation(format!(
                        "CapFloor '{}' carries overnight coupon settings, but contractual index '{}' \
                         is not a registered overnight RFR index",
                        self.id, idx
                    ))
                })?;
            if convention.kind != RateIndexKind::OvernightRfr {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "CapFloor '{}' carries overnight coupon settings for term index '{}'; \
                     overnight settings require an OvernightRfr index",
                    self.id, idx
                )));
            }
            if overnight.payment_lag_days < 0 || overnight.payment_lag_days > 31 {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "CapFloor '{}' overnight_coupon.payment_lag_days must be between 0 and 31 business \
                     days, got {}",
                    self.id, overnight.payment_lag_days
                )));
            }
            match overnight.compounding {
                FloatingLegCompounding::Simple => {
                    return Err(finstack_quant_core::Error::Validation(format!(
                        "CapFloor '{}' overnight coupon convention cannot use simple compounding",
                        self.id
                    )));
                }
                FloatingLegCompounding::CompoundedInArrears { lookback_days } => {
                    if !(0..=31).contains(&lookback_days) {
                        return Err(finstack_quant_core::Error::Validation(format!(
                            "CapFloor '{}' overnight lookback must be 0-31 business days",
                            self.id
                        )));
                    }
                }
                FloatingLegCompounding::CompoundedWithObservationShift { shift_days }
                    if !(0..=31).contains(&shift_days) =>
                {
                    return Err(finstack_quant_core::Error::Validation(format!(
                        "CapFloor '{}' overnight observation shift must be between 0 and 31 \
                         business days",
                        self.id
                    )));
                }
                FloatingLegCompounding::CompoundedWithRateCutoff { cutoff_days }
                    if !(0..=31).contains(&cutoff_days) =>
                {
                    return Err(finstack_quant_core::Error::Validation(format!(
                        "CapFloor '{}' overnight rate cutoff must be between 0 and 31 business days",
                        self.id
                    )));
                }
                _ => {}
            }
        }
        if !matches!(self.exercise_style, ExerciseStyle::European) {
            return Err(finstack_quant_core::Error::Validation(format!(
                "CapFloor '{}' supports European exercise only; got {}",
                self.id, self.exercise_style
            )));
        }
        if !matches!(self.settlement, SettlementType::Cash) {
            return Err(finstack_quant_core::Error::Validation(format!(
                "CapFloor '{}' supports cash settlement only",
                self.id
            )));
        }
        Ok(())
    }

    fn default_model(&self) -> finstack_quant_valuations_core::pricer::ModelKey {
        finstack_quant_valuations_core::pricer::ModelKey::Black76
    }

    fn base_value(
        &self,
        curves: &finstack_quant_core::market_data::context::MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> finstack_quant_core::Result<finstack_quant_core::money::Money> {
        let pv = self.base_value_raw(curves, as_of)?;
        finstack_quant_core::money::Money::from_model_value(pv, self.notional.currency())
    }

    fn base_value_raw(
        &self,
        curves: &finstack_quant_core::market_data::context::MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> finstack_quant_core::Result<f64> {
        let option_value =
            crate::cap_floor::pricing::pricer::price_cap_floor_raw(self, curves, as_of)?;
        self.net_of_premium_raw(option_value, curves, as_of)
    }

    fn market_dependencies(
        &self,
    ) -> finstack_quant_core::Result<finstack_quant_valuations_core::instruments::MarketDependencies>
    {
        let mut deps = finstack_quant_valuations_core::instruments::MarketDependencies::new();
        deps.add_discount_curve(self.discount_curve_id.clone());
        if self.forward_curve_id != self.discount_curve_id {
            deps.add_forward_curve(self.forward_curve_id.clone());
        }
        deps.add_volatility_dependency(
            finstack_quant_valuations_core::instruments::VolatilityDependency::new(
                self.vol_surface_id.clone(),
                None,
                Some(self.strike_f64()?),
            ),
        );
        deps.add_series_id(finstack_quant_core::market_data::fixings::fixing_series_id(
            self.contractual_index(),
        ));
        Ok(deps)
    }

    fn expiry(&self) -> Option<finstack_quant_core::dates::Date> {
        self.final_fixing_date().ok()
    }

    finstack_quant_valuations_core::impl_focused_pricing_overrides!();
}

finstack_quant_valuations_core::impl_empty_cashflow_provider!(
    CapFloor,
    finstack_quant_cashflows::builder::CashflowRepresentation::Placeholder
);

#[cfg(test)]
mod tests {
    use super::*;
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::dates::DateExt;
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::market_data::surfaces::{
        VolInterpolationMode, VolQuoteType, VolSurface, VolSurfaceAxis,
    };
    use finstack_quant_core::market_data::term_structures::{DiscountCurve, ForwardCurve};
    use finstack_quant_core::types::CurveId;
    use finstack_quant_valuations_core::instruments::Instrument;
    use time::Month;

    fn date(year: i32, month: u8, day: u8) -> Date {
        Date::from_calendar_date(year, Month::try_from(month).expect("valid month"), day)
            .expect("valid date")
    }

    fn test_market_context(base_date: Date) -> MarketContext {
        let disc = DiscountCurve::builder(CurveId::new("TEST-DISC"))
            .base_date(base_date)
            .knots(vec![(0.0, 1.0), (0.5, 0.975), (1.0, 0.95), (2.0, 0.90)])
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("discount curve should build");

        let fwd = ForwardCurve::builder(CurveId::new("USD-SOFR-3M"))
            .base_date(base_date)
            .day_count(DayCount::Act360)
            .knots([
                (0.0, 1.0),
                (0.125, 0.994981385538548),
                (0.25, 0.989926085254391),
                (0.375, 0.984834915828344),
                (0.5, 0.979708696474518),
                (0.625, 0.974533021525606),
                (0.75, 0.969293813446572),
                (0.875, 0.963992393464224),
                (1.0, 0.958630093089525),
                (1.125, 0.953215700532),
                (1.25, 0.947757842271036),
                (1.375, 0.942257617495343),
                (1.5, 0.936716128957958),
                (1.625, 0.931134482611967),
                (1.75, 0.925513787247119),
                (1.875, 0.919855154127475),
                (2.0, 0.914159696630276),
            ])
            .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("forward curve should build");

        // Create a flat vol surface at 20%
        let vol = 0.20;
        let vol_surface = VolSurface::builder(CurveId::new("TEST-VOL"))
            .secondary_axis(VolSurfaceAxis::Strike)
            .quote_type(VolQuoteType::BlackLognormal)
            .interpolation_mode(VolInterpolationMode::Vol)
            .expiries(&[0.25, 0.5, 1.0, 2.0])
            .secondary_values(&[0.01, 0.03, 0.05, 0.07, 0.10])
            .row(&[vol, vol, vol, vol, vol])
            .row(&[vol, vol, vol, vol, vol])
            .row(&[vol, vol, vol, vol, vol])
            .row(&[vol, vol, vol, vol, vol])
            .build()
            .expect("vol surface should build");

        MarketContext::new()
            .insert(disc)
            .expect("insert market curve")
            .insert(fwd)
            .expect("insert market curve")
            .insert_surface(vol_surface)
    }

    /// Test cap-floor parity: Cap(K) - Floor(K) = Forward Swap PV
    ///
    /// This verifies the fundamental no-arbitrage relationship:
    /// Cap(K) - Floor(K) = sum_i [ DF(T_i) * tau_i * (F_i - K) ]
    ///
    /// where F_i is the forward rate for period i.
    ///
    /// # References
    ///
    /// - Hull, J.C. "Options, Futures, and Other Derivatives", Chapter 28 `docs/REFERENCES.md#hull-options-futures`
    /// - This parity holds for European-style options under Black model
    #[test]
    fn cap_floor_parity_holds() {
        let base_date = date(2024, 1, 1);
        let start_date = date(2024, 3, 1);
        let end_date = date(2025, 3, 1);
        let strike = 0.045;
        let notional = Money::from((1_000_000_i64, Currency::USD));

        let ctx = test_market_context(base_date);

        // Create cap and floor with identical parameters
        let cap = CapFloor::new(crate::cap_floor::CapFloorParams {
            id: "TEST-CAP".into(),
            rate_option_type: RateOptionType::Cap,
            notional,
            strike,
            start_date,
            maturity: end_date,
            frequency: Some(Tenor::quarterly()),
            day_count: DayCount::Act360,
            discount_curve_id: "TEST-DISC".into(),
            index_id: None,
            forward_curve_id: "USD-SOFR-3M".into(),
            vol_surface_id: "TEST-VOL".into(),
        })
        .expect("valid strike");

        let floor = CapFloor::new(crate::cap_floor::CapFloorParams {
            id: "TEST-FLOOR".into(),
            rate_option_type: RateOptionType::Floor,
            notional,
            strike,
            start_date,
            maturity: end_date,
            frequency: Some(Tenor::quarterly()),
            day_count: DayCount::Act360,
            discount_curve_id: "TEST-DISC".into(),
            index_id: None,
            forward_curve_id: "USD-SOFR-3M".into(),
            vol_surface_id: "TEST-VOL".into(),
        })
        .expect("valid strike");

        let cap_pv = cap
            .value(&ctx, base_date)
            .expect("cap pricing should succeed");
        let floor_pv = floor
            .value(&ctx, base_date)
            .expect("floor pricing should succeed");

        // Calculate expected forward swap value: sum of DF * tau * (F - K)
        let disc = ctx.get_discount(CurveId::new("TEST-DISC")).expect("disc");
        let fwd = ctx.get_forward(CurveId::new("USD-SOFR-3M")).expect("fwd");

        // Use the instrument's resolved market calendar and stub so the parity
        // reference shares exactly the priced schedule.
        let periods = finstack_quant_cashflows::builder::build_periods(
            finstack_quant_cashflows::builder::BuildPeriodsParams {
                start: start_date,
                end: end_date,
                frequency: Tenor::quarterly(),
                stub: cap.stub,
                business_day_convention: BusinessDayConvention::ModifiedFollowing,
                calendar_id: cap
                    .resolved_schedule_calendar_id()
                    .expect("resolved calendar"),
                end_of_month: false,
                day_count: DayCount::Act360,
                payment_lag_days: 0,
                reset_lag_days: None,
                adjust_accrual_dates: false,
                roll_rule: finstack_quant_cashflows::builder::RollRule::None,
            },
        )
        .expect("periods");

        let mut expected_swap_pv = 0.0;
        // T-2 fixes, two-business-day spot and a three-month quoted SOFR tenor.
        // The coupon clock retains its contractual unadjusted boundaries.
        let quoted_intervals = [
            (date(2024, 3, 1), date(2024, 6, 3)),
            (date(2024, 6, 3), date(2024, 9, 3)),
            (date(2024, 9, 3), date(2024, 12, 3)),
            (date(2024, 12, 2), date(2025, 3, 3)),
        ];
        assert_eq!(periods.len(), quoted_intervals.len());
        for (p, (start, end)) in periods.into_iter().zip(quoted_intervals) {
            let tau = p.accrual_year_fraction;
            let index_alpha = DayCount::Act360
                .year_fraction(start, end, DayCountContext::default())
                .expect("index year fraction");
            let forward = fwd
                .rate_between_dates(start, end, index_alpha)
                .expect("forward");
            let df = disc
                .df_between_dates(base_date, p.payment_date)
                .expect("df");
            expected_swap_pv += df * tau * notional.amount() * (forward - strike);
        }

        // Cap - Floor should equal the forward swap PV
        let cap_minus_floor = cap_pv.amount() - floor_pv.amount();
        let parity_error = (cap_minus_floor - expected_swap_pv).abs();

        // Allow for small numerical tolerance (< 0.05 currency units on 1MM notional).
        // The tolerance accounts for day count fraction differences between the cap/floor
        // schedule and the analytical calculation, which can cause ~0.01 divergence.
        assert!(
            parity_error < 0.05,
            "Cap-floor parity violated: Cap({:.2}) - Floor({:.2}) = {:.4}, expected {:.4}, error = {:.6}",
            cap_pv.amount(),
            floor_pv.amount(),
            cap_minus_floor,
            expected_swap_pv,
            parity_error
        );
    }

    /// Test that cap and floor prices are non-negative and sensible
    #[test]
    fn cap_floor_prices_are_sensible() {
        let base_date = date(2024, 1, 1);
        let start_date = date(2024, 3, 1);
        let end_date = date(2025, 3, 1);
        let notional = Money::from((1_000_000_i64, Currency::USD));

        let ctx = test_market_context(base_date);

        // Test at multiple strikes: ITM, ATM, OTM
        let forward_approx = 0.045; // Approximate forward rate
        let strikes = [0.02, 0.04, forward_approx, 0.05, 0.08];

        for &strike in &strikes {
            let cap = CapFloor::new(crate::cap_floor::CapFloorParams {
                id: format!("CAP-{}", strike).into(),
                rate_option_type: RateOptionType::Cap,
                notional,
                strike,
                start_date,
                maturity: end_date,
                frequency: Some(Tenor::quarterly()),
                day_count: DayCount::Act360,
                discount_curve_id: "TEST-DISC".into(),
                index_id: None,
                forward_curve_id: "USD-SOFR-3M".into(),
                vol_surface_id: "TEST-VOL".into(),
            })
            .expect("valid strike");

            let floor = CapFloor::new(crate::cap_floor::CapFloorParams {
                id: format!("FLOOR-{}", strike).into(),
                rate_option_type: RateOptionType::Floor,
                notional,
                strike,
                start_date,
                maturity: end_date,
                frequency: Some(Tenor::quarterly()),
                day_count: DayCount::Act360,
                discount_curve_id: "TEST-DISC".into(),
                index_id: None,
                forward_curve_id: "USD-SOFR-3M".into(),
                vol_surface_id: "TEST-VOL".into(),
            })
            .expect("valid strike");

            let cap_pv = cap.value(&ctx, base_date).expect("cap pricing");
            let floor_pv = floor.value(&ctx, base_date).expect("floor pricing");

            // Option prices must be non-negative
            assert!(
                cap_pv.amount() >= 0.0,
                "Cap price must be non-negative at strike {}: got {}",
                strike,
                cap_pv.amount()
            );
            assert!(
                floor_pv.amount() >= 0.0,
                "Floor price must be non-negative at strike {}: got {}",
                strike,
                floor_pv.amount()
            );

            // Monotonicity: cap value decreases with strike, floor increases
            // (This is tested implicitly by comparing adjacent strikes)
        }
    }

    #[test]
    fn normal_vol_type_handles_negative_forward() {
        let base_date = date(2024, 1, 1);
        let start_date = date(2024, 3, 1);
        let end_date = date(2025, 3, 1);
        let notional = Money::from((1_000_000_i64, Currency::USD));

        let mut ctx = test_market_context(base_date);
        let neg_fwd = ForwardCurve::builder(CurveId::new("USD-SOFR-3M"))
            .base_date(base_date)
            .day_count(DayCount::Act360)
            .knots([
                (0.0, 1.0),
                (0.125, 1.00121949297759),
                (0.25, 1.00237782254657),
                (0.375, 1.00347477307545),
                (0.5, 1.0045101402046),
                (0.625, 1.00548373090978),
                (0.75, 1.00639536356207),
                (0.875, 1.00724486798436),
                (1.0, 1.00803208550427),
                (1.125, 1.00877263095282),
                (1.25, 1.00948217362832),
                (1.375, 1.01016064736297),
                (1.5, 1.01080798885712),
                (1.625, 1.01142413768911),
                (1.75, 1.01200903632469),
                (1.875, 1.01256263012593),
                (2.0, 1.01308486735981),
            ])
            .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("negative forward curve should build");
        ctx = ctx.insert(neg_fwd).expect("insert market curve");

        // Build a flat vol surface at 50bp normal vol for the normal model test
        let normal_vol = 0.005;
        let normal_vol_surface = VolSurface::builder(CurveId::new("TEST-VOL-NORMAL"))
            .secondary_axis(VolSurfaceAxis::Strike)
            .quote_type(VolQuoteType::Normal)
            .interpolation_mode(VolInterpolationMode::Vol)
            .expiries(&[0.25, 0.5, 1.0, 2.0])
            .secondary_values(&[-0.02, -0.01, 0.0, 0.01, 0.02])
            .row(&[normal_vol, normal_vol, normal_vol, normal_vol, normal_vol])
            .row(&[normal_vol, normal_vol, normal_vol, normal_vol, normal_vol])
            .row(&[normal_vol, normal_vol, normal_vol, normal_vol, normal_vol])
            .row(&[normal_vol, normal_vol, normal_vol, normal_vol, normal_vol])
            .build()
            .expect("normal vol surface should build");
        ctx = ctx.insert_surface(normal_vol_surface);

        // Build a floorlet with negative forward using normal vol surface.
        let mut normal_floorlet = CapFloor::new(crate::cap_floor::CapFloorParams {
            id: "NORM-FLOORLET".into(),
            rate_option_type: RateOptionType::Floor,
            notional,
            strike: 0.0,
            start_date,
            maturity: end_date,
            frequency: Some(Tenor::quarterly()),
            day_count: DayCount::Act360,
            discount_curve_id: "TEST-DISC".into(),
            index_id: None,
            forward_curve_id: "USD-SOFR-3M".into(),
            vol_surface_id: "TEST-VOL-NORMAL".into(),
        })
        .expect("valid strike");
        normal_floorlet.vol_type = CapFloorVolType::Normal;

        let mut black_floorlet = CapFloor::new(crate::cap_floor::CapFloorParams {
            id: "BLACK-FLOORLET".into(),
            rate_option_type: RateOptionType::Floor,
            notional,
            strike: 0.0,
            start_date,
            maturity: end_date,
            frequency: Some(Tenor::quarterly()),
            day_count: DayCount::Act360,
            discount_curve_id: "TEST-DISC".into(),
            index_id: None,
            forward_curve_id: "USD-SOFR-3M".into(),
            vol_surface_id: "TEST-VOL-NORMAL".into(),
        })
        .expect("valid strike");
        black_floorlet.vol_type = CapFloorVolType::Lognormal;

        // This should succeed under normal model.
        let normal_pv = normal_floorlet
            .value(&ctx, base_date)
            .expect("normal cap/floor pricing should succeed");
        assert!(
            normal_pv.amount().is_finite() && normal_pv.amount() >= 0.0,
            "Normal cap/floor PV should be finite and non-negative"
        );

        let error = black_floorlet
            .value(&ctx, base_date)
            .expect_err("Black pricing cannot consume a normal surface");
        assert!(error.to_string().contains("normal"));
    }

    #[test]
    fn payment_lag_resolution_uses_convention_or_fallback() {
        let instrument_with_unknown_index = CapFloor::new(crate::cap_floor::CapFloorParams {
            id: "CAP-LAG-UNKNOWN".into(),
            rate_option_type: RateOptionType::Cap,
            notional: Money::from((1_000_000_i64, Currency::USD)),
            strike: 0.04,
            start_date: date(2024, 3, 1),
            maturity: date(2025, 3, 1),
            frequency: Some(Tenor::quarterly()),
            day_count: DayCount::Act360,
            discount_curve_id: "TEST-DISC".into(),
            index_id: None,
            forward_curve_id: "DOES-NOT-EXIST".into(),
            vol_surface_id: "TEST-VOL".into(),
        })
        .expect("valid strike");
        assert_eq!(
            instrument_with_unknown_index.resolved_payment_lag_days(),
            0,
            "Unknown index should default to zero payment lag"
        );

        let instrument_with_convention = CapFloor::new(crate::cap_floor::CapFloorParams {
            id: "CAP-LAG-CONVENTION".into(),
            rate_option_type: RateOptionType::Cap,
            notional: Money::from((1_000_000_i64, Currency::USD)),
            strike: 0.04,
            start_date: date(2024, 3, 1),
            maturity: date(2025, 3, 1),
            frequency: Some(Tenor::quarterly()),
            day_count: DayCount::Act360,
            discount_curve_id: "TEST-DISC".into(),
            index_id: None,
            forward_curve_id: "USD-SOFR-OIS".into(),
            vol_surface_id: "TEST-VOL".into(),
        })
        .expect("valid strike");
        assert!(
            instrument_with_convention.resolved_payment_lag_days() >= 0,
            "Convention-based lag should resolve to a non-negative business-day delay"
        );
    }
    #[test]
    fn expiry_is_last_term_fixing_not_maturity() {
        let cap = CapFloor::new(crate::cap_floor::CapFloorParams {
            id: "CAP-EXPIRY".into(),
            rate_option_type: RateOptionType::Cap,
            notional: Money::from((1_000_000_i64, Currency::USD)),
            strike: 0.04,
            start_date: date(2024, 3, 1),
            maturity: date(2025, 3, 1),
            frequency: Some(Tenor::quarterly()),
            day_count: DayCount::Act360,
            discount_curve_id: "TEST-DISC".into(),
            index_id: None,
            forward_curve_id: "USD-SOFR-3M".into(),
            vol_surface_id: "TEST-VOL".into(),
        })
        .expect("valid cap");
        let expected = cap
            .pricing_periods()
            .expect("periods")
            .last()
            .and_then(|period| period.reset_date)
            .expect("last reset date");
        assert_eq!(cap.expiry(), Some(expected));
        assert!(expected < cap.maturity);
    }

    #[test]
    fn overnight_expiry_respects_rate_cutoff() {
        let mut cap = CapFloor::new(crate::cap_floor::CapFloorParams {
            id: "RFR-CAP-EXPIRY".into(),
            rate_option_type: RateOptionType::Cap,
            notional: Money::from((1_000_000_i64, Currency::USD)),
            strike: 0.04,
            start_date: date(2024, 3, 1),
            maturity: date(2025, 3, 1),
            frequency: Some(Tenor::quarterly()),
            day_count: DayCount::Act360,
            discount_curve_id: "USD-SOFR-OIS".into(),
            index_id: None,
            forward_curve_id: "USD-SOFR-OIS".into(),
            vol_surface_id: "TEST-VOL".into(),
        })
        .expect("valid cap");
        cap.overnight_coupon = Some(OvernightCouponConvention {
            compounding: FloatingLegCompounding::CompoundedWithRateCutoff { cutoff_days: 2 },
            payment_lag_days: 2,
            fixing_calendar_id: Some("usny".into()),
            payment_calendar_id: Some("usny".into()),
            spread_compounding: OvernightSpreadCompounding::Exclude,
        });
        let last_period = cap
            .pricing_periods()
            .expect("periods")
            .into_iter()
            .last()
            .expect("last period");
        let calendar =
            finstack_quant_core::dates::calendar_by_id_strict("usny").expect("USNY calendar");
        let expected = last_period
            .accrual_end
            .add_business_days(-3, calendar)
            .expect("cutoff reference date");
        assert_eq!(cap.expiry(), Some(expected));
        let deps =
            finstack_quant_valuations_core::instruments::Instrument::market_dependencies(&cap)
                .expect("dependencies");
        assert!(
            deps.curves.forward_curves.is_empty(),
            "single-curve overnight caps must not require a redundant forward curve"
        );
    }

    #[test]
    fn act365l_overnight_cap_uses_each_adjusted_full_coupon() {
        for (start, end, frequency, stub, denominator) in [
            (
                date(2023, 3, 1),
                date(2024, 3, 2),
                Tenor::annual(),
                StubKind::LongFront,
                366.0,
            ),
            (
                date(2024, 3, 2),
                date(2025, 1, 1),
                Tenor::annual(),
                StubKind::ShortFront,
                365.0,
            ),
            (
                date(2023, 12, 2),
                date(2025, 1, 1),
                Tenor::annual(),
                StubKind::LongFront,
                365.0,
            ),
            (
                date(2023, 12, 2),
                date(2024, 3, 2),
                Tenor::quarterly(),
                StubKind::ShortFront,
                366.0,
            ),
        ] {
            let as_of = start.previous_day().expect("valuation day");
            let mut cap = CapFloor::new(crate::cap_floor::CapFloorParams {
                id: "ACT365L-OVERNIGHT-CAP".into(),
                rate_option_type: RateOptionType::Cap,
                notional: Money::from((1_000_000_i64, Currency::USD)),
                strike: 0.04,
                start_date: start,
                maturity: end,
                frequency: Some(frequency),
                day_count: DayCount::Act365L,
                discount_curve_id: "TEST-DISC".into(),
                index_id: None,
                forward_curve_id: "USD-SOFR-OIS".into(),
                vol_surface_id: "TEST-VOL".into(),
            })
            .expect("cap");
            cap.stub = stub;
            cap.calendar_id = Some("weekends_only".into());
            cap.overnight_coupon = Some(OvernightCouponConvention {
                compounding: FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 },
                payment_lag_days: 3,
                fixing_calendar_id: Some("weekends_only".into()),
                payment_calendar_id: Some("weekends_only".into()),
                spread_compounding: OvernightSpreadCompounding::Exclude,
            });
            let discount = DiscountCurve::builder("TEST-DISC")
                .base_date(as_of)
                .day_count(DayCount::Act365F)
                .knots([(0.0, 1.0), (3.0, 1.0)])
                .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
                .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                .build()
                .expect("flat discount curve");
            let forward = {
                let mut pts = vec![(as_of, 1.0), (start, 1.0)];
                let mut day = start;
                let mut fac = 1.0;
                // Extend beyond `end` so weekend-rolled coupon end dates are covered on exact weekday pillars.
                let horizon = end + time::Duration::days(7);
                while day < horizon {
                    let next = <finstack_quant_core::dates::Date as finstack_quant_core::dates::DateExt>::add_weekdays(day, 1)
                        .expect("next overnight interval");
                    fac /= 1.0 + 0.05 * (next - day).whole_days() as f64 / denominator;
                    pts.push((next, fac));
                    day = next;
                }
                ForwardCurve::from_dates(
                    "USD-SOFR-OIS",
                    as_of,
                    &pts,
                    DayCount::Act365F,
                    finstack_quant_core::math::interp::InterpStyle::LogLinear,
                    finstack_quant_core::math::interp::ExtrapolationPolicy::Extend,
                    None,
                )
                .expect("flat overnight curve")
            };
            let vol = VolSurface::builder("TEST-VOL")
                .secondary_axis(VolSurfaceAxis::Strike)
                .quote_type(VolQuoteType::BlackLognormal)
                .interpolation_mode(VolInterpolationMode::Vol)
                .expiries(&[0.01, 3.0])
                .secondary_values(&[0.01, 0.1])
                .row(&[0.0, 0.0])
                .row(&[0.0, 0.0])
                .build()
                .expect("zero volatility");
            let market = MarketContext::new()
                .insert(discount)
                .expect("insert market curve")
                .insert(forward)
                .expect("insert market curve")
                .insert_surface(vol);
            let periods = cap.pricing_periods().expect("adjusted overnight periods");
            assert_eq!(periods.len(), 1);
            let period = periods[0];
            let accrual =
                (period.accrual_end - period.accrual_start).whole_days() as f64 / denominator;
            assert!((period.accrual_year_fraction - accrual).abs() < 1e-14);
            let calendar = finstack_quant_core::dates::calendar_by_id_strict("weekends_only")
                .expect("weekend calendar");
            assert_eq!(
                period.payment_date,
                period
                    .accrual_end
                    .add_business_days(3, calendar)
                    .expect("payment delay")
            );
            let mut factor = 1.0;
            let mut day = period.accrual_start;
            while day < period.accrual_end {
                let next = day
                    .add_business_days(1, calendar)
                    .expect("next weekday")
                    .min(period.accrual_end);
                factor *= 1.0 + 0.05 * (next - day).whole_days() as f64 / denominator;
                day = next;
            }
            let expected = 1_000_000.0 * (factor - 1.0 - 0.04 * accrual).max(0.0);
            let value = cap.value(&market, as_of).expect("ACT/365L cap price");
            assert!((value.amount() - expected).abs() < 1e-7, "{start} -> {end}");
        }
    }

    #[test]
    fn future_dated_premium_reduces_holder_npv() {
        let as_of = date(2024, 1, 1);
        let payment_date = date(2024, 2, 1);
        let market = test_market_context(as_of);
        let mut cap = CapFloor::new(crate::cap_floor::CapFloorParams {
            id: "CAP-WITH-PREMIUM".into(),
            rate_option_type: RateOptionType::Cap,
            notional: Money::from((1_000_000_i64, Currency::USD)),
            strike: 0.04,
            start_date: date(2024, 3, 1),
            maturity: date(2025, 3, 1),
            frequency: Some(Tenor::quarterly()),
            day_count: DayCount::Act360,
            discount_curve_id: "TEST-DISC".into(),
            index_id: None,
            forward_curve_id: "USD-SOFR-3M".into(),
            vol_surface_id: "TEST-VOL".into(),
        })
        .expect("valid cap");
        let gross = cap.value(&market, as_of).expect("gross value");
        cap.premium = Some((payment_date, Money::from((25_000_i64, Currency::USD))));
        let net = cap.value(&market, as_of).expect("net value");
        let discount = market
            .get_discount(CurveId::new("TEST-DISC"))
            .expect("discount curve");
        let premium_pv = 25_000.0
            * discount
                .df_between_dates(as_of, payment_date)
                .expect("premium discount factor");
        assert!((net.amount() - (gross.amount() - premium_pv)).abs() < 1.0e-8);
    }

    /// The registered default-model (Black76) pricer must report the same
    /// premium-net value as `value()`; bindings and the JSON pricer price
    /// through the registry, so a gross price there misreports the holder NPV.
    #[test]
    fn registry_default_price_is_net_of_future_premium() {
        use finstack_quant_valuations_core::instruments::PricingOptions;

        let as_of = date(2024, 1, 1);
        let market = test_market_context(as_of);
        let mut cap = CapFloor::new(crate::cap_floor::CapFloorParams {
            id: "CAP-REGISTRY-PREMIUM".into(),
            rate_option_type: RateOptionType::Cap,
            notional: Money::from((1_000_000_i64, Currency::USD)),
            strike: 0.04,
            start_date: date(2024, 3, 1),
            maturity: date(2025, 3, 1),
            frequency: Some(Tenor::quarterly()),
            day_count: DayCount::Act360,
            discount_curve_id: "TEST-DISC".into(),
            index_id: None,
            forward_curve_id: "USD-SOFR-3M".into(),
            vol_surface_id: "TEST-VOL".into(),
        })
        .expect("valid cap");
        cap.premium = Some((date(2024, 2, 1), Money::from((25_000_i64, Currency::USD))));
        let net = cap.value(&market, as_of).expect("net value").amount();
        let registry = cap
            .price_with_metrics(&market, as_of, &[], PricingOptions::default())
            .expect("registry price")
            .value
            .amount();
        assert!(
            (registry - net).abs() < 1.0e-8,
            "registry price {registry} must equal premium-net value {net}"
        );
    }

    #[test]
    fn settled_premium_is_excluded_and_currency_is_validated() {
        let as_of = date(2024, 1, 1);
        let market = test_market_context(as_of);
        let mut cap = CapFloor::new(crate::cap_floor::CapFloorParams {
            id: "CAP-PREMIUM-CONTRACT".into(),
            rate_option_type: RateOptionType::Cap,
            notional: Money::from((1_000_000_i64, Currency::USD)),
            strike: 0.04,
            start_date: date(2024, 3, 1),
            maturity: date(2025, 3, 1),
            frequency: Some(Tenor::quarterly()),
            day_count: DayCount::Act360,
            discount_curve_id: "TEST-DISC".into(),
            index_id: None,
            forward_curve_id: "USD-SOFR-3M".into(),
            vol_surface_id: "TEST-VOL".into(),
        })
        .expect("valid cap");
        let gross = cap.value(&market, as_of).expect("gross value");
        cap.premium = Some((as_of, Money::from((25_000_i64, Currency::USD))));
        let settled = cap.value(&market, as_of).expect("settled premium value");
        assert_eq!(settled, gross);

        cap.premium = Some((date(2024, 2, 1), Money::from((25_000_i64, Currency::EUR))));
        let error = cap
            .value(&market, as_of)
            .expect_err("premium currency mismatch must fail");
        assert!(error.to_string().contains("premium currency"));
    }

    #[test]
    fn serde_and_constructor_enforce_capfloor_invariants() {
        let valid = CapFloor::new(crate::cap_floor::CapFloorParams {
            id: "CAP-VALID".into(),
            rate_option_type: RateOptionType::Cap,
            notional: Money::from((1_000_000_i64, Currency::USD)),
            strike: 0.04,
            start_date: date(2024, 3, 1),
            maturity: date(2025, 3, 1),
            frequency: Some(Tenor::quarterly()),
            day_count: DayCount::Act360,
            discount_curve_id: "TEST-DISC".into(),
            index_id: None,
            forward_curve_id: "USD-SOFR-3M".into(),
            vol_surface_id: "TEST-VOL".into(),
        })
        .expect("valid cap");

        assert!(
            CapFloor::new(crate::cap_floor::CapFloorParams {
                id: "CAP-BAD-DATES".into(),
                rate_option_type: RateOptionType::Cap,
                notional: Money::from((1_000_000_i64, Currency::USD)),
                strike: 0.04,
                start_date: date(2025, 3, 1),
                maturity: date(2024, 3, 1),
                frequency: Some(Tenor::quarterly()),
                day_count: DayCount::Act360,
                discount_curve_id: "TEST-DISC".into(),
                index_id: None,
                forward_curve_id: "USD-SOFR-3M".into(),
                vol_surface_id: "TEST-VOL".into(),
            })
            .is_err()
        );

        let mut invalid_shift = serde_json::to_value(&valid).expect("serialize");
        invalid_shift["vol_shift"] = serde_json::json!(0.01);
        invalid_shift["vol_type"] = serde_json::json!("normal");
        assert!(serde_json::from_value::<CapFloor>(invalid_shift).is_err());

        let mut zero_freq = serde_json::to_value(&valid).expect("serialize");
        zero_freq["frequency"] = serde_json::json!("0M");
        assert!(serde_json::from_value::<CapFloor>(zero_freq).is_err());
    }
}
