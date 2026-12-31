//! Regression checks through the IG 46 instrument and calibrated market.
//! The golden runner compares the original ticket to the archived screen.

use super::cdx_ig_46::cdx_ig_46_fixture;
use finstack_quant_calibration::recalibration::{CachedRecalibrationProvider, pricing_options};
use finstack_quant_valuations::instruments::Instrument;
use finstack_quant_valuations::instruments::credit_derivatives::cds_option::{
    CdsOptionSpreadModel, CdsOptionStrike,
};
use finstack_quant_valuations::market::conventions::CdsValuationConvention;
use finstack_quant_valuations::market::conventions::ids::CdsDocClause;
use finstack_quant_valuations::metrics::MetricId;
use finstack_quant_valuations::recalibration::{
    HazardRecalibrationAction, HazardRecalibrationRequest, QuoteBump, RecalibrationProvider,
};
use rust_decimal::Decimal;
use std::sync::Arc;
use time::macros::date;

/// The IG 46 coupon gives two directly quoted ways to specify a par strike.
/// Exercise conversion, including its treatment in risk, belongs to the pricer.
#[test]
fn cdx_ig_46_par_spread_and_price_strikes_match() {
    let as_of = date!(2026 - 05 - 07);
    let (mut option, market) = cdx_ig_46_fixture();
    assert_eq!(option.coupon_bp, Some(Decimal::from(100)));
    for model in [None, Some(CdsOptionSpreadModel::Dated)] {
        option.spread_model = model;
        let keys = [
            MetricId::Dv01,
            MetricId::Recovery01,
            MetricId::Cs01,
            MetricId::Delta,
            if model == Some(CdsOptionSpreadModel::Dated) {
                MetricId::SpreadGamma
            } else {
                MetricId::Gamma
            },
            MetricId::Vega,
        ];
        let [spread, price] = [
            CdsOptionStrike::Spread(Decimal::new(1, 2)),
            CdsOptionStrike::CleanPricePct(Decimal::from(100)),
        ]
        .map(|strike| {
            option.strike = strike;
            option
                .price_with_metrics(&market, as_of, &keys, pricing_options())
                .expect("IG 46 par strike")
        });
        assert_eq!(spread.value, price.value, "{model:?}");
        for key in &keys {
            assert_eq!(
                spread.get_measures()[key],
                price.get_measures()[key],
                "{model:?} {key}"
            );
        }
    }
}

#[test]
fn cdx_ig_46_zero_rebootstrap_preserves_supplied_curve_npv() {
    let as_of = date!(2026 - 05 - 07);
    let (option, market) = cdx_ig_46_fixture();
    let supplied_pv = option
        .value(&market, as_of)
        .expect("supplied market npv")
        .amount();

    let shared = Arc::new(market.clone());
    let zero_hazard = CachedRecalibrationProvider::default()
        .rebuild_hazard_curve(&HazardRecalibrationRequest {
            hazard: market.get_hazard(&option.credit_curve_id).expect("hazard"),
            source_market: Arc::clone(&shared),
            target_market: shared,
            discount_curve_id: option.discount_curve_id.clone(),
            doc_clause: Some(CdsDocClause::IsdaNa),
            cds_valuation_convention: Some(CdsValuationConvention::BloombergCdswClean),
            deal_quote_override: None,
            action: HazardRecalibrationAction::SpreadBump(QuoteBump::ParallelBp(0.0)),
        })
        .expect("zero-bump hazard rebootstrap");
    let zero_market = market.insert(zero_hazard).expect("insert market curve");
    let zero_pv = option
        .value(&zero_market, as_of)
        .expect("zero-bump market npv")
        .amount();

    // A zero-bump rebootstrap must preserve the supplied curve.
    assert!(
        (zero_pv - supplied_pv).abs() < 1e-6,
        "zero-bump rebootstrap should reproduce the supplied-curve NPV: supplied={supplied_pv}, zero={zero_pv}",
    );
}
