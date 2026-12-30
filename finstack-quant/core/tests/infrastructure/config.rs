//! Tests for the surrounding crate component and its documented behavior.
//!
use finstack_quant_core::config::{
    CurrencyScalePolicy, FinstackConfig, RoundingContext, RoundingMode,
};
use finstack_quant_core::currency::Currency;
use serde_json::json;
use std::collections::BTreeMap;

#[test]
fn currency_scale_rejects_invalid_construction_and_preserves_policy_on_failed_update() {
    let mut policy = CurrencyScalePolicy::new(BTreeMap::from([(Currency::USD, 4)]))
        .expect("supported decimal scale");
    for scale in [29, 1 << 31, u32::MAX] {
        assert!(CurrencyScalePolicy::new(BTreeMap::from([(Currency::USD, scale)])).is_err());
        assert!(policy.set_scale(Currency::USD, scale).is_err());
        assert!(policy.set_scale(Currency::EUR, scale).is_err());
        assert_eq!(
            policy.get_overrides(),
            &BTreeMap::from([(Currency::USD, 4)])
        );
    }
}

#[test]
fn currency_scale_rejects_invalid_config_and_context_json() {
    for scale in [29, 1 << 31, u32::MAX] {
        for field in ["ingest_scale", "output_scale"] {
            let mut value = serde_json::to_value(FinstackConfig::default()).expect("config JSON");
            value["rounding"][field]["overrides"]["USD"] = json!(scale);
            let error = serde_json::from_value::<FinstackConfig>(value)
                .expect_err("unsupported decimal scale");
            assert!(error.to_string().contains("0..=28"));
        }
        for field in ["ingest_scale_by_currency", "output_scale_by_currency"] {
            let mut value = serde_json::to_value(RoundingContext::from(&FinstackConfig::default()))
                .expect("context JSON");
            value[field]["USD"] = json!(scale);
            let error = serde_json::from_value::<RoundingContext>(value)
                .expect_err("unsupported snapshot decimal scale");
            assert!(error.to_string().contains("0..=28"));
        }
    }
}

#[test]
fn rounding_snapshots_roundtrip_each_explicit_mode_and_boundary_scale() {
    for mode in [
        RoundingMode::Bankers,
        RoundingMode::MidpointAwayFromZero,
        RoundingMode::Floor,
        RoundingMode::Ceil,
        RoundingMode::TowardZero,
    ] {
        for scale in [0, 2, 28] {
            let cfg = FinstackConfig::default()
                .with_rounding_mode(Some(mode))
                .unwrap()
                .with_ingest_scale(Currency::USD, scale)
                .unwrap()
                .with_output_scale(Currency::USD, scale)
                .unwrap();
            assert!(cfg.with_rounding_mode(None).is_err());
            assert_eq!(cfg.get_rounding_mode(), Some(mode));
            let encoded = serde_json::to_value(&cfg).expect("config JSON");
            assert_eq!(
                encoded["rounding"]["output_scale"]["overrides"]["USD"],
                scale
            );
            let decoded: FinstackConfig = serde_json::from_value(encoded).expect("valid config");
            assert_eq!(decoded.get_ingest_scale(Currency::USD), Some(scale));
            let context = RoundingContext::from(&decoded);
            let restored: RoundingContext =
                serde_json::from_value(serde_json::to_value(&context).expect("context JSON"))
                    .expect("valid context");
            assert_eq!(restored, context);
            assert_eq!(restored.get_ingest_scale(Currency::USD), Some(scale));
            assert_eq!(restored.get_output_scale(Currency::USD), scale);
            assert_eq!(restored.get_rounding_mode(), Some(mode));
        }
    }
}

#[test]
fn reject_duplicate_keys_and_inconsistent_snapshots() {
    for json in [
        r#"{"rounding":{"ingest_scale":{"overrides":{"USD":2}},"output_scale":{"overrides":{}}}}"#,
        r#"{"rounding":{"ingest_scale":{"overrides":{}},"output_scale":{"overrides":{"USD":1,"USD":2}}}}"#,
        r#"{"rounding":{"ingest_scale":{"overrides":{}},"output_scale":{"overrides":{}}},"extensions":{"a.b.v0":1,"a.b.v0":2}}"#,
    ] {
        assert!(serde_json::from_str::<FinstackConfig>(json).is_err());
    }
    for json in [
        r#"{"version":1,"ingest_scale_by_currency":{},"output_scale_by_currency":{}}"#,
        r#"{"version":2,"ingest_scale_by_currency":{"USD":2},"output_scale_by_currency":{}}"#,
        r#"{"version":2,"ingest_scale_by_currency":{},"output_scale_by_currency":{"USD":2,"USD":3}}"#,
        r#"{"version":2,"ingest_scale_by_currency":{},"output_scale_by_currency":{},"tolerances":{}}"#,
    ] {
        assert!(serde_json::from_str::<RoundingContext>(json).is_err());
    }
}
#[test]
fn currency_scale_schema_bounds_policy_and_snapshot_values() {
    let policy = serde_json::to_value(schemars::schema_for!(CurrencyScalePolicy)).unwrap();
    let context = serde_json::to_value(schemars::schema_for!(RoundingContext)).unwrap();
    for map in [
        &policy["properties"]["overrides"],
        &context["properties"]["ingest_scale_by_currency"],
        &context["properties"]["output_scale_by_currency"],
    ] {
        assert_eq!(map["additionalProperties"]["minimum"], 0);
        assert_eq!(map["additionalProperties"]["maximum"], 28);
    }
}

