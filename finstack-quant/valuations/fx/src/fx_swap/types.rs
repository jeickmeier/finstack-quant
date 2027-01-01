//! FX Swap types and instrument integration.
//!
//! This file defines the `FxSwap` instrument shape and provides the
//! integration with the shared instrument trait via the `impl_instrument!`
//! macro. Core PV logic is delegated to `pricing::engine` to follow the
//! repository standards. Metrics live under `metrics/` and are registered
//! via the instrument metrics module.

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, Tenor};
use finstack_quant_core::money::Money;
use finstack_quant_core::types::Attributes;
use finstack_quant_core::types::{CurveId, InstrumentId};

use finstack_quant_cashflows::builder::CashFlowSchedule;
use finstack_quant_core::cashflow::CFKind;
use finstack_quant_valuations_core::impl_instrument_base;

/// FX Swap instrument definition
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
pub struct FxSwap {
    /// Unique instrument identifier
    pub id: InstrumentId,
    /// Base currency (foreign)
    pub base_currency: Currency,
    /// Quote currency (domestic)
    pub quote_currency: Currency,
    /// Near leg settlement date (spot leg)
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub near_date: Date,
    /// Far leg settlement date (forward leg)
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub far_date: Date,
    /// Notional amount in base currency (exchanged on near, reversed on far)
    pub notional: Money,
    /// Holder position direction (`long` receives base on near / pays base on far; `short` reverses both legs).
    #[builder(default = crate::market_inputs::default_position_long())]
    #[serde(default = "crate::market_inputs::default_position_long")]
    pub position: finstack_quant_valuations_core::instruments::Position,
    /// Value-date basis of the active FX spot quote.
    #[builder(default = default_fx_swap_spot_basis())]
    #[serde(default = "default_fx_swap_spot_basis")]
    pub spot_basis: crate::market_inputs::FxSpotBasis,
    /// Domestic discount curve id (quote currency)
    pub domestic_discount_curve_id: CurveId,
    /// Foreign discount curve id (base currency)
    pub foreign_discount_curve_id: CurveId,
    /// Booked near leg FX rate (quote per base, strictly positive finite).
    pub near_rate: f64,
    /// Booked far leg FX rate (quote per base, strictly positive finite).
    pub far_rate: f64,
    /// Optional explicitly rounded booked quote-currency leg magnitude on the near leg
    /// (positive, in `quote_currency`).
    ///
    /// When omitted, the near quote leg magnitude is materialized from `notional * near_rate`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub near_quote_amount: Option<Money>,
    /// Optional explicitly rounded booked quote-currency leg magnitude on the far leg
    /// (positive, in `quote_currency`).
    ///
    /// When omitted, the far quote leg magnitude is materialized from `notional * far_rate`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub far_quote_amount: Option<Money>,
    /// Explicit settlement disposition on or after `near_date`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub near_payment_status:
        Option<finstack_quant_valuations_core::instruments::PaymentDisposition>,
    /// Explicit settlement disposition on or after `far_date`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub far_payment_status: Option<finstack_quant_valuations_core::instruments::PaymentDisposition>,
    /// Optional base currency calendar for spot/settlement adjustment metadata.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_calendar_id: Option<finstack_quant_core::types::CalendarId>,
    /// Optional quote currency calendar for spot/settlement adjustment metadata.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quote_calendar_id: Option<finstack_quant_core::types::CalendarId>,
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

fn default_fx_swap_spot_basis() -> crate::market_inputs::FxSpotBasis {
    crate::market_inputs::FxSpotBasis::Cash
}

finstack_quant_valuations_core::validate_on_deserialize!(FxSwap);

/// Inputs of [`FxSwap::from_trade_date`].
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FxSwapTradeDateParams {
    /// Unique instrument identifier.
    pub id: InstrumentId,
    /// Base (foreign) currency: the numerator of the quote and the notional currency.
    pub base_currency: Currency,
    /// Quote (domestic) currency: the denominator of the quote.
    pub quote_currency: Currency,
    /// Trade date from which the near (spot) date is rolled.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub trade_date: Date,
    /// Calendar tenor from the near date to the far date, e.g. `6M`.
    pub far_tenor: Tenor,
    /// Notional in `base_currency`, exchanged on both legs.
    pub notional: Money,
    /// Holder position direction (`long` receives base on near / pays base on far).
    #[serde(default = "crate::market_inputs::default_position_long")]
    pub position: finstack_quant_valuations_core::instruments::Position,
    /// Booked near leg FX rate (quote per base, strictly positive finite).
    pub near_rate: f64,
    /// Booked far leg FX rate (quote per base, strictly positive finite).
    pub far_rate: f64,
    /// Quote-currency (domestic) discount curve identifier.
    pub domestic_discount_curve_id: CurveId,
    /// Base-currency (foreign) discount curve identifier.
    pub foreign_discount_curve_id: CurveId,
    /// Base-currency holiday calendar id (may itself be a composite).
    pub base_calendar_id: String,
    /// Quote-currency holiday calendar id.
    pub quote_calendar_id: String,
    /// Spot lag: business days from trade date to the near date on the joint
    /// base/quote calendar, stated by the trade's convention.
    pub settlement_days: u32,
    /// Business-day convention rolling the far date once on the joint calendar.
    pub business_day_convention: finstack_quant_core::dates::BusinessDayConvention,
    /// Keep a business month-end near date on the business month-end of the
    /// far month; month and year tenors only.
    pub preserve_business_eom: bool,
}

impl FxSwap {
    /// Validate FX swap economics at construction boundaries.
    pub fn validate(&self) -> finstack_quant_core::Result<()> {
        finstack_quant_core::validation::validate_distinct_currencies(
            self.base_currency,
            self.quote_currency,
            "FxSwap",
        )?;
        if self.notional.currency() != self.base_currency {
            return Err(finstack_quant_core::Error::Validation(format!(
                "FxSwap notional currency ({}) must match base_currency ({})",
                self.notional.currency(),
                self.base_currency
            )));
        }
        finstack_quant_core::validation::validate_money_gt(
            self.notional,
            0.into(),
            "FxSwap notional",
        )?;
        if self.near_date >= self.far_date {
            return Err(finstack_quant_core::Error::Validation(format!(
                "FxSwap near_date ({}) must be strictly before far_date ({})",
                self.near_date, self.far_date
            )));
        }
        for (name, rate) in [("near_rate", self.near_rate), ("far_rate", self.far_rate)] {
            finstack_quant_core::validation::validate_f64_positive(
                rate,
                &format!("FxSwap {name}"),
            )?;
        }
        for (name, quote_amt) in [
            ("near_quote_amount", self.near_quote_amount),
            ("far_quote_amount", self.far_quote_amount),
        ] {
            if let Some(q) = quote_amt {
                if q.currency() != self.quote_currency {
                    return Err(finstack_quant_core::Error::CurrencyMismatch {
                        expected: self.quote_currency,
                        actual: q.currency(),
                    });
                }
                finstack_quant_core::validation::validate_money_gt(
                    q,
                    0.into(),
                    &format!("FxSwap {name}"),
                )?;
            }
        }
        Ok(())
    }

