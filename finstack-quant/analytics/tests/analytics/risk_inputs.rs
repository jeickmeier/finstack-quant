//! Transport only. The same independent binary64 inputs feed native and wasm32 tests.

use serde::Deserialize;
use std::collections::HashSet;

#[derive(Deserialize)]
struct Registration {
    version: u32,
    risk_ids: Vec<String>,
    derived_ids: Vec<String>,
}

pub(crate) fn registered_ids<'a>(ids: impl Iterator<Item = &'a str>, derived: bool) {
    let manifest: Registration =
        serde_json::from_str(include_str!("../data/risk_v2_manifest.json")).unwrap();
    assert_eq!(manifest.version, 2);
    let expected = if derived {
        manifest.derived_ids
    } else {
        manifest.risk_ids
    };
    assert_eq!(expected.len(), if derived { 6 } else { 129 });
    let mut seen = HashSet::new();
    for id in &expected {
        assert!(!id.is_empty() && seen.insert(id), "{id}");
    }
    assert_eq!(ids.collect::<Vec<_>>(), expected);
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RiskInputs {
    version: u32,
    opening: String,
    cases: Vec<RiskCase>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct RiskCase {
    pub(crate) id: String,
    pub(crate) frequency: String,
    pub(crate) factor: String,
    pub(crate) cash: String,
    pub(crate) periodic: String,
    pub(crate) width: usize,
    pub(crate) returns: Vec<(String, usize)>,
    pub(crate) excess: Vec<(String, usize)>,
    pub(crate) sharpe: String,
    pub(crate) volatility: String,
    pub(crate) period_volatility: String,
    pub(crate) rolling_sharpe: Vec<String>,
    pub(crate) rolling_volatility: Vec<String>,
}

pub(crate) fn risk_cases() -> Vec<RiskCase> {
    let inputs: RiskInputs = serde_json::from_str(include_str!("../data/risk_v2.json")).unwrap();
    assert_eq!(inputs.version, 2);
    assert_eq!(inputs.opening, "1900-01-01");
    registered_ids(inputs.cases.iter().map(|case| case.id.as_str()), false);
    inputs.cases
}

pub(crate) fn number(word: &str) -> f64 {
    match word {
        "nan" => f64::NAN,
        "inf" => f64::INFINITY,
        "-inf" => f64::NEG_INFINITY,
        _ => {
            assert_eq!(word.len(), 16, "{word}");
            assert!(word.bytes().all(|c| matches!(c, b'0'..=b'9' | b'a'..=b'f')));
            let value = f64::from_bits(u64::from_str_radix(word, 16).unwrap());
            assert!(value.is_finite(), "nonfinite values require explicit tags");
            value
        }
    }
}

pub(crate) fn expand(runs: &[(String, usize)]) -> Vec<f64> {
    runs.iter()
        .flat_map(|(word, n)| {
            assert!(*n > 0);
            std::iter::repeat_n(number(word), *n)
        })
        .collect()
}
