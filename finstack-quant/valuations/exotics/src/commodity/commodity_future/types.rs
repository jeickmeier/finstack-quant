//! Linear futures on a directly observable or averaged price.

use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::Attributes;
use finstack_quant_core::types::{CurveId, InstrumentId};
use finstack_quant_valuations_core::impl_instrument_base;
use finstack_quant_valuations_core::instruments::pricing::observations::hold_observations;
use finstack_quant_valuations_core::instruments::{
    ListedFutureSettlement, ListedFutureTerms, PaymentDisposition,
};

/// Explicit live mark election for a listed commodity future.
#[derive(
    Clone,
    Copy,
    Debug,
    Default,
    PartialEq,
    Eq,
    serde::Serialize,
    serde::Deserialize,
    schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum CommodityFutureMarkBasis {
    /// Use an explicit observed exchange quote (`terms.quoted_price`); live
    /// valuation errors when absent and curve delta is zero.
    ObservedMark,
    /// Use deterministic price-curve projection (`fair_price`), omitting
    /// daily-margin convexity.
    #[default]
    CurveProjection,
}

/// Final-settlement price fixing rule for a linear commodity future: which
/// observations set the official settlement price and how they are averaged.
/// The cash/physical delivery method lives in `terms.settlement`.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum CommodityFutureFixing {
    /// One official observation at the supplied date.
    Single {
        /// Date whose forward or realized price determines final settlement.
        #[schemars(with = "finstack_quant_core::wire::DateWire")]
        observation_date: Date,
        /// Official observed price once the observation date has passed.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        realized_price: Option<f64>,
    },
    /// Equal-weight arithmetic average over explicit exchange observation dates.
    ArithmeticAverage {
        /// Ordered, unique exchange observation dates.
        #[schemars(with = "Vec<finstack_quant_core::wire::DateWire>")]
        fixing_dates: Vec<Date>,
        /// Official prices already fixed, keyed by observation date.
        #[serde(default)]
        #[schemars(with = "Vec<(finstack_quant_core::wire::DateWire, f64)>")]
        past_fixings: Vec<(Date, f64)>,
    },
}

