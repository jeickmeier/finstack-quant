//! FX Spot types and implementations.
//!
//! This file defines the `FxSpot` instrument shape and integrates with the
//! standard instrument macro. Pricing lives on the instrument and the standard
//! registry reaches it through `GenericInstrumentPricer`; metrics live under
//! `metrics/`.
//!
//! # FX Quote Conventions (Market Standards Review - Week 5)
//!
//! ## Base Currency vs Quote Currency
//!
//! FX rates are always quoted as **CCY1/CCY2** where:
//! - **CCY1 (base):** The currency being priced (numerator)
//! - **CCY2 (quote):** The currency used for pricing (denominator)
//!
//! **Example: EUR/USD = 1.10**
//! - Base: EUR (1 Euro)
//! - Quote: USD (costs 1.10 US Dollars)
//! - Interpretation: "1 EUR costs 1.10 USD"
//!
//! ## Common Market Conventions
//!
//! | Pair | Direction | Interpretation |
//! |------|-----------|----------------|
//! | EUR/USD | Euro vs Dollar | "Euro in Dollar" - price of 1 EUR in USD |
//! | GBP/USD | Pound vs Dollar | "Cable" - price of 1 GBP in USD |
//! | USD/JPY | Dollar vs Yen | "Dollar-yen" - price of 1 USD in JPY |
//! | AUD/USD | Aussie vs Dollar | Price of 1 AUD in USD |
//!
//! ## Reciprocal Rates
//!
//! The reciprocal rate swaps base and quote:
//! - EUR/USD = 1.10 → USD/EUR = 1/1.10 = 0.909
//! - GBP/USD = 1.25 → USD/GBP = 1/1.25 = 0.80
//!
//! ## In This Implementation
//!
//! The `FxSpot` instrument stores:
//! ```
//! use finstack_quant_core::currency::Currency;
//! use finstack_quant_core::money::Money;
//! use finstack_quant_core::types::InstrumentId;
//! use finstack_quant_valuations_fx::fx_spot::FxSpot;
//!
//! // CCY1 (base) is the currency being priced; CCY2 (quote) is the pricing currency.
//! let eur_usd = FxSpot::builder()
//!     .id(InstrumentId::new("EURUSD"))
//!     .base_currency(Currency::EUR)
//!     .quote_currency(Currency::USD)
//!     .notional(Money::from((1_000_000_i64, Currency::EUR)))
//!     // How many units of `quote` per 1 unit of `base`
//!     .quoted_spot(1.10)
//!     .settlement_days(2).base_calendar_id("weekends_only".into()).quote_calendar_id("weekends_only".into()).build()?;
//! # Ok::<(), finstack_quant_core::Error>(())
//! ```
//!
//! With `quoted_spot = Some(1.10)`, 1 EUR = 1.10 USD.

use finstack_quant_cashflows::CashflowProvider;
use finstack_quant_core::Result;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::Attributes;
use finstack_quant_core::types::{CurveId, InstrumentId};
use finstack_quant_valuations_core::impl_instrument_base;

/// FX Spot instrument (1 unit of `base` priced in `quote`).
///
/// Represents the spot exchange rate between two currencies following
/// standard market quoting conventions (base/quote or CCY1/CCY2).
///
/// # Quote Convention
///
/// The rate is interpreted as: **1 unit of base = rate units of quote**
///
/// For example, if `base = EUR`, `quote = USD`, and `quoted_spot = 1.10`:
/// - 1 EUR = 1.10 USD
/// - This is the "EUR/USD" rate
///
/// # Settlement
///
/// An explicit `settlement_date` is the actual value date, used as given.
/// Otherwise the settlement date is `as_of` plus `settlement_days` business
/// days on the joint base/quote calendar, and both the lag and both
/// calendars are required: there is no pair lag table, implicit `usny` or
/// weekends-only fallback (record CORE-CONVENTIONS-011 #5, #6).
///
/// See module-level documentation for comprehensive FX quoting conventions.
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
pub struct FxSpot {
    /// Unique identifier for the FX pair
    pub id: InstrumentId,
    /// Base currency (the currency being priced)
    pub base_currency: Currency,
    /// Quote currency (the currency used for pricing)
    pub quote_currency: Currency,
    /// Actual settlement (value) date, used as given; when set,
    /// `settlement_days` is ignored.
    #[serde(default)]
    #[schemars(with = "Option<finstack_quant_core::wire::DateWire>")]
    pub settlement_date: Option<Date>,
    /// Contractual spot lag in business days on the joint calendar, required
    /// when `settlement_date` is not provided.
    pub settlement_days: Option<u32>,
    /// Optional quoted FX spot rate (quote per base); `None` reads the FxMatrix.
    pub quoted_spot: Option<f64>,
    /// Optional quote-currency discount curve for PV-ing the settlement
    /// cashflow. When absent the settlement amount is reported undiscounted
    /// (a 1–2 day effect for standard spot lags).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub domestic_discount_curve_id: Option<CurveId>,
    /// Notional amount in base currency.
    pub notional: Money,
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
    /// Optional base currency calendar for joint calendar settlement adjustment.
    ///
    /// Per market convention, FX settlement uses the joint calendar of both currencies.
    /// A date is a good business day only if it's valid in both calendars.
    pub base_calendar_id: Option<finstack_quant_core::types::CalendarId>,
    /// Optional quote currency calendar for joint calendar settlement adjustment.
    ///
    /// Per market convention, FX settlement uses the joint calendar of both currencies.
    /// A date is a good business day only if it's valid in both calendars.
    pub quote_calendar_id: Option<finstack_quant_core::types::CalendarId>,
    /// Attributes for scenario selection and tagging
    #[builder(default)]
    #[serde(default)]
    pub attributes: Attributes,
}

