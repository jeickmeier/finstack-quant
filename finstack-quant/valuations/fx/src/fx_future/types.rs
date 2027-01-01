//! Exchange-listed FX futures with explicit mark source election, clearing
//! variation margin, and physical delivery invoice separation
//! (`FX-LISTED-CONTRACTS` Clauses 1–6).

use crate::market_inputs::{
    FxForwardRateRequest, FxSpotBasis, collect_fx_forward_inputs, covered_interest_parity_forward,
};
use finstack_quant_cashflows::builder::{CashFlowMeta, CashFlowSchedule, CashflowRepresentation};
use finstack_quant_core::cashflow::{CFKind, CashFlowParams};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::{Attributes, CurveId, InstrumentId};
use finstack_quant_valuations_core::impl_instrument_base;
use finstack_quant_valuations_core::instruments::{
    ListedFutureTerms, PaymentDisposition, SettlementType,
};

/// Explicit live-mark source election for [`FxFuture`].
///
/// Selecting a source never activates fallback to the other route
/// (`FX-LISTED-CONTRACTS` Clause 2).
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
pub enum FxFutureMarkSource {
    /// Use the exchange observed mark (`terms.quoted_price`); errors if missing.
    ObservedMark,
    /// Use the deterministic covered-interest-parity proxy on `spot_basis` and
    /// the delivery/benchmark value date; ignores `terms.quoted_price`.
    #[default]
    CipProxy,
}

fn default_fx_future_spot_basis() -> FxSpotBasis {
    FxSpotBasis::Cash
}

fn default_fx_future_settlement_type() -> SettlementType {
    SettlementType::Physical
}

