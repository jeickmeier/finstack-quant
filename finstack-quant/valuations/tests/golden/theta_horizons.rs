//! Theta runs at 1D, 1M and 6M for every pricing golden, one family per source.
//! The survey is `metrics::theta_horizons`. The QuantLib sweeps exceed the fast
//! suite's 60-second CI budget and run nightly.

use super::pricing_common::resolve_market;
use super::schema::GoldenFixture;
use super::walk::collect_fixture_paths_under;
use crate::metrics::theta_horizons::{Case, ExpectedFailure, HORIZONS, assert_theta_finite};
use std::path::PathBuf;

/// Bond futures are physically delivered; horizons reaching `delivery_start`
/// are intentionally rejected in favor of the typed delivery result.
const EXPECTED_FAILURES: &[ExpectedFailure] = &[(
    "golden/quantlib/bond_future/ust_10y_bond_future_quantlib",
    &["6M"],
    "theta horizon reaches physical delivery",
)];

/// Fixture paths under `relative_dir` of `tests/golden/data`.
fn golden_paths(relative_dir: &str) -> Vec<PathBuf> {
    collect_fixture_paths_under(relative_dir).expect("pricing fixtures")
}

fn golden_cases(paths: Vec<PathBuf>) -> Vec<Case> {
    paths
        .into_iter()
        .map(|path| {
            let raw = std::fs::read_to_string(&path).expect("read fixture");
            let fixture: GoldenFixture = serde_json::from_str(&raw).expect("parse fixture");
            let pricing = fixture.pricing().expect("pricing body");
            let name = path
                .to_string_lossy()
                .split("data/pricing/")
                .last()
                .unwrap_or_default()
                .trim_end_matches(".json")
                .to_string();
            Case {
                market: resolve_market(&pricing.market)
                    .unwrap_or_else(|e| panic!("{name}: market: {e}")),
                instrument: pricing.instrument.to_string(),
                as_of: fixture.metadata.valuation_date.clone(),
                model: pricing.model.clone(),
                name: format!("golden/{name}"),
            }
        })
        .collect()
}

/// The golden families are a partition of every fixture under `pricing/`:
/// a new fixture directory must be added to a family here, not silently
/// skipped.
#[test]
fn golden_families_cover_every_pricing_fixture() {
    let mut families: Vec<PathBuf> = [
        golden_paths("pricing/bloomberg"),
        golden_paths("pricing/quantlib"),
        golden_paths("pricing/regression_goldens"),
    ]
    .into_iter()
    .flatten()
    .collect();
    families.sort();
    assert_eq!(
        families,
        golden_paths("pricing"),
        "theta families must cover every pricing fixture exactly once"
    );
}

fn check(family: &str, folder: &str, horizons: &[(&str, u32, &str)]) {
    let cases = golden_cases(golden_paths(folder));
    assert_theta_finite(family, &cases, horizons, EXPECTED_FAILURES);
}

#[test]
fn theta_is_finite_bloomberg_goldens() {
    check("bloomberg", "pricing/bloomberg", &HORIZONS);
}

#[test]
fn theta_is_finite_published_goldens() {
    check("published", "pricing/regression_goldens", &HORIZONS);
}

#[test]
#[ignore = "slow: QuantLib theta sweeps exceed the 60s CI budget; covered by mise run rust-test --slow"]
fn theta_is_finite_1d_quantlib_goldens() {
    check("quantlib", "pricing/quantlib", &HORIZONS[..1]);
}

#[test]
#[ignore = "slow: QuantLib theta sweeps exceed the 60s CI budget; covered by mise run rust-test --slow"]
fn theta_is_finite_1m_quantlib_goldens() {
    check("quantlib", "pricing/quantlib", &HORIZONS[1..2]);
}

#[test]
#[ignore = "slow: QuantLib theta sweeps exceed the 60s CI budget; covered by mise run rust-test --slow"]
fn theta_is_finite_6m_quantlib_goldens() {
    check("quantlib", "pricing/quantlib", &HORIZONS[2..]);
}
