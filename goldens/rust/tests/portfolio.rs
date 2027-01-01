//! Goldens for `finstack_quant_portfolio`.

use std::collections::BTreeMap;

use finstack_quant_core::config::FinstackConfig;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_goldens::data_path;
use finstack_quant_portfolio::brinson::{BrinsonAttributionSource, SectorEffect, brinson_linked};
use finstack_quant_portfolio::metrics::aggregate_metrics;
use finstack_quant_portfolio::valuation::{
    PortfolioValuationOptions, RequestedMetrics, value_portfolio,
};
use finstack_quant_portfolio::{Portfolio, PortfolioSpec};
use finstack_quant_valuations::metrics::MetricId;
use serde::Deserialize;
use serde::de::DeserializeOwned;

fn load<T: DeserializeOwned>(name: &str) -> T {
    let path = data_path("portfolio").join(name);
    serde_json::from_str(&std::fs::read_to_string(path).expect("readable golden"))
        .expect("golden fixture")
}

fn near(label: &str, actual: f64, expected: f64, tolerance: f64) {
    assert!(
        (actual - expected).abs() <= tolerance,
        "{label}: {actual}, expected {expected}"
    );
}

#[derive(Deserialize)]
struct Link {
    tolerance: f64,
    periods: Vec<BrinsonAttributionSource>,
    expected: LinkedEffects,
}

#[derive(Deserialize)]
struct LinkedEffects {
    portfolio_return_compounded: f64,
    benchmark_return_compounded: f64,
    active_return_compounded: f64,
    linked_sectors: Vec<SectorEffect>,
    linked_allocation: f64,
    linked_selection: f64,
    linked_interaction: f64,
}

#[test]
fn linked_sector_effects_match_a_decimal_calculation() {
    let Link {
        tolerance,
        periods,
        expected,
    } = load("brinson_link.json");
    let linked = brinson_linked(&periods).expect("linked periods");
    for (label, actual, expected) in [
        (
            "portfolio",
            linked.portfolio_return_compounded,
            expected.portfolio_return_compounded,
        ),
        (
            "benchmark",
            linked.benchmark_return_compounded,
            expected.benchmark_return_compounded,
        ),
        (
            "active",
            linked.active_return_compounded,
            expected.active_return_compounded,
        ),
        (
            "allocation",
            linked.linked_allocation,
            expected.linked_allocation,
        ),
        (
            "selection",
            linked.linked_selection,
            expected.linked_selection,
        ),
        (
            "interaction",
            linked.linked_interaction,
            expected.linked_interaction,
        ),
    ] {
        near(label, actual, expected, tolerance);
    }
    assert_eq!(linked.linked_sectors.len(), expected.linked_sectors.len());
    for (actual, expected) in linked.linked_sectors.iter().zip(&expected.linked_sectors) {
        assert_eq!(actual.sector, expected.sector);
        near(
            &expected.sector,
            actual.allocation,
            expected.allocation,
            tolerance,
        );
        near(
            &expected.sector,
            actual.selection,
            expected.selection,
            tolerance,
        );
        near(
            &expected.sector,
            actual.interaction,
            expected.interaction,
            tolerance,
        );
        near(&expected.sector, actual.total, expected.total, tolerance);
    }
}

#[derive(Deserialize)]
struct SpreadRisk {
    tolerance: f64,
    portfolio: PortfolioSpec,
    market: MarketContext,
    expected: BTreeMap<String, Cs01>,
}

#[derive(Deserialize)]
struct Cs01 {
    native: f64,
    usd: f64,
}

#[test]
fn zero_coupon_spread_risk_in_native_and_base_currency() {
    let fixture: SpreadRisk = load("zero_spread_risk.json");
    let portfolio = Portfolio::from_spec(fixture.portfolio).expect("portfolio");
    let options = PortfolioValuationOptions {
        strict_risk: true,
        metrics: RequestedMetrics::Only(vec![MetricId::Cs01]),
    };
    let valuation = value_portfolio(
        &portfolio,
        &fixture.market,
        &FinstackConfig::default(),
        &options,
    )
    .expect("valuation");
    let metrics = aggregate_metrics(&valuation).expect("aggregated metrics");
    for (position_id, expected) in &fixture.expected {
        let bond = position_id.replace("POS", "ZERO");
        let key = MetricId::composite(&MetricId::Cs01, &[&bond]);
        let native = metrics.by_position[position_id.as_str()].metrics[&key];
        near(&bond, native, expected.native, fixture.tolerance);
        near(
            &bond,
            metrics.aggregated[&key].total,
            expected.usd,
            fixture.tolerance,
        );
    }
}