/// Exchange-listed future on a deliverable or cash-settled currency pair.
///
/// Prices are quote-currency units per one base-currency unit. The listed
/// multiplier is the base-currency contract size, so a one-unit price move is
/// worth `multiplier` units of the quote currency per contract.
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
    /// Explicit live futures mark election (observed exchange mark vs CIP proxy).
    #[builder(default)]
    #[serde(default)]
    pub mark_source: FxFutureMarkSource,
    /// Value-date basis of the active FX spot quote for CIP proxy and delivery valuation.
    #[builder(default = default_fx_future_spot_basis())]
    #[serde(default = "default_fx_future_spot_basis")]
    pub spot_basis: FxSpotBasis,
    /// Settlement convention (`physical` delivery invoice vs `cash` net settlement).
    #[builder(default = default_fx_future_settlement_type())]
    #[serde(default = "default_fx_future_settlement_type")]
    pub settlement_type: SettlementType,
    /// Last applied clearing mark; when set, unpaid variation margin is measured
    /// from this mark rather than `terms.entry_price`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub applied_clearing_price: Option<f64>,
    /// Contractual payment date for unpaid final variation margin (defaults to `terms.settlement_date`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "Option<finstack_quant_core::wire::DateWire>")]
    pub variation_margin_payment_date: Option<Date>,
    /// Explicit settlement disposition for final variation margin on or after its payment date.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub variation_margin_status: Option<PaymentDisposition>,
    /// Explicit settlement disposition for the physical delivery exchange on or after `terms.settlement_date`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub delivery_payment_status: Option<PaymentDisposition>,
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
            ("applied_clearing_price", self.applied_clearing_price),
            ("quoted_spot", self.quoted_spot),
        ] {
            if value.is_some_and(|rate| !rate.is_finite() || rate <= 0.0) {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "FxFuture {name} must be finite and positive"
                )));
            }
        }
        if let Some(vm_date) = self.variation_margin_payment_date
            && vm_date < self.terms.last_trading_date
        {
            return Err(finstack_quant_core::Error::Validation(format!(
                "FxFuture variation_margin_payment_date ({vm_date}) must be >= last_trading_date ({})",
                self.terms.last_trading_date
            )));
        }
        Ok(())
    }

    /// Quote currency of the pair, which is also the variation-margin currency.
    #[inline]
    pub fn quote_currency(&self) -> Currency {
        self.terms.currency
    }

    /// Effective clearing reference price for unpaid variation margin.
    #[inline]
    fn clearing_reference_price(&self) -> f64 {
        self.applied_clearing_price
            .unwrap_or(self.terms.entry_price)
    }

    /// Effective payment date for final variation margin.
    #[inline]
    fn effective_vm_payment_date(&self) -> Date {
        self.variation_margin_payment_date
            .unwrap_or(self.terms.settlement_date)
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

    /// Calculate the fair futures price from spot and the two discount curves
    /// using `self.spot_basis` (`F = X_V * DF_base / DF_quote`).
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
            spot_basis: self.spot_basis,
            context: "FxFuture",
        })
    }

    /// Resolve the active live mark (per `mark_source`, with no fallback) or
    /// official final settlement price after `last_trading_date`.
    ///
    /// # Arguments
    ///
    /// * `market` - Market context containing spot and rate inputs when CIP proxy is elected.
    /// * `as_of` - Valuation date controlling live versus post-trading state.
    pub fn mark_price(
        &self,
        market: &MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<f64> {
        self.validate()?;
        if as_of > self.terms.last_trading_date {
            return self.terms.settlement_price.ok_or_else(|| {
                finstack_quant_core::Error::Validation(format!(
                    "FxFuture {} past last_trading_date ({}) requires official settlement_price",
                    self.id, self.terms.last_trading_date
                ))
            });
        }
        if let Some(final_mark) = self.terms.settlement_price {
            return Ok(final_mark);
        }
        match self.mark_source {
            FxFutureMarkSource::ObservedMark => self.terms.quoted_price.ok_or_else(|| {
                finstack_quant_core::Error::Validation(format!(
                    "FxFuture {} elected ObservedMark but terms.quoted_price is unset",
                    self.id
                ))
            }),
            FxFutureMarkSource::CipProxy => self.fair_price(market, as_of),
        }
    }

    /// Calculate live variation margin, or post-trading final variation plus
    /// any outstanding physical delivery invoice PV.
    ///
    /// # Arguments
    ///
    /// * `market` - Market context containing spot and rate inputs.
    /// * `as_of` - Valuation date controlling the contract lifecycle.
    pub fn npv_raw(&self, market: &MarketContext, as_of: Date) -> finstack_quant_core::Result<f64> {
        self.validate()?;
        let signed_base = self.terms.position.sign() * self.terms.contracts * self.terms.multiplier;
        let ref_mark = self.clearing_reference_price();

        // Live phase (no official final settlement mark yet and on/before last trading date).
        if as_of <= self.terms.last_trading_date && self.terms.settlement_price.is_none() {
            let live_mark = self.mark_price(market, as_of)?;
            return Ok(signed_base * (live_mark - ref_mark));
        }

        // Post-trading / final-settlement phase: evaluate unpaid variation margin
        // and (for physical contracts) the booked delivery invoice separately.
        let vm_date = self.effective_vm_payment_date();
        let vm_payable =
            crate::market_inputs::cashflow_payable(self.variation_margin_status, vm_date, as_of)?;
        let delivery_payable = self.settlement_type == SettlementType::Physical
            && crate::market_inputs::cashflow_payable(
                self.delivery_payment_status,
                self.terms.settlement_date,
                as_of,
            )?;

        if !vm_payable && !delivery_payable {
            return Ok(0.0);
        }

        let final_mark = self.terms.settlement_price.ok_or_else(|| {
            finstack_quant_core::Error::Validation(format!(
                "FxFuture {} requires official settlement_price while clearing/delivery obligations remain open",
                self.id
            ))
        })?;

        let mut total_pv = 0.0;
        if vm_payable {
            let vm_cash = signed_base * (final_mark - ref_mark);
            let vm_df = if vm_date == as_of {
                1.0
            } else {
                market
                    .get_discount(self.domestic_discount_curve_id.as_str())?
                    .df_between_dates(as_of, vm_date)?
            };
            total_pv += vm_cash * vm_df;
        }
        if delivery_payable {
            let inputs = collect_fx_forward_inputs(FxForwardRateRequest {
                market,
                as_of,
                maturity: self.terms.settlement_date,
                base_currency: self.base_currency,
                quote_currency: self.quote_currency(),
                domestic_discount_curve_id: &self.domestic_discount_curve_id,
                foreign_discount_curve_id: &self.foreign_discount_curve_id,
                quoted_spot: self.quoted_spot,
                spot_basis: self.spot_basis,
                context: "FxFuture physical delivery",
            })?;
            total_pv +=
                signed_base * (inputs.spot * inputs.df_foreign - final_mark * inputs.df_domestic);
        }
        Ok(total_pv)
    }

    /// Sensitivity to a one-unit move in the quoted FX futures price.
    pub fn futures_price_delta(&self) -> finstack_quant_core::Result<f64> {
        self.terms.point_delta()
    }
}

