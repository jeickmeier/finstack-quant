//! Independent price and loss checks for the frozen five-knot calibration control.

use super::CdsTranchePricer;
use crate::cds_tranche::CdsTranche;
use finstack_quant_core::canonical::content_hash;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::path::PathBuf;

const BENCHMARK: &str = "calibration_base_correlation_full_plan_5_knots";
const INPUT_FIXTURE: &str = "valuation_b4_calibration.json";
// The original 2e-10 pool cap budget less 5e-14 independent quadrature uncertainty.
const CAP_LIMIT: f64 = 1.9995e-10;
const USD_LIMIT: f64 = 1e-9;

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct CalibrationInputs {
    schema_version: u32,
    benchmark: String,
    envelope_hash: String,
    as_of: Date,
    market: MarketContext,
    cases: Vec<CalibrationCase>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct CalibrationCase {
    id: String,
    role: String,
    quote_id: Option<String>,
    instrument: CdsTranche,
}

fn case_record(case: &CalibrationCase, inputs: &CalibrationInputs, target: &Value) -> Value {
    assert_eq!(target["id"], case.id);
    assert_eq!(target["role"], case.role);
    assert_eq!(target["quote_id"], json!(case.quote_id));
    if case.role == "off_grid" {
        assert!(case.instrument.upfront.is_none());
    }
    let pricer = CdsTranchePricer::new();
    let tranche = &case.instrument;
    let as_of = inputs.as_of;
    let market = &inputs.market;
    tranche.validate().expect("canonical calibration contract");
    assert!(tranche.credit_events.is_empty());
    let notional = tranche.notional.amount();
    assert!(notional.is_finite() && notional > 0.0);
    assert!(tranche.coupon_bp.is_finite());
    let projection = pricer
        .prepare_projection_inputs(tranche, market, as_of)
        .expect("actual calibration projection inputs");
    assert_eq!(projection.known_count, 0);
    let mut observed = Vec::new();
    let el_wd = projection
        .losses
        .evaluate_with_caps(
            &pricer,
            projection.index.base_correlation_curve(),
            |_, _, _, values| observed.push(values),
        )
        .expect("actual calibration EL/WD curve");
    assert_eq!(observed.len(), projection.periods.len());
    let index = projection.index;
    let periods = projection.periods;
    assert!(index.members().is_none());
    assert_eq!(index.num_constituents(), 125);
    assert_eq!(periods.len(), el_wd.len());
    assert!(!periods.is_empty());
    assert!(
        periods
            .windows(2)
            .all(|pair| pair[0].get_accrual_end() <= pair[1].get_accrual_end())
    );
    let pins = target["periods"].as_array().expect("period references");
    assert_eq!(periods.len(), pins.len());
    let limit = target["fraction_limit"].as_f64().expect("EL and WD limit");
    let records: Vec<_> = periods.iter().zip(&el_wd).zip(observed).zip(pins).map(
        |(((period, point), caps), pin)| {
            assert_eq!(json!(period.get_accrual_end()), pin["accrual_end"]);
            assert_eq!(json!(period.get_payment_date()), pin["payment_date"]);
            assert!(period.get_accrual_end() > as_of);
            assert!(point.el_fraction >= 0.0 && point.wd_fraction >= 0.0);
            assert!(point.wd_fraction.abs() <= limit);
            assert!((point.el_fraction - pin["expected_el"].as_f64().expect("expected EL")).abs() <= limit, "{} {} loss {}", case.id, period.get_accrual_end(), point.el_fraction);
            for (i,cap) in caps.iter().enumerate() {
                let reference = pin["raw_caps"][i].as_f64().expect("cap reference");
                assert!((cap-reference).abs() <= CAP_LIMIT, "{} {} cap {i}: {cap} vs {reference}",case.id,period.get_accrual_end());
            }
            json!({"accrual_start":period.get_accrual_start(), "accrual_end":period.get_accrual_end(), "payment_date":period.get_payment_date(), "raw_caps":caps, "el":point.el_fraction, "wd":point.wd_fraction})
        }
    ).collect();
    let actual_pv = pricer
        .price_tranche(tranche, market, as_of)
        .expect("calibration control PV");
    assert_eq!(actual_pv.currency(), tranche.notional.currency());
    let actual_pv = actual_pv.amount();
    let expected = target["expected_pv"].as_f64().expect("independent PV");
    assert!(
        (actual_pv - expected).abs() <= USD_LIMIT,
        "{}: {actual_pv} USD vs {expected} USD",
        case.id
    );
    json!({
        "id": case.id, "role": case.role, "quote_id":case.quote_id,
        "upfront_settlement": tranche.upfront.map(|(date, _)| date),
        "notional": notional, "actual_pv": actual_pv, "actual_pv_bits": actual_pv.to_bits(),
        "pv_error_bound": USD_LIMIT, "periods": records,
    })
}

#[test]
#[ignore = "manual B4/BC6 calibration budget export; root freezes the input fixture"]
fn base_correlation_pv_budget_export() {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(INPUT_FIXTURE);
    let bytes = std::fs::read(path).expect("root must freeze the calibration exporter fixture");
    let fixture: Value = serde_json::from_slice(&bytes).expect("calibration fixture JSON");
    let inputs: CalibrationInputs =
        serde_json::from_value(fixture.clone()).expect("calibration fixture schema");
    assert_eq!(inputs.schema_version, 1);
    assert_eq!(inputs.benchmark, BENCHMARK);
    let reference: Value = serde_json::from_str(include_str!(
        "../fixtures/tranche_calibration_reference.json"
    ))
    .expect("independent calibration pins");
    let pins = reference["cases"]
        .as_array()
        .expect("five quotes and two off-grid controls");
    assert_eq!(pins.len(), 7);
    assert_eq!(inputs.cases.len(), pins.len());
    let cases: Vec<_> = inputs
        .cases
        .iter()
        .zip(pins)
        .map(|(case, pin)| case_record(case, &inputs, pin))
        .collect();
    let tranche = &inputs.cases[0].instrument;
    let index = inputs
        .market
        .get_credit_index(&tranche.credit_index_id)
        .expect("frozen calibrated index");
    let curve = index.base_correlation_curve();
    assert_eq!(curve.len(), 5);
    assert!(curve.get_shape_report().is_monotonic);
    assert!(
        curve
            .correlations()
            .iter()
            .all(|rho| (0.0..0.999).contains(rho))
    );
    let record = json!({
        "evidence_schema_version": 2,
        "benchmark": BENCHMARK,
        "fixture_hash": content_hash(&fixture).expect("fixture hash"),
        "envelope_hash": inputs.envelope_hash,
        "contract_hash": content_hash(&json!({"as_of": inputs.as_of, "cases": inputs.cases})).expect("contract hash"),
        "market_hash": content_hash(&inputs.market).expect("market hash"),
        "knots": {
            "detachment_percent": curve.detachment_points(),
            "correlation_decimal": curve.correlations(),
        },
        "prerequisite_curve_hashes": {
            "discount": content_hash(inputs.market.get_discount(&tranche.discount_curve_id).expect("discount").as_ref()).expect("discount hash"),
            "hazard": content_hash(index.index_credit_curve().as_ref()).expect("hazard hash"),
        },
        "allowance_convention": "Compare absolute USD PV to independent fixed controls.",
        "cases": cases,
    });
    eprintln!("FQ_CALIBRATION_PV_BUDGET {record}");
}
