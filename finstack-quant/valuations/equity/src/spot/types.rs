//! Equity types and implementations.
//!
//! Defines the `Equity` instrument shape and integrates with the standard
//! instrument macro. Pricing uses the canonical instrument lifecycle and
//! metrics live under `metrics/`.

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::{MarketScalar, MarketScalarKind};
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::Attributes;
use finstack_quant_core::types::{CurveId, InstrumentId, PriceId};
use finstack_quant_valuations_core::impl_instrument_base;
use finstack_quant_valuations_core::instruments::MarketDependencies;

/// Simple equity (spot) instrument.
///
/// Represents a spot equity position that can be priced using market data.
/// The price can come from direct market quotes or be computed from
/// underlying fundamentals.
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
pub struct Equity {
    /// Unique identifier for the equity
    pub id: InstrumentId,
    /// Ticker symbol (e.g., "AAPL", "MSFT")
    pub ticker: String,
    /// Currency in which the equity is quoted
    pub currency: Currency,
    /// Signed number of shares held (finite; fractional shares and `0.0` are
    /// permitted, negative for a short position).
    pub quantity: f64,
    /// Optional quoted spot price per share in `currency`. When set it wins
    /// over the `spot_id` market lookup.
    pub quoted_spot: Option<f64>,
    /// Market-scalar id (`MarketContext::get_price`) of the spot price per
    /// share. Required unless `quoted_spot` is set; no id is ever derived from
    /// the ticker or instrument id.
    pub spot_id: Option<PriceId>,
    /// Market-scalar id of the unitless continuous dividend yield (decimal,
    /// 0.02 = 2%). `None` means a zero dividend yield.
    pub div_yield_id: Option<PriceId>,
    /// Optional explicit discrete cash dividend events (`event_id`, `ex_date`, `pay_date`, `amount`).
    #[serde(default)]
    #[builder(default)]
    pub discrete_dividends: Vec<finstack_quant_core::market_data::dividends::DividendEvent>,
    /// Discount curve ID for pricing
    pub discount_curve_id: CurveId,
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

finstack_quant_valuations_core::validate_on_deserialize!(Equity);

impl Equity {
    fn validate(&self) -> finstack_quant_core::Result<()> {
        use finstack_quant_core::validation;

        if self.ticker.trim().is_empty() {
            return Err(finstack_quant_core::Error::Validation(
                "Equity requires a non-empty ticker".to_string(),
            ));
        }
        validation::validate_f64_finite(self.quantity, "Equity quantity")?;
        if let Some(price) = self.quoted_spot {
            validation::validate_f64_non_negative(price, "Equity quoted_spot")?;
        }
        if self
            .spot_id
            .as_ref()
            .is_some_and(|id| id.as_str().trim().is_empty())
        {
            return Err(finstack_quant_core::Error::Validation(
                "Equity spot_id must not be empty when supplied".to_string(),
            ));
        }
        crate::underlying::validate_dividend_events(
            &self.discrete_dividends,
            self.currency,
            &format!("Equity '{}'", self.id),
        )?;
        if self.div_yield_id.is_some() && !self.discrete_dividends.is_empty() {
            return Err(finstack_quant_core::Error::Validation(format!(
                "Equity '{}' cannot combine continuous div_yield_id with discrete_dividends; elect exactly one carry mode",
                self.id
            )));
        }
        Ok(())
    }

    /// Create a canonical example equity for testing and documentation.
    ///
    /// Returns a 100-share position in AAPL with realistic market data IDs.
    pub fn example() -> finstack_quant_core::Result<Self> {
        Ok(
            Self::new("EQUITY-AAPL", "AAPL", Currency::USD, 100.0, "USD")
                .with_spot_id("AAPL-SPOT")
                .with_div_yield_id("AAPL-DIV"),
        )
    }