impl finstack_quant_valuations_core::instruments::Instrument for FxFuture {
    fn cashflow_export_terms(
        &self,
        market: &MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<
        finstack_quant_valuations_core::instruments::cashflow_export::CashflowExportTerms,
    > {
        use finstack_quant_cashflows::CashflowProvider;
        use finstack_quant_valuations_core::instruments::cashflow_export::CashflowExportTerms;

        let schedule = self.cashflow_schedule(market, as_of)?;
        let mut terms = CashflowExportTerms::from_schedule(schedule);
        terms.currency_discount_curves.insert(
            self.quote_currency(),
            self.domestic_discount_curve_id.clone(),
        );
        terms
            .currency_discount_curves
            .insert(self.base_currency, self.foreign_discount_curve_id.clone());
        terms.discount_curve_id = Some(self.domestic_discount_curve_id.clone());
        terms.reporting_currency = Some(self.quote_currency());
        if terms.schedule.get_flows().iter().any(|flow| {
            flow.get_amount().currency() == self.base_currency && flow.get_date() >= as_of
        }) {
            let inputs = collect_fx_forward_inputs(FxForwardRateRequest {
                market,
                as_of,
                maturity: self.terms.settlement_date,
                base_currency: self.base_currency,
                quote_currency: self.quote_currency(),
                domestic_discount_curve_id: &self.domestic_discount_curve_id,
                foreign_discount_curve_id: &self.foreign_discount_curve_id,
                quoted_spot: self.quoted_spot,
                spot_basis: self.spot_basis,
                context: "FxFuture cashflow export",
            })?;
            terms
                .reporting_fx_rates
                .insert(self.base_currency, inputs.spot);
        }
        Ok(terms)
    }

    fn includes_valuation_date_cashflows(&self) -> bool {
        self.variation_margin_status == Some(PaymentDisposition::Pending)
            || self.delivery_payment_status == Some(PaymentDisposition::Pending)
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
        let mark = match self.mark_source {
            FxFutureMarkSource::ObservedMark => self.terms.quoted_price.ok_or_else(|| {
                finstack_quant_core::Error::Validation(format!(
                    "FxFuture {} elected ObservedMark but terms.quoted_price is unset",
                    self.id
                ))
            })?,
            FxFutureMarkSource::CipProxy => {
                let ltd_market = market.condition_from(as_of, self.terms.last_trading_date)?;
                self.fair_price(&ltd_market, self.terms.last_trading_date)?
            }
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

impl finstack_quant_cashflows::CashflowScheduleSource for FxFuture {
    fn raw_cashflow_schedule(
        &self,
        _market: &MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<CashFlowSchedule> {
        self.validate()?;
        if as_of <= self.terms.last_trading_date && self.terms.settlement_price.is_none() {
            return Err(finstack_quant_core::Error::Validation(
                "FxFuture complete contractual cashflow schedule is unavailable while live before final settlement"
                    .into(),
            ));
        }

        let vm_date = self.effective_vm_payment_date();
        let vm_payable =
            crate::market_inputs::cashflow_payable(self.variation_margin_status, vm_date, as_of)?;
        let delivery_payable = self.settlement_type == SettlementType::Physical
            && crate::market_inputs::cashflow_payable(
                self.delivery_payment_status,
                self.terms.settlement_date,
                as_of,
            )?;

        if !vm_payable && !delivery_payable {
            return crate::market_inputs::settled_schedule();
        }

        let final_mark = self.terms.settlement_price.ok_or_else(|| {
            finstack_quant_core::Error::Validation(format!(
                "FxFuture {} requires official settlement_price to export clearing/delivery cashflows",
                self.id
            ))
        })?;
        let signed_base = self.terms.position.sign() * self.terms.contracts * self.terms.multiplier;
        let ref_mark = self.clearing_reference_price();
        let mut flows = Vec::new();

        if vm_payable {
            let vm_cash = signed_base * (final_mark - ref_mark);
            if vm_cash != 0.0 {
                let kind = match self.settlement_type {
                    SettlementType::Cash => CFKind::DerivativeSettlement,
                    SettlementType::Physical => {
                        if vm_cash > 0.0 {
                            CFKind::VariationMarginReceive
                        } else {
                            CFKind::VariationMarginPay
                        }
                    }
                };
                flows.push(
                    CashFlowParams::new(
                        vm_date,
                        None,
                        Money::from_model_value(vm_cash, self.quote_currency())?,
                        kind,
                        0.0,
                        None,
                    )
                    .build()?,
                );
            }
        }

        if delivery_payable {
            let base_cash = Money::from_model_value(signed_base, self.base_currency)?;
            let quote_cash =
                Money::from_model_value(-signed_base * final_mark, self.quote_currency())?;
            for cash in [base_cash, quote_cash] {
                flows.push(
                    CashFlowParams::new(
                        self.terms.settlement_date,
                        None,
                        cash,
                        CFKind::Notional,
                        0.0,
                        None,
                    )
                    .with_principal(cash.checked_neg(), self.terms.settlement_date)
                    .build()?,
                );
            }
        }

        if flows.is_empty() {
            return crate::market_inputs::settled_schedule();
        }
        CashFlowSchedule::from_flows(
            flows,
            None,
            CashFlowMeta::new(CashflowRepresentation::Contractual),
        )
    }
}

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

    #[test]
    fn fx_future_adr_independent_variation_and_physical_delivery_invoice_check() {
        use finstack_quant_cashflows::CashflowScheduleSource;
        use finstack_quant_core::dates::DayCount;

        // Independent numerical check #1 from fx-listed-contracts.md:
        // Three long EUR 125,000 contracts marked at 1.10010 vs applied clearing 1.10000 -> USD 37.50 live variation.
        // After applying 1.10010, final 1.10100 leaves USD 337.50 unpaid variation.
        // Physical invoice: +EUR 375,000 / -USD 412,875.
        // At cash FX 1.102, delivery factors 0.999 (EUR) and 0.998 (USD), unpaid variation DF 0.9995 -> USD 1,124.83125.
        let as_of = date!(2026 - 12 - 14);
        let ltd = date!(2026 - 12 - 14);
        let vm_pay = date!(2026 - 12 - 15);
        let delivery = date!(2026 - 12 - 16);
        let t_vm = DayCount::Act365F
            .year_fraction(as_of, vm_pay, Default::default())
            .expect("t_vm");
        let t_del = DayCount::Act365F
            .year_fraction(as_of, delivery, Default::default())
            .expect("t_del");

        let usd = DiscountCurve::builder("USD-OIS")
            .base_date(as_of)
            .day_count(DayCount::Act365F)
            .knots([(0.0, 1.0), (t_vm, 0.9995), (t_del, 0.998)])
            .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("usd");
        let eur = DiscountCurve::builder("EUR-OIS")
            .base_date(as_of)
            .day_count(DayCount::Act365F)
            .knots([(0.0, 1.0), (t_del, 0.999)])
            .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("eur");
        let market = MarketContext::new()
            .insert(usd)
            .expect("usd")
            .insert(eur)
            .expect("eur");

        // 1. Live observed mark: 3 * 125,000 * (1.10010 - 1.10000) = 37.50 USD.
        let mut live_terms = ListedFutureTerms::new(
            3.0,
            125_000.0,
            Currency::USD,
            1.10000,
            ltd,
            delivery,
            Position::Long,
        )
        .expect("terms");
        live_terms.quoted_price = Some(1.10010);
        let mut live = FxFuture::builder()
            .id(InstrumentId::new("6E-ADR"))
            .base_currency(Currency::EUR)
            .terms(live_terms)
            .mark_source(FxFutureMarkSource::ObservedMark)
            .domestic_discount_curve_id(CurveId::new("USD-OIS"))
            .foreign_discount_curve_id(CurveId::new("EUR-OIS"))
            .quoted_spot(1.102)
            .build()
            .expect("live");
        let live_pv = live.npv_raw(&market, as_of).expect("live pv");
        assert!((live_pv - 37.50).abs() < 1e-10, "live_pv={live_pv}");
        // Live cashflow schedule is unavailable while contingent.
        assert!(live.raw_cashflow_schedule(&market, as_of).is_err());

        // ObservedMark with missing quoted_price must NOT fall back to CIP proxy.
        let mut missing_obs = live.clone();
        missing_obs.terms.quoted_price = None;
        assert!(missing_obs.mark_price(&market, as_of).is_err());

        // 2. Final settlement 1.10100 after applying 1.10010 clearing mark.
        live.applied_clearing_price = Some(1.10010);
        live.terms.settlement_price = Some(1.10100);
        live.variation_margin_payment_date = Some(vm_pay);
        let combined_pv = live.npv_raw(&market, as_of).expect("combined pv");
        assert!(
            (combined_pv - 1_124.831_25).abs() < 1e-9,
            "expected 1124.83125, got {combined_pv}"
        );

        // Cashflow schedule exports unpaid variation margin + physical delivery invoice legs.
        let sched = live
            .raw_cashflow_schedule(&market, as_of)
            .expect("final settlement schedule");
        let flows = sched.get_flows();
        assert_eq!(flows.len(), 3);
        assert_eq!(flows[0].get_kind(), CFKind::VariationMarginReceive);
        assert!((flows[0].get_amount().amount() - 337.50).abs() < 1e-9);
        assert_eq!(flows[1].get_kind(), CFKind::Notional);
        assert_eq!(flows[1].get_amount().currency(), Currency::EUR);
        assert!((flows[1].get_amount().amount() - 375_000.0).abs() < 1e-9);
        assert_eq!(flows[2].get_kind(), CFKind::Notional);
        assert_eq!(flows[2].get_amount().currency(), Currency::USD);
        assert!((flows[2].get_amount().amount() + 412_875.0).abs() < 1e-9);
    }
}
