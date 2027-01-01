//! FX Spot types and implementations.
//!
//! Represents a booked two-leg deliverable FX spot exchange of fixed native
//! base and quote cash amounts on a fixed contractual value date
//! (`FX-DELIVERY-CIP` Clauses 1–6).

use finstack_quant_core::Result;
use finstack_quant_core::cashflow::CFKind;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::{Attributes, CurveId, InstrumentId};
use finstack_quant_valuations_core::impl_instrument_base;
use finstack_quant_valuations_core::instruments::{PaymentDisposition, Position};

fn default_spot_basis_cash() -> crate::market_inputs::FxSpotBasis {
    crate::market_inputs::FxSpotBasis::Cash
}

/// Inputs of [`FxSpot::from_trade_date`].
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FxSpotTradeDateParams {
    /// Unique instrument identifier.
    pub id: InstrumentId,
    /// Base currency (numerator of the pair and notional currency).
    pub base_currency: Currency,
    /// Quote currency (denominator of the pair and PV currency).
    pub quote_currency: Currency,
    /// Trade date from which the fixed settlement date is derived once.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub trade_date: Date,
    /// Positive base-currency notional amount.
    pub notional: Money,
    /// Holder side (`long` receives base / pays quote; `short` pays base / receives quote).
    #[serde(default = "crate::market_inputs::default_position_long")]
    pub position: Position,
    /// Booked outright contract rate (quote per base, strictly positive).
    pub contract_rate: f64,
    /// Contractual spot lag in business days on the joint base/quote calendar.
    pub settlement_days: u32,
    /// Base-currency holiday calendar identifier.
    pub base_calendar_id: String,
    /// Quote-currency holiday calendar identifier.
    pub quote_calendar_id: String,
    /// Optional quote-currency discount curve identifier.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub domestic_discount_curve_id: Option<CurveId>,
    /// Optional base-currency discount curve identifier.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub foreign_discount_curve_id: Option<CurveId>,
}

/// Booked deliverable FX Spot exchange of fixed base and quote cash amounts on
/// a fixed contractual value date.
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
    /// Unique identifier for the FX spot trade.
    pub id: InstrumentId,
    /// Base currency (numerator of the pair and notional currency).
    pub base_currency: Currency,
    /// Quote currency (denominator of the pair and PV currency).
    pub quote_currency: Currency,
    /// Fixed contractual settlement (value) date, preserved across reprices.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub settlement_date: Date,
    /// Positive base-currency notional amount.
    pub notional: Money,
    /// Holder side (`long` receives base / pays quote; `short` pays base / receives quote).
    #[builder(default = crate::market_inputs::default_position_long())]
    #[serde(default = "crate::market_inputs::default_position_long")]
    pub position: Position,
    /// Booked outright contract rate (quote per base, strictly positive finite).
    pub contract_rate: f64,
    /// Optional explicitly rounded booked quote-currency leg magnitude (positive, in `quote_currency`).
    ///
    /// When omitted, the quote leg magnitude is materialized from `notional * contract_rate`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quote_amount: Option<Money>,
    /// Value-date basis of the selected active FX spot quote.
    #[builder(default = default_spot_basis_cash())]
    #[serde(default = "default_spot_basis_cash")]
    pub spot_basis: crate::market_inputs::FxSpotBasis,
    /// Optional market FX spot override (quote per base); `None` reads `FxMatrix`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quoted_spot: Option<f64>,
    /// Optional quote-currency discount curve for PV-ing the quote leg and spot bridge.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub domestic_discount_curve_id: Option<CurveId>,
    /// Optional base-currency discount curve for PV-ing the base leg and spot bridge.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub foreign_discount_curve_id: Option<CurveId>,
    /// Explicit settlement disposition on or after `settlement_date`.
    ///
    /// Ordinary clean-close valuation (`None`) excludes same-day cash. Set
    /// `Some(PaymentDisposition::Pending)` for an explicitly entitled same-day cut.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub payment_status: Option<PaymentDisposition>,
    /// Optional base currency calendar metadata.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_calendar_id: Option<finstack_quant_core::types::CalendarId>,
    /// Optional quote currency calendar metadata.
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
    /// Attributes for scenario selection and tagging.
    #[builder(default)]
    #[serde(default)]
    pub attributes: Attributes,
}

finstack_quant_valuations_core::validate_on_deserialize!(FxSpot);

