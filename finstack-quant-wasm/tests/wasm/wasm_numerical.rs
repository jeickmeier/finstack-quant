//! Run the independent Core and Analytics reference checks on the actual wasm32
//! target. Each suite calls production Rust directly. The packaged JavaScript
//! facade exercises the host conversions separately.

#![cfg(target_arch = "wasm32")]

use wasm_bindgen_test::wasm_bindgen_test;

// Reuse the target-independent checks without pulling the full native
// test-utils dependency graph into the WASM test package.
#[path = "../../../finstack-quant/test-utils/src/assert/risk.rs"]
mod risk;
use risk::{matches_risk, matches_risk_abs};

#[path = "../../../finstack-quant/core/tests/math/deterministic_growth.rs"]
mod deterministic_growth;
#[path = "../../../finstack-quant/core/tests/data/effective_rates.rs"]
mod effective_rates;
#[path = "../../../finstack-quant/core/tests/data/elementary.rs"]
mod elementary;
#[path = "../../../finstack-quant/core/tests/data/ratio_certificates.rs"]
mod ratio_certificates;

#[path = "../../../finstack-quant/analytics/tests/analytics/numerical_parity.rs"]
mod numerical_parity;
#[path = "../../../finstack-quant/analytics/tests/analytics/risk_inputs.rs"]
mod risk_inputs;
#[path = "../../../finstack-quant/analytics/tests/analytics/support.rs"]
mod support;

#[wasm_bindgen_test]
fn embedded_risk_reference_digests() {
    use sha2::{Digest, Sha256};
    use std::fmt::Write;

    let manifest: serde_json::Value = serde_json::from_str(include_str!(
        "../../../finstack-quant/analytics/tests/data/risk_v2_manifest.json"
    ))
    .expect("risk reference manifest");
    assert_eq!(manifest["version"], 2);
    let hashes = manifest["sha256"].as_object().expect("reference hashes");
    let inputs: [(&str, &[u8]); 6] = [
        (
            "risk_v2.json",
            include_bytes!("../../../finstack-quant/analytics/tests/data/risk_v2.json"),
        ),
        (
            "risk_v2_changes.csv",
            include_bytes!("../../../finstack-quant/analytics/tests/data/risk_v2_changes.csv"),
        ),
        (
            "risk_v2_seed_changes.csv",
            include_bytes!("../../../finstack-quant/analytics/tests/data/risk_v2_seed_changes.csv"),
        ),
        (
            "derived_v2.json",
            include_bytes!("../../../finstack-quant/analytics/tests/data/derived_v2.json"),
        ),
        (
            "price_returns.csv",
            include_bytes!("../../../finstack-quant/analytics/tests/data/price_returns.csv"),
        ),
        (
            "w60_inputs.csv",
            include_bytes!("../../../finstack-quant/analytics/tests/data/w60_inputs.csv"),
        ),
    ];
    assert_eq!(hashes.len(), inputs.len());
    for (name, data) in inputs {
        let mut digest = String::with_capacity(64);
        for byte in Sha256::digest(data) {
            write!(&mut digest, "{byte:02x}").expect("digest byte");
        }
        assert_eq!(hashes[name], digest, "{name}");
    }
}

#[wasm_bindgen_test]
fn exact_risk_comparisons() {
    risk::check_comparisons();
}

#[wasm_bindgen_test]
fn deterministic_elementary_words() {
    elementary::check_elementary_controls();
}

#[wasm_bindgen_test]
fn single_rounding_effective_rates() {
    effective_rates::check_effective_rates();
}

#[wasm_bindgen_test]
fn growth_and_compounding() {
    deterministic_growth::check_growth();
}

#[wasm_bindgen_test]
fn ratio_certificate_containment() {
    ratio_certificates::check_certificates();
}

#[wasm_bindgen_test]
fn scalar_panel_and_rolling_risk_words() {
    numerical_parity::shared_risk_words();
}

#[wasm_bindgen_test]
fn observation_frequencies() {
    numerical_parity::frequency_controls();
}

#[wasm_bindgen_test]
fn benchmark_and_price_routes() {
    numerical_parity::w60_and_prices();
}

#[wasm_bindgen_test]
fn derived_risk_consumers() {
    numerical_parity::derived_consumers();
}

#[wasm_bindgen_test]
fn cash_words_and_validation() {
    numerical_parity::cash_and_validation();
}
