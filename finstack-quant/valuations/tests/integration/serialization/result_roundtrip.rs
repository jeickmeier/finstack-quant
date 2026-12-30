//! Tests for the surrounding crate component and its documented behavior.
//!
use finstack_quant_core::currency::Currency;
use finstack_quant_core::money::Money;
use finstack_quant_valuations::metrics::MetricId;
use finstack_quant_valuations::results::ValuationResult;

#[test]
fn valuation_result_roundtrip_serde() {
    // Build a simple result
    let as_of = time::macros::date!(2024 - 01 - 15);
    let mut vr = ValuationResult::stamped(
        "BOND-1",
        as_of,
        Money::new(100.0, Currency::USD).expect("valid money fixture"),
    );
    vr.set_measure(MetricId::custom("pv"), 100.0)
        .expect("finite measure");
    vr.set_measure(MetricId::Dv01, 0.0123)
        .expect("finite measure");

    // Serialize to JSON
    let json = serde_json::to_string(&vr).expect("serialize");

    // Deserialize back
    let de: ValuationResult = serde_json::from_str(&json).expect("deserialize");

    assert_eq!(de.instrument_id, "BOND-1");
    assert_eq!(de.as_of, as_of);
    assert_eq!(de.value.currency(), Currency::USD);
    assert!((de.value.amount() - 100.0).abs() < 1e-9);
    assert!(de.get_measures().get("pv").is_some());
    assert!(de.get_measures().get("dv01").is_some());
    // Ensure meta carried through
    assert_eq!(
        de.meta.get_numeric_mode(),
        finstack_quant_core::config::NUMERIC_MODE_F64
    );
}

#[test]
fn nonfinite_measure_cannot_be_published_as_null() {
    for invalid in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        let result = ValuationResult::stamped(
            "BOND-1",
            time::macros::date!(2024 - 01 - 15),
            Money::from((100_i64, Currency::USD)),
        )
        .with_measures([(MetricId::Dv01, invalid)].into());
        let error = result.expect_err("nonfinite batch");
        assert!(error.to_string().contains("dv01"));
    }
}

#[test]
fn rejected_overwrite_keeps_the_admitted_measure_and_convention() {
    let result = ValuationResult::stamped(
        "OPTION",
        time::macros::date!(2024 - 01 - 15),
        Money::from((100_i64, Currency::USD)),
    )
    .with_measures([(MetricId::Vega, 0.0)].into())
    .expect("finite batch");
    let mut wire = serde_json::to_value(result).expect("valuation");
    wire["metric_conventions"] = serde_json::json!({"vega": MetricId::Vega.convention()});
    let mut restored: ValuationResult =
        serde_json::from_value(wire.clone()).expect("valid conventions");
    assert!(restored.set_measure(MetricId::Vega, f64::NAN).is_err());
    assert_eq!(serde_json::to_value(&restored).expect("original"), wire);
    restored.retain_measures(|_| false);
    assert!(restored.get_metric_conventions().is_empty());
    wire["measures"] = serde_json::json!({});
    let error = serde_json::from_value::<ValuationResult>(wire).expect_err("orphan convention");
    assert!(error.to_string().contains("vega"));
}
