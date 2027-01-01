//! Projection factors of a calibrated FRA strip against their closed form.

use finstack_quant_calibration::api::engine;
use finstack_quant_calibration::api::schema::CalibrationEnvelope;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_goldens::data_path;
use serde::Deserialize;

#[derive(Deserialize)]
struct Reference {
    inputs: Inputs,
    expected: Expected,
}

#[derive(Deserialize)]
struct Inputs {
    envelope: CalibrationEnvelope,
    curve_id: String,
}

#[derive(Deserialize)]
struct Expected {
    factors: Vec<Factor>,
    tolerance: f64,
}

#[derive(Deserialize)]
struct Factor {
    date: Date,
    factor: f64,
}

#[test]
fn a_fra_strip_calibrates_to_its_closed_form_projection_factors() {
    let raw = std::fs::read_to_string(data_path("calibration/fra_strip.json")).expect("fixture");
    let reference: Reference = serde_json::from_str(&raw).expect("parse fixture");
    let result = engine::calibrate(&reference.inputs.envelope).expect("calibration");
    let market = MarketContext::try_from(result.result.final_market).expect("market");
    let curve = market
        .get_forward(&reference.inputs.curve_id)
        .expect("forward curve");
    assert_eq!(reference.expected.factors.len(), 3);
    for Factor { date, factor } in reference.expected.factors {
        let actual = curve.df_on_date(date).expect("projection factor");
        assert!(
            (actual - factor).abs() <= reference.expected.tolerance,
            "{date}: got {actual}, expected {factor}"
        );
    }
}