    /// Create a canonical example FX swap for testing and documentation.
    ///
    /// Returns a 6-month EUR/USD swap with realistic forward points.
    pub fn example() -> finstack_quant_core::Result<Self> {
        Self::builder()
            .id(InstrumentId::new("FXSWAP-EURUSD-6M"))
            .base_currency(Currency::EUR)
            .quote_currency(Currency::USD)
            .near_date(time::macros::date!(2024 - 01 - 05))
            .far_date(time::macros::date!(2024 - 07 - 05))
            .notional(Money::from((1_000_000_i64, Currency::EUR)))
            .domestic_discount_curve_id(CurveId::new("USD-OIS"))
            .foreign_discount_curve_id(CurveId::new("EUR-OIS"))
            .near_rate(1.10)
            .far_rate(1.12)
            .attributes(Attributes::new())
            .build()
    }

    /// Construct an FX swap from trade date and a standard calendar tenor.
    ///
    /// The near date is `trade_date` rolled by the T+N spot lag on the joint
    /// base/quote calendar; the far date is the near date plus `far_tenor`.
    ///
    /// # Arguments
    ///
    /// * `params` - Identifier, currency pair, trade date, far tenor,
    ///   notional, curves and spot-roll conventions; see
    ///   [`FxSwapTradeDateParams`].
    ///
    /// # Errors
    ///
    /// Returns an error if a calendar id is unknown, the dates cannot be
    /// rolled, or the swap fails validation.
    pub fn from_trade_date(params: FxSwapTradeDateParams) -> finstack_quant_core::Result<Self> {
        let FxSwapTradeDateParams {
            id,
            base_currency,
            quote_currency,
            trade_date,
            far_tenor,
            notional,
            position,
            near_rate,
            far_rate,
            domestic_discount_curve_id,
            foreign_discount_curve_id,
            base_calendar_id,
            quote_calendar_id,
            settlement_days,
            business_day_convention,
            preserve_business_eom,
        } = params;
        let calendar = crate::market_inputs::joint_calendar(&base_calendar_id, &quote_calendar_id)?;
        let (near_date, far_date) = crate::market_inputs::roll_fx_spot_and_maturity(
            trade_date,
            settlement_days,
            far_tenor,
            calendar,
            business_day_convention,
            preserve_business_eom,
        )?;

        Self::builder()
            .id(id)
            .base_currency(base_currency)
            .quote_currency(quote_currency)
            .near_date(near_date)
            .far_date(far_date)
            .notional(notional)
            .position(position)
            .spot_basis(crate::market_inputs::FxSpotBasis::ValueDate { date: near_date })
            .near_rate(near_rate)
            .far_rate(far_rate)
            .domestic_discount_curve_id(domestic_discount_curve_id)
            .foreign_discount_curve_id(foreign_discount_curve_id)
            .base_calendar_id_opt(Some(base_calendar_id.into()))
            .quote_calendar_id_opt(Some(quote_calendar_id.into()))
            .attributes(Attributes::new())
            .build()
    }