/// Exchange-listed future whose settlement is one price or an average of prices.
///
/// This covers linear commodity and price-index futures, including monthly
/// average-settled contracts such as iron ore, energy, and freight futures.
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
pub struct CommodityFuture {
    /// Unique instrument identifier.
    pub id: InstrumentId,
    /// Exchange symbol or underlying label.
    pub underlying_ticker: String,
    /// Standard listed position and lifecycle terms.
    pub terms: ListedFutureTerms,
    /// Commodity forward `PriceCurve` used for projected observations.
    pub forward_curve_id: CurveId,
    /// Final-settlement price fixing rule (single observation or average).
    pub fixing: CommodityFutureFixing,
    /// Explicit live valuation mark election (observed exchange mark vs curve projection).
    #[builder(default)]
    #[serde(default)]
    pub mark_basis: CommodityFutureMarkBasis,
    /// Optional discount curve used to value unpaid post-trading variation margin
    /// prior to `terms.settlement_date`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub discount_curve_id: Option<CurveId>,
    /// Recorded disposition of final variation-margin cash once trading ends.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub variation_margin_status: Option<PaymentDisposition>,
    /// True once physical commodity delivery has been fulfilled for a
    /// physically settled future.
    #[builder(default)]
    #[serde(default)]
    pub delivery_fulfilled: bool,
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

finstack_quant_valuations_core::validate_on_deserialize!(
    CommodityFuture,
    CommodityFuture::validate
);

impl CommodityFuture {
    /// Validate settlement dates, fixings, and listed terms.
    pub fn validate(&self) -> finstack_quant_core::Result<()> {
        self.terms.validate()?;
        if self.underlying_ticker.trim().is_empty() {
            return Err(finstack_quant_core::Error::Validation(
                "CommodityFuture underlying_ticker must not be empty".to_string(),
            ));
        }
        if self.mark_basis == CommodityFutureMarkBasis::CurveProjection
            && self.terms.quoted_price.is_some()
        {
            return Err(finstack_quant_core::Error::Validation(format!(
                "CommodityFuture '{}' elects curve_projection but supplies quoted_price; elect observed_mark to use a live exchange quote",
                self.id
            )));
        }
        if self.delivery_fulfilled
            && !matches!(
                self.terms.settlement,
                ListedFutureSettlement::Physical { .. }
            )
        {
            return Err(finstack_quant_core::Error::Validation(format!(
                "CommodityFuture '{}' delivery_fulfilled applies only to physical settlement",
                self.id
            )));
        }
        match &self.fixing {
            CommodityFutureFixing::Single {
                observation_date,
                realized_price,
            } => {
                if *observation_date > self.terms.settlement_date {
                    return Err(finstack_quant_core::Error::Validation(format!(
                        "CommodityFuture observation_date {observation_date} must not be after settlement_date {}",
                        self.terms.settlement_date
                    )));
                }
                if realized_price.is_some_and(|price| !price.is_finite()) {
                    return Err(finstack_quant_core::Error::Validation(
                        "CommodityFuture realized_price must be finite when supplied".to_string(),
                    ));
                }
            }
            CommodityFutureFixing::ArithmeticAverage {
                fixing_dates,
                past_fixings,
            } => {
                if fixing_dates.is_empty() {
                    return Err(finstack_quant_core::Error::Validation(
                        "CommodityFuture arithmetic average requires at least one fixing date"
                            .to_string(),
                    ));
                }
                if fixing_dates.windows(2).any(|pair| pair[0] >= pair[1]) {
                    return Err(finstack_quant_core::Error::Validation(
                        "CommodityFuture fixing_dates must be strictly increasing and unique"
                            .to_string(),
                    ));
                }
                if fixing_dates
                    .last()
                    .is_some_and(|date| *date > self.terms.settlement_date)
                {
                    return Err(finstack_quant_core::Error::Validation(
                        "CommodityFuture fixing_dates must not extend past settlement_date"
                            .to_string(),
                    ));
                }
                for (date, price) in past_fixings {
                    if !fixing_dates.contains(date) || !price.is_finite() {
                        return Err(finstack_quant_core::Error::Validation(format!(
                            "CommodityFuture past fixing ({date}, {price}) must be finite and match a fixing date"
                        )));
                    }
                }
                let mut past_dates = past_fixings
                    .iter()
                    .map(|(date, _)| *date)
                    .collect::<Vec<_>>();
                past_dates.sort_unstable();
                if past_dates.windows(2).any(|pair| pair[0] == pair[1]) {
                    return Err(finstack_quant_core::Error::Validation(
                        "CommodityFuture realized fixings must have unique dates".to_string(),
                    ));
                }
            }
        }
        Ok(())
    }

    /// Create a canonical monthly average-settled commodity future.
    pub fn example() -> finstack_quant_core::Result<Self> {
        use finstack_quant_core::currency::Currency;
        use finstack_quant_valuations_core::instruments::Position;
        use time::macros::date;

        Self::builder()
            .id(InstrumentId::new("SGX-IRON-ORE-DEC26"))
            .underlying_ticker("TSI-62-FE".to_string())
            .terms(ListedFutureTerms::new(
                10.0,
                100.0,
                Currency::USD,
                105.25,
                date!(2026 - 12 - 31),
                date!(2027 - 01 - 04),
                Position::Long,
            )?)
            .forward_curve_id(CurveId::new("IRON-ORE-FORWARD"))
            .fixing(CommodityFutureFixing::ArithmeticAverage {
                fixing_dates: vec![
                    date!(2026 - 12 - 29),
                    date!(2026 - 12 - 30),
                    date!(2026 - 12 - 31),
                ],
                past_fixings: Vec::new(),
            })
            .attributes(Attributes::new())
            .build()
    }

