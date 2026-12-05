//! Commodity forward types and implementations.
//!
//! Defines the `CommodityForward` instrument for physical or cash-settled
//! commodity forward contracts. Pricing uses curve-based forward interpolation
//! with an optional quoted forward override (`quoted_forward`).

use crate::commodity::{CommodityConvention, CommodityUnderlyingParams};
use finstack_quant_cashflows::builder::CashFlowSchedule;
use finstack_quant_core::Result;
use finstack_quant_core::cashflow::CFKind;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{BusinessDayConvention, Date};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::Attributes;
use finstack_quant_core::types::{CurveId, InstrumentId, PriceId};
use finstack_quant_valuations_core::impl_instrument_base;
use finstack_quant_valuations_core::instruments::Position;

use finstack_quant_valuations_core::instruments::SettlementType;

/// Commodity forward or futures contract.
///
/// Represents a commitment to buy or sell a commodity at a specified future
/// date at a predetermined price. Can be physically settled (delivery) or
/// cash settled (price difference).
///
/// # Pricing
///
/// Forward value is calculated as:
/// ```text
/// NPV = sign(position) × (F - K) × Q × M × DF(T)
/// ```
/// where:
/// - sign = +1.0 for Long, -1.0 for Short
/// - F = Forward price from price curve (or quoted_forward if provided)
/// - K = Contract price (entry price). If None, treated as at-market (K = F)
/// - Q = Quantity
/// - M = Contract multiplier
/// - DF(T_pay) = Discount factor to the payment date (see below)
///
/// # Settlement
///
/// The forward fixes on `maturity` (the last pricing date) and pays
/// [`CommodityForward::payment_date`]: `maturity` plus the effective settlement
/// lag in business days on the effective settlement calendar, adjusted by the
/// effective business-day convention (for example T+2 on the CME calendar for
/// WTI). The value is zero once the payment date is before `as_of`.
///
/// # At-Market vs Off-Market
///
/// - **At-market**: `contract_price = None` → NPV ≈ 0 (like entering a new futures position)
/// - **Off-market**: `contract_price = Some(K)` → NPV reflects mark-to-market vs K
///
/// # Examples
///
/// ```rust
/// use finstack_quant_valuations_exotics::commodity::commodity_forward::CommodityForward;
/// use finstack_quant_valuations_core::instruments::Position;
/// use finstack_quant_valuations_exotics::commodity::CommodityUnderlyingParams;
/// use finstack_quant_core::currency::Currency;
/// use finstack_quant_core::dates::Date;
/// use finstack_quant_core::types::{CurveId, InstrumentId};
/// use time::Month;
///
/// // At-market long forward (NPV ≈ 0)
/// let at_market = CommodityForward::builder()
///     .id(InstrumentId::new("WTI-FWD-2025M03"))
///     .underlying(CommodityUnderlyingParams::new("Energy", "CL", "BBL", Currency::USD))
///     .quantity(1000.0)
///     .multiplier(1.0)
///     .maturity(Date::from_calendar_date(2025, Month::March, 15).unwrap())
///     .position(Position::Long)
///     .forward_curve_id(CurveId::new("WTI-FORWARD"))
///     .discount_curve_id(CurveId::new("USD-OIS"))
///     // Illustrative contract settlement calendar; real contracts state theirs.
///     .settlement_calendar_id_opt(Some("usny".into()))
///     .build()
///     .expect("Valid forward");
///
/// // Off-market forward with specific contract price
/// let off_market = CommodityForward::builder()
///     .id(InstrumentId::new("WTI-FWD-2025M03-TRADE"))
///     .underlying(CommodityUnderlyingParams::new("Energy", "CL", "BBL", Currency::USD))
///     .quantity(1000.0)
///     .multiplier(1.0)
///     .maturity(Date::from_calendar_date(2025, Month::March, 15).unwrap())
///     .position(Position::Long)
///     .contract_price_opt(Some(72.0)) // Entry price
///     .forward_curve_id(CurveId::new("WTI-FORWARD"))
///     .discount_curve_id(CurveId::new("USD-OIS"))
///     // Illustrative contract settlement calendar; real contracts state theirs.
///     .settlement_calendar_id_opt(Some("usny".into()))
///     .build()
///     .expect("Valid forward");
/// ```
#[derive(
    Clone,
    Debug,
    finstack_quant_valuations_macros::FinancialBuilder,
    serde::Serialize,
    serde::Deserialize,
)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "json-schema", schemars(deny_unknown_fields))]
#[serde(remote = "Self")]
pub struct CommodityForward {
    /// Unique instrument identifier.
    pub id: InstrumentId,
    /// Commodity underlying parameters (commodity_type, underlying_ticker, unit, currency).
    #[serde(flatten)]
    pub underlying: CommodityUnderlyingParams,
    /// Contract quantity in units.
    #[serde(
        serialize_with = "finstack_quant_core::wire::serialize_positive_f64",
        deserialize_with = "finstack_quant_core::wire::deserialize_positive_f64"
    )]
    #[cfg_attr(
        feature = "json-schema",
        schemars(with = "finstack_quant_core::wire::PositiveF64Wire")
    )]
    pub quantity: f64,
    /// Contract multiplier (typically 1.0 for OTC forwards, defaults to 1.0).
    #[serde(
        default = "default_multiplier",
        serialize_with = "finstack_quant_core::wire::serialize_positive_f64",
        deserialize_with = "finstack_quant_core::wire::deserialize_positive_f64"
    )]
    #[cfg_attr(
        feature = "json-schema",
        schemars(with = "finstack_quant_core::wire::PositiveF64Wire")
    )]
    #[builder(default = 1.0)]
    pub multiplier: f64,
    /// Settlement/delivery date.
    #[cfg_attr(
        feature = "json-schema",
        schemars(with = "finstack_quant_core::wire::DateWire")
    )]
    pub maturity: Date,
    /// Settlement type (physical or cash).
    ///
    /// Defaults to cash settlement when omitted in serialized payloads.
    #[serde(default = "finstack_quant_valuations_core::serde_defaults::settlement_cash")]
    #[builder(default = SettlementType::Cash)]
    pub settlement: SettlementType,
    /// Position direction (long or short).
    ///
    /// - Long: buyer of the commodity at settlement
    /// - Short: seller of the commodity at settlement
    #[builder(default)]
    #[serde(default)]
    pub position: Position,
    /// Contract price (entry/trade price K).
    ///
    /// If `None`, the forward is treated as **at-market** (K = F), meaning
    /// NPV ≈ 0 at inception (like a newly opened futures position).
    ///
    /// If `Some(K)`, the forward is **off-market** and NPV reflects the
    /// mark-to-market difference: sign × (F - K) × Q × M × DF.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub contract_price: Option<f64>,
    /// Optional quoted forward price (overrides curve lookup for F).
    ///
    /// This is a market price override, not the contract entry price.
    /// Use `contract_price` for the trade entry price K.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quoted_forward: Option<f64>,
    /// Forward/futures price curve ID for price interpolation.
    ///
    /// Should reference a `PriceCurve` in the `MarketContext`.
    pub forward_curve_id: CurveId,
    /// Optional observed spot identifier. At maturity the scalar is the delivery
    /// observation. After maturity use the exact delivery observation in the
    /// corresponding `FIXING:{spot_id}` series. Before maturity an explicitly
    /// identified spot can supply the cost-of-carry input if the forward curve is absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spot_id: Option<PriceId>,
    /// Discount curve ID.
    pub discount_curve_id: CurveId,
    /// Optional exchange identifier (e.g., "NYMEX", "ICE").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exchange: Option<String>,
    /// Optional contract month (e.g., "2025M03" for March 2025).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub contract_month: Option<String>,
    /// Optional market convention for this commodity.
    ///
    /// When set, provides default settlement days and calendar if not
    /// explicitly specified. See `CommodityConvention` for available options.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub convention: Option<CommodityConvention>,
    /// Settlement lag in business days (T+N).
    ///
    /// Defaults to 2 for most commodity markets (T+2). If `convention` is set,
    /// uses the convention's default unless explicitly overridden here.
    ///
    /// # Market Standards
    ///
    /// | Market | Settlement |
    /// |--------|------------|
    /// | Energy (WTI, Brent, NG) | T+2 |
    /// | Precious metals | T+2 |
    /// | Base metals (LME) | T+2 |
    /// | Power | T+1 |
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub settlement_days: Option<u32>,
    /// The contract's settlement calendar ID.
    ///
    /// Required whenever the settlement (payment) date is calculated: no
    /// calendar is inferred from `convention` or defaulted to weekends only.
    /// `nerc` is a power-market label calendar, not a settlement calendar,
    /// and is rejected.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub settlement_calendar_id: Option<finstack_quant_core::types::CalendarId>,
    /// Business day convention for settlement date adjustment.
    ///
    /// Defaults to `Following` for energy commodities, `ModifiedFollowing`
    /// for precious metals.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub settlement_business_day_convention: Option<BusinessDayConvention>,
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
    /// Rejects unknown JSON fields (restores `deny_unknown_fields` despite the
    /// `#[serde(flatten)]` on `underlying`).
    #[serde(flatten)]
    #[cfg_attr(feature = "json-schema", schemars(skip))]
    #[builder(default)]
    pub(crate) unknown_fields: finstack_quant_core::serde_guard::UnknownFieldGuard,
}

