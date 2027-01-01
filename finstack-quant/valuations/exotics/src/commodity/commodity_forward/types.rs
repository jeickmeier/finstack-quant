//! Commodity forward types and implementations.
//!
//! Defines the `CommodityForward` instrument for physical or cash-settled
//! commodity forward contracts. Pricing uses curve-based forward interpolation
//! with an optional quoted forward override (`quoted_forward`).

use crate::commodity::{CommodityConvention, CommodityUnderlyingParams};
use finstack_quant_cashflows::builder::CashFlowSchedule;
use finstack_quant_core::Result;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{BusinessDayConvention, Date};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::Attributes;
use finstack_quant_core::types::{CurveId, InstrumentId, PriceId};
use finstack_quant_valuations_core::impl_instrument_base;
use finstack_quant_valuations_core::instruments::{PaymentDisposition, Position, SettlementType};

/// Commodity forward or futures contract.
///
/// Represents a commitment to buy or sell a commodity at a specified future
/// date at a predetermined price. Can be physically settled (delivery) or
/// cash settled (price difference).
///
/// # Pricing
///
/// With signed notional quantity `sQ = sign(position) × Q × M`, contractual
/// price `K`, dated delivery factor `D_delivery = DF(T_delivery)`, and dated
/// payment factor `D_payment = DF(T_pay)`:
///
/// - **Cash settlement**: `NPV = sQ × (F − K) × D_payment`
/// - **Physical settlement (outstanding exchange)**:
///   `NPV = sQ × (F × D_delivery − K × D_payment)`
/// - **Physical settlement (after fulfilled delivery)**:
///   `NPV = −sQ × K × D_payment` (unpaid invoice only)
///
/// # Settlement
///
/// The forward fixes/delivers on `maturity` (`T_delivery`) and pays on
/// [`CommodityForward::payment_date`] (`T_pay`), which is either an explicit
/// `payment_date` override or `maturity` plus the effective settlement lag in
/// business days on the effective settlement calendar, adjusted by the
/// effective business-day convention.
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
/// let forward = CommodityForward::builder()
///     .id(InstrumentId::new("WTI-FWD-2025M03-TRADE"))
///     .underlying(CommodityUnderlyingParams::new("Energy", "CL", "BBL", Currency::USD))
///     .quantity(1000.0)
///     .multiplier(1.0)
///     .maturity(Date::from_calendar_date(2025, Month::March, 15).unwrap())
///     .position(Position::Long)
///     .contract_price(72.0)
///     .forward_curve_id(CurveId::new("WTI-FORWARD"))
///     .discount_curve_id(CurveId::new("USD-OIS"))
///     // Illustrative contract settlement calendar; real contracts state theirs.
///     .settlement_calendar_id_opt(Some("usny".into()))
///     .settlement_days_opt(Some(2))
///     .settlement_business_day_convention_opt(Some(finstack_quant_core::dates::BusinessDayConvention::Following))
///     .build()
///     .expect("Valid forward");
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
    #[schemars(with = "finstack_quant_core::wire::PositiveF64Wire")]
    pub quantity: f64,
    /// Contract multiplier (typically 1.0 for OTC forwards, defaults to 1.0).
    #[serde(
        default = "default_multiplier",
        serialize_with = "finstack_quant_core::wire::serialize_positive_f64",
        deserialize_with = "finstack_quant_core::wire::deserialize_positive_f64"
    )]
    #[schemars(with = "finstack_quant_core::wire::PositiveF64Wire")]
    #[builder(default = 1.0)]
    pub multiplier: f64,
    /// Settlement/delivery date.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub maturity: Date,
    /// Settlement type (physical or cash).
    pub settlement: SettlementType,
    /// Position direction (long or short).
    ///
    /// - Long: buyer of the commodity at settlement
    /// - Short: seller of the commodity at settlement
    pub position: Position,
    /// Booked contractual price `K` (required; finite signed prices admitted).
    pub contract_price: f64,
    /// Optional explicit cash payment or physical invoice date (on or after `maturity`).
    ///
    /// When supplied, overrides the lag-derived payment date.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "Option<finstack_quant_core::wire::DateWire>")]
    pub payment_date_override: Option<Date>,
    /// True once physical commodity delivery has been fulfilled, leaving only any unpaid invoice.
    #[builder(default)]
    #[serde(default)]
    pub delivery_fulfilled: bool,
    /// Recorded disposition of the cash settlement or physical invoice payment.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub payment_status: Option<PaymentDisposition>,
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
    /// A holiday-label calendar such as `nerc` cannot settle dates and is
    /// rejected.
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
    #[schemars(skip)]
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
        validation::validate_f64_finite(self.contract_price, "CommodityForward contract_price")?;
        if let Some(price) = self.quoted_forward {
            validation::validate_f64_finite(price, "CommodityForward quoted_forward")?;
        }
        if let Some(pay_date) = self.payment_date_override
            && pay_date < self.maturity
        {
            return Err(finstack_quant_core::Error::Validation(format!(
                "CommodityForward '{}' payment_date_override {pay_date} cannot precede maturity {}",
                self.id, self.maturity
            )));
        }
        if self.delivery_fulfilled && self.settlement != SettlementType::Physical {
            return Err(finstack_quant_core::Error::Validation(format!(
                "CommodityForward '{}' delivery_fulfilled applies only to physical settlement",
                self.id
            )));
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
            .contract_price(75.0)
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
    /// * `as_of` - Valuation date; decides, with
    ///   [`MarketContext::get_information_date`], whether the contract has
    ///   delivered, and anchors the carry discount factor.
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
        // Realized cash is built for an opening date on a market that knows
        // later fixings, so the fixing decides, not the valuation date.
        let fixed = market.get_information_date(as_of) > self.maturity;
        let delivered = fixed || self.maturity <= as_of;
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
            if fixed {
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
    /// 2. `convention.settlement_days()` if an explicit convention template is set
    ///
    /// # Errors
    ///
    /// Returns a validation error when neither `settlement_days` nor `convention` is set.
    pub fn effective_settlement_days(&self) -> Result<u32> {
        self.settlement_days
            .or_else(|| self.convention.map(|c| c.settlement_days()))
            .ok_or_else(|| {
                finstack_quant_core::Error::Validation(format!(
                    "CommodityForward '{}' requires explicit settlement_days or convention",
                    self.id.as_str()
                ))
            })
    }

    /// Get the effective business day convention for settlement.
    ///
    /// Resolution order:
    /// 1. `settlement_business_day_convention` if explicitly set
    /// 2. `convention.business_day_convention()` if an explicit convention template is set
    ///
    /// # Errors
    ///
    /// Returns a validation error when neither `settlement_business_day_convention` nor
    /// `convention` is set.
    pub fn effective_settlement_business_day_convention(&self) -> Result<BusinessDayConvention> {
        self.settlement_business_day_convention
            .or_else(|| self.convention.map(|c| c.business_day_convention()))
            .ok_or_else(|| {
                finstack_quant_core::Error::Validation(format!(
                    "CommodityForward '{}' requires explicit settlement_business_day_convention or convention",
                    self.id.as_str()
                ))
            })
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
    /// Returns a validation error when `settlement_calendar_id`, settlement lag,
    /// or settlement business-day convention is absent, `InputError::CalendarNotFound`
    /// when the calendar is not registered, and a validation error when the lag
    /// exceeds the supported range or no business day is found while adjusting.
    pub fn payment_date(&self) -> Result<Date> {
        use finstack_quant_core::dates::DateExt;
        if let Some(explicit) = self.payment_date_override {
            if explicit < self.maturity {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "CommodityForward '{}' payment_date_override {explicit} cannot precede maturity {}",
                    self.id, self.maturity
                )));
            }
            return Ok(explicit);
        }
        let id = self.settlement_calendar_id.as_deref().ok_or_else(|| {
            finstack_quant_core::Error::Validation(format!(
                "CommodityForward '{}' requires the contract's settlement_calendar_id to compute its payment date",
                self.id.as_str()
            ))
        })?;
        let calendar = finstack_quant_core::dates::calendar_by_id_strict(id)?;
        let lag = i32::try_from(self.effective_settlement_days()?).map_err(|_| {
            finstack_quant_core::Error::Validation(
                "CommodityForward settlement_days exceeds the supported range".to_string(),
            )
        })?;
        let lagged = self.maturity.add_business_days(lag, calendar)?;
        finstack_quant_core::dates::adjust(
            lagged,
            self.effective_settlement_business_day_convention()?,
            calendar,
        )
    }

    fn cash_is_payable(&self, payment_date: Date, as_of: Date) -> Result<bool> {
        if self.payment_status.is_some() {
            PaymentDisposition::payable(self.payment_status, payment_date, as_of)
        } else {
            Ok(payment_date >= as_of)
        }
    }

    fn contractual_invoice_amount(&self) -> Result<Money> {
        let amount = -self.position.sign() * self.contract_price * self.quantity * self.multiplier;
        Money::new(amount, self.underlying.currency)
    }
}

