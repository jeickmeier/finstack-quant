//! Compare registered CDX metrics under the market and fully dated models.
//! Both valuations use the same calibrated market and instrument terms.

#[path = "../tests/instruments/cds_option/cdx_ig_46.rs"]
mod cdx_ig_46;

use cdx_ig_46::{cdx_ig_46_fixture, fixture_json};
use finstack_quant_calibration::recalibration::pricing_options;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_valuations::instruments::Instrument;
use finstack_quant_valuations::instruments::credit_derivatives::cds_option::{
    CdsOption, CdsOptionSpreadModel,
};
use finstack_quant_valuations::metrics::MetricId;
use time::macros::date;

fn main() -> finstack_quant_core::Result<()> {
    let (mut option, market) = cdx_ig_46_fixture();
    compare(&option, &market)?;
    option.spread_model = Some(CdsOptionSpreadModel::Dated);
    compare(&option, &market)
}

fn compare(option: &CdsOption, market: &MarketContext) -> finstack_quant_core::Result<()> {
    let as_of = date!(2026 - 05 - 07);
    let fixture = fixture_json();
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
        let screen = fixture["expected"][name]
            .as_f64()
            .expect("CDSO observation");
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
