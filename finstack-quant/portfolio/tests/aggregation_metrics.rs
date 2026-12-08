//! Aggregation metrics tests for portfolio.

use crate::common::*;
use finstack_quant_core::config::FinstackConfig;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::Attributes;
use finstack_quant_portfolio::Portfolio;
use finstack_quant_portfolio::position::{Position, PositionUnit};
use finstack_quant_portfolio::types::Entity;
use finstack_quant_valuations::instruments::Instrument;
use finstack_quant_valuations::metrics::MetricId;
use finstack_quant_valuations::pricer::InstrumentType;
use finstack_quant_valuations::results::ValuationResult;
use indexmap::IndexMap;
use std::any::Any;
use std::sync::Arc;

#[derive(Clone)]
struct FixedMetricInstrument {
    id: String,
    value: Money,
    measures: IndexMap<MetricId, f64>,
    attributes: Attributes,
}

finstack_quant_valuations::impl_empty_cashflow_provider!(
    FixedMetricInstrument,
    finstack_quant_cashflows::builder::CashflowRepresentation::NoResidual
);

impl FixedMetricInstrument {
    fn new(id: &str, value: Money, measures: IndexMap<MetricId, f64>) -> Self {
        Self {
            id: id.to_string(),
            value,
            measures,
            attributes: Attributes::new(),
        }
    }
}

impl Instrument for FixedMetricInstrument {
    fn includes_valuation_date_cashflows(&self) -> bool {
        true
    }
    /// Test mock: reads no market data.
    fn market_dependencies(
        &self,
    ) -> finstack_quant_core::Result<finstack_quant_valuations::instruments::MarketDependencies>
    {
        Ok(finstack_quant_valuations::instruments::MarketDependencies::new())
    }

    fn id(&self) -> &str {
        &self.id
    }

    fn key(&self) -> InstrumentType {
        InstrumentType::Bond
    }

    fn as_any(&self) -> &dyn Any {
        self
    }

    fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
        self
    }

    fn attributes(&self) -> &Attributes {
        &self.attributes
    }

    fn attributes_mut(&mut self) -> &mut Attributes {
        &mut self.attributes
    }

    fn clone_box(&self) -> Box<dyn Instrument> {
        Box::new(self.clone())
    }

    fn base_value(
        &self,
        _curves: &MarketContext,
        _as_of: Date,
    ) -> finstack_quant_core::Result<Money> {
        Ok(self.value)
    }

    fn price_with_metrics(
        &self,
        _curves: &MarketContext,
        as_of: Date,
        _metrics: &[MetricId],
        _options: finstack_quant_valuations::instruments::PricingOptions,
    ) -> std::result::Result<ValuationResult, finstack_quant_valuations::pricer::PricingError> {
        Ok(ValuationResult::stamped(self.id(), as_of, self.value)
            .with_measures(self.measures.clone()))
    }
}

/// Prices fine but fails to produce any risk metric, so the position is
/// degraded to a PV-only valuation and contributes nothing to metric totals.
#[derive(Clone)]
struct MetricFailingInstrument {
    id: String,
    value: Money,
    attributes: Attributes,
}

finstack_quant_valuations::impl_empty_cashflow_provider!(
    MetricFailingInstrument,
    finstack_quant_cashflows::builder::CashflowRepresentation::NoResidual
);

impl Instrument for MetricFailingInstrument {
    fn includes_valuation_date_cashflows(&self) -> bool {
        true
    }
    /// Test mock: reads no market data.
    fn market_dependencies(
        &self,
    ) -> finstack_quant_core::Result<finstack_quant_valuations::instruments::MarketDependencies>
    {
        Ok(finstack_quant_valuations::instruments::MarketDependencies::new())
    }

    fn id(&self) -> &str {
        &self.id
    }

    fn key(&self) -> InstrumentType {
        InstrumentType::Bond
    }

    fn as_any(&self) -> &dyn Any {
        self
    }

    fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
        self
    }

    fn attributes(&self) -> &Attributes {
        &self.attributes
    }

    fn attributes_mut(&mut self) -> &mut Attributes {
        &mut self.attributes
    }

    fn clone_box(&self) -> Box<dyn Instrument> {
        Box::new(self.clone())
    }

    fn base_value(
        &self,
        _curves: &MarketContext,
        _as_of: Date,
    ) -> finstack_quant_core::Result<Money> {
        Ok(self.value)
    }

    fn price_with_metrics(
        &self,
        _curves: &MarketContext,
        _as_of: Date,
        _metrics: &[MetricId],
        _options: finstack_quant_valuations::instruments::PricingOptions,
    ) -> std::result::Result<ValuationResult, finstack_quant_valuations::pricer::PricingError> {
        Err(finstack_quant_core::Error::Validation("pricing always fails".to_string()).into())
    }
}