    /// Return whether either swap leg remains payable at `as_of`.
    pub(crate) fn has_payable_leg(&self, as_of: Date) -> finstack_quant_core::Result<bool> {
        let near = crate::market_inputs::cashflow_payable(
            self.near_payment_status,
            self.near_date,
            as_of,
        )?;
        let far =
            crate::market_inputs::cashflow_payable(self.far_payment_status, self.far_date, as_of)?;
        Ok(near || far)
    }

    fn exchange_flow(
        payment_date: Date,
        cash: Money,
    ) -> finstack_quant_core::Result<finstack_quant_core::cashflow::CashFlow> {
        // Every contractual exchange leg carries its exact native principal movement
        // (`principal_delta = -cash`, never inferred from cash sign; CORE-CONVENTIONS-015 #4).
        finstack_quant_core::cashflow::CashFlowParams::new(
            payment_date,
            None,
            cash,
            CFKind::Notional,
            0.0,
            None,
        )
        .with_principal(cash.checked_neg(), payment_date)
        .build()
    }
}

impl finstack_quant_valuations_core::instruments::Instrument for FxSwap {
    fn includes_valuation_date_cashflows(&self) -> bool {
        use finstack_quant_valuations_core::instruments::PaymentDisposition;
        self.near_payment_status == Some(PaymentDisposition::Pending)
            || self.far_payment_status == Some(PaymentDisposition::Pending)
    }
    fn cashflow_export_terms(
        &self,
        market: &finstack_quant_core::market_data::context::MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> finstack_quant_core::Result<
        finstack_quant_valuations_core::instruments::cashflow_export::CashflowExportTerms,
    > {
        // Each leg settles in its own currency and discounts on that
        // currency's curve; the envelope reports in the quote currency.
        let mut terms = finstack_quant_valuations_core::instruments::cashflow_export::CashflowExportTerms::from_schedule(
            finstack_quant_cashflows::CashflowProvider::cashflow_schedule(self, market, as_of)?,
        );
        terms
            .currency_discount_curves
            .insert(self.base_currency, self.foreign_discount_curve_id.clone());
        terms
            .currency_discount_curves
            .insert(self.quote_currency, self.domestic_discount_curve_id.clone());
        terms.discount_curve_id = Some(self.domestic_discount_curve_id.clone());
        terms.reporting_currency = Some(self.quote_currency);
        if !terms.schedule.get_flows().is_empty() {
            let ctx = super::pricing_helper::FxSwapPricingContext::build(self, market, as_of)?;
            terms
                .reporting_fx_rates
                .insert(self.base_currency, ctx.model_spot);
        }
        Ok(terms)
    }

    impl_instrument_base!(
        finstack_quant_valuations_core::pricer::InstrumentType::FxSwap,
        crate::FX
    );

    fn validate_invariants(&self) -> finstack_quant_core::Result<()> {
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
        deps.add_discount_curve(self.domestic_discount_curve_id.clone());
        deps.add_discount_curve(self.foreign_discount_curve_id.clone());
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
            false,
        ))
    }