finstack_quant_valuations_core::validate_on_deserialize!(FxSpot);

impl FxSpot {
    /// Compute the effective settlement date for this FX spot.
    ///
    /// Returns the settlement date adjusted for business days according to the
    /// configured calendars and business day convention.
    ///
    /// # Joint Calendar Support
    ///
    /// When both `base_calendar_id` and `quote_calendar_id` are provided, settlement
    /// uses joint calendar logic: a date is valid only if it's a business day in both
    /// currencies' calendars. This matches professional FX settlement conventions.
    ///
    /// # Arguments
    ///
    /// * `as_of` - Trade/valuation date used as the T+0 origin when
    ///   `settlement_date` is unset: the spot lag is counted from it on the
    ///   joint calendar. An explicit `settlement_date` ignores `as_of`.
    pub fn effective_settlement_date(&self, as_of: Date) -> Result<Date> {
        if let Some(date) = self.settlement_date {
            Ok(date)
        } else {
            let (Some(settlement_days), Some(base), Some(quote)) = (
                self.settlement_days,
                self.base_calendar_id.as_deref(),
                self.quote_calendar_id.as_deref(),
            ) else {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "FxSpot {} needs a settlement_date, or settlement_days with both \
                     base_calendar_id and quote_calendar_id",
                    self.id
                )));
            };
            let calendar = crate::market_inputs::joint_calendar(base, quote)?;
            crate::market_inputs::spot_date_from_lag(as_of, settlement_days, calendar)
        }
    }

    fn validate_economics(&self) -> finstack_quant_core::Result<()> {
        finstack_quant_core::validation::validate_distinct_currencies(
            self.base_currency,
            self.quote_currency,
            "FxSpot",
        )?;
        if self.notional.currency() != self.base_currency {
            return Err(finstack_quant_core::Error::CurrencyMismatch {
                expected: self.base_currency,
                actual: self.notional.currency(),
            });
        }
        // The builder and serde paths share the `quoted_spot` invariants:
        // finite and strictly positive.
        if let Some(rate) = self.quoted_spot {
            if !rate.is_finite() {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "FX spot rate must be finite (got {rate}). \
                     NaN and Infinity are not valid rates."
                )));
            }
            if rate <= 0.0 {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "FX spot rate must be positive (got {rate})."
                )));
            }
        }
        Ok(())
    }

    /// Create a representative EUR/USD spot example with 1M EUR notional.
    ///
    /// Useful for tests, demos, and documentation examples.
    pub fn example() -> Result<Self> {
        Self::builder()
            .id(InstrumentId::new("EURUSD"))
            .base_currency(Currency::EUR)
            .quote_currency(Currency::USD)
            .notional(Money::from((1_000_000_i64, Currency::EUR)))
            .quoted_spot(1.10)
            .settlement_days(2)
            .base_calendar_id("target2".into())
            .quote_calendar_id("usny".into())
            .build()
    }
}

impl finstack_quant_valuations_core::instruments::Instrument for FxSpot {
    fn cashflow_discount_curve(&self) -> Option<&finstack_quant_core::types::CurveId> {
        self.domestic_discount_curve_id.as_ref()
    }

    fn includes_valuation_date_cashflows(&self) -> bool {
        true
    }
    fn with_bumped_fx_quote(
        &self,
        relative: f64,
        _as_of: Date,
    ) -> Option<Box<dyn finstack_quant_valuations_core::instruments::Instrument>> {
        let mut bumped = self.clone();
        *bumped.quoted_spot.as_mut()? *= 1.0 + relative;
        Some(Box::new(bumped))
    }

