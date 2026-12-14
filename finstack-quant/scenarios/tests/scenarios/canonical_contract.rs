//! Canonical bytes, hash, and insertion-order invariance for scenario specifications.

use finstack_quant_core::canonical::{content_hash, to_canonical_bytes};
use finstack_quant_scenarios::ScenarioSpec;

fn scenario_json(attrs: &str) -> String {
    include_str!("../data/canonical/scenario.json").replace(
        r#""attrs":{"desk":"rates","region":"us"}"#,
        &format!(r#""attrs":{attrs}"#),
    )
}

#[test]
fn scenario_spec_has_golden_canonical_bytes_hash_and_order_invariance() {
    let first = ScenarioSpec::from_json(&scenario_json(r#"{"desk":"rates","region":"us"}"#))
        .expect("first scenario is strictly valid");
    let second = ScenarioSpec::from_json(&scenario_json(r#"{"region":"us","desk":"rates"}"#))
        .expect("second scenario is strictly valid");

    let canonical = to_canonical_bytes(&first).expect("scenario canonicalizes");
    assert_eq!(canonical, include_bytes!("../data/canonical/scenario.json"));
    assert_eq!(
        content_hash(&first).expect("scenario hashes"),
        include_str!("../data/canonical/scenario.sha256").trim()
    );
    assert_eq!(
        canonical,
        to_canonical_bytes(&second).expect("reverse-order scenario canonicalizes")
    );
}