finstack_quant_valuations_core::validate_on_deserialize!(
    CommodityForward,
    CommodityForward::validate
);

fn default_multiplier() -> f64 {
    1.0
}

impl CommodityForward {
    fn validate(&self) -> Result<()> {
        use finstack_quant_core::validation;

        self.underlying.validate("CommodityForward")?;
        validation::validate_f64_positive(self.quantity, "CommodityForward quantity")?;
        validation::validate_f64_positive(self.multiplier, "CommodityForward multiplier")?;
        if let Some(price) = self.contract_price {
            validation::validate_f64_finite(price, "CommodityForward contract_price")?;
        }
        if let Some(price) = self.quoted_forward {
            validation::validate_f64_finite(price, "CommodityForward quoted_forward")?;
        }
        if self
            .spot_id
            .as_deref()
            .is_some_and(|id| id.trim().is_empty())
        {
            return Err(finstack_quant_core::Error::Validation(
                "CommodityForward spot_id must not be empty when supplied".to_string(),
            ));
        }
        if self
            .settlement_calendar_id
            .as_deref()
            .is_some_and(|id| id.trim().is_empty())
        {
            return Err(finstack_quant_core::Error::Validation(
                "CommodityForward settlement_calendar_id must not be empty when supplied"
                    .to_string(),
            ));
        }
        if self
            .settlement_calendar_id
            .as_deref()
            .is_some_and(|id| id.eq_ignore_ascii_case("nerc"))
        {
            return Err(finstack_quant_core::Error::Validation(
                "CommodityForward settlement_calendar_id 'nerc' is a power-market label \
                 calendar, not a settlement calendar"
                    .to_string(),
            ));
        }
        self.payment_date()?;
        Ok(())
    }

    /// Create a canonical example commodity forward for testing and documentation.
    ///
    /// Returns a WTI crude oil forward with realistic parameters.
    pub fn example() -> finstack_quant_core::Result<Self> {
        Self::builder()
            .id(InstrumentId::new("WTI-FWD-2025M03"))
            .underlying(CommodityUnderlyingParams::new(
                "Energy",
                "CL",
                "BBL",
                Currency::USD,
            ))
            .quantity(1000.0)
            .multiplier(1.0)
            .maturity(time::macros::date!(2025 - 03 - 15))
            .settlement(SettlementType::Cash)
            .position(Position::Long)
            .forward_curve_id(CurveId::new("WTI-FORWARD"))
            .discount_curve_id(CurveId::new("USD-OIS"))
            .exchange_opt(Some("NYMEX".to_string()))
            .contract_month_opt(Some("2025M03".to_string()))
            .convention_opt(Some(CommodityConvention::WtiCrude)) // Use WTI convention
            // Illustrative contract settlement calendar; real contracts state theirs.
            .settlement_calendar_id_opt(Some("usny".into()))
            .attributes(
                Attributes::new()
                    .with_tag("energy")
                    .with_meta("sector", "crude"),
            )
            .build()
    }

