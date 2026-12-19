//! Linear futures on a directly observable or averaged price.

use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::Attributes;
use finstack_quant_core::types::{CurveId, InstrumentId};
use finstack_quant_valuations_core::impl_instrument_base;
use finstack_quant_valuations_core::instruments::ListedFutureTerms;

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
    /// # Arguments
    ///
    /// * `market` - Market context containing the configured price curve.
    /// * `as_of` - Valuation date; observations strictly before it must be realized.
    pub fn fair_price(
        &self,
        market: &MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<f64> {
        self.validate()?;
        match &self.fixing {
            CommodityFutureFixing::Single {
                observation_date,
                realized_price,
            } => {
                if *observation_date < as_of {
                    realized_price.ok_or_else(|| {
                        finstack_quant_core::Error::Validation(format!(
                            "CommodityFuture '{}' requires realized_price for observation {} before as_of {}",
                            self.id, observation_date, as_of
                        ))
                    })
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
                let curve = if fixing_dates.iter().any(|date| *date >= as_of) {
                    Some(market.get_price_curve(self.forward_curve_id.as_str())?)
                } else {
                    None
                };
                let mut sum = finstack_quant_core::math::summation::NeumaierAccumulator::new();
                for fixing_date in fixing_dates {
                    let price = if *fixing_date < as_of {
                        past_fixings
                            .iter()
                            .find_map(|(date, price)| (date == fixing_date).then_some(*price))
                            .ok_or_else(|| {
                                finstack_quant_core::Error::Validation(format!(
                                    "CommodityFuture '{}' requires past fixing for {} before as_of {}",
                                    self.id, fixing_date, as_of
                                ))
                            })?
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

    /// Resolve the live quote, model mark, or official final settlement price.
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
        self.terms
            .resolve_mark(self.id.as_str(), as_of, || self.fair_price(market, as_of))
    }

    /// Calculate variation-margin P&L versus the trade fill.
    ///
    /// # Arguments
    ///
    /// * `market` - Market context containing the configured price curve.
    /// * `as_of` - Valuation date controlling projected versus realized observations.
    pub fn npv_raw(&self, market: &MarketContext, as_of: Date) -> finstack_quant_core::Result<f64> {
        self.terms
            .npv_from_model_price(self.id.as_str(), as_of, || self.fair_price(market, as_of))
    }

    /// Sensitivity to a parallel one-unit increase in every projected price observation.
    ///
    /// Realized observations carry no curve risk. For an arithmetic average,
    /// each remaining observation contributes its equal settlement weight.
    /// An explicit live quote or official post-trading settlement replaces the
    /// model mark, so its sensitivity to the price curve is zero. Missing
    /// required official settlement still returns a validation error.
    ///
    /// # Arguments
    ///
    /// * `as_of` - Valuation date separating realized from projected observations.
    pub fn price_curve_delta(&self, as_of: Date) -> finstack_quant_core::Result<f64> {
        self.validate()?;
        if as_of > self.terms.settlement_date {
            return Ok(0.0);
        }
        if as_of > self.terms.last_trading_date {
            // Reuse mark resolution to retain its missing-official-price
            // failure policy. The live-model callback is not evaluated here.
            self.terms
                .resolve_mark(self.id.as_str(), as_of, || Ok(0.0))?;
            return Ok(0.0);
        }
        if self.terms.quoted_price.is_some() {
            return Ok(0.0);
        }
        let projected_weight = match &self.fixing {
            CommodityFutureFixing::Single {
                observation_date, ..
            } => f64::from(*observation_date >= as_of),
            CommodityFutureFixing::ArithmeticAverage { fixing_dates, .. } => {
                fixing_dates.iter().filter(|date| **date >= as_of).count() as f64
                    / fixing_dates.len() as f64
            }
        };
        Ok(self.terms.point_delta()? * projected_weight)
    }
}

impl finstack_quant_valuations_core::instruments::Instrument for CommodityFuture {
    fn includes_valuation_date_cashflows(&self) -> bool {
        true
    }
    impl_instrument_base!(
        finstack_quant_valuations_core::pricer::InstrumentType::CommodityFuture,
        crate::EXOTICS
    );

    fn validate_invariants(&self) -> finstack_quant_core::Result<()> {
        self.validate()
    }

    fn market_dependencies(
        &self,
    ) -> finstack_quant_core::Result<finstack_quant_valuations_core::instruments::MarketDependencies>
    {
        let mut dependencies =
            finstack_quant_valuations_core::instruments::MarketDependencies::new();
        dependencies.add_forward_curve(self.forward_curve_id.clone());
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

    fn expiry(&self) -> Option<Date> {
        Some(self.terms.settlement_date)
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
        let curve = market.get_price_curve(self.forward_curve_id.as_str()).ok();
        match &mut observed.fixing {
            CommodityFutureFixing::Single {
                observation_date,
                realized_price,
            } => {
                if realized_price.is_none()
                    && *observation_date >= as_of
                    && *observation_date < rolled_date
                {
                    let price = market
                        .get_price_curve(self.forward_curve_id.as_str())?
                        .price_on_date(*observation_date)?;
                    *realized_price = Some(price);
                    changed = true;
                }
            }
            CommodityFutureFixing::ArithmeticAverage {
                fixing_dates,
                past_fixings,
            } => {
                let mut added = false;
                for &date in fixing_dates.iter() {
                    if date >= as_of
                        && date < rolled_date
                        && !past_fixings.iter().any(|(d, _)| *d == date)
                    {
                        let price = match curve.as_ref() {
                            Some(c) => c.price_on_date(date)?,
                            None => market
                                .get_price_curve(self.forward_curve_id.as_str())?
                                .price_on_date(date)?,
                        };
                        past_fixings.push((date, price));
                        added = true;
                    }
                }
                if added {
                    past_fixings.sort_by_key(|(d, _)| *d);
                    changed = true;
                }
            }
        }
        if observed.terms.settlement_price.is_none()
            && as_of <= observed.terms.last_trading_date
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

finstack_quant_valuations_core::impl_empty_cashflow_provider!(
    CommodityFuture,
    finstack_quant_cashflows::builder::CashflowRepresentation::NoResidual
);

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
        let settlement = future
            .fair_price(&flat_market(), as_of)
            .expect("settlement");
        assert!((settlement - 93.33333333333333).abs() < 1.0e-12);
        assert!(
            (future.price_curve_delta(as_of).expect("delta") - 133.33333333333334).abs() < 1.0e-12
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
        let mut future = average_future(vec![(date!(2026 - 01 - 02), 80.0)]);
        // A single realized fixing leaves two-thirds of the 200-unit trade
        // exposed. The final settlement or a quoted mark fixes the value.
        future.terms.settlement_price = Some(115.0);
        for (position, quote, expected_delta, live_pv, settled_pv) in [
            (
                Position::Long,
                None,
                133.33333333333334,
                666.6666666666666,
                5000.0,
            ),
            (
                Position::Short,
                None,
                -133.33333333333334,
                -666.6666666666666,
                -5000.0,
            ),
            (Position::Long, Some(110.0), 0.0, 4000.0, 5000.0),
            (Position::Short, Some(110.0), 0.0, -4000.0, -5000.0),
        ] {
            future.terms.position = position;
            future.terms.quoted_price = quote;
            for (day, delta, pv) in [
                (date!(2026 - 01 - 05), expected_delta, live_pv),
                (date!(2026 - 01 - 06), 0.0, settled_pv),
                (date!(2026 - 01 - 07), 0.0, 0.0),
            ] {
                assert!((future.price_curve_delta(day).expect("delta") - delta).abs() < 1e-12);
                let value = future.npv_raw(&flat_market(), day).expect("future value");
                assert!((value - pv).abs() < 1e-8, "{day}: {value}");
            }
        }
        future.terms.settlement_price = None;
        assert!(future.price_curve_delta(date!(2026 - 01 - 06)).is_err());
        assert!(
            future
                .npv_raw(&flat_market(), date!(2026 - 01 - 06))
                .is_err()
        );
    }
}
