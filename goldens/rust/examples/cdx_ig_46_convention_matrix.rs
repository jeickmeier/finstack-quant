//! Compare registered CDX metrics under the market and fully dated models.
//! Both valuations use the same calibrated market and instrument terms.

use finstack_quant_calibration::recalibration::pricing_options;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_goldens::pricing::resolve_market;
use finstack_quant_goldens::schema::GoldenFixture;
use finstack_quant_valuations::instruments::Instrument;
use finstack_quant_valuations::instruments::credit_derivatives::cds_option::{
    CdsOption, CdsOptionSpreadModel,
};
use finstack_quant_valuations::metrics::MetricId;
use time::macros::date;

fn main() -> finstack_quant_core::Result<()> {
    let fixture: GoldenFixture = serde_json::from_str(include_str!(
        "../../data/pricing/bloomberg/cds_option/cdx_ig_46_payer_atm_jun26.json"
    ))
    .expect("parse CDSO fixture");
    let pricing = fixture.pricing().expect("pricing body");
    let market = resolve_market(&pricing.market).expect("calibrate CDSO market");
    let mut option: CdsOption =
        serde_json::from_value(pricing.instrument["instrument"]["spec"].clone())
            .expect("parse CDSO option");
    compare(&fixture, &option, &market)?;
    option.spread_model = Some(CdsOptionSpreadModel::Dated);
    compare(&fixture, &option, &market)
}

fn compare(
    fixture: &GoldenFixture,
    option: &CdsOption,
    market: &MarketContext,
) -> finstack_quant_core::Result<()> {
    let as_of = date!(2026 - 05 - 07);
    let keys = [
        MetricId::ParSpread,
        MetricId::Delta,
        MetricId::Gamma,
        MetricId::Cs01,
        MetricId::Dv01,
        MetricId::Vega,
        MetricId::Theta,
    ];
    let result = option.price_with_metrics(market, as_of, &keys, pricing_options())?;
    let print_row = |name: &str, actual: f64| {
        let screen = fixture.expected[name];
        let diff = actual - screen;
        println!("{name:<14} {screen:>14.5} {actual:>14.5} {diff:>14.5}");
    };
    println!(
        "\n{:?} on the same S531 and index curves",
        option.effective_spread_model()
    );
    println!("USD per position, par spread in bp, delta and gamma as ratios");
    println!(
        "{:<14} {:>14} {:>14} {:>14}",
        "metric", "CDSO", "native", "difference"
    );
    print_row("npv", result.value.amount());
    for key in keys {
        print_row(key.as_str(), result.get_measures()[&key]);
    }
    Ok(())
}