    /// Get the market forward price for this contract at `maturity`.
    ///
    /// # Resolution Order
    ///
    /// 1. `quoted_forward`, when set.
    /// 2. Before delivery, the declared forward curve at the maturity date.
    /// 3. Before delivery, an explicitly named `spot_id` supports a cost-of-carry
    ///    estimate when the forward curve is absent. On delivery use the observed
    ///    spot scalar. After delivery require the exact maturity fixing in
    ///    `FIXING:{spot_id}`. A quoted override at settlement must be the realized price.
    ///
    /// # Arguments
    ///
    /// * `market` - Market context supplying the price curve, or the spot
    ///   scalar and discount curve for the cost-of-carry fallback.
    /// * `as_of` - Valuation date; decides whether the contract has delivered
    ///   and anchors the carry discount factor.
    ///
    /// # Errors
    ///
    /// Returns a validation error for an invalid instrument,
    /// `InputError::NotFound` when neither `quoted_forward`, the price curve
    /// nor a `spot_id` is available, and propagates spot or discount-curve
    /// lookup failures of the carry fallback.
    pub fn forward_price(&self, market: &MarketContext, as_of: Date) -> Result<f64> {
        self.validate()?;
        if let Some(price) = self.quoted_forward {
            return Ok(price);
        }
        let delivered = self.maturity <= as_of;
        if !delivered {
            match market.get_price_curve(self.forward_curve_id.as_str()) {
                Ok(curve) => return curve.price_on_date(self.maturity),
                Err(finstack_quant_core::Error::Input(
                    finstack_quant_core::InputError::MissingCurve { .. },
                )) if self.spot_id.is_some() => {}
                Err(error) => return Err(error),
            }
        }
        if let Some(spot_id) = self.spot_id.as_deref() {
            if as_of > self.maturity {
                let series =
                    finstack_quant_core::market_data::fixings::get_fixing_series(market, spot_id)?;
                return series.get_value_exact(self.maturity);
            }
            let spot = finstack_quant_valuations_core::instruments::pricing::market_inputs::scalar_price_amount(
                market.get_price(spot_id)?,
                self.underlying.currency,
            )?;
            if delivered {
                return Ok(spot);
            }
            let disc = market.get_discount(self.discount_curve_id.as_str())?;
            let df = disc.df_between_dates(as_of, self.maturity)?;
            return Ok(spot / df);
        }
        Err(finstack_quant_core::Error::Input(
            finstack_quant_core::InputError::NotFound {
                id: format!(
                    "delivered commodity forward '{}' requires an observed settlement price or spot_id",
                    self.id
                ),
            },
        ))
    }

    /// Get the effective settlement lag in business days.
    ///
    /// Resolution order:
    /// 1. `settlement_days` if explicitly set
    /// 2. `convention.settlement_days()` if convention is set
    /// 3. Default: 2 (T+2, standard for most commodities)
    pub fn effective_settlement_days(&self) -> u32 {
        self.settlement_days
            .or_else(|| self.convention.map(|c| c.settlement_days()))
            .unwrap_or(2)
    }

    /// Get the effective business day convention for settlement.
    ///
    /// Resolution order:
    /// 1. `settlement_business_day_convention` if explicitly set
    /// 2. `convention.business_day_convention()` if convention is set
    /// 3. Default: `Following`
    pub fn effective_settlement_business_day_convention(&self) -> BusinessDayConvention {
        self.settlement_business_day_convention
            .or_else(|| self.convention.map(|c| c.business_day_convention()))
            .unwrap_or(BusinessDayConvention::Following)
    }

    /// Date on which the forward's settlement amount is paid.
    ///
    /// `maturity` plus [`Self::effective_settlement_days`] business days on the
    /// contract's `settlement_calendar_id`, adjusted by
    /// [`Self::effective_settlement_business_day_convention`].
    /// The forward price is still observed at `maturity`; only discounting and
    /// the cashflow date use the payment date.
    ///
    /// # Errors
    ///
    /// Returns a validation error when `settlement_calendar_id` is absent,
    /// `InputError::CalendarNotFound` when it is not registered, and a
    /// validation error when the lag exceeds the supported range or no
    /// business day is found while adjusting.
    pub fn payment_date(&self) -> Result<Date> {
        use finstack_quant_core::dates::DateExt;
        let id = self.settlement_calendar_id.as_deref().ok_or_else(|| {
            finstack_quant_core::Error::Validation(format!(
                "CommodityForward '{}' requires the contract's settlement_calendar_id to compute its payment date",
                self.id.as_str()
            ))
        })?;
        let calendar = finstack_quant_core::dates::calendar_by_id_strict(id)?;
        let lag = i32::try_from(self.effective_settlement_days()).map_err(|_| {
            finstack_quant_core::Error::Validation(
                "CommodityForward settlement_days exceeds the supported range".to_string(),
            )
        })?;
        let lagged = self.maturity.add_business_days(lag, calendar)?;
        finstack_quant_core::dates::adjust(
            lagged,
            self.effective_settlement_business_day_convention(),
            calendar,
        )
    }

    fn contractual_invoice_amount(&self, market: &MarketContext, as_of: Date) -> Result<Money> {
        let contract_price = match self.contract_price {
            Some(price) => price,
            None => self.forward_price(market, as_of)?,
        };
        let amount = -self.position.sign() * contract_price * self.quantity * self.multiplier;
        Money::new(amount, self.underlying.currency)
    }
}

impl finstack_quant_valuations_core::instruments::Instrument for CommodityForward {
    fn cashflow_discount_curve(&self) -> Option<&finstack_quant_core::types::CurveId> {
        (self.settlement == SettlementType::Cash).then_some(&self.discount_curve_id)
    }

    fn includes_valuation_date_cashflows(&self) -> bool {
        true
    }
    impl_instrument_base!(
        finstack_quant_valuations_core::pricer::InstrumentType::CommodityForward,
        crate::EXOTICS
    );

    fn validate_invariants(&self) -> Result<()> {
        self.validate()
    }

    fn market_dependencies(
        &self,
    ) -> finstack_quant_core::Result<finstack_quant_valuations_core::instruments::MarketDependencies>
    {
        let mut deps = finstack_quant_valuations_core::instruments::MarketDependencies::new();
        deps.add_discount_curve(self.discount_curve_id.clone());
        deps.add_forward_curve(self.forward_curve_id.clone());
        if let Some(spot_id) = self.spot_id.as_deref() {
            deps.add_market_scalar_id(spot_id);
            deps.add_series_id(finstack_quant_core::market_data::fixings::fixing_series_id(
                spot_id,
            ));
        }
        Ok(deps)
    }

    #[tracing::instrument(
        name = "commodity_forward.base_value",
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
        // Zero once the payment date is before `as_of`; a payment on `as_of`
        // is still owed, matching the `date >= as_of` flow-inclusion rule.
        let payment_date = self.payment_date()?;
        if payment_date < as_of {
            return Ok(finstack_quant_core::money::Money::from((
                0_i64,
                self.underlying.currency,
            )));
        }

