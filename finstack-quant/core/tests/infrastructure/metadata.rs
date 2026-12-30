//! Producer metadata and restoration checks.

use finstack_quant_core::config::{FinstackConfig, ResultsMeta, RoundingContext, results_meta};
use serde_json::json;

#[test]
fn only_known_facts_are_stamped() {
    let meta = results_meta();
    assert_eq!(meta, ResultsMeta::default());
    assert_eq!(
        serde_json::to_value(meta).unwrap(),
        json!({"numeric_mode":"f64","version":env!("CARGO_PKG_VERSION")})
    );
    let unknown: ResultsMeta =
        serde_json::from_value(json!({"numeric_mode":"f64","parallel":null,"version":null}))
            .unwrap();
    assert_eq!(unknown.get_version(), None);
    assert_eq!(unknown.get_parallel(), None);
    assert_eq!(
        serde_json::to_value(unknown).unwrap(),
        json!({"numeric_mode":"f64"})
    );
}

#[test]
fn serial_parallel_and_historical_facts_roundtrip() {
    for parallel in [false, true] {
        let mut meta: ResultsMeta =
            serde_json::from_value(json!({"numeric_mode":"f64","version":"historic"})).unwrap();
        meta.set_parallel(parallel).unwrap();
        meta.set_timestamp(time::OffsetDateTime::UNIX_EPOCH)
            .unwrap();
        meta.set_fx_policy_applied("spot".into()).unwrap();
        meta.set_rounding_applied(RoundingContext::from(&FinstackConfig::default()))
            .unwrap();
        assert!(meta.set_fx_policy_applied("forward".into()).is_err());
        assert!(meta.set_parallel(!parallel).is_err());
        let wire = serde_json::to_value(&meta).unwrap();
        assert_eq!(wire["parallel"], parallel);
        assert_eq!(wire["rounding_applied"]["version"], 2);
        let restored: ResultsMeta = serde_json::from_value(wire).unwrap();
        assert_eq!(restored.get_version(), Some("historic"));
        assert_eq!(restored, meta);
    }
}

#[test]
fn invalid_labels_and_obsolete_fields_fail() {
    for wire in [
        json!({"numeric_mode":"decimal"}),
        json!({"numeric_mode":"f64","version":" "}),
        json!({"numeric_mode":"f64","fx_policy_applied":""}),
        json!({"numeric_mode":"f64","rounding":null}),
    ] {
        assert!(serde_json::from_value::<ResultsMeta>(wire).is_err());
    }
}
