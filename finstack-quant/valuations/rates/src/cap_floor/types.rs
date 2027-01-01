//! Interest rate option instrument types and Black model greeks.

use finstack_quant_cashflows::builder::FloatingLegCompounding;
use finstack_quant_core::dates::{BusinessDayConvention, Date, DayCount, StubKind, Tenor};
use finstack_quant_core::money::Money;
use finstack_quant_core::types::Attributes;
use finstack_quant_core::types::IndexId;
use finstack_quant_core::types::{CalendarId, CurveId, InstrumentId};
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
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, schemars::JsonSchema,
)]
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
}

impl std::fmt::Display for CapFloorVolType {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            CapFloorVolType::Lognormal => write!(f, "lognormal"),
            CapFloorVolType::ShiftedLognormal => write!(f, "shifted_lognormal"),
            CapFloorVolType::Normal => write!(f, "normal"),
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
            _ => Err(format!(
                "Unknown cap/floor vol type: '{}'. Valid: lognormal, shifted_lognormal, normal",
                s
            )),
        }
    }
}

/// Type of interest rate option
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, schemars::JsonSchema,
)]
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
#[derive(
    Debug,
    Clone,
    Copy,
    Default,
    PartialEq,
    Eq,
    serde::Serialize,
    serde::Deserialize,
    schemars::JsonSchema,
)]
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
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct OvernightCouponConvention {
    /// Daily overnight compounding convention.
    pub compounding: FloatingLegCompounding,
    /// Payment lag in business days after the accrual end date.
    #[serde(default)]
    #[schemars(range(min = 0, max = 31))]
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
/// Every caplet and floorlet is European and cash-settled; the contract has no
/// exercise-style or settlement election.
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
    schemars::JsonSchema,
)]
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
    #[schemars(with = "finstack_quant_core::wire::DecimalWire")]
    pub strike: Decimal,
    /// Contractual margin added to the referenced rate, in basis points (10 = 10bp).
    ///
    /// Term-index coupons add this spread after projecting the index. For
    /// overnight coupons, [`OvernightSpreadCompounding`] determines whether it
    /// is added after compounding or included in every daily factor.
    #[serde(default, skip_serializing_if = "Decimal::is_zero")]
    #[builder(default)]
    #[serde(with = "finstack_quant_core::wire::decimal")]
    #[schemars(with = "finstack_quant_core::wire::DecimalWire")]
    pub spread_bp: Decimal,
    /// Start date of underlying period
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub start_date: Date,
    /// End date of underlying period
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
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
    pub business_day_convention: BusinessDayConvention,
    /// Optional holiday calendar identifier for schedule and roll conventions
    pub calendar_id: Option<CalendarId>,
    /// Discount curve identifier
    pub discount_curve_id: CurveId,
    /// Forward curve identifier
    pub forward_curve_id: CurveId,
    /// Contractual index for coupon conventions, fixings and calibrated Hull-White parameters.
    /// When omitted the projection curve identifier is also the contractual index.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub index_id: Option<IndexId>,
    /// Volatility surface identifier
    pub vol_surface_id: CurveId,
    /// Volatility type convention (lognormal/Black, shifted-lognormal, or normal/Bachelier).
    ///
    /// **Critical**: This must match the convention of your vol surface data.
    /// Using lognormal vol with a normal surface (or vice versa) will produce
    /// incorrect prices. No implicit `Auto` default is inferred (Rec 05).
    ///
    /// - `Lognormal` requires unshifted Black quotes.
    /// - `ShiftedLognormal` requires the exact configured displacement and
    ///   positive shifted forward and strike.
    /// - `Normal`: Bachelier model using normal quotes in decimal rate units;
    ///   handles negative rates. Incompatible source conventions return errors.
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
    pub overnight_coupon: Option<OvernightCouponConvention>,
    /// Optional dated premium paid by the cap/floor holder.
    ///
    /// A positive amount is an outflow from the holder and reduces NPV while
    /// the payment date is strictly after `as_of`. The premium currency must
    /// match the notional currency.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "Option<(finstack_quant_core::wire::DateWire, Money)>")]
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
    #[builder(default)]
    #[serde(default)]
    pub attributes: Attributes,
}