impl FxSpot {
    /// Construct a booked FX spot trade by rolling `trade_date` once on the joint
    /// base/quote calendar and fixing the resulting `settlement_date`.
    ///
    /// # Arguments
    ///
    /// * `params` - Trade date, lag, joint calendars, pair, notional, side, and booked rate.
    pub fn from_trade_date(params: FxSpotTradeDateParams) -> Result<Self> {
        let FxSpotTradeDateParams {
            id,
            base_currency,
            quote_currency,
            trade_date,
            notional,
            position,
            contract_rate,
            settlement_days,
            base_calendar_id,
            quote_calendar_id,
            domestic_discount_curve_id,
            foreign_discount_curve_id,
        } = params;
        let calendar = crate::market_inputs::joint_calendar(&base_calendar_id, &quote_calendar_id)?;
        let settlement_date =
            crate::market_inputs::spot_date_from_lag(trade_date, settlement_days, calendar)?;
        Self::builder()
            .id(id)
            .base_currency(base_currency)
            .quote_currency(quote_currency)
            .settlement_date(settlement_date)
            .notional(notional)
            .position(position)
            .contract_rate(contract_rate)
            .spot_basis(crate::market_inputs::FxSpotBasis::ValueDate {
                date: settlement_date,
            })
            .domestic_discount_curve_id_opt(domestic_discount_curve_id)
            .foreign_discount_curve_id_opt(foreign_discount_curve_id)
            .base_calendar_id_opt(Some(base_calendar_id.into()))
            .quote_calendar_id_opt(Some(quote_calendar_id.into()))
            .build()
    }

    /// Return the fixed booked settlement date.
    #[inline]
    pub fn effective_settlement_date(&self) -> Date {
        self.settlement_date
    }

    /// Signed base-currency and quote-currency booked cash amounts.
    fn booked_legs(&self) -> Result<(Money, Money)> {
        let sign = self.position.sign();
        let base_leg = Money::from_model_value(sign * self.notional.amount(), self.base_currency)?;
        let quote_mag = match self.quote_amount {
            Some(q) => q.amount(),
            None => self.notional.amount() * self.contract_rate,
        };
        let quote_leg = Money::from_model_value(-sign * quote_mag, self.quote_currency)?;
        Ok((base_leg, quote_leg))
    }

    /// Resolve cash-equivalent FX rate `X_V` and leg discount factors `(cash_fx, df_dom, df_for)`.
    fn resolve_valuation_factors(
        &self,
        market: &MarketContext,
        as_of: Date,
    ) -> Result<(f64, f64, f64)> {
        let raw_spot = crate::market_inputs::resolve_fx_matrix_spot(
            market,
            self.base_currency,
            self.quote_currency,
            as_of,
            self.quoted_spot,
            None,
        )?;
        finstack_quant_core::validation::validate_f64_positive(raw_spot, "FxSpot market spot")?;

        let dom_curve = self
            .domestic_discount_curve_id
            .as_ref()
            .map(|id| market.get_discount(id.as_str()))
            .transpose()?;
        let for_curve = self
            .foreign_discount_curve_id
            .as_ref()
            .map(|id| market.get_discount(id.as_str()))
            .transpose()?;

        let cash_fx = match self.spot_basis {
            crate::market_inputs::FxSpotBasis::Cash => raw_spot,
            crate::market_inputs::FxSpotBasis::ValueDate { date } if date == as_of => raw_spot,
            crate::market_inputs::FxSpotBasis::ValueDate { .. } => {
                let (Some(dom), Some(for_c)) = (dom_curve.as_ref(), for_curve.as_ref()) else {
                    return Err(finstack_quant_core::Error::Validation(format!(
                        "FxSpot {} with ValueDate spot_basis requires both domestic_discount_curve_id and foreign_discount_curve_id",
                        self.id
                    )));
                };
                self.spot_basis
                    .cash_rate(raw_spot, dom.as_ref(), for_c.as_ref(), as_of)?
                    .0
            }
        };

        let df_dom = if self.settlement_date == as_of {
            1.0
        } else {
            match dom_curve.as_ref() {
                Some(c) => c.df_between_dates(as_of, self.settlement_date)?,
                None => 1.0,
            }
        };
        let df_for = if self.settlement_date == as_of {
            1.0
        } else {
            match for_curve.as_ref() {
                Some(c) => c.df_between_dates(as_of, self.settlement_date)?,
                None => 1.0,
            }
        };
        Ok((cash_fx, df_dom, df_for))
    }

    fn validate_economics(&self) -> Result<()> {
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
        finstack_quant_core::validation::validate_money_gt(
            self.notional,
            0.into(),
            "FxSpot notional",
        )?;
        finstack_quant_core::validation::validate_f64_positive(
            self.contract_rate,
            "FxSpot contract_rate",
        )?;
        if let Some(q) = self.quote_amount {
            if q.currency() != self.quote_currency {
                return Err(finstack_quant_core::Error::CurrencyMismatch {
                    expected: self.quote_currency,
                    actual: q.currency(),
                });
            }
            finstack_quant_core::validation::validate_money_gt(q, 0.into(), "FxSpot quote_amount")?;
        }
        if let Some(rate) = self.quoted_spot {
            finstack_quant_core::validation::validate_f64_positive(rate, "FxSpot quoted_spot")?;
        }
        Ok(())
    }

