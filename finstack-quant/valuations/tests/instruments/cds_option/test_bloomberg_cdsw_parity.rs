//! Check the CDS underlying each IG option against its calibrated quote recipe.
//! Settlement invoices and quote DV01s are distinct from valuation-date measures.

use super::cdx_ig_46::{calibrated_market, fixture_json};
use finstack_quant_calibration::recalibration::pricing_options;
use finstack_quant_core::dates::Date;
use finstack_quant_valuations::instruments::Instrument;
use finstack_quant_valuations::instruments::credit_derivatives::cds_option::pricer::synthetic_underlying_cds;
use finstack_quant_valuations::metrics::MetricId;
use rust_decimal::Decimal;
use time::macros::date;

fn check_linked_cds(fixture: &serde_json::Value, as_of: Date) {
    let market = calibrated_market(fixture);
    let option = serde_json::from_value(fixture["instrument"]["instrument"]["spec"].clone())
        .expect("CDSO instrument");
    let mut cds = synthetic_underlying_cds(&option, as_of).expect("linked CDS");
    let credit = market.get_hazard(&option.credit_curve_id).expect("CDX");
    let recipe = credit.hazard_calibration().expect("index calibration");
    let source = recipe
        .calibration_inputs()
        .iter()
        .find(|input| input.pillar_date == cds.premium_leg.end)
        .expect("quoted index maturity");
    let risk = recipe
        .spread_risk_inputs()
        .iter()
        .find(|input| input.pillar_date == cds.premium_leg.end)
        .expect("par replay maturity");
    assert_eq!(source.quote["type"], "cds_quoted_spread");
    assert_eq!(
        source.quote["coupon_bp"],
        cds.premium_leg.coupon_bp.as_f64()
    );
    assert_eq!(risk.quote["type"], "cds_par_spread");

    let measures = [MetricId::Cs01, MetricId::Dv01, MetricId::RiskyAnnuity];
    let mark = cds
        .price_with_metrics(&market, as_of, &measures, pricing_options())
        .expect("underlying CDS valuation");
    assert!(mark.value.amount() < 0.0);
    for key in measures {
        assert!(mark.get_measures()[&key] > 0.0, "{key}");
    }

    let par = cds
        .zero_upfront_spread(&market, as_of)
        .expect("clean par spread");
    let replay = risk.quote["spread_bp"].as_f64().expect("par quote");
    assert!(
        (par - replay).abs() < 1e-7,
        "linked CDS {par} bp, replay {replay} bp"
    );
    cds.premium_leg.coupon_bp = Decimal::try_from(replay).expect("par coupon");
    let pv = cds
        .value_raw(&market, as_of)
        .expect("linked CDS at its par coupon");
    assert!(pv.abs() < 0.01, "par PV {pv}");
}

#[test]
fn cdx_ig_46_linked_spot_cds_reconciliation() {
    check_linked_cds(&fixture_json(), date!(2026 - 05 - 07));
}

#[test]
fn cdx_ig_47_linked_spot_cds_reconciliation() {
    let fixture = serde_json::from_str(include_str!(
        "../../golden/data/pricing/bloomberg/cds_option/cdx_ig_47_17_payer_atm_mar27.json"
    ))
    .expect("IG 47 CDSO");
    check_linked_cds(&fixture, date!(2026 - 12 - 16));
}