    #[tracing::instrument(
        name = "fx_swap.base_value",
        level = "debug",
        skip(self, curves),
        fields(inst_id = %self.id(), as_of = %as_of),
        err,
    )]
    fn base_value(
        &self,
        curves: &finstack_quant_core::market_data::context::MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> finstack_quant_core::Result<finstack_quant_core::money::Money> {
        let (pv, ccy) = self.base_value_raw_with_currency(curves, as_of)?;
        finstack_quant_core::money::Money::from_model_value(pv, ccy)
    }

    fn base_value_raw_with_currency(
        &self,
        curves: &finstack_quant_core::market_data::context::MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> finstack_quant_core::Result<(f64, Currency)> {
        use super::pricing_helper::FxSwapPricingContext;

        self.validate()?;
        if !self.has_payable_leg(as_of)? {
            return Ok((0.0, self.quote_currency));
        }

        let ctx = FxSwapPricingContext::build(self, curves, as_of)?;

        Ok((ctx.total_pv(), self.quote_currency))
    }

    fn expiry(&self) -> Option<finstack_quant_core::dates::Date> {
        Some(self.far_date)
    }

    finstack_quant_valuations_core::impl_focused_pricing_overrides!();
}

impl finstack_quant_cashflows::CashflowScheduleSource for FxSwap {
    fn raw_cashflow_schedule(
        &self,
        _curves: &finstack_quant_core::market_data::context::MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<CashFlowSchedule> {
        self.validate()?;
        let include_near = crate::market_inputs::cashflow_payable(
            self.near_payment_status,
            self.near_date,
            as_of,
        )?;
        let include_far =
            crate::market_inputs::cashflow_payable(self.far_payment_status, self.far_date, as_of)?;
        if !include_near && !include_far {
            return crate::market_inputs::settled_schedule();
        }

        let sign = self.position.sign();
        let base_near = if sign >= 0.0 {
            self.notional
        } else {
            self.notional.checked_neg()
        };
        let base_far = base_near.checked_neg();
        let quote_near = match self.near_quote_amount {
            Some(q) if sign >= 0.0 => q.checked_neg(),
            Some(q) => q,
            None => Money::from_model_value(
                -sign * self.notional.amount() * self.near_rate,
                self.quote_currency,
            )?,
        };
        let quote_far = match self.far_quote_amount {
            Some(q) if sign >= 0.0 => q,
            Some(q) => q.checked_neg(),
            None => Money::from_model_value(
                sign * self.notional.amount() * self.far_rate,
                self.quote_currency,
            )?,
        };
        let mut flows = Vec::with_capacity(4);
        if include_near {
            flows.push(Self::exchange_flow(self.near_date, base_near)?);
            flows.push(Self::exchange_flow(self.near_date, quote_near)?);
        }
        if include_far {
            flows.push(Self::exchange_flow(self.far_date, base_far)?);
            flows.push(Self::exchange_flow(self.far_date, quote_far)?);
        }

        CashFlowSchedule::from_flows(
            flows,
            None,
            finstack_quant_cashflows::builder::CashFlowMeta::new(
                finstack_quant_cashflows::builder::CashflowRepresentation::Contractual,
            ),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use finstack_quant_cashflows::CashflowProvider;
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_core::money::fx::{FxMatrix, SimpleFxProvider};
    use finstack_quant_valuations_core::instruments::Instrument;
    use std::sync::Arc;
    use time::Month;

    fn date(year: i32, month: Month, day: u8) -> Date {
        Date::from_calendar_date(year, month, day).expect("valid test date")
    }

    fn base_market(as_of: Date) -> MarketContext {
        let usd_curve = DiscountCurve::builder("USD-OIS")
            .base_date(as_of)
            .knots(vec![(0.0, 1.0), (1.0, 0.95)])
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("should build");
        let eur_curve = DiscountCurve::builder("EUR-OIS")
            .base_date(as_of)
            .knots(vec![(0.0, 1.0), (1.0, 0.97)])
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("should build");

        let fx_provider = {
            let provider = Arc::new(SimpleFxProvider::new());
            provider
                .set_quotes(&[(Currency::EUR, Currency::USD, 1.10)])
                .expect("valid EUR/USD quote");
            provider
        };

        MarketContext::new()
            .insert(usd_curve)
            .expect("insert market curve")
            .insert(eur_curve)
            .expect("insert market curve")
            .insert_fx(FxMatrix::new(fx_provider, None))
    }

    #[test]
    fn test_fx_swap_example_creation() {
        let swap = FxSwap::example().expect("example");
        assert_eq!(swap.id.as_str(), "FXSWAP-EURUSD-6M");
        assert_eq!(swap.base_currency, Currency::EUR);
        assert_eq!(swap.quote_currency, Currency::USD);
    }

    #[test]
    fn test_fx_swap_market_dependencies() {
        let swap = FxSwap::example().expect("example");
        let deps = swap
            .market_dependencies()
            .expect("market_dependencies")
            .curves;

        assert_eq!(deps.discount_curves.len(), 2);
        assert!(deps.discount_curves.iter().any(|c| c.as_str() == "USD-OIS"));
        assert!(deps.discount_curves.iter().any(|c| c.as_str() == "EUR-OIS"));
    }

    #[test]
    fn test_fx_swap_rejects_invalid_date_ordering() {
        let err = FxSwap::builder()
            .id(InstrumentId::new("INVALID-SWAP"))
            .base_currency(Currency::EUR)
            .quote_currency(Currency::USD)
            .near_date(date(2024, Month::July, 5)) // Far date is actually earlier
            .far_date(date(2024, Month::January, 5))
            .notional(Money::from((1_000_000_i64, Currency::EUR)))
            .domestic_discount_curve_id(CurveId::new("USD-OIS"))
            .foreign_discount_curve_id(CurveId::new("EUR-OIS"))
            .near_rate(1.10)
            .far_rate(1.12)
            .attributes(Attributes::new())
            .build()
            .expect_err("near_date > far_date should be rejected at construction");

        let err_msg = err.to_string();
        assert!(
            err_msg.contains("near_date") && err_msg.contains("far_date"),
            "Error should mention date ordering: {}",
            err_msg
        );
    }

    #[test]
    fn test_fx_swap_serde_rejects_invalid_date_ordering() {
        let swap = FxSwap::example().expect("example");
        let mut json = serde_json::to_value(&swap).expect("serialize");
        json["near_date"] = serde_json::json!("2024-07-05");
        json["far_date"] = serde_json::json!("2024-01-05");

        let err = serde_json::from_value::<FxSwap>(json)
            .expect_err("near_date > far_date should fail during deserialization");
        assert!(
            err.to_string().contains("near_date") && err.to_string().contains("far_date"),
            "error should mention date ordering: {}",
            err
        );
    }

    #[test]
    fn test_fx_swap_returns_zero_when_fully_settled() {
        let as_of = date(2024, Month::August, 1); // After far_date
        let market = base_market(as_of);
        let swap = FxSwap::example().expect("example"); // far_date is 2024-07-05

        let pv = swap.value(&market, as_of).expect("should price");
        assert_eq!(pv.amount(), 0.0, "Fully settled swap should have zero PV");
    }

    #[test]
    fn test_fx_swap_near_leg_settled_far_leg_active() {
        // as_of is between near_date and far_date
        let as_of = date(2024, Month::March, 1);
        let market = base_market(as_of);
        let swap = FxSwap::example().expect("example");
        // Example has near_date=2024-01-05, far_date=2024-07-05

        // Should only include far leg since near has settled
        let result = swap.value(&market, as_of);
        assert!(
            result.is_ok(),
            "Should price when near settled but far active: {:?}",
            result.as_ref().err()
        );
        let pv = result.expect("should price");
        // PV should not be zero (far leg has value)
        // The sign depends on rates; just verify it's non-zero
        assert!(
            pv.amount().abs() > 1e-6,
            "PV should be non-zero when far leg is active"
        );
    }

    #[test]
    fn test_fx_swap_cashflow_provider_emits_four_settlement_flows() {
        let as_of = date(2024, Month::January, 3);
        let market = base_market(as_of);
        let swap = FxSwap::example().expect("example");

        let flows = swap
            .get_settlements(&market, as_of, as_of, true)
            .expect("fx swap contractual schedule should build");

        assert_eq!(
            flows.len(),
            4,
            "fx swap should emit near/far base+quote flows"
        );
        assert!(flows.iter().any(|(date, money)| *date == swap.near_date
            && money.currency() == swap.base_currency
            && money.amount() > 0.0));
        assert!(flows.iter().any(|(date, money)| *date == swap.near_date
            && money.currency() == swap.quote_currency
            && money.amount() < 0.0));
        assert!(flows.iter().any(|(date, money)| *date == swap.far_date
            && money.currency() == swap.base_currency
            && money.amount() < 0.0));
        assert!(flows.iter().any(|(date, money)| *date == swap.far_date
            && money.currency() == swap.quote_currency
            && money.amount() > 0.0));
    }

    #[test]
    fn fx_swap_adr_independent_spot_basis_and_risk_checks() {
        use crate::FxSpotBasis;
        use finstack_quant_core::dates::DayCount;
        use finstack_quant_valuations_core::metrics::MetricId;

        // Independent numerical check #1 from fx-delivery-cip.md:
        // USD-per-EUR swap, valuation before near and near before market spot:
        // spot 1.20 at spot date P with (D_Q, D_B) = (0.98, 0.99),
        // near (0.99, 0.995), far (0.94, 0.96).
        // Receiving EUR 1,000 at near 1.18, returning at far 1.21 -> USD 10.775757575758.
        let as_of = date(2025, Month::January, 1);
        let near = date(2025, Month::January, 2);
        let spot_date = date(2025, Month::January, 3);
        let far = date(2025, Month::July, 1);
        let t_near = DayCount::Act365F
            .year_fraction(as_of, near, Default::default())
            .expect("t_near");
        let t_spot = DayCount::Act365F
            .year_fraction(as_of, spot_date, Default::default())
            .expect("t_spot");
        let t_far = DayCount::Act365F
            .year_fraction(as_of, far, Default::default())
            .expect("t_far");

        let usd = DiscountCurve::builder("USD-OIS")
            .base_date(as_of)
            .day_count(DayCount::Act365F)
            .knots([(0.0, 1.0), (t_near, 0.99), (t_spot, 0.98), (t_far, 0.94)])
            .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("usd");
        let eur = DiscountCurve::builder("EUR-OIS")
            .base_date(as_of)
            .day_count(DayCount::Act365F)
            .knots([(0.0, 1.0), (t_near, 0.995), (t_spot, 0.99), (t_far, 0.96)])
            .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("eur");
        let provider = Arc::new(SimpleFxProvider::new());
        provider
            .set_quotes(&[(Currency::EUR, Currency::USD, 1.20)])
            .expect("fx");
        let market = MarketContext::new()
            .insert(usd)
            .expect("insert usd")
            .insert(eur)
            .expect("insert eur")
            .insert_fx(FxMatrix::new(provider, None));

        let swap = FxSwap::builder()
            .id(InstrumentId::new("ADR-SWAP-1"))
            .base_currency(Currency::EUR)
            .quote_currency(Currency::USD)
            .near_date(near)
            .far_date(far)
            .notional(Money::from((1_000_i64, Currency::EUR)))
            .spot_basis(FxSpotBasis::ValueDate { date: spot_date })
            .domestic_discount_curve_id(CurveId::new("USD-OIS"))
            .foreign_discount_curve_id(CurveId::new("EUR-OIS"))
            .near_rate(1.18)
            .far_rate(1.21)
            .build()
            .expect("swap");

        let pv = swap.value(&market, as_of).expect("pv").amount();
        assert!(
            (pv - 10.775_757_575_758).abs() < 1e-9,
            "expected 10.775757575758, got {pv}"
        );

        // Verify schedule uses Contractual representation and exact principal_delta = -cash.
        let sched = finstack_quant_cashflows::CashflowScheduleSource::raw_cashflow_schedule(
            &swap, &market, as_of,
        )
        .expect("schedule");
        assert_eq!(
            sched.get_meta().representation,
            finstack_quant_cashflows::builder::CashflowRepresentation::Contractual
        );
        for cf in sched.get_flows() {
            let p = cf.get_principal_delta().expect("principal delta");
            assert_eq!(p, cf.get_amount().checked_neg());
        }

        // Independent numerical check #3 from fx-delivery-cip.md:
        // EUR 10,000 swap, near = spot, spot 1.20, strikes 1.19 and 1.23,
        // quote/base factors (.99, .98) at spot (times .10 and .125) and (.96, .94) at far (time 1.0).
        let as_of2 = date(2025, Month::January, 1);
        let spot2 = date(2025, Month::February, 7); // 37/365 -> use exact knot times via Act360 / Act365
        let _ = spot2;
        let spot_d = date(2025, Month::February, 6); // 36/360 = 0.10
        let far_d = date(2025, Month::December, 27); // 360/360 = 1.00
        let usd2 = DiscountCurve::builder("USD-OIS")
            .base_date(as_of2)
            .day_count(DayCount::Act360)
            .knots([(0.0, 1.0), (0.10, 0.99), (1.0, 0.96)])
            .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("usd2");
        // For base curve with time 0.125 at spot_d (36 days), use custom 288-day basis or check exact factor:
        // 36/360 = 0.10; 45/360 = 0.125. Here check FX01 (which depends only on DFs, not clock times):
        let eur2 = DiscountCurve::builder("EUR-OIS")
            .base_date(as_of2)
            .day_count(DayCount::Act360)
            .knots([(0.0, 1.0), (0.10, 0.98), (1.0, 0.94)])
            .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("eur2");
        let p2 = Arc::new(SimpleFxProvider::new());
        p2.set_quotes(&[(Currency::EUR, Currency::USD, 1.20)])
            .expect("fx");
        let m2 = MarketContext::new()
            .insert(usd2)
            .expect("usd2")
            .insert(eur2)
            .expect("eur2")
            .insert_fx(FxMatrix::new(p2, None));
        let swap2 = FxSwap::builder()
            .id(InstrumentId::new("ADR-SWAP-3"))
            .base_currency(Currency::EUR)
            .quote_currency(Currency::USD)
            .near_date(spot_d)
            .far_date(far_d)
            .notional(Money::from((10_000_i64, Currency::EUR)))
            .spot_basis(FxSpotBasis::ValueDate { date: spot_d })
            .domestic_discount_curve_id(CurveId::new("USD-OIS"))
            .foreign_discount_curve_id(CurveId::new("EUR-OIS"))
            .near_rate(1.19)
            .far_rate(1.23)
            .build()
            .expect("swap2");
        let res = swap2
            .price_with_metrics(&m2, as_of2, &[MetricId::Fx01], Default::default())
            .expect("fx01");
        let fx01 = res.metric(MetricId::Fx01).expect("fx01 metric");
        assert!(
            (fx01 - 4.848_979_591_837).abs() < 1e-8,
            "expected FX01 4.848979591837, got {fx01}"
        );
    }

    #[test]
    fn booked_quote_amounts_take_precedence_in_pricing_cashflows_and_validation() {
        use finstack_quant_core::dates::DayCount;

        let as_of = date(2025, Month::January, 1);
        let near = date(2025, Month::January, 3);
        let far = date(2025, Month::July, 3);
        let t_near = DayCount::Act365F
            .year_fraction(as_of, near, Default::default())
            .expect("t_near");
        let t_far = DayCount::Act365F
            .year_fraction(as_of, far, Default::default())
            .expect("t_far");
        let usd = DiscountCurve::builder("USD-OIS")
            .base_date(as_of)
            .day_count(DayCount::Act365F)
            .knots([(0.0, 1.0), (t_near, 0.998), (t_far, 0.960)])
            .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("usd");
        let eur = DiscountCurve::builder("EUR-OIS")
            .base_date(as_of)
            .day_count(DayCount::Act365F)
            .knots([(0.0, 1.0), (t_near, 0.999), (t_far, 0.980)])
            .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("eur");
        let provider = Arc::new(SimpleFxProvider::new());
        provider
            .set_quotes(&[(Currency::EUR, Currency::USD, 1.11)])
            .expect("fx");
        let market = MarketContext::new()
            .insert(usd)
            .expect("usd")
            .insert(eur)
            .expect("eur")
            .insert_fx(FxMatrix::new(provider, None));

        // 1_000_000 * 1.1012345 = 1_101_234.50 vs booked 1_101_235.00 USD;
        // 1_000_000 * 1.1234567 = 1_123_456.70 vs booked 1_123_457.00 USD.
        let near_booked =
            Money::from_decimal_str("1101235.00", Currency::USD).expect("near booked");
        let far_booked = Money::from_decimal_str("1123457.00", Currency::USD).expect("far booked");
        let rate_only = FxSwap::builder()
            .id(InstrumentId::new("SWAP-RATE-ONLY"))
            .base_currency(Currency::EUR)
            .quote_currency(Currency::USD)
            .near_date(near)
            .far_date(far)
            .notional(Money::from((1_000_000_i64, Currency::EUR)))
            .domestic_discount_curve_id(CurveId::new("USD-OIS"))
            .foreign_discount_curve_id(CurveId::new("EUR-OIS"))
            .near_rate(1.101_234_5)
            .far_rate(1.123_456_7)
            .build()
            .expect("rate_only");
        let booked = FxSwap::builder()
            .id(InstrumentId::new("SWAP-BOOKED"))
            .base_currency(Currency::EUR)
            .quote_currency(Currency::USD)
            .near_date(near)
            .far_date(far)
            .notional(Money::from((1_000_000_i64, Currency::EUR)))
            .domestic_discount_curve_id(CurveId::new("USD-OIS"))
            .foreign_discount_curve_id(CurveId::new("EUR-OIS"))
            .near_rate(1.101_234_5)
            .far_rate(1.123_456_7)
            .near_quote_amount(near_booked)
            .far_quote_amount(far_booked)
            .build()
            .expect("booked");

        // Offline 60-digit Decimal references:
        // rate-only PV = 1e6*1.11*(0.999-0.980) - 1_101_234.50*0.998 + 1_123_456.70*0.960 = 576.401
        // booked PV    = 1e6*1.11*(0.999-0.980) - 1_101_235.00*0.998 + 1_123_457.00*0.960 = 576.19
        let pv_rate = rate_only.value_raw(&market, as_of).expect("pv_rate");
        let pv_booked = booked.value_raw(&market, as_of).expect("pv_booked");
        assert!(
            (pv_rate - 576.401).abs() < 1e-9,
            "rate PV mismatch: {pv_rate}"
        );
        assert!(
            (pv_booked - 576.19).abs() < 1e-9,
            "booked PV mismatch: {pv_booked}"
        );
        assert!(
            ((pv_booked - pv_rate) - (-0.211)).abs() < 1e-9,
            "rounding diff mismatch: {}",
            pv_booked - pv_rate
        );

        // Cashflow schedule preserves exact booked Decimal Money on both legs.
        let flows = booked
            .get_settlements(&market, as_of, as_of, true)
            .expect("flows");
        assert_eq!(flows.len(), 4);
        assert!(
            flows
                .iter()
                .any(|(d, m)| *d == near && *m == near_booked.checked_neg())
        );
        assert!(flows.iter().any(|(d, m)| *d == far && *m == far_booked));

        // Short position negates PV and reverses exact booked quote legs.
        let mut booked_short = booked;
        booked_short.position = finstack_quant_valuations_core::instruments::Position::Short;
        let pv_short = booked_short.value_raw(&market, as_of).expect("pv_short");
        assert!(
            (pv_short - (-576.19)).abs() < 1e-9,
            "short booked PV mismatch: {pv_short}"
        );
        let short_flows = booked_short
            .get_settlements(&market, as_of, as_of, true)
            .expect("short flows");
        assert!(
            short_flows
                .iter()
                .any(|(d, m)| *d == near && *m == near_booked)
        );
        assert!(
            short_flows
                .iter()
                .any(|(d, m)| *d == far && *m == far_booked.checked_neg())
        );

        // Validation rejects wrong currency and non-positive booked quote amounts.
        let bad_near_currency = FxSwap::builder()
            .id(InstrumentId::new("SWAP-BAD-NEAR-CCY"))
            .base_currency(Currency::EUR)
            .quote_currency(Currency::USD)
            .near_date(near)
            .far_date(far)
            .notional(Money::from((1_000_000_i64, Currency::EUR)))
            .domestic_discount_curve_id(CurveId::new("USD-OIS"))
            .foreign_discount_curve_id(CurveId::new("EUR-OIS"))
            .near_rate(1.10)
            .far_rate(1.12)
            .near_quote_amount(Money::from((1_100_000_i64, Currency::EUR)))
            .build();
        assert!(matches!(
            bad_near_currency,
            Err(finstack_quant_core::Error::CurrencyMismatch { .. })
        ));

        let bad_far_amt = FxSwap::builder()
            .id(InstrumentId::new("SWAP-BAD-FAR-AMT"))
            .base_currency(Currency::EUR)
            .quote_currency(Currency::USD)
            .near_date(near)
            .far_date(far)
            .notional(Money::from((1_000_000_i64, Currency::EUR)))
            .domestic_discount_curve_id(CurveId::new("USD-OIS"))
            .foreign_discount_curve_id(CurveId::new("EUR-OIS"))
            .near_rate(1.10)
            .far_rate(1.12)
            .far_quote_amount(Money::from((0_i64, Currency::USD)))
            .build()
            .expect_err("zero far_quote_amount must fail");
        assert!(
            bad_far_amt.to_string().contains("far_quote_amount"),
            "{bad_far_amt}"
        );
    }
}