finstack_quant_valuations_core::validate_on_deserialize!(CapFloor);

/// Inputs of [`CapFloor::new`].
///
/// The constructor fixes the remaining terms: short-front stub, Modified
/// Following, no holiday calendar and zero index spread.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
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
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub start_date: Date,
    /// Final payment date.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub maturity: Date,
    /// Payment frequency generating the period schedule. `None` requests one
    /// period with the exact calendar-day span from start to maturity. Supply
    /// the contractual tenor for accrual conventions requiring a nominal frequency.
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
    /// zero spread).
    ///
    /// # Arguments
    ///
    /// * `params` - Identifier, option type, notional, strike, dates,
    ///   frequency, day count and curve ids; see [`CapFloorParams`].
    ///
    /// # Errors
    ///
    /// Returns an error for an unrepresentable strike, invalid dates or
    /// inconsistent instrument terms.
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
        let frequency = match frequency {
            Some(frequency) => frequency,
            None => {
                let days = u32::try_from((maturity - start_date).whole_days()).map_err(|_| {
                    finstack_quant_core::Error::Validation(
                        "CapFloor start_date must precede maturity".into(),
                    )
                })?;
                Tenor::new(days, finstack_quant_core::dates::TenorUnit::Days)?
            }
        };
        let inst = Self {
            id,
            rate_option_type,
            notional,
            strike: finstack_quant_core::decimal::f64_to_decimal(strike)?,
            spread_bp: Decimal::ZERO,
            start_date,
            maturity,
            frequency,
            day_count,
            stub: StubKind::ShortFront,
            business_day_convention: BusinessDayConvention::ModifiedFollowing,
            calendar_id: None,
            discount_curve_id,
            forward_curve_id,
            index_id,
            vol_surface_id,
            vol_type: CapFloorVolType::Lognormal,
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
        let params = finstack_quant_cashflows::builder::BuildPeriodsParams {
            start: self.start_date,
            end: self.maturity,
            frequency: self.frequency,
            stub: self.stub,
            business_day_convention: self.business_day_convention,
            calendar_id: Some(self.resolved_schedule_calendar_id()?),
            grid: finstack_quant_core::dates::GridMode::Natural,
            day_count: self.day_count,
            payment_lag_days: if overnight_payment_delay.is_some() {
                0
            } else {
                self.resolved_payment_lag_days()
            },
            end_is_termination_date: Some(true),
            // Overnight coupons have multiple observations. Term resets use the
            // product-specific fixing rule below, independent of accrual rolls.
            fixing_calendar_id: None,
            reset_lag_days: None,
            adjust_accrual_dates: overnight_payment_delay.is_some(),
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
            let payment_calendar_id = terms
                .payment_calendar_id
                .as_deref()
                .or(self.calendar_id.as_deref())
                .or(terms.fixing_calendar_id.as_deref());
            for period in &mut periods {
                let payment = crate::swap_legs::add_payment_delay(
                    period.get_accrual_end(),
                    terms.payment_lag_days,
                    payment_calendar_id,
                )?;
                *period = period.with_events(payment, None)?;
            }
        } else {
            // Term options use the resolved contract calendar for both resets
            // and payments. A registered benchmark also requires publication.
            let reset_lag = self.resolved_reset_lag_days().unwrap_or(0);
            for period in &mut periods {
                let reset = finstack_quant_cashflows::builder::term_reset_date(
                    self.contractual_index(),
                    period.get_accrual_start(),
                    reset_lag,
                    Some(self.business_day_convention),
                    params.calendar_id,
                )?;
                *period = period.with_events(period.get_payment_date(), Some(reset))?;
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
            return Ok(period
                .get_reset_date()
                .unwrap_or(period.get_accrual_start()));
        };
        let fixing_calendar_id = terms
            .fixing_calendar_id
            .as_deref()
            .or(self.calendar_id.as_deref());
        let fixing_calendar =
            finstack_quant_valuations_core::instruments::pricing::overnight::resolve_overnight_fixing_calendar(
                fixing_calendar_id,
                self.contractual_index(),
                &format!("CapFloor '{}'", self.id),
            )?;
        crate::overnight::final_overnight_fixing_date(
            period.get_accrual_start(),
            period.get_accrual_end(),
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
        Ok(())
    }

    fn default_model(&self) -> finstack_quant_valuations_core::pricer::ModelKey {
        match self.vol_type {
            CapFloorVolType::Normal => finstack_quant_valuations_core::pricer::ModelKey::Normal,
            CapFloorVolType::Lognormal | CapFloorVolType::ShiftedLognormal => {
                finstack_quant_valuations_core::pricer::ModelKey::Black76
            }
        }
    }

    fn base_value(
        &self,
        curves: &finstack_quant_core::market_data::context::MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> finstack_quant_core::Result<finstack_quant_core::money::Money> {
        let pv = self.base_value_raw(curves, as_of)?;
        finstack_quant_core::money::Money::from_model_value(pv, self.notional.currency())
    }

    fn base_value_raw_with_currency(
        &self,
        curves: &finstack_quant_core::market_data::context::MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> finstack_quant_core::Result<(f64, finstack_quant_core::currency::Currency)> {
        let option_value =
            crate::cap_floor::pricing::pricer::price_cap_floor_raw(self, curves, as_of)?;
        Ok((
            self.net_of_premium_raw(option_value, curves, as_of)?,
            self.notional.currency(),
        ))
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

    fn validate_cashflow_export(
        &self,
        model: finstack_quant_valuations_core::pricer::ModelKey,
    ) -> finstack_quant_core::Result<()> {
        use finstack_quant_valuations_core::pricer::ModelKey;
        match model {
            ModelKey::Black76 | ModelKey::Normal | ModelKey::HullWhite1F => Ok(()),
            _ => Err(finstack_quant_core::Error::Validation(format!(
                "CapFloor '{}' supports cashflow export only for Black76, Normal, or HullWhite1F, got {model}",
                self.id
            ))),
        }
    }

    fn cashflow_discount_curve(&self) -> Option<&CurveId> {
        Some(&self.discount_curve_id)
    }

    fn cashflow_export_terms_for_model(
        &self,
        market: &finstack_quant_core::market_data::context::MarketContext,
        as_of: finstack_quant_core::dates::Date,
        model: finstack_quant_valuations_core::pricer::ModelKey,
    ) -> finstack_quant_core::Result<
        finstack_quant_valuations_core::instruments::cashflow_export::CashflowExportTerms,
    > {
        self.validate_cashflow_export(model)?;
        let schedule = self.raw_cashflow_schedule_for_model(market, as_of, model)?;
        Ok(
            finstack_quant_valuations_core::instruments::cashflow_export::CashflowExportTerms::from_schedule(
                schedule,
            ),
        )
    }

    fn projected_fixing_observations(
        &self,
        market: &finstack_quant_core::market_data::context::MarketContext,
        as_of: finstack_quant_core::dates::Date,
        _horizon: finstack_quant_core::dates::Date,
    ) -> finstack_quant_core::Result<Vec<finstack_quant_cashflows::fixings::ProjectedFixing>> {
        let mut observations = Vec::new();
        for period in self.pricing_periods()? {
            if period.get_payment_date() > as_of {
                observations.extend(crate::cap_floor::pricing::settlement::projected_fixings(
                    self, &period, market, as_of,
                )?);
            }
        }
        Ok(observations)
    }

    /// Coupons settled in `(start_date, end_date]`, less a premium the holder pays there.
    fn period_cash_override(
        &self,
        market: &finstack_quant_core::market_data::context::MarketContext,
        start_date: finstack_quant_core::dates::Date,
        end_date: finstack_quant_core::dates::Date,
        base_currency: finstack_quant_core::currency::Currency,
    ) -> finstack_quant_core::Result<Option<finstack_quant_valuations_core::metrics::PeriodCash>>
    {
        use finstack_quant_valuations_core::metrics::PeriodCash;
        crate::cap_floor::pricing::settlement::settled_payments(self, market, start_date, end_date)?
            .into_iter()
            .try_fold(PeriodCash::zero(base_currency), |cash, (date, paid)| {
                let paid = finstack_quant_core::money::Money::from_model_value(
                    paid,
                    self.notional.currency(),
                )?;
                cash.checked_add(PeriodCash::paid_on(
                    paid,
                    false,
                    market,
                    date,
                    base_currency,
                )?)
            })
            .map(Some)
    }

    finstack_quant_valuations_core::impl_focused_pricing_overrides!();
}

impl CapFloor {
    /// Invert a gross single-period caplet/floorlet premium to annual implied
    /// volatility using explicit [`IvControls`](finstack_quant_models::closed_form::IvControls)
    /// and paired original-currency gross and OTM time-value gates (Rec 06 Cl. 8–9).
    ///
    /// # Arguments
    ///
    /// * `market` - Curves and fixings for forward, accrual, and payment discount factor.
    /// * `as_of` - Valuation date; fixed, settled, or expired optionlets return an error.
    /// * `target_price` - Gross as-of option PV in the notional currency (must be finite and non-negative).
    /// * `controls` - Explicit annual volatility upper bound, stopping tolerance, iteration cap,
    ///   and paired absolute (`target_price` currency) and relative replay tolerances.
    ///
    /// # Errors
    ///
    /// Returns an error for multi-period caps/floors, currency mismatch, settled/fixed/expired
    /// optionlets, quotes outside model arbitrage bounds, exhausted iterations, or failed
    /// gross/OTM replay gates.
    pub fn implied_vol(
        &self,
        market: &finstack_quant_core::market_data::context::MarketContext,
        as_of: Date,
        target_price: Money,
        controls: &finstack_quant_models::closed_form::IvControls,
    ) -> finstack_quant_core::Result<f64> {
        use finstack_quant_models::closed_form::{IvControls, OptionModel, implied_vol};

        if matches!(
            self.rate_option_type,
            RateOptionType::Cap | RateOptionType::Floor
        ) {
            return Err(finstack_quant_core::Error::Validation(
                "implied_vol is only supported for single-period Caplet/Floorlet instruments. \
                 For multi-period Cap/Floor instruments, use cap stripping to extract per-caplet \
                 implied volatilities."
                    .to_string(),
            ));
        }
        if target_price.currency() != self.notional.currency() {
            return Err(finstack_quant_core::Error::Validation(format!(
                "CapFloor '{}' implied_vol target currency {} differs from notional currency {}",
                self.id,
                target_price.currency(),
                self.notional.currency()
            )));
        }
        let price = target_price.amount();
        finstack_quant_core::validation::validate_f64_non_negative(
            price,
            "CapFloor implied_vol target_price",
        )?;

        let period = self.pricing_periods()?.into_iter().next().ok_or_else(|| {
            finstack_quant_core::Error::Validation(
                "CapFloor implied_vol requires a non-empty caplet/floorlet schedule".into(),
            )
        })?;
        if period.get_payment_date() <= as_of {
            return Err(finstack_quant_core::Error::Validation(format!(
                "CapFloor '{}' implied_vol unavailable: payment date {} <= as_of {as_of}",
                self.id,
                period.get_payment_date()
            )));
        }
        let resolved_inputs =
            crate::cap_floor::pricing::projection::resolve_optioned_caplet_inputs(
                self, &period, market, as_of,
            )?;
        let projection = &resolved_inputs.coupon;
        let t = resolved_inputs.time_to_fixing;
        if !t.is_finite() || t <= 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "CapFloor '{}' implied_vol unavailable: time_to_fixing {t} must be positive",
                self.id
            )));
        }
        let weight = self.notional.amount()
            * projection.accrual_year_fraction
            * resolved_inputs.discount_factor;
        finstack_quant_core::validation::validate_f64_positive(
            weight,
            "CapFloor implied_vol cash weight (N * A * DF)",
        )?;
        let forward = projection.forward - projection.additive_spread;
        let strike = self.strike_f64()? - projection.additive_spread;
        let is_call = self.rate_option_type.is_cap();
        let model = match self.vol_type {
            CapFloorVolType::Normal => OptionModel::Bachelier {
                forward,
                strike,
                expiry: t,
                is_call,
            },
            CapFloorVolType::Lognormal => OptionModel::Black76 {
                forward,
                strike,
                expiry: t,
                is_call,
            },
            CapFloorVolType::ShiftedLognormal => OptionModel::ShiftedBlack {
                forward,
                strike,
                shift: self.resolved_vol_shift(),
                expiry: t,
                is_call,
            },
        };
        let unit_price = price / weight;
        let unit_controls = IvControls::new(
            controls.get_max_vol(),
            controls.get_vol_tol(),
            controls.get_max_iterations(),
            controls.get_price_abs_tol() / weight,
            controls.get_price_rel_tol(),
        )?;
        let sigma = implied_vol(&model, unit_price, &unit_controls)?;

        // Independent currency-level gross PV and OTM time-value repricing gate (Rec 06 Cl. 9).
        let (repriced_gross, repriced_otm) = {
            let gross_quote = crate::vol_resolution::ResolvedVolatility {
                sigma,
                convention: match self.vol_type {
                    CapFloorVolType::Normal => {
                        finstack_quant_models::volatility::VolatilityConvention::Normal
                    }
                    CapFloorVolType::Lognormal => {
                        finstack_quant_models::volatility::VolatilityConvention::Lognormal
                    }
                    CapFloorVolType::ShiftedLognormal => {
                        finstack_quant_models::volatility::VolatilityConvention::ShiftedLognormal {
                            shift: self.resolved_vol_shift(),
                        }
                    }
                },
            };
            let gross = crate::cap_floor::pricing::pricer::price_caplet_quote_raw(
                crate::cap_floor::pricing::CapletFloorletInputs {
                    is_cap: is_call,
                    notional: self.notional.amount(),
                    strike,
                    forward,
                    discount_factor: resolved_inputs.discount_factor,
                    sigma,
                    time_to_fixing: t,
                    accrual_year_fraction: projection.accrual_year_fraction,
                    currency: self.notional.currency(),
                },
                gross_quote,
            )?;
            let otm = crate::cap_floor::pricing::pricer::price_caplet_quote_raw(
                crate::cap_floor::pricing::CapletFloorletInputs {
                    is_cap: !is_call,
                    notional: self.notional.amount(),
                    strike,
                    forward,
                    discount_factor: resolved_inputs.discount_factor,
                    sigma,
                    time_to_fixing: t,
                    accrual_year_fraction: projection.accrual_year_fraction,
                    currency: self.notional.currency(),
                },
                gross_quote,
            )?;
            let (gross_tv, otm_tv) = if is_call {
                let intrinsic = (forward - strike).max(0.0) * weight;
                let otm_target = price - (forward - strike) * weight;
                (gross - intrinsic, otm - otm_target)
            } else {
                let intrinsic = (strike - forward).max(0.0) * weight;
                let otm_target = price - (strike - forward) * weight;
                (gross - intrinsic, otm - otm_target)
            };
            (
                gross - price,
                if is_call && forward > strike || !is_call && strike > forward {
                    otm_tv
                } else {
                    gross_tv
                        - (price
                            - if is_call {
                                (forward - strike).max(0.0) * weight
                            } else {
                                (strike - forward).max(0.0) * weight
                            })
                },
            )
        };
        let gross_tol = controls
            .get_price_abs_tol()
            .max(controls.get_price_rel_tol() * price.abs());
        let otm_target_abs = if is_call {
            price - (forward - strike).max(0.0) * weight
        } else {
            price - (strike - forward).max(0.0) * weight
        };
        let otm_tol = controls
            .get_price_abs_tol()
            .max(controls.get_price_rel_tol() * otm_target_abs.abs());
        if !repriced_gross.is_finite() || repriced_gross.abs() > gross_tol {
            return Err(finstack_quant_core::Error::Validation(format!(
                "CapFloor '{}' implied_vol {sigma} failed gross PV repricing gate: residual={repriced_gross}, tol={gross_tol}",
                self.id
            )));
        }
        if !repriced_otm.is_finite() || repriced_otm.abs() > otm_tol {
            return Err(finstack_quant_core::Error::Validation(format!(
                "CapFloor '{}' implied_vol {sigma} failed OTM time-value repricing gate: residual={repriced_otm}, tol={otm_tol}",
                self.id
            )));
        }
        Ok(sigma)
    }
}