impl finstack_quant_valuations_core::instruments::Instrument for CommodityForward {
    fn cashflow_discount_curve(&self) -> Option<&finstack_quant_core::types::CurveId> {
        (self.settlement == SettlementType::Cash || self.delivery_fulfilled)
            .then_some(&self.discount_curve_id)
    }

    fn includes_valuation_date_cashflows(&self) -> bool {
        self.payment_status != Some(PaymentDisposition::Discharged)
    }
    impl_instrument_base!(
        finstack_quant_valuations_core::pricer::InstrumentType::CommodityForward,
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
        let (pv, ccy) = self.base_value_raw_with_currency(market, as_of)?;
        finstack_quant_core::money::Money::from_model_value(pv, ccy)
    }

    fn base_value_raw_with_currency(
        &self,
        market: &finstack_quant_core::market_data::context::MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> finstack_quant_core::Result<(f64, finstack_quant_core::currency::Currency)> {
        self.validate()?;
        let payment_date = self.payment_date()?;
        let cash_payable = self.cash_is_payable(payment_date, as_of)?;
        let signed_qty = self.position.sign() * self.quantity * self.multiplier;

        match self.settlement {
            SettlementType::Cash => {
                if !cash_payable {
                    return Ok((0.0, self.underlying.currency));
                }
                let forward_price = self.forward_price(market, as_of)?;
                let df_payment = if as_of == payment_date {
                    1.0
                } else {
                    market
                        .get_discount(self.discount_curve_id.as_str())?
                        .df_between_dates(as_of, payment_date)?
                };
                let pv = signed_qty * (forward_price - self.contract_price) * df_payment;
                Ok((pv, self.underlying.currency))
            }
            SettlementType::Physical => {
                if self.delivery_fulfilled {
                    if !cash_payable {
                        return Ok((0.0, self.underlying.currency));
                    }
                    let df_payment = if as_of == payment_date {
                        1.0
                    } else {
                        market
                            .get_discount(self.discount_curve_id.as_str())?
                            .df_between_dates(as_of, payment_date)?
                    };
                    let pv = -signed_qty * self.contract_price * df_payment;
                    return Ok((pv, self.underlying.currency));
                }
                if !cash_payable && as_of > self.maturity {
                    return Ok((0.0, self.underlying.currency));
                }
                if as_of > self.maturity {
                    return Err(finstack_quant_core::Error::Validation(format!(
                        "CommodityForward '{}' physical delivery on {} is overdue at {as_of} without delivery_fulfilled",
                        self.id, self.maturity
                    )));
                }
                let forward_price = self.forward_price(market, as_of)?;
                let disc = market.get_discount(self.discount_curve_id.as_str())?;
                let df_delivery = if as_of == self.maturity {
                    1.0
                } else {
                    disc.df_between_dates(as_of, self.maturity)?
                };
                let df_payment = if !cash_payable {
                    0.0
                } else if as_of == payment_date {
                    1.0
                } else {
                    disc.df_between_dates(as_of, payment_date)?
                };
                let pv =
                    signed_qty * (forward_price * df_delivery - self.contract_price * df_payment);
                Ok((pv, self.underlying.currency))
            }
        }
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

    /// Net value a physical delivery settles.
    ///
    /// The schedule lists the invoice alone, because the delivered commodity is
    /// not cash. Total return needs both sides: the holder pays the contract
    /// price for goods worth the delivery price.
    fn period_cash_override(
        &self,
        market: &finstack_quant_core::market_data::context::MarketContext,
        start_date: Date,
        end_date: Date,
        base_currency: finstack_quant_core::currency::Currency,
    ) -> finstack_quant_core::Result<Option<finstack_quant_valuations_core::metrics::PeriodCash>>
    {
        let payment_date = self.payment_date()?;
        if self.settlement == SettlementType::Cash || self.delivery_fulfilled {
            return Ok(None);
        }
        if self.payment_status == Some(PaymentDisposition::Discharged) {
            return Ok(Some(
                finstack_quant_valuations_core::metrics::PeriodCash::zero(base_currency),
            ));
        }
        // The value includes a delivery due on its own date.
        if payment_date < start_date || payment_date >= end_date {
            return Ok(Some(
                finstack_quant_valuations_core::metrics::PeriodCash::zero(base_currency),
            ));
        }
        let forward = self.forward_price(market, start_date)?;
        let settled = Money::from_model_value(
            self.position.sign()
                * (forward - self.contract_price)
                * self.quantity
                * self.multiplier,
            self.underlying.currency,
        )?;
        finstack_quant_valuations_core::metrics::PeriodCash::paid_on(
            settled,
            false,
            market,
            payment_date,
            base_currency,
        )
        .map(Some)
    }

    finstack_quant_valuations_core::impl_focused_pricing_overrides!();
}

impl finstack_quant_cashflows::CashflowScheduleSource for CommodityForward {
    fn raw_cashflow_schedule(
        &self,
        market: &MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<CashFlowSchedule> {
        use finstack_quant_cashflows::builder::{CashFlowMeta, CashflowRepresentation};
        use finstack_quant_core::cashflow::{CFKind, CashFlowParams};

        self.validate()?;
        let payment_date = self.payment_date()?;
        let cash_payable = self.cash_is_payable(payment_date, as_of)?;
        let empty = || {
            CashFlowSchedule::from_flows(
                Vec::new(),
                None,
                CashFlowMeta::new(CashflowRepresentation::NoResidual),
            )
        };

        match self.settlement {
            SettlementType::Cash => {
                if !cash_payable {
                    return empty();
                }
                let forward = self.forward_price(market, as_of)?;
                let settlement = Money::from_model_value(
                    self.position.sign()
                        * (forward - self.contract_price)
                        * self.quantity
                        * self.multiplier,
                    self.underlying.currency,
                )?;
                let fixed = self.quoted_forward.is_some()
                    || market.get_information_date(as_of) > self.maturity
                    || self.maturity <= as_of;
                let representation = if fixed {
                    CashflowRepresentation::Contractual
                } else {
                    CashflowRepresentation::Projected
                };
                CashFlowSchedule::from_flows(
                    vec![
                        CashFlowParams::new(
                            payment_date,
                            None,
                            settlement,
                            CFKind::DerivativeSettlement,
                            0.0,
                            None,
                        )
                        .build()?,
                    ],
                    None,
                    CashFlowMeta::new(representation),
                )
            }
            SettlementType::Physical => {
                if !self.delivery_fulfilled {
                    if !cash_payable && as_of > self.maturity {
                        return empty();
                    }
                    return Err(finstack_quant_core::Error::Validation(format!(
                        "CommodityForward '{}' physical exchange cannot be represented as a cash-only schedule while commodity delivery is outstanding",
                        self.id
                    )));
                }
                if !cash_payable {
                    return empty();
                }
                let invoice = self.contractual_invoice_amount()?;
                CashFlowSchedule::from_flows(
                    vec![
                        CashFlowParams::new(
                            payment_date,
                            None,
                            invoice,
                            CFKind::DerivativeSettlement,
                            0.0,
                            None,
                        )
                        .build()?,
                    ],
                    None,
                    CashFlowMeta::new(CashflowRepresentation::Contractual),
                )
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use finstack_quant_valuations_core::instruments::Instrument;

    #[test]
    fn physical_period_cash_override_honors_delivery_fulfilled_and_discharged() {
        let mut fwd = CommodityForward::example().expect("example");
        fwd.settlement = SettlementType::Physical;
        let pay_date = fwd.payment_date().expect("payment date");
        let start = pay_date;
        let end = pay_date + time::Duration::days(1);
        let market = MarketContext::new();

        // Fulfilled physical delivery delegates to the contractual invoice schedule (`None`).
        fwd.delivery_fulfilled = true;
        assert!(
            fwd.period_cash_override(&market, start, end, fwd.underlying.currency)
                .expect("fulfilled override")
                .is_none()
        );

        // Unfulfilled but Discharged payment returns zero period cash without touching the forward curve.
        fwd.delivery_fulfilled = false;
        fwd.payment_status = Some(PaymentDisposition::Discharged);
        let cash = fwd
            .period_cash_override(&market, start, end, fwd.underlying.currency)
            .expect("discharged override")
            .expect("explicit zero override");
        assert_eq!(cash.total.amount(), 0.0);
    }
}
