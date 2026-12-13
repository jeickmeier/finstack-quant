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
use finstack_quant_valuations::metrics::{
    MetricAggregation, MetricBasis, MetricId, MetricRegistry, ShockBasis,
};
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

    fn metric_basis(&self, registry: &MetricRegistry, id: &MetricId) -> Option<MetricBasis> {
        // These synthetic outputs are supplied by the test pricer independently
        // of the bond calculators registered on its mock instrument type.
        if *id == MetricId::Fx01 {
            return Some(MetricBasis::new(
                MetricAggregation::NativeMoney,
                ShockBasis::None,
            ));
        }
        if [MetricId::Delta, MetricId::Gamma, MetricId::Vega].contains(&id.base()) {
            return Some(MetricBasis::new(
                MetricAggregation::PositionOnly,
                ShockBasis::None,
            ));
        }
        registry.declared_basis(id, self.key())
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
        as_of: Date,
        metrics: &[MetricId],
        options: finstack_quant_valuations::instruments::PricingOptions,
    ) -> std::result::Result<ValuationResult, finstack_quant_valuations::pricer::PricingError> {
        failed_metric_batch(
            ValuationResult::stamped(self.id(), as_of, self.value),
            metrics,
            &options,
            "metric failed".to_string(),
        )
    }
}

/// A failed batch leaves the admitting position's PV intact. Any surviving
/// DV01 contribution is a partial subtotal with the omitted holding identified.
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
    assert_eq!(metrics.get_total("dv01"), None);
    assert!(
        metrics
            .require_total("dv01")
            .unwrap_err()
            .to_string()
            .contains("incomplete")
    );
    let subtotal = &metrics.subtotals["dv01"][0];
    assert_eq!(subtotal.total, 1000.0);
    assert_eq!(subtotal.missing_positions[0].as_str(), "DEGRADED");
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
    // S6 (audit F1-07): the table export carries the same signal, so a
    // DataFrame consumer can see that the dv01 total covers 1 of 2 positions.
    let table = finstack_quant_portfolio::dataframe::aggregated_metrics_to_table(&metrics).unwrap();
    let json = serde_json::to_value(&table).unwrap();
    let column = json["columns"]
        .as_array()
        .unwrap()
        .iter()
        .find(|column| column["name"] == "positions_degraded")
        .unwrap_or_else(|| panic!("no positions_degraded column: {json}"));
    assert_eq!(column["data"]["values"], serde_json::json!([1]), "{column}");
}