    impl_instrument_base!(
        finstack_quant_valuations_core::pricer::InstrumentType::FxSpot,
        crate::FX
    );

    fn validate_invariants(&self) -> Result<()> {
        self.validate_economics()
    }

    fn default_model(&self) -> finstack_quant_valuations_core::pricer::ModelKey {
        finstack_quant_valuations_core::pricer::ModelKey::Discounting
    }

    fn market_dependencies(
        &self,
    ) -> finstack_quant_core::Result<finstack_quant_valuations_core::instruments::MarketDependencies>
    {
        let mut deps = finstack_quant_valuations_core::instruments::MarketDependencies::new();
        if let Some(discount_curve) = &self.domestic_discount_curve_id {
            deps.add_discount_curve(discount_curve.clone());
        }
        deps.add_fx_pair(self.base_currency, self.quote_currency);
        Ok(deps)
    }

    fn fx_exposure(&self) -> Option<(Currency, Currency)> {
        Some((self.base_currency, self.quote_currency))
    }

    fn valuation_details(
        &self,
        market: &finstack_quant_core::market_data::context::MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> Option<finstack_quant_valuations_core::results::ValuationDetails> {
        Some(crate::market_inputs::fx_valuation_details(
            market,
            self.base_currency,
            self.quote_currency,
            as_of,
            self.quoted_spot.is_some(),
        ))
    }

    #[tracing::instrument(
        name = "fx_spot.base_value",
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
        Money::from_model_value(pv, ccy)
    }

    fn base_value_raw_with_currency(
        &self,
        market: &finstack_quant_core::market_data::context::MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> finstack_quant_core::Result<(f64, Currency)> {
        // PV the settlement cashflow on the configured quote-currency
        // discount curve; without one the flow is reported undiscounted
        // (1–2 days of carry for standard spot lags).
        let disc = self
            .domestic_discount_curve_id
            .as_ref()
            .map(|id| market.get_discount(id))
            .transpose()?;
        let mut total = finstack_quant_core::math::summation::NeumaierAccumulator::new();
        for (date, amount) in self.get_settlements(market, as_of, as_of, true)? {
            if amount.currency() != self.quote_currency {
                return Err(finstack_quant_core::Error::CurrencyMismatch {
                    expected: self.quote_currency,
                    actual: amount.currency(),
                });
            }
            let df = match disc.as_ref() {
                Some(curve) => curve.df_between_dates(as_of, date)?,
                None => 1.0,
            };
            total.add(amount.amount() * df)?;
        }
        Ok((total.get_total()?, self.quote_currency))
    }

    finstack_quant_valuations_core::impl_focused_pricing_overrides!();
}

impl finstack_quant_cashflows::CashflowScheduleSource for FxSpot {
    fn notional(&self) -> finstack_quant_core::Result<Option<Money>> {
        Ok(Some(self.notional))
    }

    fn raw_cashflow_schedule(
        &self,
        curves: &MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<finstack_quant_cashflows::builder::CashFlowSchedule> {
        self.validate_economics()?;
        let settle_date = self.effective_settlement_date(as_of)?;

        if crate::market_inputs::event_has_occurred(settle_date, as_of) {
            return crate::market_inputs::settled_schedule();
        }

        let flows = {
            let rate = crate::market_inputs::resolve_fx_matrix_spot(
                curves,
                self.base_currency,
                self.quote_currency,
                as_of,
                self.quoted_spot,
                None,
            )?;
            let value =
                Money::from_model_value(self.notional.amount() * rate, self.quote_currency)?;
            vec![(settle_date, value)]
        };

        let schedule = finstack_quant_cashflows::builder::CashFlowSchedule::from_flows(
            flows
                .into_iter()
                .map(
                    |(date, cash): (
                        finstack_quant_core::dates::Date,
                        finstack_quant_core::money::Money,
                    )| {
                        // The exchanged amount is the principal movement (record
                        // CORE-CONVENTIONS-015 #4).
                        finstack_quant_core::cashflow::CashFlowParams::new(
                            date,
                            None,
                            cash,
                            finstack_quant_core::cashflow::CFKind::Notional,
                            0.0,
                            None,
                        )
                        .with_principal(cash.checked_neg(), date)
                        .build()
                    },
                )
                .collect::<finstack_quant_core::Result<Vec<_>>>()?,
            None,
            finstack_quant_cashflows::builder::CashFlowMeta::new(
                finstack_quant_cashflows::builder::CashflowRepresentation::Contractual,
            ),
        )?;
        Ok(schedule)
    }
}