    /// Create an equity position with an explicit signed share count.
    ///
    /// # Arguments
    /// * `id` - Stable instrument identifier for pricing and portfolio positions.
    /// * `ticker` - Symbol identifying the share class or index.
    /// * `currency` - Quote and pricing currency of the spot price per share.
    /// * `quantity` - Finite signed share count (fractional shares and `0.0`
    ///   are permitted; negative for a short position). Pass `1.0` explicitly
    ///   for a per-share position.
    /// * `discount_curve_id` - Exact identifier of the discount curve used for
    ///   forward prices and rate sensitivities in `currency`. No curve id is
    ///   inferred from the currency code.
    pub fn new(
        id: impl Into<InstrumentId>,
        ticker: impl Into<String>,
        currency: Currency,
        quantity: f64,
        discount_curve_id: impl Into<CurveId>,
    ) -> Self {
        Self {
            id: id.into(),
            ticker: ticker.into(),
            currency,
            quantity,
            quoted_spot: None,
            spot_id: None,
            div_yield_id: None,
            discrete_dividends: Vec::new(),
            discount_curve_id: discount_curve_id.into(),
            instrument_pricing_overrides: Default::default(),
            metric_pricing_overrides: Default::default(),
            scenario_pricing_overrides: Default::default(),
            attributes: Attributes::new(),
        }
    }

    /// Set the number of shares held.
    ///
    /// # Arguments
    ///
    /// * `quantity` - Share count (finite; negative for a short position).
    pub fn with_quantity(mut self, quantity: f64) -> Self {
        self.quantity = quantity;
        self
    }

    /// Set a quoted spot price that replaces the `spot_id` market lookup.
    ///
    /// # Arguments
    ///
    /// * `price` - Spot price per share in the equity's `currency` (non-negative).
    pub fn with_quoted_spot(mut self, price: f64) -> Self {
        self.quoted_spot = Some(price);
        self
    }

    /// Set the market-scalar id used to resolve the spot price.
    ///
    /// # Arguments
    ///
    /// * `spot_id` - `MarketContext::get_price` id of the spot price per share.
    pub fn with_spot_id(mut self, spot_id: impl Into<PriceId>) -> Self {
        self.spot_id = Some(spot_id.into());
        self
    }

    /// Override the scalar identifier used to resolve the dividend yield.
    pub fn with_div_yield_id(mut self, div_id: impl Into<PriceId>) -> Self {
        self.div_yield_id = Some(div_id.into());
        self
    }