/// S6 (audit F1-06): a requested metric that a position's instrument type has
/// no calculator for contributes nothing to the total. The portfolio metrics
/// result must say which positions a total leaves out, not only the
/// per-position valuation rows.
#[test]
fn inapplicable_positions_are_disclosed_per_metric() {
    use finstack_quant_portfolio::valuation::{PortfolioValuationOptions, RequestedMetrics};
    use finstack_quant_valuations::instruments::rates::deposit::Deposit;

    let as_of = base_date();
    let deposit = Deposit::builder()
        .id("DEP".into())
        .notional(Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"))
        .start_date(as_of)
        .maturity(as_of + time::Duration::days(90))
        .day_count(finstack_quant_core::dates::DayCount::Act360)
        .discount_curve_id("USD".into())
        .fixed_rate_opt(Some(rust_decimal::Decimal::try_from(0.04).expect("rate")))
        .build()
        .unwrap();
    let position = Position::new(
        "POS_DEP",
        "E1",
        "DEP",
        Arc::new(deposit),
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
    let valuation = finstack_quant_portfolio::valuation::value_portfolio(
        &portfolio,
        &market_with_usd(),
        &FinstackConfig::default(),
        &PortfolioValuationOptions {
            metrics: RequestedMetrics::StandardPlus(vec![MetricId::Cs01]),
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(
        valuation
            .get_position_value("POS_DEP")
            .unwrap()
            .inapplicable_metrics,
        vec![MetricId::Cs01]
    );
    let metrics = finstack_quant_portfolio::metrics::aggregate_metrics(&valuation).unwrap();
    let json = serde_json::to_value(&metrics).unwrap();
    assert_eq!(
        json["inapplicable_positions"],
        serde_json::json!({"cs01": ["POS_DEP"]}),
        "{json}"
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
    measures.insert(MetricId::Recovery01, 4.0);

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
    assert_eq!(long_metrics.metrics.get("recovery01"), Some(&8.0));
    assert_eq!(short_metrics.metrics.get("recovery01"), Some(&-12.0));
    assert_eq!(metrics.get_total("recovery01"), Some(-4.0));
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

#[test]
fn quotes_and_ratios_stay_native_while_cash_scales_once() {
    use finstack_quant_core::money::fx::{FxMatrix, SimpleFxProvider};
    let provider = Arc::new(SimpleFxProvider::new());
    provider
        .set_quotes(&[(Currency::EUR, Currency::USD, 1.25)])
        .unwrap();
    let market = MarketContext::new().insert_fx(FxMatrix::new(provider, None));
    let quotes = [
        (MetricId::CleanPricePct, 99.5),
        (MetricId::DirtyPricePct, 100.5),
        (MetricId::ExpectedLoss, 0.075),
        (MetricId::AbsChargeOff, 5.0),
        (MetricId::FuturesPrice, 95.25),
        (MetricId::Ytm, 0.05),
    ];
    let cash = [
        (MetricId::CleanPrice, 995.0),
        (MetricId::DirtyPrice, 1005.0),
        (MetricId::EmbeddedOptionVega, -10.0),
    ];
    let measures = quotes.iter().chain(&cash).cloned().collect();
    let portfolio = single_fixed_metric_book(Currency::USD, Currency::EUR, -3.0, measures);
    let valuation = finstack_quant_portfolio::valuation::value_portfolio(
        &portfolio,
        &market,
        &FinstackConfig::default(),
        &Default::default(),
    )
    .unwrap();
    let metrics = finstack_quant_portfolio::metrics::aggregate_metrics(&valuation).unwrap();
    let row = metrics.get_position_metrics("POS_FIXED").unwrap();
    for (id, value) in quotes {
        assert_eq!(row.metrics.get(id.as_str()), Some(&value));
        assert_eq!(metrics.get_total(id.as_str()), None);
    }
    for (id, value) in cash {
        assert_eq!(row.metrics.get(id.as_str()), Some(&(value * -3.0)));
        assert_eq!(metrics.get_total(id.as_str()), Some(value * -3.0 * 1.25));
    }
}

/// Re-aggregation must use the historical spot, even with no PV from
/// which to infer it. A fresh valuation observes the revised quote.
#[test]
fn metrics_use_the_valuation_fx_rate() {
    use finstack_quant_core::money::fx::{FxMatrix, SimpleFxProvider};
    use finstack_quant_portfolio::metrics::aggregate_metrics;
    use finstack_quant_portfolio::valuation::value_portfolio;

    let instrument = FixedMetricInstrument::new(
        "ZERO",
        Money::from((0_i64, Currency::EUR)),
        [(MetricId::Dv01, 10.0)].into(),
    );
    let position = Position::new(
        "P",
        "E",
        "ZERO",
        Arc::new(instrument),
        1.0,
        PositionUnit::Units,
    )
    .unwrap();
    let portfolio = Portfolio::builder("ZERO-PV")
        .base_currency(Currency::USD)
        .as_of(base_date())
        .entity(Entity::new("E"))
        .position(position)
        .build()
        .unwrap();
    let provider = Arc::new(SimpleFxProvider::new());
    let market = MarketContext::new().insert_fx(FxMatrix::new(
        Arc::<SimpleFxProvider>::clone(&provider),
        None,
    ));
    let price = |rate| {
        provider
            .set_quotes(&[(Currency::EUR, Currency::USD, rate)])
            .unwrap();
        value_portfolio(
            &portfolio,
            &market,
            &FinstackConfig::default(),
            &Default::default(),
        )
        .unwrap()
    };
    let original = price(1.25);
    assert_eq!(original.total_base_currency.amount(), 0.0);
    let revised = price(1.10);
    assert_eq!(
        aggregate_metrics(&original).unwrap().get_total("dv01"),
        Some(12.50)
    );
    assert_eq!(
        aggregate_metrics(&revised).unwrap().get_total("dv01"),
        Some(11.0)
    );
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

/// S2 (audit F1-01): `delta::<ticker>` on an equity is a share count (the
/// registry declares it `FactorQuantity`), not a currency amount. In a EUR-base
/// book a 1,000-share USD position has 1,000 shares of AAPL exposure whatever
/// the USD→EUR rate; multiplying by FX (0.92) reports 920 shares.
#[test]
fn factor_quantity_delta_is_not_fx_converted() {
    use finstack_quant_portfolio::valuation::{PortfolioValuationOptions, RequestedMetrics};
    use finstack_quant_valuations::instruments::equity::spot::Equity;

    let as_of = base_date();
    let equity = Equity::new("EQ-AAPL", "AAPL", Currency::USD).with_quoted_spot(100.0);
    let position = Position::new(
        "POS_AAPL",
        "E1",
        "EQ-AAPL",
        Arc::new(equity),
        1_000.0,
        PositionUnit::Units,
    )
    .unwrap();
    let portfolio = Portfolio::builder("P")
        .base_currency(Currency::EUR)
        .as_of(as_of)
        .entity(Entity::new("E1"))
        .position(position)
        .build()
        .unwrap();

    let market = market_with_eur_and_fx(0.92);
    let valuation = finstack_quant_portfolio::valuation::value_portfolio(
        &portfolio,
        &market,
        &FinstackConfig::default(),
        &PortfolioValuationOptions {
            metrics: RequestedMetrics::Only(vec![MetricId::Delta]),
            ..Default::default()
        },
    )
    .unwrap();
    // PV is FX-converted: 1,000 × 100 USD × 0.92 = 92,000 EUR.
    assert!((valuation.total_base_currency.amount() - 92_000.0).abs() < 1e-6);

    let metrics = finstack_quant_portfolio::metrics::aggregate_metrics(&valuation).unwrap();
    // Hand value: 1,000 shares × per-share delta 1 = 1,000 shares, no FX.
    assert_eq!(metrics.get_total("delta::AAPL"), Some(1_000.0));
    assert_eq!(
        metrics
            .get_metric("delta::AAPL")
            .unwrap()
            .by_entity
            .get("E1"),
        Some(&1_000.0)
    );
}

/// S2 (audit F1-02): a factor-qualified Greek whose producer declares no
/// aggregation basis has no portfolio total. The commodity spread option emits
/// `delta::leg1` for whichever commodity is its first leg; two such positions on
/// different commodities used to be summed into one meaningless 0.4 + 0.7 = 1.1.
#[test]
fn undeclared_factor_greek_is_not_summed() {
    let leg1 = MetricId::custom("delta::leg1");
    let position = |id: &str, delta: f64| {
        let mut measures = IndexMap::new();
        measures.insert(leg1.clone(), delta);
        measures.insert(MetricId::Dv01, 10.0);
        Position::new(
            id,
            "E1",
            id,
            Arc::new(FixedMetricInstrument::new(
                id,
                Money::new(100.0, Currency::USD).expect("valid money fixture"),
                measures,
            )),
            1.0,
            PositionUnit::Units,
        )
        .unwrap()
    };
    let portfolio = Portfolio::builder("P")
        .base_currency(Currency::USD)
        .as_of(base_date())
        .entity(Entity::new("E1"))
        .position(position("SPREAD_BRENT_WTI", 0.4))
        .position(position("SPREAD_GAS_POWER", 0.7))
        .build()
        .unwrap();
    let valuation = finstack_quant_portfolio::valuation::value_portfolio(
        &portfolio,
        &market_with_usd(),
        &FinstackConfig::default(),
        &Default::default(),
    )
    .unwrap();
    let metrics = finstack_quant_portfolio::metrics::aggregate_metrics(&valuation).unwrap();

    assert!(metrics.get_total("delta::leg1").is_none());
    assert!(
        metrics
            .unaggregated_metrics
            .contains(&"delta::leg1".to_string())
    );
    // Per-position values and other totals are unaffected.
    assert_eq!(
        metrics
            .get_position_metrics("SPREAD_GAS_POWER")
            .unwrap()
            .metrics
            .get(&leg1),
        Some(&0.7)
    );
    assert_eq!(metrics.get_total("dv01"), Some(20.0));
}

#[path = "mixed_coupon_eligibility.rs"]
mod mixed_coupon_eligibility;

#[test]
fn different_rate_steps_publish_the_same_per_bp_unit() {
    use finstack_quant_core::dates::DayCount;
    use finstack_quant_portfolio::metrics::aggregate_metrics;
    use finstack_quant_portfolio::valuation::value_portfolio;
    use finstack_quant_valuations::instruments::rates::deposit::Deposit;

    let mut book = Portfolio::builder("NORMALIZED")
        .base_currency(Currency::USD)
        .as_of(base_date())
        .entity(Entity::new("E"));
    for (id, width) in [("NARROW", 1.0), ("WIDE", 5.0)] {
        let mut deposit = Deposit::builder()
            .id(id.into())
            .notional(Money::from((1_000_000_i64, Currency::USD)))
            .start_date(base_date())
            .maturity(base_date() + time::Duration::days(365))
            .day_count(DayCount::Act365F)
            .discount_curve_id("USD".into())
            .fixed_rate_opt(Some(rust_decimal::Decimal::ZERO))
            .build()
            .unwrap();
        deposit.metric_pricing_overrides =
            deposit.metric_pricing_overrides.with_rate_bump_bp(width);
        book = book.position(
            Position::new(id, "E", id, Arc::new(deposit), 1.0, PositionUnit::Units).unwrap(),
        );
    }
    let valuation = value_portfolio(
        &book.build().unwrap(),
        &market_with_usd(),
        &FinstackConfig::default(),
        &Default::default(),
    )
    .unwrap();
    let metrics = aggregate_metrics(&valuation).unwrap();
    // For one year's principal at a zero rate the central response per
    // basis point is -1,000,000 sinh(width × 0.0001) / width.
    for (id, width) in [("NARROW", 1.0_f64), ("WIDE", 5.0)] {
        let expected = -1e6 * (width * 1e-4).sinh() / width;
        assert!((metrics.by_position[id].metrics["dv01"] - expected).abs() < 1e-7);
    }
    assert!((metrics.require_total("dv01").unwrap() + 200.0).abs() < 1e-5);
}

#[test]
fn opposite_callable_bonds_separate_workout_and_curve_risk() {
    use finstack_quant_core::dates::{DayCount, StubKind};
    use finstack_quant_core::market_data::bumps::{BumpSpec, MarketBump};
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_core::math::interp::InterpStyle;
    use finstack_quant_core::types::Rate;
    use finstack_quant_portfolio::metrics::aggregate_metrics;
    use finstack_quant_portfolio::valuation::{
        PortfolioValuationOptions, RequestedMetrics, value_portfolio,
    };
    use finstack_quant_valuations::instruments::fixed_income::bond::{
        Bond, CallPut, CallPutSchedule,
    };
    use finstack_quant_valuations::instruments::pricing_overrides::BondRiskBasis;
    use time::macros::date;

    let as_of = date!(2025 - 01 - 01);
    let curve = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .knots([(0.0, 1.0), (1.0, 0.96), (5.0, 0.78), (10.0, 0.60)])
        .interp(InterpStyle::Linear)
        .day_count(DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();
    let market = MarketContext::new().insert(curve).unwrap();
    let mut long = Bond::fixed(
        "WORKOUT",
        Money::from((1_000_000_i64, Currency::USD)),
        Rate::from_decimal(0.05).unwrap(),
        as_of,
        date!(2030 - 01 - 01),
        StubKind::ShortFront,
        "USD-OIS",
    )
    .unwrap();
    long.call_put = Some(CallPutSchedule {
        calls: vec![CallPut {
            start: date!(2027 - 01 - 01),
            end: date!(2027 - 01 - 01),
            price_pct_of_par: 100.0,
            make_whole: None,
        }],
        puts: vec![],
    });
    long.instrument_pricing_overrides = long
        .instrument_pricing_overrides
        .with_hw1f_sigma(0.01)
        .with_hw1f_mean_reversion(0.03);
    let mut short = long.clone();
    short.id = "DIRECT".into();
    short.metric_pricing_overrides = short
        .metric_pricing_overrides
        .with_bond_risk_basis(BondRiskBasis::CallableOas);
    let book = |long: Bond| {
        Portfolio::builder("BONDS")
            .base_currency(Currency::USD)
            .as_of(as_of)
            .entity(Entity::new("FUND"))
            .position(
                Position::new(
                    "L",
                    "FUND",
                    "WORKOUT",
                    Arc::new(long),
                    1.0,
                    PositionUnit::Units,
                )
                .unwrap(),
            )
            .position(
                Position::new(
                    "S",
                    "FUND",
                    "DIRECT",
                    Arc::new(short.clone()),
                    -1.0,
                    PositionUnit::Units,
                )
                .unwrap(),
            )
            .build()
            .unwrap()
    };
    let pair = book(long.clone());
    let cfg = FinstackConfig::default();
    let valuation = value_portfolio(&pair, &market, &cfg, &Default::default()).unwrap();
    let totals = aggregate_metrics(&valuation).unwrap();
    assert_eq!(valuation.total_base_currency.amount(), 0.0);
    assert!(totals.get_total("dv01").is_none());
    assert!(
        totals
            .require_total("dv01")
            .unwrap_err()
            .to_string()
            .contains("ambiguous")
    );
    let groups = &totals.subtotals["dv01"];
    assert_eq!(groups.len(), 2);
    assert_eq!(groups[0].basis.shock, ShockBasis::WorkoutYield);
    assert_eq!(groups[1].basis.shock, ShockBasis::CallableOas);
    assert!((groups[0].total + 432.662567).abs() < 1e-5);
    assert!((groups[1].total - 346.027595).abs() < 1e-5);
    for bp in [1.0, -1.0] {
        let shocked = market
            .bump([MarketBump::DiscountCurve {
                id: "USD-OIS".into(),
                spec: BumpSpec::parallel_bp(bp),
            }])
            .unwrap();
        let value = value_portfolio(
            &pair,
            &shocked,
            &cfg,
            &PortfolioValuationOptions {
                strict_risk: true,
                metrics: RequestedMetrics::Only(vec![]),
            },
        )
        .unwrap();
        assert_eq!(value.total_base_currency.amount(), 0.0);
    }
    long.metric_pricing_overrides = long
        .metric_pricing_overrides
        .with_bond_risk_basis(BondRiskBasis::CallableOas);
    let matching = value_portfolio(&book(long), &market, &cfg, &Default::default()).unwrap();
    assert_eq!(
        aggregate_metrics(&matching).unwrap().get_total("dv01"),
        Some(0.0)
    );
}

#[test]
fn direct_and_wrapped_eur_shares_are_quantities_in_usd_book() {
    use finstack_quant_core::money::fx::{FxMatrix, SimpleFxProvider};
    use finstack_quant_portfolio::metrics::aggregate_metrics;
    use finstack_quant_portfolio::valuation::{
        PortfolioValuationOptions, RequestedMetrics, value_portfolio,
    };
    use finstack_quant_valuations::instruments::composite::{
        CompositeLegSpec, CompositeSpec, RebalanceRule, WeightingMethod,
    };
    use finstack_quant_valuations::instruments::equity::spot::Equity;
    use finstack_quant_valuations::instruments::json_loader::InstrumentJson;

    let eur = Equity::new("EUR-LEG", "EUR-LEG", Currency::EUR)
        .with_quantity(1.0)
        .with_quoted_spot(100.0);
    let usd = Equity::new("USD-LEG", "USD-LEG", Currency::USD)
        .with_quantity(1.0)
        .with_quoted_spot(100.0);
    let wrapped = CompositeSpec::new(
        "WRAPPED",
        Currency::USD,
        Money::from((100_i64, Currency::USD)),
        vec![
            CompositeLegSpec::new("USD-LEG", InstrumentJson::Equity(usd), 1.0),
            CompositeLegSpec::new("EUR-LEG", InstrumentJson::Equity(eur.clone()), 1.0),
        ],
        WeightingMethod::FixedQuantity,
        RebalanceRule::Manual,
    )
    .initialize_fixed(base_date())
    .unwrap()
    .instrument;
    let provider = Arc::new(SimpleFxProvider::new());
    provider
        .set_quotes(&[(Currency::EUR, Currency::USD, 1.20)])
        .unwrap();
    let market = MarketContext::new().insert_fx(FxMatrix::new(provider, None));
    for instrument in [Arc::new(eur) as Arc<dyn Instrument>, Arc::new(wrapped)] {
        for lots in [1.0, -2.0] {
            let position = Position::new(
                "P",
                "E",
                instrument.id(),
                Arc::clone(&instrument),
                lots,
                PositionUnit::Units,
            )
            .unwrap();
            let portfolio = Portfolio::builder("SHARES")
                .base_currency(Currency::USD)
                .as_of(base_date())
                .entity(Entity::new("E"))
                .position(position)
                .build()
                .unwrap();
            let valuation = value_portfolio(
                &portfolio,
                &market,
                &FinstackConfig::default(),
                &PortfolioValuationOptions {
                    strict_risk: true,
                    metrics: RequestedMetrics::Only(vec![MetricId::Delta]),
                },
            )
            .unwrap();
            let totals = aggregate_metrics(&valuation).unwrap();
            let key = "delta::EUR-LEG";
            assert_eq!(totals.by_position["P"].metrics[key], lots);
            assert_eq!(totals.get_total(key), Some(lots));
            assert_eq!(totals.aggregated[key].currency, None);
            let report = finstack_quant_portfolio::primitive::primitive_exposures(
                &portfolio,
                &market,
                &[MetricId::Delta],
            )
            .unwrap();
            let leg = report
                .paths
                .iter()
                .find(|row| row.instrument_id.as_str() == "EUR-LEG")
                .unwrap();
            assert_eq!(leg.measures[key], lots);
        }
    }
}

/// `hazard01` bumps hazard intensities directly. It is a testing diagnostic,
/// so a position reports it scaled by its holding and the book publishes no
/// total, and an exposure report refuses it.
#[test]
fn direct_hazard_diagnostic_is_position_sized_and_never_totalled() {
    use finstack_quant_core::dates::{DayCount, Tenor};
    use finstack_quant_core::market_data::term_structures::HazardCurve;
    use finstack_quant_portfolio::valuation::{PortfolioValuationOptions, RequestedMetrics};
    use finstack_quant_valuations::instruments::fixed_income::revolving_credit::{
        DrawRepaySpec, RevolvingCredit, RevolvingCreditFees,
    };

    let as_of = base_date();
    let usd = |amount: f64| Money::new(amount, Currency::USD).expect("valid money fixture");
    let facility: Arc<dyn Instrument> = Arc::new(
        RevolvingCredit::builder()
            .id("RCF".into())
            .commitment(usd(10_000_000.0))
            .drawn(usd(4_000_000.0))
            .issue_date(as_of)
            .maturity(as_of + time::Duration::days(5 * 365))
            .rate(finstack_quant_cashflows::builder::RateSpec::Fixed { rate: 0.05 })
            .day_count(DayCount::Act360)
            .yield_basis(finstack_quant_valuations::metrics::returns::YieldBasis::Act360)
            .frequency(Tenor::quarterly())
            .quote_compounding(finstack_quant_core::math::Compounding::QUARTERLY)
            .fees(RevolvingCreditFees::default())
            .draw_repay_spec(DrawRepaySpec::Deterministic(vec![]))
            .discount_curve_id("USD".into())
            .credit_curve_id_opt(Some("HZ".into()))
            .recovery_rate(0.4)
            .leq(0.5)
            .build()
            .expect("revolver"),
    );
    let market = market_with_usd()
        .insert(HazardCurve::flat("HZ", as_of, 0.02, 0.4, DayCount::Act365F).expect("hazard"))
        .expect("insert market curve");
    let position = |id: &str, quantity: f64| {
        Position::new(
            id,
            "E1",
            "RCF",
            Arc::clone(&facility),
            quantity,
            PositionUnit::Units,
        )
        .unwrap()
    };
    let portfolio = Portfolio::builder("P")
        .base_currency(Currency::USD)
        .as_of(as_of)
        .entity(Entity::new("E1"))
        .position(position("LONG", 1.0))
        .position(position("SHORT", -3.0))
        .build()
        .unwrap();
    let valuation = finstack_quant_portfolio::valuation::value_portfolio(
        &portfolio,
        &market,
        &FinstackConfig::default(),
        &PortfolioValuationOptions {
            metrics: RequestedMetrics::StandardPlus(vec![MetricId::Hazard01]),
            ..Default::default()
        },
    )
    .unwrap();
    let metrics = finstack_quant_portfolio::metrics::aggregate_metrics(&valuation).unwrap();

    let row = |id: &str| {
        let position = metrics.get_position_metrics(id).unwrap();
        let (key, value) = position
            .metrics
            .iter()
            .find(|(key, _)| key.as_str().starts_with("hazard01"))
            .expect("hazard01 on the position");
        (key.clone(), *value)
    };
    let (key, long) = row("LONG");
    let (_, short) = row("SHORT");
    assert!(long.abs() > 1e-6, "{long}");
    assert!(
        (short + 3.0 * long).abs() < 1e-9 * long.abs(),
        "{short} vs {long}"
    );
    assert!(
        metrics.get_total(key.as_str()).is_none(),
        "{key} must not be totalled"
    );
    assert!(metrics.get_total("hazard01").is_none());
}