/// A degraded position contributes zero to every metric total. Without a
/// portfolio-level record of which positions degraded, a DV01 total of 1000
/// from two 1000-DV01 positions is indistinguishable from a correct total.
/// `PortfolioMetrics::degraded_positions` makes the partial aggregate
/// self-describing.
#[test]
fn degraded_positions_are_reported_on_portfolio_metrics() {
    let as_of = base_date();
    let mut measures = IndexMap::new();
    measures.insert(MetricId::Dv01, 1000.0);

    let healthy = Position::new(
        "HEALTHY",
        "E1",
        "HEALTHY_INST",
        Arc::new(FixedMetricInstrument::new(
            "HEALTHY_INST",
            Money::new(100.0, Currency::USD).expect("valid money fixture"),
            measures,
        )),
        1.0,
        PositionUnit::Units,
    )
    .unwrap();
    let degraded = Position::new(
        "DEGRADED",
        "E1",
        "DEGRADED_INST",
        Arc::new(MetricFailingInstrument {
            id: "DEGRADED_INST".to_string(),
            value: Money::new(100.0, Currency::USD).expect("valid money fixture"),
            attributes: Attributes::new(),
        }),
        1.0,
        PositionUnit::Units,
    )
    .unwrap();

    let portfolio = Portfolio::builder("P")
        .base_currency(Currency::USD)
        .as_of(as_of)
        .entity(Entity::new("E1"))
        .position(healthy)
        .position(degraded)
        .build()
        .unwrap();

    let market = market_with_usd();
    let valuation = finstack_quant_portfolio::valuation::value_portfolio(
        &portfolio,
        &market,
        &FinstackConfig::default(),
        &finstack_quant_portfolio::valuation::PortfolioValuationOptions {
            strict_risk: false,
            ..Default::default()
        },
    )
    .unwrap();
    let metrics = finstack_quant_portfolio::metrics::aggregate_metrics(&valuation).unwrap();

    // The total is partial: only the healthy position contributed.
    assert_eq!(metrics.get_total("dv01"), Some(1000.0));
    // Non-finite skips do not cover this failure mode.
    assert!(metrics.skipped_metrics.is_empty());
    // The partial total must be self-describing.
    assert_eq!(
        metrics
            .degraded_positions
            .iter()
            .map(|id| id.to_string())
            .collect::<Vec<_>>(),
        vec!["DEGRADED".to_string()]
    );
}

/// `fx_delta` is a currency-denominated, position-linear sensitivity and must
/// aggregate like DV01. Metrics that are present per-position but excluded
/// from aggregation must be named on the result so the omission is visible.
#[test]
fn additive_currency_metrics_aggregate_and_omissions_are_reported() {
    let as_of = base_date();
    let mut measures = IndexMap::new();
    measures.insert(MetricId::Fx01, 500.0);
    measures.insert(MetricId::custom("exotic_widget_score"), 7.0);

    let position = Position::new(
        "POS_FX",
        "E1",
        "FX_INST",
        Arc::new(FixedMetricInstrument::new(
            "FX_INST",
            Money::new(100.0, Currency::USD).expect("valid money fixture"),
            measures,
        )),
        1.0,
        PositionUnit::Units,
    )
    .unwrap();

    let portfolio = Portfolio::builder("P")
        .base_currency(Currency::USD)
        .as_of(as_of)
        .entity(Entity::new("E1"))
        .position(position)
        .build()
        .unwrap();

    let market = market_with_usd();
    let valuation = finstack_quant_portfolio::valuation::value_portfolio(
        &portfolio,
        &market,
        &FinstackConfig::default(),
        &Default::default(),
    )
    .unwrap();
    let metrics = finstack_quant_portfolio::metrics::aggregate_metrics(&valuation).unwrap();

    assert_eq!(metrics.get_total("fx01"), Some(500.0));
    assert!(metrics.get_total("exotic_widget_score").is_none());
    assert_eq!(
        metrics.unaggregated_metrics,
        vec!["exotic_widget_score".to_string()]
    );
}