    fn money_from_scalar(
        &self,
        scalar: &MarketScalar,
        market: &MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> finstack_quant_core::Result<Money> {
        let monetary = match scalar.get_kind() {
            MarketScalarKind::EquityQuote { value, currency } => Some(Money::new(value, currency)?),
            _ => scalar.get_price(),
        };
        let price = if let Some(m) = monetary {
            market
                .convert_money(
                    m,
                    self.currency,
                    as_of,
                    finstack_quant_core::money::fx::FxConversionPolicy::CashflowDate,
                )?
                .amount
        } else {
            let v = scalar.get_unitless().ok_or_else(|| {
                finstack_quant_core::Error::Validation(
                    "Unsupported MarketScalar variant".to_string(),
                )
            })?;
            Money::new(v, self.currency)?
        };
        finstack_quant_core::validation::validate_f64_non_negative(
            price.amount(),
            "Equity market price",
        )?;
        Ok(price)
    }

    /// Resolve price per share for the equity.
    ///
    /// A direct `quoted_spot` has highest priority; otherwise the `spot_id`
    /// scalar is read. Missing or invalid data returns an error.
    ///
    /// # Arguments
    ///
    /// * `market` - Market context holding the `spot_id` scalar (and the FX
    ///   matrix when the scalar is a price in another currency).
    /// * `as_of` - Valuation date used for any FX conversion.
    pub fn price_per_share(
        &self,
        market: &MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> finstack_quant_core::Result<Money> {
        self.validate()?;
        if let Some(px) = self.quoted_spot {
            return Money::new(px, self.currency);
        }
        let spot_id = self.spot_id.as_ref().ok_or_else(|| {
            finstack_quant_core::Error::Validation(format!(
                "Equity '{}' requires either quoted_spot or spot_id",
                self.id
            ))
        })?;
        self.money_from_scalar(market.get_price(spot_id)?, market, as_of)
    }

    /// Resolve dividend yield (annualized, decimal) for the equity
    pub fn dividend_yield(&self, market: &MarketContext) -> finstack_quant_core::Result<f64> {
        finstack_quant_valuations_core::instruments::pricing::market_inputs::resolve_optional_dividend_yield(
            market,
            self.div_yield_id.as_ref(),
        )
    }

    /// Calculate the dated forward price per share to `delivery_date`.
    ///
    /// # Arguments
    ///
    /// * `market` - Market context supplying spot, discount curve, and continuous yield (if elected).
    /// * `as_of` - Valuation date.
    /// * `delivery_date` - Contractual forward delivery date (`delivery_date >= as_of`).
    pub fn forward_price_per_share(
        &self,
        market: &MarketContext,
        as_of: finstack_quant_core::dates::Date,
        delivery_date: finstack_quant_core::dates::Date,
    ) -> finstack_quant_core::Result<Money> {
        let s0 = self.price_per_share(market, as_of)?;
        let disc = market.get_discount(self.discount_curve_id.as_str())?;
        if delivery_date < as_of {
            return Err(finstack_quant_core::Error::Validation(format!(
                "Equity '{}' forward delivery_date ({delivery_date}) must be on or after as_of ({as_of})",
                self.id
            )));
        }

        let df_horizon = disc.df_between_dates(as_of, delivery_date)?;
        if !df_horizon.is_finite() || df_horizon <= 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "Equity '{}' discount curve returned invalid forward discount factor {df_horizon}",
                self.id
            )));
        }
        let dy = self.dividend_yield(market)?;
        let t_act365f = finstack_quant_core::dates::DayCount::Act365F.year_fraction(
            as_of,
            delivery_date,
            finstack_quant_core::dates::DayCountContext::default(),
        )?;
        let mut pv_dividends = 0.0;
        for event in &self.discrete_dividends {
            if event.get_ex_date() > as_of && event.get_ex_date() <= delivery_date {
                pv_dividends += event.get_amount().amount()
                    * disc.df_between_dates(as_of, event.get_pay_date())?;
            }
        }
        let prepaid = s0.amount() * (-dy * t_act365f).exp() - pv_dividends;
        if !prepaid.is_finite() || prepaid < 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "Equity '{}' prepaid spot after discrete dividends must be finite and non-negative, got {prepaid}",
                self.id
            )));
        }
        let fwd = prepaid / df_horizon;
        Money::from_model_value(fwd, self.currency)
    }
}

impl finstack_quant_valuations_core::instruments::Instrument for Equity {
    fn includes_valuation_date_cashflows(&self) -> bool {
        false
    }
    impl_instrument_base!(
        finstack_quant_valuations_core::pricer::InstrumentType::Equity,
        crate::EQUITY
    );

    fn default_model(&self) -> finstack_quant_valuations_core::pricer::ModelKey {
        finstack_quant_valuations_core::pricer::ModelKey::Discounting
    }

    fn validate_invariants(&self) -> finstack_quant_core::Result<()> {
        self.validate()
    }

    fn market_dependencies(&self) -> finstack_quant_core::Result<MarketDependencies> {
        let mut deps = MarketDependencies::new();
        deps.add_discount_curve(self.discount_curve_id.clone());
        if let Some(spot_id) = &self.spot_id {
            deps.add_market_scalar_id(spot_id);
        }
        if let Some(dividend_yield_id) = &self.div_yield_id {
            deps.add_market_scalar_id(dividend_yield_id);
        }
        Ok(deps)
    }