    /// Create a representative EUR/USD booked FX spot trade with 1M EUR notional.
    pub fn example() -> Result<Self> {
        Self::builder()
            .id(InstrumentId::new("EURUSD"))
            .base_currency(Currency::EUR)
            .quote_currency(Currency::USD)
            .settlement_date(time::macros::date!(2025 - 01 - 17))
            .notional(Money::from((1_000_000_i64, Currency::EUR)))
            .position(Position::Long)
            .contract_rate(1.10)
            .quoted_spot_opt(Some(1.10))
            .base_calendar_id_opt(Some("target2".into()))
            .quote_calendar_id_opt(Some("usny".into()))
            .build()
    }
}

impl finstack_quant_valuations_core::instruments::Instrument for FxSpot {
    fn cashflow_discount_curve(&self) -> Option<&CurveId> {
        self.domestic_discount_curve_id.as_ref()
    }

    fn includes_valuation_date_cashflows(&self) -> bool {
        self.payment_status == Some(PaymentDisposition::Pending)
    }

    fn cashflow_export_terms(
        &self,
        market: &MarketContext,
        as_of: Date,
    ) -> Result<finstack_quant_valuations_core::instruments::cashflow_export::CashflowExportTerms>
    {
        let mut terms = finstack_quant_valuations_core::instruments::cashflow_export::CashflowExportTerms::from_schedule(
            finstack_quant_cashflows::CashflowProvider::cashflow_schedule(self, market, as_of)?,
        );
        if let Some(for_id) = &self.foreign_discount_curve_id {
            terms
                .currency_discount_curves
                .insert(self.base_currency, for_id.clone());
        }
        if let Some(dom_id) = &self.domestic_discount_curve_id {
            terms
                .currency_discount_curves
                .insert(self.quote_currency, dom_id.clone());
            terms.discount_curve_id = Some(dom_id.clone());
        }
        terms.reporting_currency = Some(self.quote_currency);
        if !terms.schedule.get_flows().is_empty() {
            let (cash_fx, ..) = self.resolve_valuation_factors(market, as_of)?;
            terms.reporting_fx_rates.insert(self.base_currency, cash_fx);
        }
        Ok(terms)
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
    ) -> Result<finstack_quant_valuations_core::instruments::MarketDependencies> {
        let mut deps = finstack_quant_valuations_core::instruments::MarketDependencies::new();
        if let Some(discount_curve) = &self.domestic_discount_curve_id {
            deps.add_discount_curve(discount_curve.clone());
        }
        if let Some(foreign_curve) = &self.foreign_discount_curve_id {
            deps.add_discount_curve(foreign_curve.clone());
        }
        deps.add_fx_pair(self.base_currency, self.quote_currency);
        Ok(deps)
    }

    fn fx_exposure(&self) -> Option<(Currency, Currency)> {
        Some((self.base_currency, self.quote_currency))
    }

    fn valuation_details(
        &self,
        market: &MarketContext,
        as_of: Date,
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
    fn base_value(&self, market: &MarketContext, as_of: Date) -> Result<Money> {
        let (pv, ccy) = self.base_value_raw_with_currency(market, as_of)?;
        Money::from_model_value(pv, ccy)
    }

    fn base_value_raw_with_currency(
        &self,
        market: &MarketContext,
        as_of: Date,
    ) -> Result<(f64, Currency)> {
        self.validate_economics()?;
        if !crate::market_inputs::cashflow_payable(
            self.payment_status,
            self.settlement_date,
            as_of,
        )? {
            return Ok((0.0, self.quote_currency));
        }
        let (base_leg, quote_leg) = self.booked_legs()?;
        let (cash_fx, df_dom, df_for) = self.resolve_valuation_factors(market, as_of)?;
        let pv = base_leg.amount() * df_for * cash_fx + quote_leg.amount() * df_dom;
        Ok((pv, self.quote_currency))
    }

    finstack_quant_valuations_core::impl_focused_pricing_overrides!();
}

impl finstack_quant_cashflows::CashflowScheduleSource for FxSpot {
    fn notional(&self) -> Result<Option<Money>> {
        Ok(Some(self.notional))
    }

    fn raw_cashflow_schedule(
        &self,
        _curves: &MarketContext,
        as_of: Date,
    ) -> Result<finstack_quant_cashflows::builder::CashFlowSchedule> {
        self.validate_economics()?;
        if !crate::market_inputs::cashflow_payable(
            self.payment_status,
            self.settlement_date,
            as_of,
        )? {
            return crate::market_inputs::settled_schedule();
        }
        let (base_leg, quote_leg) = self.booked_legs()?;
        let schedule = finstack_quant_cashflows::builder::CashFlowSchedule::from_flows(
            [base_leg, quote_leg]
                .into_iter()
                .map(|cash| {
                    finstack_quant_core::cashflow::CashFlowParams::new(
                        self.settlement_date,
                        None,
                        cash,
                        CFKind::Notional,
                        0.0,
                        None,
                    )
                    .with_principal(cash.checked_neg(), self.settlement_date)
                    .build()
                })
                .collect::<Result<Vec<_>>>()?,
            None,
            finstack_quant_cashflows::builder::CashFlowMeta::new(
                finstack_quant_cashflows::builder::CashflowRepresentation::Contractual,
            ),
        )?;
        Ok(schedule)
    }
}
