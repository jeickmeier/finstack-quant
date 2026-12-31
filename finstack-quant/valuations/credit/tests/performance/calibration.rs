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

fn case_record(
    case: &CalibrationCase,
    inputs: &CalibrationInputs,
    schedule: &Value,
    target: &Value,
) -> Value {
    assert_eq!(target["id"], case.id);
    assert_eq!(target["role"], case.role);
    assert_eq!(target["quote_id"], json!(case.quote_id));
    if case.role == "off_grid" {
        assert!(case.instrument.upfront.is_none());
    }
    let pricer = CdsTranchePricer::gaussian();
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
    let mut observed = Vec::new();
    let el_wd = projection
        .losses
        .evaluate_with_caps(
            &pricer,
            projection.index.base_correlation_curve(),
            |_, _, _, values| observed.push(values),
        )
        .expect("actual calibration EL/WD curve");
    assert_eq!(observed.len(), projection.days.len());
    let days = projection.days;
    let index = projection.index;
    let periods = projection.periods;
    assert!(index.members().is_none());
    assert_eq!(index.num_constituents(), 125);
    assert_eq!(days.len(), el_wd.len());
    assert!(!periods.is_empty());
    assert!(
        periods
            .windows(2)
            .all(|pair| pair[0].get_accrual_end() <= pair[1].get_accrual_end())
    );
    let coupon_pins = schedule["periods"].as_array().expect("coupon references");
    assert_eq!(periods.len(), coupon_pins.len());
    for (period, pin) in periods.iter().zip(coupon_pins) {
        assert_eq!(json!(period.get_accrual_start()), pin["accrual_start"]);
        assert_eq!(json!(period.get_accrual_end()), pin["accrual_end"]);
        assert_eq!(json!(period.get_payment_date()), pin["payment_date"]);
    }
    let pins = target["days"].as_array().expect("daily references");
    assert_eq!(days.len(), pins.len());
    let limit = target["fraction_limit"].as_f64().expect("EL and WD limit");
    let calendar = schedule["days"].as_array().expect("daily schedule");
    assert_eq!(calendar.len(), days.len());
    let mut records = Vec::with_capacity(days.len());
    for (i, day) in days.iter().enumerate() {
        // Every recovery strike exceeds the maximum 40% recovery.
        // Its common reference is stored once alongside each civil date.
        let date = &calendar[i];
        let pin = &pins[i];
        let point = &el_wd[i];
        let caps = &observed[i];
        assert_eq!(json!(day.date), date[0]);
        assert_eq!(day.payment, day.date);
        assert!(day.date > as_of);
        assert_eq!(json!(day.period), date[1]);
        assert!(point.el_fraction >= 0.0 && point.wd_fraction >= 0.0);
        assert!(point.wd_fraction.abs() <= limit);
        let expected = pin[0].as_f64().expect("expected EL");
        assert!(
            (point.el_fraction - expected).abs() <= limit,
            "{} {} loss {}",
            case.id,
            day.date,
            point.el_fraction
        );
        for (cap, target) in caps.iter().zip([&pin[1], &date[2], &pin[2], &date[2]]) {
            let reference = target.as_f64().expect("cap reference");
            assert!(
                (cap - reference).abs() <= CAP_LIMIT,
                "{} {} cap {cap} vs {reference}",
                case.id,
                day.date
            );
        }
        records.push(json!({"date":day.date, "period":day.period,"payment_date":day.payment,"raw_caps":caps,"el":point.el_fraction,"wd":point.wd_fraction}));
    }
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
        "pv_error_bound": USD_LIMIT, "days": records,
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
        .map(|(case, pin)| case_record(case, &inputs, &reference, pin))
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
        "evidence_schema_version": 3,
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