    fn base_value(
        &self,
        market: &finstack_quant_core::market_data::context::MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> finstack_quant_core::Result<finstack_quant_core::money::Money> {
        let (raw, currency) = self.base_value_raw_with_currency(market, as_of)?;
        finstack_quant_core::money::Money::from_model_value(raw, currency)
    }

    fn base_value_raw(
        &self,
        market: &finstack_quant_core::market_data::context::MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> finstack_quant_core::Result<f64> {
        Ok(self.base_value_raw_with_currency(market, as_of)?.0)
    }

    fn base_value_raw_with_currency(
        &self,
        market: &finstack_quant_core::market_data::context::MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> finstack_quant_core::Result<(f64, Currency)> {
        let spot = if let Some(px) = self.quoted_spot {
            if !px.is_finite() || px < 0.0 {
                return Err(finstack_quant_core::Error::Validation(
                    "Equity quoted_spot must be finite and non-negative".to_string(),
                ));
            }
            px
        } else {
            let spot_id = self.spot_id.as_ref().ok_or_else(|| {
                finstack_quant_core::Error::Validation(format!(
                    "Equity '{}' requires either quoted_spot or spot_id",
                    self.id
                ))
            })?;
            let scalar = market.get_price(spot_id)?;
            if let MarketScalarKind::EquityQuote { value, currency } = scalar.get_kind() {
                if currency == self.currency {
                    value
                } else {
                    self.money_from_scalar(scalar, market, as_of)?.amount()
                }
            } else if let Some(m) = scalar.get_price() {
                if m.currency() == self.currency {
                    let amt = m.amount();
                    if !amt.is_finite() || amt < 0.0 {
                        return Err(finstack_quant_core::Error::Validation(
                            "Equity market price must be finite and non-negative".to_string(),
                        ));
                    }
                    amt
                } else {
                    self.money_from_scalar(scalar, market, as_of)?.amount()
                }
            } else {
                let v = scalar.get_unitless().ok_or_else(|| {
                    finstack_quant_core::Error::Validation(
                        "Unsupported MarketScalar variant".to_string(),
                    )
                })?;
                if !v.is_finite() || v < 0.0 {
                    return Err(finstack_quant_core::Error::Validation(
                        "Equity market price must be finite and non-negative".to_string(),
                    ));
                }
                v
            }
        };
        finstack_quant_core::validation::validate_f64_finite(self.quantity, "Equity quantity")?;
        let raw = spot * self.quantity;
        if !raw.is_finite() {
            return Err(finstack_quant_core::Error::Validation(
                "Equity raw value must be finite".to_string(),
            ));
        }
        Ok((raw, self.currency))
    }

    finstack_quant_valuations_core::impl_focused_pricing_overrides!();
}

impl finstack_quant_cashflows::CashflowScheduleSource for Equity {
    fn notional(&self) -> finstack_quant_core::Result<Option<Money>> {
        // Equity notional is shares * price (market value)
        // If price not quoted, return None to avoid incorrect estimation
        self.quoted_spot
            .map(|p| Money::new(self.quantity * p, self.currency))
            .transpose()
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
mod tests {
    use super::*;
    use finstack_quant_cashflows::CashflowProvider as _;
    use time::Month;

    #[test]
    fn test_equity_creation() {
        let equity =
            Equity::new("AAPL", "AAPL", Currency::USD, 100.0, "USD").with_quoted_spot(150.0);

        assert_eq!(equity.id.as_str(), "AAPL");
        assert_eq!(equity.ticker, "AAPL");
        assert_eq!(equity.currency, Currency::USD);
        assert_eq!(equity.quantity, 100.0);
        assert_eq!(equity.quoted_spot, Some(150.0));
    }

    #[test]
    fn explicit_market_dependencies_exclude_fallback_candidates() {
        let equity = Equity::example().expect("example");
        let deps =
            finstack_quant_valuations_core::instruments::Instrument::market_dependencies(&equity)
                .expect("dependencies");

        assert_eq!(deps.market_scalar_ids.len(), 2);
        assert!(deps.market_scalar_ids.iter().any(|id| id == "AAPL-SPOT"));
        assert!(deps.market_scalar_ids.iter().any(|id| id == "AAPL-DIV"));
        assert!(deps.series_ids.is_empty());
    }

    #[test]
    fn missing_explicit_price_id_does_not_use_global_fallback() {
        let equity =
            Equity::new("AAPL", "AAPL", Currency::USD, 1.0, "USD").with_spot_id("AAPL-PRIMARY");
        let market = MarketContext::new().insert_price(
            "EQUITY-SPOT",
            finstack_quant_core::market_data::scalars::MarketScalar::unitless(999.0)
                .expect("valid scalar"),
        );
        let as_of = Date::from_calendar_date(2025, Month::January, 2).expect("valid date");

        let error = equity
            .price_per_share(&market, as_of)
            .expect_err("missing explicit quote must fail");
        assert!(error.to_string().contains("AAPL-PRIMARY"));
    }

    #[test]
    fn quantity_is_required_finite_signed_and_rejects_missing_or_non_finite() {
        // Explicit short fractional share count (-2.5 shares at 120 -> -300.0; record 02 check #1).
        let short =
            Equity::new("SHORT", "AAPL", Currency::USD, -2.5, "USD").with_quoted_spot(120.0);
        let market = MarketContext::new();
        let as_of = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");
        let pv =
            finstack_quant_valuations_core::instruments::Instrument::value(&short, &market, as_of)
                .expect("short fractional shares");
        assert_eq!(pv.amount(), -300.0);

        // Literal zero shares is valid.
        let zero = Equity::new("ZERO", "AAPL", Currency::USD, 0.0, "USD").with_quoted_spot(120.0);
        let zero_pv =
            finstack_quant_valuations_core::instruments::Instrument::value(&zero, &market, as_of)
                .expect("zero shares");
        assert_eq!(zero_pv.amount(), 0.0);

        // Non-finite quantities are rejected by validate(), builder, and pricing.
        for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            let eq = Equity::new("BAD", "AAPL", Currency::USD, bad, "USD").with_quoted_spot(100.0);
            assert!(eq.validate().is_err(), "validate must reject {bad}");
            assert!(
                finstack_quant_valuations_core::instruments::Instrument::value(&eq, &market, as_of)
                    .is_err(),
                "pricing must reject {bad}"
            );
            assert!(
                Equity::builder()
                    .id(InstrumentId::new("BAD"))
                    .ticker("AAPL".to_string())
                    .currency(Currency::USD)
                    .quantity(bad)
                    .discount_curve_id(CurveId::new("USD"))
                    .build()
                    .is_err(),
                "builder must reject {bad}"
            );
        }

        // Omitting `quantity` on wire JSON is rejected by serde deserialization.
        let mut json = serde_json::to_value(Equity::example().expect("example")).expect("json");
        json.as_object_mut().expect("object").remove("quantity");
        let err = serde_json::from_value::<Equity>(json)
            .expect_err("omitting quantity on wire must fail");
        assert!(err.to_string().contains("quantity"), "{err}");
    }

    #[test]
    fn test_equity_valuation() {
        let equity =
            Equity::new("AAPL", "AAPL", Currency::USD, 100.0, "USD").with_quoted_spot(150.0);

        let curves = MarketContext::new();
        let as_of = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");

        use finstack_quant_valuations_core::instruments::Instrument;
        let value = equity.value(&curves, as_of).expect("should succeed");
        assert_eq!(value.amount(), 15_000.0);
        assert_eq!(value.currency(), Currency::USD);
    }

    #[test]
    fn test_equity_no_cashflows() {
        let equity = Equity::new("AAPL", "AAPL", Currency::USD, 1.0, "USD");
        let curves = MarketContext::new();
        let as_of = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");

        let flows = equity
            .get_settlements(&curves, as_of, as_of, true)
            .expect("should succeed");
        assert!(flows.is_empty());
    }

    #[test]
    fn test_equity_metrics() {
        let equity =
            Equity::new("AAPL", "AAPL", Currency::USD, 50.0, "USD").with_quoted_spot(200.0);

        let curves = MarketContext::new();
        let as_of = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");

        use finstack_quant_valuations_core::instruments::Instrument;
        let result = equity
            .price_with_metrics(
                &curves,
                as_of,
                &[
                    finstack_quant_valuations_core::metrics::MetricId::EquityPricePerShare,
                    finstack_quant_valuations_core::metrics::MetricId::EquityShares,
                ],
                finstack_quant_valuations_core::instruments::PricingOptions::default(),
            )
            .expect("should succeed");
        assert_eq!(result.value.amount(), 10_000.0); // This is the market value (PV)
        assert_eq!(
            result.get_measures().get("equity_price_per_share"),
            Some(&200.0)
        );
        assert_eq!(result.get_measures().get("equity_shares"), Some(&50.0));
    }
}

#[cfg(test)]
mod lifecycle_tests {
    use super::*;
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::dates::create_date;
    use finstack_quant_core::market_data::{
        context::MarketContext, term_structures::DiscountCurve,
    };
    use finstack_quant_valuations_core::instruments::Instrument;
    use time::Month;

    fn create_test_equity() -> Equity {
        Equity::new("AAPL", "Apple Inc.", Currency::USD, 1.0, "USD").with_quoted_spot(150.0)
    }

    fn create_test_market_context() -> MarketContext {
        let base_date = create_date(2025, Month::January, 1).expect("should succeed");
        let discount_curve = DiscountCurve::builder("USD-OIS")
            .base_date(base_date)
            .knots(vec![(0.0, 1.0), (1.0, 0.95), (5.0, 0.85)])
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("should succeed");

        MarketContext::new()
            .insert(discount_curve)
            .expect("insert market curve")
    }

    #[test]
    fn test_equity_pricing_with_valid_market_data() {
        let equity = create_test_equity();
        let market = create_test_market_context();
        let as_of =
            finstack_quant_core::dates::Date::from_calendar_date(2024, time::Month::January, 1)
                .expect("valid date");

        let value = equity.value(&market, as_of).expect("should succeed");
        assert!(value.amount() > 0.0);
    }

    #[test]
    fn test_equity_pricing_without_discount_curve() {
        let equity = create_test_equity();
        let empty_market = MarketContext::new(); // No discount curve
        let as_of =
            finstack_quant_core::dates::Date::from_calendar_date(2024, time::Month::January, 1)
                .expect("valid date");

        // Should still price correctly even without discount curve
        let value = equity.value(&empty_market, as_of).expect("should succeed");
        assert!(value.amount() > 0.0);
    }

    #[test]
    fn test_equity_pricing_with_different_currencies() {
        let eur_equity =
            Equity::new("SAP", "SAP SE", Currency::EUR, 1.0, "EUR").with_quoted_spot(120.0);

        let market = MarketContext::new(); // No discount curve for EUR
        let as_of =
            finstack_quant_core::dates::Date::from_calendar_date(2024, time::Month::January, 1)
                .expect("valid date");

        let value = eur_equity.value(&market, as_of).expect("should succeed");
        assert_eq!(value.currency(), Currency::EUR);
        assert!(value.amount() > 0.0);
    }

    #[test]
    fn test_equity_pricing_error_message_quality() {
        let equity = create_test_equity();
        let market = create_test_market_context();
        let as_of =
            finstack_quant_core::dates::Date::from_calendar_date(2024, time::Month::January, 1)
                .expect("valid date");

        assert_eq!(
            equity.value(&market, as_of).expect("quoted share").amount(),
            150.0
        );
        let unquoted = Equity::new("AAPL", "Apple Inc.", Currency::USD, 1.0, "USD");
        let error = unquoted
            .value(&market, as_of)
            .expect_err("missing quote and price key");
        assert!(
            matches!(error, finstack_quant_core::Error::Validation(ref message) if message.contains("AAPL") && message.contains("quoted_spot or spot_id")),
            "{error}"
        );
    }

    #[test]
    fn forward_price_per_share_skips_historical_dividends() {
        let as_of = create_date(2025, Month::March, 1).expect("valid date");
        let market = create_test_market_context();
        let mut equity = Equity::new("AAPL", "Apple Inc.", Currency::USD, 1.0, "USD-OIS")
            .with_quoted_spot(150.0);
        equity.discrete_dividends = vec![
            finstack_quant_core::market_data::dividends::DividendEvent::new(
                "div-0",
                create_date(2024, Month::December, 15).expect("valid"),
                create_date(2024, Month::December, 15).expect("valid"),
                finstack_quant_core::money::Money::new(
                    2.0,
                    finstack_quant_core::currency::Currency::USD,
                )
                .expect("div money"),
            )
            .expect("div event"),
            finstack_quant_core::market_data::dividends::DividendEvent::new(
                "div-1",
                create_date(2025, Month::June, 1).expect("valid"),
                create_date(2025, Month::June, 1).expect("valid"),
                finstack_quant_core::money::Money::new(
                    1.5,
                    finstack_quant_core::currency::Currency::USD,
                )
                .expect("div money"),
            )
            .expect("div event"),
        ];
        let fwd = equity
            .forward_price_per_share(
                &market,
                as_of,
                create_date(2025, Month::September, 1).expect("valid"),
            )
            .expect("forward skips historical dividend");
        assert!(fwd.amount().is_finite() && fwd.amount() > 0.0);
    }
}