    /// Calculate the model final-settlement price from realized and projected observations.
    ///
    /// Uses [`MarketContext::get_information_date`] as the fixing publication cut:
    /// observations strictly before `known` must be realized, observations on `known`
    /// hold a published fixing when supplied and otherwise project, and observations
    /// strictly after `known` project from the price curve.
    ///
    /// # Arguments
    ///
    /// * `market` - Market context containing the configured price curve and information date.
    /// * `as_of` - Valuation date anchoring the information-date fixing cut.
    pub fn fair_price(
        &self,
        market: &MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<f64> {
        self.validate()?;
        let known = market.get_information_date(as_of);
        match &self.fixing {
            CommodityFutureFixing::Single {
                observation_date,
                realized_price,
            } => {
                if *observation_date < known {
                    realized_price.ok_or_else(|| {
                        finstack_quant_core::Error::Validation(format!(
                            "CommodityFuture '{}' requires realized_price for observation {} before information date {}",
                            self.id, observation_date, known
                        ))
                    })
                } else if *observation_date == known
                    && let Some(fixed) = realized_price
                {
                    Ok(*fixed)
                } else {
                    market
                        .get_price_curve(self.forward_curve_id.as_str())?
                        .price_on_date(*observation_date)
                }
            }
            CommodityFutureFixing::ArithmeticAverage {
                fixing_dates,
                past_fixings,
            } => {
                let needs_curve = fixing_dates.iter().any(|date| {
                    *date > known
                        || (*date == known && !past_fixings.iter().any(|(d, _)| d == date))
                });
                let curve = if needs_curve {
                    Some(market.get_price_curve(self.forward_curve_id.as_str())?)
                } else {
                    None
                };
                let mut sum = finstack_quant_core::math::summation::NeumaierAccumulator::new();
                for fixing_date in fixing_dates {
                    let realized = past_fixings
                        .iter()
                        .find_map(|(date, price)| (date == fixing_date).then_some(*price));
                    let price = if *fixing_date < known {
                        realized.ok_or_else(|| {
                            finstack_quant_core::Error::Validation(format!(
                                "CommodityFuture '{}' requires past fixing for {} before information date {}",
                                self.id, fixing_date, known
                            ))
                        })?
                    } else if *fixing_date == known
                        && let Some(fixed) = realized
                    {
                        fixed
                    } else {
                        curve
                            .as_ref()
                            .ok_or_else(|| {
                                finstack_quant_core::Error::Validation(
                                    "CommodityFuture projected fixing requires price curve"
                                        .to_string(),
                                )
                            })?
                            .price_on_date(*fixing_date)?
                    };
                    sum.add(price)?;
                }
                Ok(sum.get_total()? / fixing_dates.len() as f64)
            }
        }
    }

    /// Resolve the live quote, model mark, or official final settlement price
    /// according to [`Self::mark_basis`].
    ///
    /// # Arguments
    ///
    /// * `market` - Market context containing the configured price curve when a live model mark is needed.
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
                    "listed future '{}' requires settlement_price after last_trading_date {}",
                    self.id, self.terms.last_trading_date
                ))
            });
        }
        match self.mark_basis {
            CommodityFutureMarkBasis::ObservedMark => self.terms.quoted_price.ok_or_else(|| {
                finstack_quant_core::Error::Validation(format!(
                    "CommodityFuture '{}' elects observed_mark and requires terms.quoted_price while live",
                    self.id
                ))
            }),
            CommodityFutureMarkBasis::CurveProjection => self.fair_price(market, as_of),
        }
    }

    fn variation_margin_payable(&self, as_of: Date) -> finstack_quant_core::Result<bool> {
        if self.variation_margin_status.is_some() {
            PaymentDisposition::payable(
                self.variation_margin_status,
                self.terms.settlement_date,
                as_of,
            )
        } else {
            Ok(as_of <= self.terms.settlement_date)
        }
    }

    /// Calculate variation-margin P&L versus the reference fill or last applied
    /// clearing mark.
    ///
    /// Live variation (`as_of <= last_trading_date`) is undiscounted. Unpaid
    /// post-trading variation margin (`last_trading_date < as_of <= settlement_date`)
    /// is discounted to `terms.settlement_date` when `discount_curve_id` is
    /// configured (same-day unpaid cash uses factor `1.0`).
    ///
    /// # Arguments
    ///
    /// * `market` - Market context containing the configured price curve and optional discount curve.
    /// * `as_of` - Valuation date controlling projected versus realized observations and clearing state.
    pub fn npv_raw(&self, market: &MarketContext, as_of: Date) -> finstack_quant_core::Result<f64> {
        self.validate()?;
        if as_of <= self.terms.last_trading_date {
            let mark = self.mark_price(market, as_of)?;
            return self.terms.mark_to_market(mark);
        }
        if !self.variation_margin_payable(as_of)? {
            return Ok(0.0);
        }
        let mark = self.mark_price(market, as_of)?;
        let vm = self.terms.mark_to_market(mark)?;
        if as_of == self.terms.settlement_date {
            return Ok(vm);
        }
        let df = match self.discount_curve_id.as_ref() {
            Some(curve_id) => market
                .get_discount(curve_id.as_str())?
                .df_between_dates(as_of, self.terms.settlement_date)?,
            None => 1.0,
        };
        Ok(vm * df)
    }

    /// Live point delta: signed cash per live futures price point for either
    /// mark route (`ObservedMark` or `CurveProjection`). Returns `0.0` once
    /// trading ends and the official final mark locks variation margin.
    ///
    /// # Arguments
    ///
    /// * `as_of` - Valuation date controlling live versus post-trading state.
    pub fn point_delta(&self, as_of: Date) -> finstack_quant_core::Result<f64> {
        self.validate()?;
        if as_of > self.terms.last_trading_date {
            if self.variation_margin_payable(as_of)? {
                let _ = self.terms.get_observed_mark(self.id.as_str(), as_of)?;
            }
            return Ok(0.0);
        }
        self.terms.point_delta()
    }

    /// Sensitivity to a parallel one-unit increase in every projected price observation.
    ///
    /// Realized observations carry no curve risk. For an arithmetic average,
    /// each remaining projected observation (determined via
    /// [`MarketContext::get_information_date`]) contributes its equal settlement
    /// weight. Electing [`CommodityFutureMarkBasis::ObservedMark`] or passing
    /// `last_trading_date` ends curve sensitivity (`0.0`). Missing required
    /// official settlement still returns a validation error while unpaid.
    ///
    /// # Arguments
    ///
    /// * `market` - Market context supplying the information-date fixing cut.
    /// * `as_of` - Valuation date anchoring the information-date cut and live versus post-trading lifecycle.
    pub fn price_curve_delta(
        &self,
        market: &MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<f64> {
        self.validate()?;
        if as_of > self.terms.last_trading_date {
            if self.variation_margin_payable(as_of)? {
                let _ = self.terms.get_observed_mark(self.id.as_str(), as_of)?;
            }
            return Ok(0.0);
        }
        if self.mark_basis == CommodityFutureMarkBasis::ObservedMark {
            let _ = self.terms.quoted_price.ok_or_else(|| {
                finstack_quant_core::Error::Validation(format!(
                    "CommodityFuture '{}' elects observed_mark and requires terms.quoted_price while live",
                    self.id
                ))
            })?;
            return Ok(0.0);
        }
        let known = market.get_information_date(as_of);
        let projected_weight = match &self.fixing {
            CommodityFutureFixing::Single {
                observation_date,
                realized_price,
            } => f64::from(
                *observation_date > known
                    || (*observation_date == known && realized_price.is_none()),
            ),
            CommodityFutureFixing::ArithmeticAverage {
                fixing_dates,
                past_fixings,
            } => {
                fixing_dates
                    .iter()
                    .filter(|date| {
                        **date > known
                            || (**date == known && !past_fixings.iter().any(|(d, _)| d == *date))
                    })
                    .count() as f64
                    / fixing_dates.len() as f64
            }
        };
        Ok(self.terms.point_delta()? * projected_weight)
    }
}