#[test]
fn config_extensions_roundtrip() {
    let mut cfg = FinstackConfig::default();
    cfg = cfg
        .with_rounding_mode(Some(RoundingMode::MidpointAwayFromZero))
        .expect("valid mode");
    cfg.extensions
        .insert("custom.section.v1", json!({ "alpha": 1, "beta": true }))
        .expect("valid extension key");

    let encoded = serde_json::to_string(&cfg).expect("serialize");
    let decoded: FinstackConfig = serde_json::from_str(&encoded).expect("deserialize");

    assert_eq!(
        decoded.get_rounding_mode(),
        Some(RoundingMode::MidpointAwayFromZero)
    );
    let section = decoded
        .extensions
        .get("custom.section.v1")
        .expect("section exists");
    assert_eq!(section["alpha"], 1);
    assert_eq!(section["beta"], true);
}

#[test]
fn config_extensions_serde_roundtrip() {
    let json = r#"{
        "rounding": {
            "mode": "bankers",
            "ingest_scale": { "overrides": {} },
            "output_scale": { "overrides": {} }
        }
    }"#;

    let cfg: FinstackConfig = serde_json::from_str(json).expect("deserialize");
    assert_eq!(cfg.get_rounding_mode(), Some(RoundingMode::Bankers));
    assert!(cfg.extensions.is_empty());
}
/// A misspelled top-level config key must not silently select defaults.
#[test]
fn finstack_config_rejects_unknown_top_level_field() {
    let json = r#"{
        "rounding": {
            "mode": "bankers",
            "ingest_scale": {"overrides": {}},
            "output_scale": {"overrides": {}}
        },
        "roundingmode": "floor"
    }"#;
    let error = serde_json::from_str::<FinstackConfig>(json)
        .expect_err("a misspelled top-level key must be rejected");
    assert!(
        error.to_string().contains("roundingmode"),
        "error must name the offending key: {error}"
    );
}

#[test]
fn rounding_policy_rejects_unknown_field() {
    let json = r#"{
        "rounding": {
            "mode": "bankers",
            "ingest_scale": {"overrides": {}},
            "output_scale": {"overrides": {}},
            "output_scaal": {"overrides": {}}
        }
    }"#;
    let error = serde_json::from_str::<FinstackConfig>(json)
        .expect_err("a misspelled rounding-policy key must be rejected");
    assert!(error.to_string().contains("output_scaal"));
}

#[test]
fn tolerance_config_rejects_unknown_field() {
    let json = r#"{
        "rounding": {
            "mode": "bankers",
            "ingest_scale": {"overrides": {}},
            "output_scale": {"overrides": {}}
        },
        "tolerances": {"generic_epsilon": 1e-10, "generic_epsilonn": 1e-9}
    }"#;
    let error = serde_json::from_str::<FinstackConfig>(json)
        .expect_err("the retired tolerance field must be rejected");
    assert!(error.to_string().contains("tolerances"));
}

#[test]
fn finstack_config_still_accepts_valid_minimal_config() {
    let json = r#"{
        "rounding": {
            "mode": "bankers",
            "ingest_scale": {"overrides": {}},
            "output_scale": {"overrides": {}}
        }
    }"#;
    let config: serde_json::Result<FinstackConfig> = serde_json::from_str(json);
    assert!(
        config.is_ok(),
        "minimal valid config must deserialize: {config:?}"
    );
}

#[test]
fn finstack_config_still_accepts_valid_extensions() {
    let json = r#"{
        "rounding": {
            "mode": "bankers",
            "ingest_scale": {"overrides": {}},
            "output_scale": {"overrides": {}}
        },
        "extensions": {"calibration.config.v1": {"anything": 1}}
    }"#;
    let config: serde_json::Result<FinstackConfig> = serde_json::from_str(json);
    assert!(
        config.is_ok(),
        "valid extensions must deserialize: {config:?}"
    );
}

#[test]
fn rounding_mode_is_optional_and_never_defaulted() {
    // Record 012 #8/#9: no default mode, an absent mode stays absent on the
    // wire, and no implicit ingest scale exists.
    let cfg = FinstackConfig::default();
    assert_eq!(cfg.get_rounding_mode(), None);
    assert_eq!(cfg.get_ingest_scale(Currency::USD), None);
    assert_eq!(
        cfg.ingest_rounding(Currency::USD).expect("no override"),
        None
    );
    let encoded = serde_json::to_value(&cfg).expect("config JSON");
    assert!(encoded["rounding"].get("mode").is_none());
    let context = serde_json::to_value(RoundingContext::from(&cfg)).expect("context JSON");
    assert!(context.get("mode").is_none());
    let decoded: FinstackConfig = serde_json::from_str(
        r#"{"rounding":{"ingest_scale":{"overrides":{}},"output_scale":{"overrides":{}}}}"#,
    )
    .expect("mode may be absent");
    assert_eq!(decoded, cfg);

    assert!(cfg.with_ingest_scale(Currency::USD, 2).is_err());
    assert_eq!(cfg.get_ingest_scale(Currency::USD), None);
}
