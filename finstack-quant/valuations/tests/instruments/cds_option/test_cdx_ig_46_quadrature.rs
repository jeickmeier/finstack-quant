//! Exercise both CDX spread models through the instrument API on the IG 46 ticket.

use super::cdx_ig_46::cdx_ig_46_fixture;
use super::common::usd_cent;
use finstack_quant_calibration::recalibration::pricing_options;
use finstack_quant_valuations::instruments::Instrument;
use finstack_quant_valuations::instruments::credit_derivatives::cds_option::CdsOptionSpreadModel;
use finstack_quant_valuations::metrics::MetricId;
use time::macros::date;

#[test]
fn cdx_ig_46_default_uses_the_market_model_for_value_and_risk() {
    let as_of = date!(2026 - 05 - 07);
    let (mut option, market) = cdx_ig_46_fixture();
    assert_eq!(option.spread_model, None);
    let metrics = |gamma| {
        [
            MetricId::ParSpread,
            MetricId::Delta,
            gamma,
            MetricId::Vega,
            MetricId::Cs01,
            MetricId::Dv01,
            MetricId::Theta,
        ]
    };
    let [default, explicit, dated] = [
        None,
        Some(CdsOptionSpreadModel::CdxMarket),
        Some(CdsOptionSpreadModel::Dated),
    ]
    .map(|model| {
        option.spread_model = model;
        let metrics = metrics(if model == Some(CdsOptionSpreadModel::Dated) {
            MetricId::SpreadGamma
        } else {
            MetricId::Gamma
        });
        option
            .price_with_metrics(&market, as_of, &metrics, pricing_options())
            .expect("IG 46 valuation")
    });

    assert_eq!(default.value, explicit.value);
    assert_ne!(default.value, dated.value);
    for metric in metrics(MetricId::Gamma) {
        assert_eq!(
            default.get_measures()[&metric],
            explicit.get_measures()[&metric],
            "{metric}"
        );
    }
    for metric in metrics(MetricId::SpreadGamma) {
        assert!(dated.get_measures()[&metric].is_finite(), "{metric}");
    }
    assert_ne!(
        default.get_measures()[&MetricId::ParSpread],
        dated.get_measures()[&MetricId::ParSpread]
    );
}

#[test]
fn cdx_ig_46_recovers_ticket_volatility_for_both_models() {
    let as_of = date!(2026 - 05 - 07);
    let (mut option, market) = cdx_ig_46_fixture();
    let quote = option
        .instrument_pricing_overrides
        .market_quotes
        .implied_volatility
        .expect("CDSO volatility");
    for model in [None, Some(CdsOptionSpreadModel::Dated)] {
        option.spread_model = model;
        let premium = option.value(&market, as_of).expect("IG 46 premium");
        let recovered = option
            .implied_vol(&market, as_of, premium, usd_cent(), None)
            .expect("IG 46 implied volatility");
        assert!((recovered - quote).abs() < 1e-7, "{model:?}, {recovered}");
    }
}
