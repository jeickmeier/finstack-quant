//! Finite homogeneous pool loss against SciPy.

use finstack_quant_goldens::data_path;
use finstack_quant_models::correlation::CopulaSpec;
use finstack_quant_valuations::instruments::credit_derivatives::cds_tranche::{
    PoolLossParams, expected_pool_loss,
};
use serde::Deserialize;

/// Twice the pricer's absolute integration budget, as a fraction of pool notional.
const LOSS_TOLERANCE: f64 = 2e-10;

#[derive(Debug, Deserialize)]
struct Reference {
    cases: Vec<Case>,
}

#[derive(Debug, Deserialize)]
struct Case {
    n: u16,
    pd: f64,
    correlation: f64,
    cap: f64,
    recovery: f64,
    expected_loss: f64,
}

impl Case {
    fn params(&self) -> PoolLossParams {
        PoolLossParams {
            num_constituents: self.n,
            default_probability: self.pd,
            recovery_rate: self.recovery,
            correlation: self.correlation,
            copula: CopulaSpec::Gaussian,
        }
    }
}

fn load<T: serde::de::DeserializeOwned>(relative: &str) -> T {
    let raw = std::fs::read_to_string(data_path(relative)).expect("read reference");
    serde_json::from_str(&raw).expect("parse reference")
}

#[test]
fn expected_pool_loss_matches_scipy() {
    let reference: Reference = load("valuations/production_tranche_loss_reference.json");
    assert_eq!(reference.cases.len(), 10);
    for case in &reference.cases {
        let actual = expected_pool_loss(&case.params(), case.cap).expect("expected loss");
        assert!(
            (actual - case.expected_loss).abs() < LOSS_TOLERANCE,
            "{case:?}: {actual:.15}"
        );
    }
}