impl finstack_quant_valuations_core::instruments::Instrument for CommodityFuture {
    fn cashflow_discount_curve(&self) -> Option<&finstack_quant_core::types::CurveId> {
        self.discount_curve_id.as_ref()
    }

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
        if let Some(curve_id) = &self.discount_curve_id {
            terms.discount_curve_id = Some(curve_id.clone());
        } else {
            terms.undiscounted = true;
        }
        Ok(terms)
    }

    fn includes_valuation_date_cashflows(&self) -> bool {
        self.variation_margin_status != Some(PaymentDisposition::Discharged)
    }
    impl_instrument_base!(
        finstack_quant_valuations_core::pricer::InstrumentType::CommodityFuture,
        crate::EXOTICS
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
        dependencies.add_forward_curve(self.forward_curve_id.clone());
        if let Some(discount_curve_id) = &self.discount_curve_id {
            dependencies.add_discount_curve(discount_curve_id.clone());
        }
        Ok(dependencies)
    }

    #[tracing::instrument(
        name = "commodity_future.base_value",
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
        Money::from_model_value(self.npv_raw(market, as_of)?, self.terms.currency)
    }

    fn base_value_raw_with_currency(
        &self,
        market: &MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<(f64, finstack_quant_core::currency::Currency)> {
        Ok((self.npv_raw(market, as_of)?, self.terms.currency))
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
        let mut observed = self.clone();
        let mut changed = false;
        let level = |date: Date| {
            market
                .get_price_curve(self.forward_curve_id.as_str())?
                .price_on_date(date)
        };
        match &mut observed.fixing {
            CommodityFutureFixing::Single {
                observation_date,
                realized_price,
            } => {
                let known = realized_price.is_some() && *observation_date <= as_of;
                if !known && *observation_date >= as_of && *observation_date < rolled_date {
                    *realized_price = Some(level(*observation_date)?);
                    changed = true;
                }
            }
            CommodityFutureFixing::ArithmeticAverage {
                fixing_dates,
                past_fixings,
            } => {
                let crossed = fixing_dates
                    .iter()
                    .copied()
                    .filter(|date| *date >= as_of && *date < rolled_date);
                changed |= hold_observations(past_fixings, crossed, as_of, level)?;
            }
        }
        if as_of <= observed.terms.last_trading_date
            && rolled_date > observed.terms.last_trading_date
            && rolled_date <= observed.terms.settlement_date
        {
            let mark = observed.mark_price(market, observed.terms.last_trading_date)?;
            observed.terms.settlement_price = Some(mark);
            changed = true;
        }
        Ok(changed.then(|| {
            Box::new(observed) as Box<dyn finstack_quant_valuations_core::instruments::Instrument>
        }))
    }

    finstack_quant_valuations_core::impl_focused_pricing_overrides!();
}