        // Get market forward price F from quoted_forward or the curve
        let forward_price = self.forward_price(market, as_of)?;

        // Get contract price K (entry price). If None, treat as at-market (K = F)
        let contract_price = self.contract_price.unwrap_or(forward_price);

        let disc = market.get_discount(self.discount_curve_id.as_str())?;
        let df = disc.df_between_dates(as_of, payment_date)?;

        // NPV = sign(position) × (F - K) × Q × M × DF(T_pay)
        let price_diff = forward_price - contract_price;
        let notional_qty = self.quantity * self.multiplier;
        let pv = self.position.sign() * price_diff * notional_qty * df;

        finstack_quant_core::money::Money::from_model_value(pv, self.underlying.currency)
    }

    fn expiry(&self) -> Option<Date> {
        Some(self.maturity)
    }

    /// Record the delivery price a theta roll reaches.
    ///
    /// Theta holds the market fixed and the price curve is dated, so a
    /// forward whose maturity lies in `(as_of, rolled_date]` delivers at the
    /// `as_of` forward price for that date.
    ///
    /// # Arguments
    /// * `market` - Market at `as_of` supplying the forward price held over the roll.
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
        if self.quoted_forward.is_some() || self.maturity <= as_of || self.maturity > rolled_date {
            return Ok(None);
        }
        let mut observed = self.clone();
        observed.quoted_forward = Some(self.forward_price(market, as_of)?);
        Ok(Some(Box::new(observed)))
    }

    finstack_quant_valuations_core::impl_focused_pricing_overrides!();
}

