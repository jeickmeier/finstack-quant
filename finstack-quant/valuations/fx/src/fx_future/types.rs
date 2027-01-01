//! Exchange-listed FX futures under a deterministic-rate CIP approximation.
//!
//! The model sets the futures mark equal to the corresponding FX forward.
//! It does not include forward/futures convexity from stochastic domestic
//! rates, foreign rates, or their correlations with FX.

use crate::market_inputs::{FxForwardRateRequest, covered_interest_parity_forward};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::Attributes;
use finstack_quant_core::types::{CurveId, InstrumentId};
use finstack_quant_valuations_core::impl_instrument_base;
use finstack_quant_valuations_core::instruments::ListedFutureTerms;

/// Exchange-listed future on a deliverable currency pair.
///
/// Prices are quote-currency units per one base-currency unit. The listed
/// multiplier is the base-currency contract size, so a one-unit price move is
/// worth `multiplier` units of the quote currency per contract.
///
/// # Model limitation
///
/// [`Self::fair_price`] is a deterministic-rate approximation: it equals the
/// covered-interest-parity forward. Use it only when forward/futures convexity
/// is immaterial or handled outside this instrument.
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
pub struct FxFuture {
    /// Unique instrument identifier.
    pub id: InstrumentId,
    /// Base currency, the numerator of the quoted pair.
    pub base_currency: Currency,
    /// Standard listed position and lifecycle terms. `terms.currency` is the
    /// quote currency of the pair and the variation-margin currency.
    pub terms: ListedFutureTerms,
    /// Quote-currency discount curve.
    pub domestic_discount_curve_id: CurveId,
    /// Base-currency discount curve.
    pub foreign_discount_curve_id: CurveId,
    /// Optional spot override in quote currency per base currency.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quoted_spot: Option<f64>,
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
    /// Attributes for selection and reporting.
    #[builder(default)]
    #[serde(default)]
    pub attributes: Attributes,
}

finstack_quant_valuations_core::validate_on_deserialize!(FxFuture);