#[test]
fn summable_metrics_scale_with_quantity_and_short_sign() {
    let as_of = base_date();
    let mut measures = IndexMap::new();
    measures.insert(MetricId::Dv01, 2.5);
    measures.insert(MetricId::Ytm, 0.05);

    let instrument: Arc<dyn Instrument> = Arc::new(FixedMetricInstrument::new(
        "RISKY",
        Money::new(100.0, Currency::USD).expect("valid money fixture"),
        measures,
    ));

    let long = Position::new(
        "LONG",
        "E1",
        "RISKY",
        Arc::clone(&instrument),
        2.0,
        PositionUnit::Units,
    )
    .unwrap();
    let short = Position::new(
        "SHORT",
        "E1",
        "RISKY",
        instrument,
        -3.0,
        PositionUnit::Units,
    )
    .unwrap();

    let portfolio = Portfolio::builder("P")
        .base_currency(Currency::USD)
        .as_of(as_of)
        .entity(Entity::new("E1"))
        .position(long)
        .position(short)
        .build()
        .unwrap();

    let market = market_with_usd();
    let config = FinstackConfig::default();
    let valuation = finstack_quant_portfolio::valuation::value_portfolio(
        &portfolio,
        &market,
        &config,
        &Default::default(),
    )
    .unwrap();
    let metrics = finstack_quant_portfolio::metrics::aggregate_metrics(&valuation).unwrap();

    let long_metrics = metrics.get_position_metrics("LONG").unwrap();
    let short_metrics = metrics.get_position_metrics("SHORT").unwrap();

    assert_eq!(long_metrics.metrics.get("ytm"), Some(&0.05));
    assert_eq!(short_metrics.metrics.get("ytm"), Some(&0.05));
    assert_eq!(long_metrics.metrics.get("dv01"), Some(&5.0));
    assert_eq!(short_metrics.metrics.get("dv01"), Some(&-7.5));
    assert_eq!(metrics.get_total("dv01"), Some(-2.5));
}

fn single_fixed_metric_book(
    base: Currency,
    native: Currency,
    quantity: f64,
    measures: IndexMap<MetricId, f64>,
) -> Portfolio {
    let position = Position::new(
        "POS_FIXED",
        "E1",
        "FIXED_INST",
        Arc::new(FixedMetricInstrument::new(
            "FIXED_INST",
            Money::new(100.0, native).expect("valid money fixture"),
            measures,
        )),
        quantity,
        PositionUnit::Units,
    )
    .unwrap();
    Portfolio::builder("P")
        .base_currency(base)
        .as_of(base_date())
        .entity(Entity::new("E1"))
        .position(position)
        .build()
        .unwrap()
}

/// S4 (audit F1-10): metrics convert with the FX rate stamped on the position
/// at valuation, the same factor that produced `value_base`. Aggregation used
/// to re-query a caller-supplied market, so a market quoting USD→EUR at 0.50
/// reported 500 against a PV converted at 0.92; it now takes no market at all.
#[test]
fn metrics_use_the_valuation_fx_rate() {
    let mut measures = IndexMap::new();
    measures.insert(MetricId::Dv01, 1_000.0);
    let portfolio = single_fixed_metric_book(Currency::EUR, Currency::USD, 1.0, measures);
    let valuation = finstack_quant_portfolio::valuation::value_portfolio(
        &portfolio,
        &market_with_usd_and_fx(0.92),
        &FinstackConfig::default(),
        &Default::default(),
    )
    .unwrap();
    let metrics = finstack_quant_portfolio::metrics::aggregate_metrics(&valuation).unwrap();
    // Hand value: 1,000 USD × 0.92 = 920 EUR.
    let total = metrics.get_total("dv01").unwrap();
    assert!((total - 920.0).abs() < 1e-9, "dv01 total {total}");
}

/// S3 (audit F1-03, owner decision D1): a position row is position-sized.
/// A short 100-lot position whose per-unit delta is 0.5 has delta −50; the
/// row used to show the per-unit 0.5 while `dv01` on the same row was scaled.
/// Ratios such as `ytm` stay per unit.
#[test]
fn position_level_greeks_are_position_sized() {
    let mut measures = IndexMap::new();
    measures.insert(MetricId::Delta, 0.5);
    measures.insert(MetricId::Gamma, 0.02);
    measures.insert(MetricId::Vega, 12.0);
    measures.insert(MetricId::Ytm, 0.045);
    measures.insert(MetricId::custom("widget_level"), 7.0);
    let portfolio = single_fixed_metric_book(Currency::USD, Currency::USD, -100.0, measures);
    let market = market_with_usd();
    let valuation = finstack_quant_portfolio::valuation::value_portfolio(
        &portfolio,
        &market,
        &FinstackConfig::default(),
        &Default::default(),
    )
    .unwrap();
    let metrics = finstack_quant_portfolio::metrics::aggregate_metrics(&valuation).unwrap();
    let row = &metrics.get_position_metrics("POS_FIXED").unwrap().metrics;
    // Hand values: −100 × 0.5, −100 × 0.02, −100 × 12; ytm unchanged.
    assert_eq!(row.get(&MetricId::Delta), Some(&-50.0));
    assert_eq!(row.get(&MetricId::Gamma), Some(&-2.0));
    assert_eq!(row.get(&MetricId::Vega), Some(&-1_200.0));
    assert_eq!(row.get(&MetricId::Ytm), Some(&0.045));
    // A level that is not quantity-linear stays per unit.
    assert_eq!(row.get(&MetricId::custom("widget_level")), Some(&7.0));
    // Unqualified Greeks still have no portfolio total.
    assert!(metrics.get_total("delta").is_none());
}