impl finstack_quant_cashflows::CashflowScheduleSource for CommodityFuture {
    fn raw_cashflow_schedule(
        &self,
        _market: &MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<finstack_quant_cashflows::builder::CashFlowSchedule> {
        use finstack_quant_cashflows::builder::{
            CashFlowMeta, CashFlowSchedule, CashflowRepresentation,
        };
        use finstack_quant_core::cashflow::{CFKind, CashFlowParams};

        self.validate()?;
        let empty = || {
            CashFlowSchedule::from_flows(
                Vec::new(),
                None,
                CashFlowMeta::new(CashflowRepresentation::NoResidual),
            )
        };
        if as_of <= self.terms.last_trading_date {
            return Err(finstack_quant_core::Error::Validation(format!(
                "CommodityFuture '{}' complete contractual cashflow schedule is unavailable while trading is live",
                self.id
            )));
        }
        let vm_payable = self.variation_margin_payable(as_of)?;
        if matches!(
            self.terms.settlement,
            ListedFutureSettlement::Physical { .. }
        ) && !self.delivery_fulfilled
        {
            if !vm_payable {
                return empty();
            }
            return Err(finstack_quant_core::Error::Validation(format!(
                "CommodityFuture '{}' physical delivery cannot be represented as a cash-only schedule while commodity delivery is outstanding",
                self.id
            )));
        }
        if !vm_payable {
            return empty();
        }
        let settlement_price = self.terms.settlement_price.ok_or_else(|| {
            finstack_quant_core::Error::Validation(format!(
                "listed future '{}' requires settlement_price after last_trading_date {}",
                self.id, self.terms.last_trading_date
            ))
        })?;
        let vm_amount = self.terms.mark_to_market(settlement_price)?;
        if vm_amount == 0.0 {
            return empty();
        }
        let kind = if vm_amount > 0.0 {
            CFKind::VariationMarginReceive
        } else {
            CFKind::VariationMarginPay
        };
        let cash = Money::from_model_value(vm_amount, self.terms.currency)?;
        CashFlowSchedule::from_flows(
            vec![
                CashFlowParams::new(self.terms.settlement_date, None, cash, kind, 0.0, None)
                    .build()?,
            ],
            None,
            CashFlowMeta::new(CashflowRepresentation::Contractual),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::market_data::term_structures::PriceCurve;
    use finstack_quant_valuations_core::instruments::Position;
    use time::macros::date;

    fn average_future(past_fixings: Vec<(Date, f64)>) -> CommodityFuture {
        CommodityFuture::builder()
            .id(InstrumentId::new("AVG"))
            .underlying_ticker("INDEX".to_string())
            .terms(
                ListedFutureTerms::new(
                    2.0,
                    100.0,
                    Currency::USD,
                    90.0,
                    date!(2026 - 01 - 05),
                    date!(2026 - 01 - 06),
                    Position::Long,
                )
                .expect("valid terms"),
            )
            .forward_curve_id(CurveId::new("INDEX-FWD"))
            .fixing(CommodityFutureFixing::ArithmeticAverage {
                fixing_dates: vec![
                    date!(2026 - 01 - 02),
                    date!(2026 - 01 - 05),
                    date!(2026 - 01 - 06),
                ],
                past_fixings,
            })
            .attributes(Attributes::new())
            .build()
            .expect("valid future")
    }

    fn flat_market() -> MarketContext {
        let curve = PriceCurve::builder("INDEX-FWD")
            .kind(finstack_quant_core::market_data::term_structures::PriceCurveKind::Price)
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .interp(finstack_quant_core::math::interp::InterpStyle::Linear)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Flat)
            .base_date(date!(2026 - 01 - 01))
            .knots([(0.0, 100.0), (1.0, 100.0)])
            .build()
            .expect("valid price curve");
        MarketContext::new()
            .insert(curve)
            .expect("insert market curve")
    }

    #[test]
    fn average_settlement_combines_realized_and_projected_prices() {
        let future = average_future(vec![(date!(2026 - 01 - 02), 80.0)]);
        let as_of = date!(2026 - 01 - 05);
        let market = flat_market();
        let settlement = future.fair_price(&market, as_of).expect("settlement");
        assert!((settlement - 93.33333333333333).abs() < 1.0e-12);
        assert!(
            (future.price_curve_delta(&market, as_of).expect("delta") - 133.33333333333334).abs()
                < 1.0e-12
        );
    }

    #[test]
    fn missing_realized_average_fixing_is_rejected() {
        let future = average_future(Vec::new());
        let error = future
            .fair_price(&flat_market(), date!(2026 - 01 - 05))
            .expect_err("missing fixing must fail");
        assert!(error.to_string().contains("2026-01-02"));
    }

    #[test]
    fn fully_realized_average_does_not_require_price_curve() {
        let future = average_future(vec![
            (date!(2026 - 01 - 02), 80.0),
            (date!(2026 - 01 - 05), 90.0),
            (date!(2026 - 01 - 06), 100.0),
        ]);
        let settlement = future
            .fair_price(&MarketContext::new(), date!(2026 - 01 - 07))
            .expect("fully realized settlement");
        assert_eq!(settlement, 90.0);
    }

    #[test]
    fn commodity_future_curve_delta_tracks_the_selected_mark() {
        let market = flat_market();
        let mut future = average_future(vec![(date!(2026 - 01 - 02), 80.0)]);
        // A single realized fixing leaves two-thirds of the 200-unit trade
        // exposed. The final settlement or a quoted mark fixes the value.
        future.terms.settlement_price = Some(115.0);
        for (position, basis, quote, expected_delta, expected_point, live_pv, settled_pv) in [
            (
                Position::Long,
                CommodityFutureMarkBasis::CurveProjection,
                None,
                133.33333333333334,
                200.0,
                666.6666666666666,
                5000.0,
            ),
            (
                Position::Short,
                CommodityFutureMarkBasis::CurveProjection,
                None,
                -133.33333333333334,
                -200.0,
                -666.6666666666666,
                -5000.0,
            ),
            (
                Position::Long,
                CommodityFutureMarkBasis::ObservedMark,
                Some(110.0),
                0.0,
                200.0,
                4000.0,
                5000.0,
            ),
            (
                Position::Short,
                CommodityFutureMarkBasis::ObservedMark,
                Some(110.0),
                0.0,
                -200.0,
                -4000.0,
                -5000.0,
            ),
        ] {
            future.terms.position = position;
            future.mark_basis = basis;
            future.terms.quoted_price = quote;
            for (day, curve_delta, pt_delta, pv) in [
                (
                    date!(2026 - 01 - 05),
                    expected_delta,
                    expected_point,
                    live_pv,
                ),
                (date!(2026 - 01 - 06), 0.0, 0.0, settled_pv),
                (date!(2026 - 01 - 07), 0.0, 0.0, 0.0),
            ] {
                assert!(
                    (future.price_curve_delta(&market, day).expect("curve delta") - curve_delta)
                        .abs()
                        < 1e-12
                );
                assert!((future.point_delta(day).expect("point delta") - pt_delta).abs() < 1e-12);
                let value = future.npv_raw(&market, day).expect("future value");
                assert!((value - pv).abs() < 1e-8, "{day}: {value}");
            }
        }
        future.terms.settlement_price = None;
        assert!(
            future
                .price_curve_delta(&market, date!(2026 - 01 - 06))
                .is_err()
        );
        assert!(future.npv_raw(&market, date!(2026 - 01 - 06)).is_err());
    }

    #[test]
    fn commodity_future_information_date_variation_margin_and_physical_export() {
        use finstack_quant_cashflows::CashflowScheduleSource;
        use finstack_quant_cashflows::builder::CashflowRepresentation;
        use finstack_quant_core::cashflow::CFKind;
        use finstack_quant_core::market_data::term_structures::DiscountCurve;

        // COMMODITY-DELIVERY-LISTED independent calculation:
        // Three long 1,000-barrel futures with equal slots -10, 70, 75;
        // only the first fixed; mark = 45; fill = 42 -> live VM = 9,000,
        // point delta = 3,000, curve delta = 2,000.
        let as_of = date!(2026 - 01 - 05);
        let curve = PriceCurve::builder("WTI-AVG")
            .kind(finstack_quant_core::market_data::term_structures::PriceCurveKind::Price)
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .interp(finstack_quant_core::math::interp::InterpStyle::Linear)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Flat)
            .base_date(as_of)
            .knots([(0.0, 70.0), (1.0 / 365.0, 75.0), (1.0, 75.0)])
            .build()
            .expect("curve");
        let disc = DiscountCurve::builder("USD-OIS")
            .base_date(date!(2026 - 01 - 07))
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .knots([(0.0, 1.0), (1.0 / 365.0, 0.999), (1.0, 0.95)])
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("disc");
        let market = MarketContext::new()
            .insert(curve)
            .expect("insert curve")
            .insert(disc)
            .expect("insert disc");

        let mut future = CommodityFuture::builder()
            .id(InstrumentId::new("WTI-AVG-FUT"))
            .underlying_ticker("CL".to_string())
            .terms(
                ListedFutureTerms::new(
                    3.0,
                    1_000.0,
                    Currency::USD,
                    42.0,
                    date!(2026 - 01 - 06),
                    date!(2026 - 01 - 08),
                    Position::Long,
                )
                .expect("terms"),
            )
            .forward_curve_id(CurveId::new("WTI-AVG"))
            .discount_curve_id_opt(Some(CurveId::new("USD-OIS")))
            .fixing(CommodityFutureFixing::ArithmeticAverage {
                fixing_dates: vec![
                    date!(2026 - 01 - 04),
                    date!(2026 - 01 - 05),
                    date!(2026 - 01 - 06),
                ],
                past_fixings: vec![(date!(2026 - 01 - 04), -10.0)],
            })
            .build()
            .expect("future");

        assert!((future.mark_price(&market, as_of).expect("mark") - 45.0).abs() < 1e-12);
        assert!((future.npv_raw(&market, as_of).expect("live vm") - 9_000.0).abs() < 1e-10);
        assert!((future.point_delta(as_of).expect("point delta") - 3_000.0).abs() < 1e-12);
        assert!(
            (future
                .price_curve_delta(&market, as_of)
                .expect("curve delta")
                - 2_000.0)
                .abs()
                < 1e-12
        );
        // Information date cut ahead of as_of requires Jan 5 fixing to be realized.
        let later_info_mkt = market
            .clone()
            .with_fixings_known_through(date!(2026 - 01 - 06));
        assert!(future.fair_price(&later_info_mkt, as_of).is_err());

        // Live future cashflow schedule is unavailable.
        assert!(future.raw_cashflow_schedule(&market, as_of).is_err());

        // After applying mark 45, official final mark 46 fixes USD 3,000 unpaid VM,
        // worth USD 2,997 at factor 0.999 on 2026-01-07.
        future.terms.entry_price = 45.0;
        future.terms.settlement_price = Some(46.0);
        let post_trade = date!(2026 - 01 - 07);
        assert!((future.npv_raw(&market, post_trade).expect("unpaid vm") - 2_997.0).abs() < 1e-9);
        let recv_sched = future
            .raw_cashflow_schedule(&market, post_trade)
            .expect("vm receive schedule");
        assert_eq!(recv_sched.get_flows().len(), 1);
        assert_eq!(
            recv_sched.get_flows()[0].get_kind(),
            CFKind::VariationMarginReceive
        );
        assert!((recv_sched.get_flows()[0].get_amount().amount() - 3_000.0).abs() < 1e-9);

        // Short position emits VariationMarginPay.
        future.terms.position = Position::Short;
        let pay_sched = future
            .raw_cashflow_schedule(&market, post_trade)
            .expect("vm pay schedule");
        assert_eq!(
            pay_sched.get_flows()[0].get_kind(),
            CFKind::VariationMarginPay
        );
        assert!((pay_sched.get_flows()[0].get_amount().amount() + 3_000.0).abs() < 1e-9);

        // Physical settlement rejects cash-only schedule while delivery is outstanding.
        future.terms.settlement = ListedFutureSettlement::Physical {
            asset: "WTI-CUSHING".into(),
            quantity_per_contract: 1_000.0,
        };
        assert!(future.raw_cashflow_schedule(&market, post_trade).is_err());
        future.delivery_fulfilled = true;
        assert!(future.raw_cashflow_schedule(&market, post_trade).is_ok());

        // Discharged variation margin returns NoResidual and zero PV.
        future.variation_margin_status = Some(PaymentDisposition::Discharged);
        let settled = future
            .raw_cashflow_schedule(&market, date!(2026 - 01 - 08))
            .expect("discharged");
        assert_eq!(
            settled.get_meta().representation,
            CashflowRepresentation::NoResidual
        );
        assert_eq!(
            future
                .npv_raw(&market, date!(2026 - 01 - 08))
                .expect("zero"),
            0.0
        );
    }

    #[test]
    fn undiscounted_commodity_future_exports_reconciled_cashflows() {
        let mut future = average_future(vec![
            (date!(2026 - 01 - 02), 80.0),
            (date!(2026 - 01 - 05), 90.0),
            (date!(2026 - 01 - 06), 100.0),
        ]);
        future.terms.last_trading_date = date!(2026 - 01 - 06);
        future.terms.settlement_date = date!(2026 - 01 - 08);
        future.terms.entry_price = 90.0;
        future.terms.settlement_price = Some(95.0);
        assert!(future.discount_curve_id.is_none());

        // Post-trading unpaid VM with no discount curve exports with df=1.0 and reconciles.
        let exported =
            finstack_quant_valuations_core::instruments::cashflow_export::instrument_cashflows(
                &future,
                &MarketContext::new(),
                "2026-01-07",
                "discounting",
            )
            .expect("undiscounted future cashflow export");
        assert!(exported.reconciles_with_base_value);
        assert_eq!(exported.flows.len(), 1);
        assert_eq!(exported.flows[0].discount_factor, Some(1.0));
        assert_eq!(exported.flows[0].discount_curve_id, None);
        assert!((exported.total_pv - 1_000.0).abs() < 1e-12);
    }
}