impl FxFuture {
    /// Validate currency, price, and position invariants.
    pub fn validate(&self) -> finstack_quant_core::Result<()> {
        self.terms.validate()?;
        if self.base_currency == self.terms.currency {
            return Err(finstack_quant_core::Error::Validation(
                "FxFuture base_currency and terms.currency must differ".to_string(),
            ));
        }
        for (name, value) in [
            ("entry_price", Some(self.terms.entry_price)),
            ("quoted_price", self.terms.quoted_price),
            ("settlement_price", self.terms.settlement_price),
            ("quoted_spot", self.quoted_spot),
        ] {
            if value.is_some_and(|rate| !rate.is_finite() || rate <= 0.0) {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "FxFuture {name} must be finite and positive"
                )));
            }
        }
        Ok(())
    }

    /// Quote currency of the pair, which is also the variation-margin currency.
    #[inline]
    pub fn quote_currency(&self) -> Currency {
        self.terms.currency
    }

    /// Create a canonical CME EUR/USD future example.
    pub fn example() -> finstack_quant_core::Result<Self> {
        use finstack_quant_valuations_core::instruments::Position;
        use time::macros::date;

        Self::builder()
            .id(InstrumentId::new("CME-6E-DEC26"))
            .base_currency(Currency::EUR)
            .terms(ListedFutureTerms::new(
                4.0,
                125_000.0,
                Currency::USD,
                1.10,
                date!(2026 - 12 - 14),
                date!(2026 - 12 - 16),
                Position::Long,
            )?)
            .domestic_discount_curve_id(CurveId::new("USD-OIS"))
            .foreign_discount_curve_id(CurveId::new("EUR-OIS"))
            .attributes(Attributes::new())
            .build()
    }

    /// Calculate the fair futures price from spot and the two discount curves.
    ///
    /// This is the deterministic-rate approximation `F = S × DF_base / DF_quote`.
    /// No stochastic-rate/FX convexity adjustment is applied.
    ///
    /// # Arguments
    ///
    /// * `market` - Market context containing the FX matrix and both discount curves.
    /// * `as_of` - Valuation date used for spot and date-based discount factors.
    pub fn fair_price(
        &self,
        market: &MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<f64> {
        self.validate()?;
        covered_interest_parity_forward(FxForwardRateRequest {
            market,
            as_of,
            maturity: self.terms.settlement_date,
            base_currency: self.base_currency,
            quote_currency: self.quote_currency(),
            domestic_discount_curve_id: &self.domestic_discount_curve_id,
            foreign_discount_curve_id: &self.foreign_discount_curve_id,
            quoted_spot: self.quoted_spot,
            spot_basis: crate::market_inputs::FxSpotBasis::Cash,
            context: "FxFuture",
        })
    }

    /// Resolve the live quote, model mark, or official final settlement price.
    ///
    /// # Arguments
    ///
    /// * `market` - Market context containing spot and rate inputs when a live model mark is needed.
    /// * `as_of` - Valuation date controlling live versus post-trading state.
    pub fn mark_price(
        &self,
        market: &MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<f64> {
        self.terms
            .resolve_mark(self.id.as_str(), as_of, || self.fair_price(market, as_of))
    }

    /// Calculate variation-margin P&L without forward-style discounting.
    ///
    /// # Arguments
    ///
    /// * `market` - Market context containing spot and rate inputs.
    /// * `as_of` - Valuation date controlling the contract lifecycle.
    pub fn npv_raw(&self, market: &MarketContext, as_of: Date) -> finstack_quant_core::Result<f64> {
        self.terms
            .npv_from_model_price(self.id.as_str(), as_of, || self.fair_price(market, as_of))
    }

    /// Sensitivity to a one-unit move in the quoted FX futures price.
    pub fn futures_price_delta(&self) -> finstack_quant_core::Result<f64> {
        self.terms.point_delta()
    }
}

impl finstack_quant_valuations_core::instruments::Instrument for FxFuture {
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
        finstack_quant_valuations_core::pricer::InstrumentType::FxFuture,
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
        let mut dependencies =
            finstack_quant_valuations_core::instruments::MarketDependencies::new();
        dependencies.add_discount_curve(self.domestic_discount_curve_id.clone());
        dependencies.add_discount_curve(self.foreign_discount_curve_id.clone());
        dependencies.add_fx_pair(self.base_currency, self.quote_currency());
        Ok(dependencies)
    }

    fn fx_exposure(&self) -> Option<(Currency, Currency)> {
        Some((self.base_currency, self.quote_currency()))
    }

    #[tracing::instrument(
        name = "fx_future.base_value",
        level = "debug",
        skip(self, market),
        fields(inst_id = %self.id(), as_of = %as_of),
        err,
    )]
    fn base_value(
        &self,
        market: &MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<Money> {
        Money::from_model_value(self.npv_raw(market, as_of)?, self.quote_currency())
    }

    fn base_value_raw_with_currency(
        &self,
        market: &MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<(f64, Currency)> {
        Ok((self.npv_raw(market, as_of)?, self.quote_currency()))
    }

    fn expiry(&self) -> Option<Date> {
        Some(self.terms.settlement_date)
    }

    fn has_settlement_record(&self) -> bool {
        self.terms.settlement_price.is_some()
    }

    fn theta_observed_state(
        &self,
        market: &MarketContext,
        as_of: Date,
        rolled_date: Date,
        _model: finstack_quant_valuations_core::pricer::ModelKey,
    ) -> finstack_quant_core::Result<
        Option<Box<dyn finstack_quant_valuations_core::instruments::Instrument>>,
    > {
        if as_of > self.terms.last_trading_date
            || rolled_date <= self.terms.last_trading_date
            || rolled_date > self.terms.settlement_date
        {
            return Ok(None);
        }
        let mark = if let Some(q) = self.terms.quoted_price {
            q
        } else {
            let ltd_market = market.condition_from(as_of, self.terms.last_trading_date)?;
            self.fair_price(&ltd_market, self.terms.last_trading_date)?
        };
        let mut observed = self.clone();
        observed.terms.settlement_price = Some(mark);
        Ok(Some(Box::new(observed)))
    }

    fn valuation_details(
        &self,
        market: &finstack_quant_core::market_data::context::MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> Option<finstack_quant_valuations_core::results::ValuationDetails> {
        Some(crate::market_inputs::fx_valuation_details(
            market,
            self.base_currency,
            self.quote_currency(),
            as_of,
            self.quoted_spot.is_some(),
        ))
    }

    finstack_quant_valuations_core::impl_focused_pricing_overrides!();
}

finstack_quant_valuations_core::impl_empty_cashflow_provider!(
    FxFuture,
    finstack_quant_cashflows::builder::CashflowRepresentation::NoResidual
);

#[cfg(test)]
mod tests {
    use super::*;
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_valuations_core::instruments::Position;
    use time::macros::date;

    #[test]
    fn fx_future_uses_cirp_and_does_not_discount_variation_margin_pnl() {
        let as_of = date!(2026 - 01 - 01);
        let settlement = date!(2027 - 01 - 01);
        let domestic = DiscountCurve::builder("USD-OIS")
            .base_date(as_of)
            .knots([(0.0, 1.0), (1.0, 0.960_789_439_152_323_2)])
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("domestic curve");
        let foreign = DiscountCurve::builder("EUR-OIS")
            .base_date(as_of)
            .knots([(0.0, 1.0), (1.0, 0.980_198_673_306_755_3)])
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("foreign curve");
        let market = MarketContext::new()
            .insert(domestic)
            .expect("insert market curve")
            .insert(foreign)
            .expect("insert market curve");
        let future = FxFuture::builder()
            .id(InstrumentId::new("6E"))
            .base_currency(Currency::EUR)
            .terms(
                ListedFutureTerms::new(
                    2.0,
                    125_000.0,
                    Currency::USD,
                    1.10,
                    date!(2026 - 12 - 30),
                    settlement,
                    Position::Long,
                )
                .expect("terms"),
            )
            .domestic_discount_curve_id(CurveId::new("USD-OIS"))
            .foreign_discount_curve_id(CurveId::new("EUR-OIS"))
            .quoted_spot(1.10)
            .attributes(Attributes::new())
            .build()
            .expect("future");

        let fair = future.fair_price(&market, as_of).expect("fair price");
        // Offline 2% continuous carry over one year. USD P&L and FX01
        // use the two contracted EUR 125k lots.
        let expected_fair = 1.122_221_474_029_431_4;
        assert!((fair - expected_fair).abs() < 1.0e-12);
        let expected_pnl = 5_555.368_507_357_827;
        assert!((future.npv_raw(&market, as_of).expect("pv") - expected_pnl).abs() < 1.0e-8);

        use finstack_quant_valuations_core::instruments::Instrument;

        // Quoted-spot FxFuture bumps its embedded quoted_spot rather than reading FxMatrix.
        let bumped = future
            .price_with_metrics(
                &market,
                as_of,
                &[finstack_quant_valuations_core::metrics::MetricId::Fx01],
                finstack_quant_valuations_core::instruments::PricingOptions::default(),
            )
            .expect("quoted_spot Fx01 should succeed without FxMatrix");
        let fx01 = *bumped
            .get_measures()
            .get(finstack_quant_valuations_core::metrics::MetricId::Fx01.as_str())
            .expect("fx01");
        let expected_fx01 = 2_805.553_685_073_578_4;
        assert!((fx01 - expected_fx01).abs() < 1e-6);
        assert!(matches!(
            bumped.details,
            Some(
                finstack_quant_valuations_core::results::ValuationDetails::Fx(
                    finstack_quant_valuations_core::results::FxValuationDetails {
                        fx_triangulated: None
                    }
                )
            )
        ));

        let mut bad = serde_json::to_value(&future).expect("serialize");
        bad["quoted_spot"] = serde_json::json!(-1.0);
        assert!(serde_json::from_value::<FxFuture>(bad).is_err());
    }
}
