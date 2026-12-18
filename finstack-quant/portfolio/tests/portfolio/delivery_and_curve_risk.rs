//! Independent PV-only shocks against the strict portfolio metric path.

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::market_data::bumps::{BumpSpec, MarketBump, MarketDataTarget};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::{
    DiscountCurve, ForwardCurve, NelsonSiegelModel, ParametricCurve,
};
use finstack_quant_core::money::fx::{FxMatrix, SimpleFxProvider};
use finstack_quant_portfolio::Portfolio;
use finstack_quant_portfolio::position::{Position, PositionUnit};
use finstack_quant_portfolio::types::Entity;
use finstack_quant_portfolio::valuation::{
    PortfolioValuation, PortfolioValuationOptions, RequestedMetrics, value_portfolio,
};
use finstack_quant_valuations::instruments::Instrument;
use finstack_quant_valuations::instruments::fx::fx_option::{
    FxOption, FxOptionDelivery, FxOptionPosition,
};
use finstack_quant_valuations::instruments::rates::irs::InterestRateSwap;
use finstack_quant_valuations::metrics::MetricId;
use std::sync::Arc;
use time::macros::date;

fn single_lot(instrument: impl Instrument + 'static, as_of: Date) -> Portfolio {
    let id = instrument.id().to_owned();
    let position = Position::new("P", "E", id, Arc::new(instrument), 1.0, PositionUnit::Units)
        .expect("one lot");
    Portfolio::builder("STRICT")
        .base_currency(Currency::USD)
        .as_of(as_of)
        .entity(Entity::new("E"))
        .position(position)
        .build()
        .expect("portfolio")
}

fn price(book: &Portfolio, market: &MarketContext, metrics: Vec<MetricId>) -> PortfolioValuation {
    let options = PortfolioValuationOptions {
        strict_risk: true,
        metrics: RequestedMetrics::Only(metrics),
    };
    let strict =
        value_portfolio(book, market, &Default::default(), &options).expect("strict price");
    let best_effort = value_portfolio(
        book,
        market,
        &Default::default(),
        &PortfolioValuationOptions {
            strict_risk: false,
            ..options
        },
    )
    .expect("best-effort price");
    assert_eq!(strict.as_of, book.as_of);
    assert_eq!(strict.total_base_currency, best_effort.total_base_currency);
    let row = strict.get_position_value("P").unwrap();
    let other = best_effort.get_position_value("P").unwrap();
    assert_eq!(row.value_native, other.value_native);
    assert_eq!((row.fx_rate, row.fx_triangulated), (None, None));
    assert_eq!((other.fx_rate, other.fx_triangulated), (None, None));
    assert!(other.risk_metrics_complete && other.inapplicable_metrics.is_empty());
    assert_eq!(
        row.valuation_result.as_ref().map(|result| &result.measures),
        other
            .valuation_result
            .as_ref()
            .map(|result| &result.measures)
    );
    strict
}

fn reported(result: &PortfolioValuation, metric: MetricId) -> f64 {
    let row = result.get_position_value("P").expect("priced position");
    assert!(row.risk_metrics_complete && row.inapplicable_metrics.is_empty());
    row.valuation_result
        .as_ref()
        .expect("pricing result")
        .metric(metric)
        .expect("requested metric")
        * row.metric_scale
}

#[test]
fn exercised_fx_call_moves_one_hundred_usd_per_pip_before_delivery() {
    let as_of = date!(2026 - 12 - 08);
    let mut option = FxOption::example().expect("EUR/USD call");
    option.expiry = date!(2026 - 12 - 07);
    option.strike = 1.10;
    option.delivery = FxOptionDelivery::Physical {
        date: date!(2026 - 12 - 09),
        position: FxOptionPosition::Long,
        exercised: Some(true),
    };
    let book = single_lot(option, as_of);
    let mut curves = MarketContext::new();
    for id in ["USD-OIS", "EUR-OIS"] {
        curves = curves
            .insert(DiscountCurve::flat(id, as_of, 0.0, DayCount::Act365F).unwrap())
            .unwrap();
    }
    let mark = |spot, metrics| {
        let provider = SimpleFxProvider::new();
        provider
            .set_quotes(&[(Currency::EUR, Currency::USD, spot)])
            .expect("cash FX");
        let market = curves
            .clone()
            .insert_fx(FxMatrix::new(Arc::new(provider), None));
        price(&book, &market, metrics)
    };
    let spot = 1.20;
    let base = mark(spot, vec![MetricId::Delta]);
    let up = mark(1.2001, vec![]).total_base_currency.amount();
    let down = mark(1.1999, vec![]).total_base_currency.amount();
    assert!((base.total_base_currency.amount() - 100_000.0).abs() < 1e-7);
    assert!((up - 100_100.0).abs() < 1e-7 && (down - 99_900.0).abs() < 1e-7);
    let delta = reported(&base, MetricId::Delta);
    assert!((delta - 1_000_000.0).abs() < 1e-7);
}

#[test]
fn strict_swap_cross_gamma_matches_pv_only_repricing_in_both_representations() {
    let as_of = date!(2023 - 12 - 20);
    let swap = InterestRateSwap::example().expect("USD 5Y payer");
    let disc = swap.fixed_leg.discount_curve_id.clone();
    let fwd = swap.float_leg.forward_curve_id.clone();
    let book = single_lot(swap, as_of);
    let dc = DayCount::Act365F;
    let base = MarketContext::new()
        .insert(ForwardCurve::flat(fwd.clone(), as_of, 0.045, dc).unwrap())
        .unwrap();
    let nodal = DiscountCurve::flat(&disc, as_of, 0.04, dc).unwrap();
    let ns = ParametricCurve::builder(disc.clone())
        .base_date(as_of)
        .day_count(dc)
        .model(NelsonSiegelModel::ns(0.04, 0.0, 0.0, 2.0).unwrap())
        .build()
        .unwrap();
    for (market, target) in [
        (
            base.clone().insert(nodal).unwrap(),
            MarketDataTarget::DiscountCurve(disc.clone()),
        ),
        (
            base.insert(ns).unwrap(),
            MarketDataTarget::ParametricCurve(disc),
        ),
    ] {
        let result = price(&book, &market, vec![MetricId::IrCrossGamma]);
        let corner = |d, f| {
            let shifted = market
                .bump([
                    target.clone().into_bump(BumpSpec::parallel_bp(d)),
                    MarketBump::ForwardCurve {
                        id: fwd.clone(),
                        spec: BumpSpec::parallel_bp(f),
                    },
                ])
                .expect("independent curve bumps");
            price(&book, &shifted, vec![]).total_base_currency.amount()
        };
        // QuantLib Settlement 3M index deposit dates, 30/360 fixed,
        // ACT/365F curves. Raw USD per decimal rate squared as in the IRS
        // ir_convexity worksheet. 1e-7 USD/bp² is USD 10 per decimal².
        assert!((reported(&result, MetricId::IrCrossGamma) + 117_652_466.055_005_79).abs() < 10.0);
        for (d, f, pv) in [
            (1., 1., 252229.024312168),
            (1., -1., 243115.098135604),
            (-1., 1., 252314.754265504),
            (-1., -1., 243196.121990298),
        ] {
            assert!((corner(d, f) - pv).abs() < 1e-7, "corner {d} {f}");
        }
    }
}