impl finstack_quant_cashflows::CashflowScheduleSource for CommodityForward {
    fn raw_cashflow_schedule(
        &self,
        market: &MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<CashFlowSchedule> {
        self.validate()?;
        let (settlement, representation) = match self.settlement {
            SettlementType::Cash => {
                let forward = self.forward_price(market, as_of)?;
                let strike = self.contract_price.unwrap_or(forward);
                (
                    Money::from_model_value(
                        self.position.sign() * (forward - strike) * self.quantity * self.multiplier,
                        self.underlying.currency,
                    )?,
                    finstack_quant_cashflows::builder::CashflowRepresentation::Projected,
                )
            }
            SettlementType::Physical => (
                self.contractual_invoice_amount(market, as_of)?,
                if self.contract_price.is_some() {
                    finstack_quant_cashflows::builder::CashflowRepresentation::Contractual
                } else {
                    finstack_quant_cashflows::builder::CashflowRepresentation::Projected
                },
            ),
        };
        let schedule = finstack_quant_cashflows::schedule_from_classified_flows(
            vec![(self.payment_date()?, settlement)]
                .into_iter()
                .map(
                    |(date, cash): (
                        finstack_quant_core::dates::Date,
                        finstack_quant_core::money::Money,
                    )| {
                        // The opening notional is this exchange's magnitude: a paid
                        // leg is already held, a received leg repays it (record
                        // CORE-CONVENTIONS-015 #4, #5).
                        let delta = if cash.amount() < 0.0 {
                            finstack_quant_core::money::Money::zero(cash.currency())
                        } else {
                            cash.checked_neg()
                        };
                        finstack_quant_core::cashflow::CashFlowParams::new(
                            date,
                            None,
                            cash,
                            CFKind::Notional,
                            0.0,
                            None,
                        )
                        .with_principal_delta(delta)
                        .with_principal_date(date)
                        .build()
                    },
                )
                .collect::<finstack_quant_core::Result<Vec<_>>>()?,
            finstack_quant_core::dates::DayCount::Act365F,
            finstack_quant_cashflows::ScheduleBuildOpts {
                notional_hint: Some(Money::new(
                    settlement.amount().abs(),
                    settlement.currency(),
                )?),
                meta: finstack_quant_cashflows::builder::CashFlowMeta {
                    representation,
                    ..Default::default()
                },
            },
        )?;
        Ok(schedule)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commodity::CommodityUnderlyingParams;
    use finstack_quant_cashflows::CashflowProvider;
    use finstack_quant_core::market_data::term_structures::{DiscountCurve, PriceCurve};
    use finstack_quant_valuations_core::instruments::Instrument;
    use time::Month;
    use time::macros::date;

    fn test_market(as_of: Date) -> MarketContext {
        // Create a PriceCurve for WTI forward prices
        let price_curve = PriceCurve::builder("WTI-FORWARD")
            .kind(finstack_quant_core::market_data::term_structures::PriceCurveKind::Price)
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .interp(finstack_quant_core::math::interp::InterpStyle::Linear)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Flat)
            .base_date(as_of)
            .knots([(0.0, 75.0), (0.25, 76.0), (0.5, 77.0), (1.0, 78.0)])
            .build()
            .expect("Valid price curve");

        // Create a discount curve
        let disc = DiscountCurve::builder("USD-OIS")
            .base_date(as_of)
            .knots([(0.0, 1.0), (0.25, 0.99), (0.5, 0.98), (1.0, 0.96)])
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("Valid discount curve");

        use finstack_quant_core::market_data::scalars::{
            MarketScalar, ScalarTimeSeries, SeriesExtrapolation, SeriesInterpolation,
        };
        let fixing = ScalarTimeSeries::new(
            "FIXING:WTI-SETTLE",
            vec![(date!(2025 - 04 - 15), 77.0)],
            None,
            SeriesInterpolation::Step,
            SeriesExtrapolation::Error,
        )
        .expect("fixing");
        MarketContext::new()
            .insert_price("WTI-SETTLE", MarketScalar::unitless(77.0).expect("spot"))
            .insert_series(fixing)
            .insert(price_curve)
            .expect("insert market curve")
            .insert(disc)
            .expect("insert market curve")
    }

    #[test]
    fn delivered_forward_requires_an_observation_instead_of_projected_levels() {
        let market = test_market(date!(2025 - 01 - 15));
        let mut forward = CommodityForward::example().unwrap();
        forward.maturity = date!(2025 - 04 - 15);
        forward.forward_curve_id = CurveId::new("WTI-FORWARD");
        assert!(forward.forward_price(&market, forward.maturity).is_err());
        forward.spot_id = Some("WTI-SETTLE".into());
        assert_eq!(
            forward.forward_price(&market, forward.maturity).unwrap(),
            77.0
        );
        // A later live spot cannot overwrite the contractual settlement fixing.
        let market = market.insert_price(
            "WTI-SETTLE",
            finstack_quant_core::market_data::scalars::MarketScalar::unitless(90.0).unwrap(),
        );
        assert_eq!(
            forward
                .forward_price(&market, date!(2025 - 04 - 16))
                .unwrap(),
            77.0
        );
    }

    #[test]
    fn test_commodity_forward_creation() {
        let forward = CommodityForward::builder()
            .id(InstrumentId::new("TEST-FWD"))
            .underlying(CommodityUnderlyingParams::new(
                "Energy",
                "CL",
                "BBL",
                Currency::USD,
            ))
            .quantity(1000.0)
            .multiplier(1.0)
            .maturity(Date::from_calendar_date(2025, Month::June, 15).expect("valid date"))
            .position(Position::Long)
            .forward_curve_id(CurveId::new("CL-FWD"))
            .discount_curve_id(CurveId::new("USD-OIS"))
            .settlement_calendar_id_opt(Some("usny".into()))
            .attributes(Attributes::new())
            .build()
            .expect("should build");

        assert_eq!(forward.id.as_str(), "TEST-FWD");
        assert_eq!(forward.underlying.underlying_ticker, "CL");
        assert_eq!(forward.quantity, 1000.0);
        assert_eq!(forward.underlying.currency, Currency::USD);
        assert_eq!(forward.position, Position::Long);
        assert!(forward.contract_price.is_none());
    }

    #[test]
    fn validation_rejects_non_finite_or_degenerate_contract_scalars() {
        let mut forward = CommodityForward::example().expect("example");
        forward.quantity = f64::NAN;
        assert!(forward.validate_for_pricing().is_err());

        forward.quantity = 1.0;
        forward.multiplier = 0.0;
        assert!(forward.validate_for_pricing().is_err());

        forward.multiplier = 1.0;
        forward.contract_price = Some(f64::INFINITY);
        assert!(forward.validate_for_pricing().is_err());
    }

    #[test]
    fn test_commodity_forward_example() {
        let forward = CommodityForward::example().expect("example");
        assert_eq!(forward.id.as_str(), "WTI-FWD-2025M03");
        assert_eq!(forward.underlying.commodity_type, "Energy");
        assert_eq!(forward.underlying.underlying_ticker, "CL");
        assert_eq!(forward.position, Position::Long);
        assert!(forward.attributes.has_tag("energy"));
    }

    #[test]
    fn test_commodity_forward_with_quoted_forward() {
        let forward = CommodityForward::builder()
            .id(InstrumentId::new("GC-FWD"))
            .underlying(CommodityUnderlyingParams::new(
                "Metal",
                "GC",
                "OZ",
                Currency::USD,
            ))
            .quantity(100.0)
            .multiplier(1.0)
            .maturity(Date::from_calendar_date(2025, Month::April, 15).expect("valid date"))
            .quoted_forward_opt(Some(2000.0))
            .forward_curve_id(CurveId::new("GC-FWD"))
            .discount_curve_id(CurveId::new("USD-OIS"))
            .settlement_calendar_id_opt(Some("usny".into()))
            .attributes(Attributes::new())
            .build()
            .expect("should build");

        assert_eq!(forward.quoted_forward, Some(2000.0));

        // When quoted_forward is set, it should be used directly
        let market = MarketContext::new();
        let as_of = Date::from_calendar_date(2025, Month::January, 15).expect("valid date");
        let price = forward
            .forward_price(&market, as_of)
            .expect("should get price");
        assert_eq!(price, 2000.0);
    }

    #[test]
    fn test_commodity_forward_at_market_npv_near_zero() {
        let as_of = Date::from_calendar_date(2025, Month::January, 15).expect("valid date");
        let market = test_market(as_of);

        // At-market forward (no contract_price)
        let forward = CommodityForward::builder()
            .id(InstrumentId::new("WTI-AT-MARKET"))
            .underlying(CommodityUnderlyingParams::new(
                "Energy",
                "CL",
                "BBL",
                Currency::USD,
            ))
            .quantity(1000.0)
            .multiplier(1.0)
            .maturity(Date::from_calendar_date(2025, Month::April, 15).expect("valid date"))
            .position(Position::Long)
            .forward_curve_id(CurveId::new("WTI-FORWARD"))
            .discount_curve_id(CurveId::new("USD-OIS"))
            .settlement_calendar_id_opt(Some("usny".into()))
            .build()
            .expect("should build");

        let npv = forward.value(&market, as_of).expect("should price");
        // At-market: K = F, so NPV = sign × (F - F) × Q × M × DF = 0
        assert!(
            npv.amount().abs() < 1e-10,
            "At-market forward NPV should be ~0, got {}",
            npv.amount()
        );
    }

    #[test]
    fn test_commodity_forward_off_market_long() {
        let as_of = Date::from_calendar_date(2025, Month::January, 15).expect("valid date");
        let market = test_market(as_of);

        // Off-market long forward with contract price below current forward
        let forward = CommodityForward::builder()
            .id(InstrumentId::new("WTI-OFF-MARKET-LONG"))
            .underlying(CommodityUnderlyingParams::new(
                "Energy",
                "CL",
                "BBL",
                Currency::USD,
            ))
            .quantity(1000.0)
            .multiplier(1.0)
            .maturity(Date::from_calendar_date(2025, Month::April, 15).expect("valid date"))
            .position(Position::Long)
            .contract_price_opt(Some(72.0)) // Bought at $72, market is ~$76
            .forward_curve_id(CurveId::new("WTI-FORWARD"))
            .discount_curve_id(CurveId::new("USD-OIS"))
            .settlement_calendar_id_opt(Some("usny".into()))
            .build()
            .expect("should build");

        let npv = forward.value(&market, as_of).expect("should price");
        // Long position, F > K: NPV should be positive
        assert!(
            npv.amount() > 0.0,
            "Long position with F > K should have positive NPV, got {}",
            npv.amount()
        );
    }

    #[test]
    fn test_commodity_forward_off_market_short() {
        let as_of = Date::from_calendar_date(2025, Month::January, 15).expect("valid date");
        let market = test_market(as_of);

        // Off-market short forward with contract price below current forward
        let forward = CommodityForward::builder()
            .id(InstrumentId::new("WTI-OFF-MARKET-SHORT"))
            .underlying(CommodityUnderlyingParams::new(
                "Energy",
                "CL",
                "BBL",
                Currency::USD,
            ))
            .quantity(1000.0)
            .multiplier(1.0)
            .maturity(Date::from_calendar_date(2025, Month::April, 15).expect("valid date"))
            .position(Position::Short)
            .contract_price_opt(Some(72.0)) // Sold at $72, market is ~$76
            .forward_curve_id(CurveId::new("WTI-FORWARD"))
            .discount_curve_id(CurveId::new("USD-OIS"))
            .settlement_calendar_id_opt(Some("usny".into()))
            .build()
            .expect("should build");

        let npv = forward.value(&market, as_of).expect("should price");
        // Short position, F > K: NPV should be negative (loss on short)
        assert!(
            npv.amount() < 0.0,
            "Short position with F > K should have negative NPV, got {}",
            npv.amount()
        );
    }

    #[test]
    fn test_commodity_forward_position_sign_symmetry() {
        let as_of = Date::from_calendar_date(2025, Month::January, 15).expect("valid date");
        let market = test_market(as_of);
        let settlement = Date::from_calendar_date(2025, Month::April, 15).expect("valid date");

        let wti = CommodityUnderlyingParams::new("Energy", "CL", "BBL", Currency::USD);
        let long = CommodityForward::builder()
            .id(InstrumentId::new("LONG"))
            .underlying(wti.clone())
            .quantity(1000.0)
            .multiplier(1.0)
            .maturity(settlement)
            .position(Position::Long)
            .contract_price_opt(Some(72.0))
            .forward_curve_id(CurveId::new("WTI-FORWARD"))
            .discount_curve_id(CurveId::new("USD-OIS"))
            .settlement_calendar_id_opt(Some("usny".into()))
            .build()
            .expect("should build");

        let short = CommodityForward::builder()
            .id(InstrumentId::new("SHORT"))
            .underlying(wti)
            .quantity(1000.0)
            .multiplier(1.0)
            .maturity(settlement)
            .position(Position::Short)
            .contract_price_opt(Some(72.0))
            .forward_curve_id(CurveId::new("WTI-FORWARD"))
            .discount_curve_id(CurveId::new("USD-OIS"))
            .settlement_calendar_id_opt(Some("usny".into()))
            .build()
            .expect("should build");

        let long_npv = long.value(&market, as_of).expect("should price");
        let short_npv = short.value(&market, as_of).expect("should price");

        // Long + Short should net to zero (opposing positions cancel)
        let net = long_npv.amount() + short_npv.amount();
        assert!(
            net.abs() < 1e-10,
            "Long + Short should sum to zero, got {}",
            net
        );
    }

    #[test]
    fn test_commodity_forward_instrument_trait() {
        use finstack_quant_valuations_core::instruments::Instrument;

        let forward = CommodityForward::example().expect("example");

        assert_eq!(forward.id(), "WTI-FWD-2025M03");
        assert_eq!(
            forward.key(),
            finstack_quant_valuations_core::pricer::InstrumentType::CommodityForward
        );
        assert!(forward.attributes().has_tag("energy"));
    }

    #[test]
    fn test_commodity_forward_market_dependencies() {
        let forward = CommodityForward::example().expect("example");
        let deps = forward
            .market_dependencies()
            .expect("market_dependencies")
            .curves;

        assert_eq!(deps.discount_curves.len(), 1);
        assert_eq!(deps.forward_curves.len(), 1);
    }

    #[test]
    fn test_commodity_forward_convention_defaults() {
        use finstack_quant_core::dates::BusinessDayConvention;

        // Forward with WTI convention
        let forward = CommodityForward::builder()
            .id(InstrumentId::new("WTI-CONV-TEST"))
            .underlying(CommodityUnderlyingParams::new(
                "Energy",
                "CL",
                "BBL",
                Currency::USD,
            ))
            .quantity(1000.0)
            .multiplier(1.0)
            .maturity(Date::from_calendar_date(2025, Month::June, 15).expect("valid date"))
            .position(Position::Long)
            .forward_curve_id(CurveId::new("WTI-FORWARD"))
            .discount_curve_id(CurveId::new("USD-OIS"))
            .settlement_calendar_id_opt(Some("usny".into()))
            .convention_opt(Some(CommodityConvention::WtiCrude))
            .build()
            .expect("should build");

        // WTI convention: T+2, Following, CME calendar (NYMEX)
        assert_eq!(forward.effective_settlement_days(), 2);
        assert_eq!(forward.settlement_calendar_id.as_deref(), Some("usny"));
        assert_eq!(
            forward.effective_settlement_business_day_convention(),
            BusinessDayConvention::Following
        );

        // Gold convention: T+2, Modified Following, CME calendar (COMEX)
        let gold_forward = CommodityForward::builder()
            .id(InstrumentId::new("GOLD-CONV-TEST"))
            .underlying(CommodityUnderlyingParams::new(
                "Metal",
                "GC",
                "OZ",
                Currency::USD,
            ))
            .quantity(100.0)
            .multiplier(1.0)
            .maturity(Date::from_calendar_date(2025, Month::June, 15).expect("valid date"))
            .position(Position::Long)
            .forward_curve_id(CurveId::new("GC-FORWARD"))
            .discount_curve_id(CurveId::new("USD-OIS"))
            .settlement_calendar_id_opt(Some("usny".into()))
            .convention_opt(Some(CommodityConvention::Gold))
            .build()
            .expect("should build");

        assert_eq!(gold_forward.effective_settlement_days(), 2);
        assert_eq!(gold_forward.settlement_calendar_id.as_deref(), Some("usny"));
        assert_eq!(
            gold_forward.effective_settlement_business_day_convention(),
            BusinessDayConvention::ModifiedFollowing
        );
    }

    #[test]
    fn test_commodity_forward_explicit_override_convention() {
        use finstack_quant_core::dates::BusinessDayConvention;

        // Explicit settlement lag overrides convention
        let forward = CommodityForward::builder()
            .id(InstrumentId::new("OVERRIDE-TEST"))
            .underlying(CommodityUnderlyingParams::new(
                "Energy",
                "CL",
                "BBL",
                Currency::USD,
            ))
            .quantity(1000.0)
            .multiplier(1.0)
            .maturity(Date::from_calendar_date(2025, Month::June, 15).expect("valid date"))
            .position(Position::Long)
            .forward_curve_id(CurveId::new("WTI-FORWARD"))
            .discount_curve_id(CurveId::new("USD-OIS"))
            .settlement_calendar_id_opt(Some("usny".into()))
            .convention_opt(Some(CommodityConvention::WtiCrude)) // T+2, Following
            .settlement_days_opt(Some(1)) // Override to T+1
            .settlement_business_day_convention_opt(Some(BusinessDayConvention::ModifiedFollowing)) // Override BDC
            .build()
            .expect("should build");

        // Explicit values take precedence over convention
        assert_eq!(forward.effective_settlement_days(), 1);
        assert_eq!(
            forward.effective_settlement_business_day_convention(),
            BusinessDayConvention::ModifiedFollowing
        );
        // Calendar still comes from convention
        assert_eq!(forward.settlement_calendar_id.as_deref(), Some("usny"));
    }

    #[test]
    fn test_commodity_forward_no_convention_defaults() {
        use finstack_quant_core::dates::BusinessDayConvention;

        // No convention set - should use hardcoded defaults
        let forward = CommodityForward::builder()
            .id(InstrumentId::new("NO-CONV-TEST"))
            .underlying(CommodityUnderlyingParams::new(
                "Energy",
                "CL",
                "BBL",
                Currency::USD,
            ))
            .quantity(1000.0)
            .multiplier(1.0)
            .maturity(Date::from_calendar_date(2025, Month::June, 15).expect("valid date"))
            .position(Position::Long)
            .forward_curve_id(CurveId::new("WTI-FORWARD"))
            .discount_curve_id(CurveId::new("USD-OIS"))
            .settlement_calendar_id_opt(Some("usny".into()))
            .build()
            .expect("should build");

        // Defaults: T+2, Following, no calendar
        assert_eq!(forward.effective_settlement_days(), 2);
        assert_eq!(forward.settlement_calendar_id.as_deref(), Some("usny"));
        assert_eq!(
            forward.effective_settlement_business_day_convention(),
            BusinessDayConvention::Following
        );
    }

    #[test]
    fn test_commodity_forward_serde_roundtrip() {
        let forward = CommodityForward::example().expect("example");
        let json = serde_json::to_string(&forward).expect("serialize");
        let deserialized: CommodityForward = serde_json::from_str(&json).expect("deserialize");

        assert_eq!(forward.id.as_str(), deserialized.id.as_str());
        assert_eq!(
            forward.underlying.underlying_ticker,
            deserialized.underlying.underlying_ticker
        );
        assert_eq!(forward.quantity, deserialized.quantity);
        assert_eq!(forward.position, deserialized.position);
    }

    #[test]
    fn test_cashflow_provider_emits_contractual_invoice_flow() {
        let as_of = Date::from_calendar_date(2025, Month::January, 15).expect("valid date");
        let market = test_market(as_of);

        let forward = CommodityForward::builder()
            .id(InstrumentId::new("WTI-INVOICE"))
            .underlying(CommodityUnderlyingParams::new(
                "Energy",
                "CL",
                "BBL",
                Currency::USD,
            ))
            .quantity(1_000.0)
            .multiplier(1.0)
            .maturity(Date::from_calendar_date(2025, Month::April, 15).expect("valid date"))
            .position(Position::Long)
            .settlement(SettlementType::Physical)
            .contract_price_opt(Some(72.0))
            .forward_curve_id(CurveId::new("WTI-FORWARD"))
            .discount_curve_id(CurveId::new("USD-OIS"))
            .settlement_calendar_id_opt(Some("usny".into()))
            .build()
            .expect("should build");

        let flows = forward
            .dated_cashflows(&market, as_of)
            .expect("contractual schedule should build");

        assert_eq!(
            flows.len(),
            1,
            "commodity forward should emit one invoice flow"
        );
        // Pays T+2 weekends-only after the 2025-04-15 maturity (V25 settlement wiring).
        assert_eq!(flows[0].0, date!(2025 - 04 - 17));
        assert_eq!(flows[0].1.currency(), Currency::USD);
        assert!(
            (flows[0].1.amount() + 72_000.0).abs() < 1e-10,
            "expected invoice flow of -72,000 USD, got {}",
            flows[0].1.amount()
        );
    }

    #[test]
    fn commodity_forward_cash_schedule_reconciles_pv_and_physical_invoice() {
        use finstack_quant_cashflows::CashflowScheduleSource;
        use finstack_quant_cashflows::builder::CashflowRepresentation;
        let as_of = Date::from_calendar_date(2025, Month::January, 15).expect("date");
        let market = test_market(as_of);
        let mut forward = CommodityForward::example().expect("example");
        forward.maturity = Date::from_calendar_date(2025, Month::April, 15).expect("maturity");
        forward.spot_id = Some("WTI-SETTLE".into());
        forward.forward_curve_id = CurveId::new("WTI-FORWARD");
        forward.discount_curve_id = CurveId::new("USD-OIS");
        forward.quantity = 1000.0;
        forward.multiplier = 2.0;
        // WTI on the CME calendar: Tue 2025-04-15 + 2 business days.
        let payment_date = forward.payment_date().expect("payment date");
        assert_eq!(payment_date, date!(2025 - 04 - 17));
        for quoted in [None, Some(80.0)] {
            forward.quoted_forward = quoted;
            let f = forward.forward_price(&market, as_of).expect("forward");
            for position in [Position::Long, Position::Short] {
                forward.position = position;
                for strike in [None, Some(f - 5.0), Some(f), Some(f + 5.0)] {
                    forward.contract_price = strike;
                    forward.settlement = SettlementType::Cash;
                    for valuation_date in [as_of, forward.maturity] {
                        let schedule = forward
                            .raw_cashflow_schedule(&market, valuation_date)
                            .expect("cash schedule");
                        assert_eq!(
                            schedule.get_meta().representation,
                            CashflowRepresentation::Projected
                        );
                        let flows = forward
                            .dated_cashflows(&market, valuation_date)
                            .expect("flows");
                        assert_eq!(flows.len(), 1);
                        assert_eq!(flows[0].0, payment_date);
                        let df = market
                            .get_discount("USD-OIS")
                            .expect("discount")
                            .df_between_dates(valuation_date, payment_date)
                            .expect("df");
                        assert!(
                            (flows[0].1.amount() * df
                                - forward.value(&market, valuation_date).expect("PV").amount())
                            .abs()
                                < 1e-8
                        );
                    }
                    assert!(
                        forward
                            .dated_cashflows(&market, payment_date + time::Duration::days(1))
                            .expect("expired")
                            .is_empty()
                    );
                    assert_eq!(
                        forward
                            .value(&market, payment_date + time::Duration::days(1))
                            .expect("expired PV")
                            .amount(),
                        0.0
                    );
                    forward.settlement = SettlementType::Physical;
                    let flows = forward
                        .dated_cashflows(&market, as_of)
                        .expect("physical flows");
                    let expected = -position.sign() * strike.unwrap_or(f) * 2000.0;
                    assert!((flows[0].1.amount() - expected).abs() < 1e-8);
                    let representation = forward
                        .raw_cashflow_schedule(&market, as_of)
                        .expect("physical schedule")
                        .get_meta()
                        .representation;
                    assert_eq!(
                        representation,
                        if strike.is_some() {
                            CashflowRepresentation::Contractual
                        } else {
                            CashflowRepresentation::Projected
                        }
                    );
                }
            }
        }
    }

    #[test]
    fn payment_date_rolls_the_settlement_lag_over_exchange_holidays() {
        let mut forward = CommodityForward::example().expect("example");
        // WTI: T+2 Following on CME. Thu 2025-07-03 + 2 business days skips
        // Independence Day and the weekend.
        forward.maturity = date!(2025 - 07 - 03);
        assert_eq!(forward.payment_date().expect("WTI"), date!(2025 - 07 - 08));
        // An explicit lag and calendar override the convention.
        forward.settlement_days = Some(1);
        forward.settlement_calendar_id = Some("gblo".into());
        assert_eq!(
            forward.payment_date().expect("override"),
            date!(2025 - 07 - 04)
        );
        // No contract calendar: the payment date cannot be computed.
        forward.settlement_calendar_id = None;
        assert!(forward.payment_date().is_err());
        // NERC is a label calendar, never a settlement calendar.
        forward.settlement_calendar_id = Some("nerc".into());
        assert!(forward.validate_invariants().is_err());
    }

    #[test]
    fn unknown_settlement_calendar_fails_at_build() {
        let mut forward = CommodityForward::example().expect("example");
        forward.settlement_calendar_id = Some("not_a_calendar".into());
        assert!(forward.validate_invariants().is_err());
    }

    #[test]
    fn pv_discounts_to_the_payment_date_until_it_passes() {
        let as_of = Date::from_calendar_date(2025, Month::January, 15).expect("date");
        let market = test_market(as_of);
        let mut forward = CommodityForward::example().expect("example");
        forward.maturity = date!(2025 - 04 - 15);
        forward.spot_id = Some("WTI-SETTLE".into());
        forward.forward_curve_id = CurveId::new("WTI-FORWARD");
        forward.discount_curve_id = CurveId::new("USD-OIS");
        forward.contract_price = Some(70.0);
        let payment_date = forward.payment_date().expect("payment date");
        let f = forward.forward_price(&market, as_of).expect("forward");
        let df = market
            .get_discount("USD-OIS")
            .expect("discount")
            .df_between_dates(as_of, payment_date)
            .expect("df");
        let expected = (f - 70.0) * forward.quantity * forward.multiplier * df;
        let pv = forward.value(&market, as_of).expect("pv").amount();
        assert!((pv - expected).abs() < 1e-8, "{pv} vs {expected}");
        // Fixed but unpaid between maturity and payment: still valued.
        assert!(
            forward
                .value(&market, payment_date)
                .expect("on payment")
                .amount()
                != 0.0
        );
    }

    #[test]
    fn to_builder_round_trip_preserves_builder_default_fields() {
        let mut original = CommodityForward::example().expect("example");
        // Non-default values for `#[builder(default = ...)]` fields (`1.0`, `Cash`).
        original.multiplier = 42.0;
        original.settlement = SettlementType::Physical;
        original.contract_price = Some(71.5);
        original.quoted_forward = Some(74.25);
        original.attributes = Attributes::new()
            .with_tag("commodities-desk")
            .with_meta("book", "wti");

        let rebuilt = original
            .to_builder()
            .build()
            .expect("rebuilt CommodityForward");
        assert_eq!(
            serde_json::to_value(&rebuilt).expect("ser rebuilt"),
            serde_json::to_value(&original).expect("ser original")
        );
        assert_eq!(rebuilt.multiplier, 42.0);
        assert_eq!(rebuilt.settlement, SettlementType::Physical);
        assert_eq!(rebuilt.contract_price, Some(71.5));
        assert_eq!(rebuilt.quoted_forward, Some(74.25));
        assert!(rebuilt.attributes.has_tag("commodities-desk"));
    }

    #[test]
    fn spot_fallback_enforces_currency_and_post_maturity_delta_is_zero() {
        let as_of = date!(2025 - 01 - 15);
        let mut forward = CommodityForward::example().expect("example");
        forward.forward_curve_id = CurveId::new("MISSING-FWD");
        forward.spot_id = Some("WTI-EUR-SPOT".into());
        forward.maturity = date!(2025 - 04 - 15);

        let market = test_market(as_of).insert_price(
            "WTI-EUR-SPOT",
            finstack_quant_core::market_data::scalars::MarketScalar::price(
                Money::new(75.0, Currency::EUR).expect("money"),
            ),
        );
        let err = forward
            .forward_price(&market, as_of)
            .expect_err("foreign spot scalar must error");
        assert!(err.to_string().contains("Currency mismatch"), "err={err}");

        // Post-maturity before payment date: fixed forward has zero delta.
        let mut settled_fix_fwd = CommodityForward::example().expect("example");
        settled_fix_fwd.maturity = date!(2025 - 04 - 15);
        settled_fix_fwd.spot_id = Some("WTI-SETTLE".into());
        settled_fix_fwd.contract_price = Some(70.0);
        let payment_date = settled_fix_fwd.payment_date().expect("payment date");
        let after_maturity = settled_fix_fwd.maturity + time::Duration::days(1);
        assert!(after_maturity <= payment_date);
        let metrics = settled_fix_fwd
            .price_with_metrics(
                &market,
                after_maturity,
                &[finstack_quant_valuations_core::metrics::MetricId::Delta],
                Default::default(),
            )
            .expect("delta after maturity");
        assert_eq!(
            metrics
                .metric(finstack_quant_valuations_core::metrics::MetricId::Delta)
                .expect("delta"),
            0.0
        );
    }
}