impl CapFloor {
    /// Project the undiscounted forward-measure cashflow schedule under an
    /// explicit valuation `model` (`Black76`, `Normal`, or `HullWhite1F`).
    ///
    /// # Arguments
    ///
    /// * `curves` - Market context supplying curves, fixings, and volatility surface.
    /// * `as_of` - Effective valuation date.
    /// * `model` - Selected pricing model (`Black76`, `Normal`, or `HullWhite1F`).
    ///
    /// # Errors
    ///
    /// Returns a validation error for unsupported models, incompatible
    /// volatility quote types, or invalid pricing inputs.
    pub fn raw_cashflow_schedule_for_model(
        &self,
        curves: &finstack_quant_core::market_data::context::MarketContext,
        as_of: Date,
        model: finstack_quant_valuations_core::pricer::ModelKey,
    ) -> finstack_quant_core::Result<finstack_quant_cashflows::builder::CashFlowSchedule> {
        use finstack_quant_cashflows::builder::{
            CashFlowMeta, CashFlowSchedule, CashflowRepresentation,
        };
        use finstack_quant_core::cashflow::{CFKind, CashFlowParams};
        use finstack_quant_valuations_core::instruments::Instrument;
        use finstack_quant_valuations_core::pricer::ModelKey;

        self.validate_for_pricing()?;
        let mut flows = Vec::new();
        match model {
            ModelKey::HullWhite1F => {
                let mut live_model = None;
                for period in &self.pricing_periods()? {
                    if period.get_payment_date() <= as_of {
                        continue;
                    }
                    let resolved_inputs =
                        crate::cap_floor::pricing::projection::resolve_optioned_caplet_inputs(
                            self, period, curves, as_of,
                        )?;
                    let projection = &resolved_inputs.coupon;
                    if projection.payment_date <= as_of || projection.accrual_year_fraction <= 0.0 {
                        continue;
                    }
                    let df = resolved_inputs.discount_factor;
                    let pv = crate::cap_floor::hw_pricer::price_caplet_hw1f_raw(
                        self,
                        period,
                        &resolved_inputs,
                        curves,
                        as_of,
                        &mut live_model,
                    )?;
                    let expected_payoff = if df > 0.0 { pv / df } else { 0.0 };
                    flows.push(
                        CashFlowParams::new(
                            projection.payment_date,
                            Some(projection.fixing_date),
                            Money::from_model_value(expected_payoff, self.notional.currency())?,
                            CFKind::Floating,
                            projection.accrual_year_fraction,
                            Some(projection.forward),
                        )
                        .build()?,
                    );
                }
            }
            ModelKey::Black76 | ModelKey::Normal => {
                let expected_vol_type = match model {
                    ModelKey::Normal => CapFloorVolType::Normal,
                    _ => CapFloorVolType::Lognormal,
                };
                if self.vol_type != expected_vol_type {
                    return Err(finstack_quant_core::Error::Validation(format!(
                        "CapFloor '{}' vol_type {:?} is incompatible with model {model}",
                        self.id, self.vol_type
                    )));
                }
                let is_cap = self.rate_option_type.is_cap();
                for caplet in
                    crate::cap_floor::pricing::projection::unpaid_caplets(self, curves, as_of)?
                {
                    let crate::cap_floor::pricing::projection::UnpaidCaplet {
                        inputs: resolved_inputs,
                        forward,
                        strike,
                    } = caplet?;
                    let projection = &resolved_inputs.coupon;
                    let has_no_option_time = projection.fixing_date <= as_of;
                    let effective_t_fix = if has_no_option_time {
                        0.0
                    } else {
                        resolved_inputs.time_to_fixing
                    };
                    let quote = if !has_no_option_time {
                        crate::cap_floor::pricing::pricer::resolve_caplet_volatility(
                            self,
                            curves,
                            effective_t_fix,
                            strike,
                        )?
                    } else {
                        crate::vol_resolution::ResolvedVolatility {
                            sigma: 0.0,
                            convention:
                                finstack_quant_models::volatility::VolatilityConvention::Normal,
                        }
                    };
                    let df = resolved_inputs.discount_factor;
                    let pv = crate::cap_floor::pricing::pricer::price_caplet_quote_raw(
                        crate::cap_floor::pricing::CapletFloorletInputs {
                            is_cap,
                            notional: self.notional.amount(),
                            strike,
                            forward,
                            discount_factor: df,
                            sigma: quote.sigma,
                            time_to_fixing: effective_t_fix,
                            accrual_year_fraction: projection.accrual_year_fraction,
                            currency: self.notional.currency(),
                        },
                        quote,
                    )?;
                    // Forward-measure expected payoff (undiscounted) for the schedule row.
                    let expected_payoff = if df > 0.0 { pv / df } else { 0.0 };
                    flows.push(
                        CashFlowParams::new(
                            projection.payment_date,
                            Some(projection.fixing_date),
                            Money::from_model_value(expected_payoff, self.notional.currency())?,
                            CFKind::Floating,
                            projection.accrual_year_fraction,
                            Some(forward),
                        )
                        .build()?,
                    );
                }
            }
            _ => {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "CapFloor '{}' does not support cashflow schedule for model {model}",
                    self.id
                )));
            }
        }
        if let Some((prem_date, prem)) = self.premium
            && prem_date > as_of
        {
            flows.push(
                CashFlowParams::new(prem_date, None, prem.checked_neg(), CFKind::Fee, 0.0, None)
                    .build()?,
            );
        }
        CashFlowSchedule::from_flows(
            flows,
            None,
            CashFlowMeta::new(CashflowRepresentation::Projected),
        )
    }
}

impl finstack_quant_cashflows::CashflowScheduleSource for CapFloor {
    fn notional(&self) -> finstack_quant_core::Result<Option<Money>> {
        Ok(Some(self.notional))
    }

    fn raw_cashflow_schedule(
        &self,
        curves: &finstack_quant_core::market_data::context::MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<finstack_quant_cashflows::builder::CashFlowSchedule> {
        use finstack_quant_valuations_core::instruments::Instrument;
        self.raw_cashflow_schedule_for_model(curves, as_of, self.default_model())
    }
}

#[cfg(test)]
#[path = "tests/types.rs"]
mod tests;
