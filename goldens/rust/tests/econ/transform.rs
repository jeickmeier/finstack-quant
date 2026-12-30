//! Series transformation checks for all seven codes, including the initial levels needed
//! for inversion and small changes in large positive levels.

use finstack_quant_econ::{inverse_transform, transform};
use finstack_quant_test_utils::golden::load_suite_from_str;
use serde::Deserialize;

#[derive(Deserialize)]
struct SeriesFixture {
    transforms: Vec<TransformReference>,
}

#[derive(Deserialize)]
struct TransformReference {
    code: u8,
    levels: Vec<f64>,
    anchors: Vec<f64>,
    transformed: Vec<f64>,
    restored: Vec<f64>,
}

fn close(actual: &[f64], expected: &[f64], tolerance: f64) {
    assert_eq!(actual.len(), expected.len());
    for (actual, expected) in actual.iter().zip(expected) {
        assert!(
            (actual - expected).abs() <= tolerance * expected.abs().max(1.0),
            "actual {actual}, expected {expected}"
        );
    }
}

#[test]
fn transformations_match_base_r_fixture() {
    let fixture =
        load_suite_from_str::<SeriesFixture>(include_str!("../../../data/econ/series.json"))
            .expect("base R transformation fixture");
    assert_eq!(fixture.cases.len(), 1);
    assert_eq!(fixture.cases[0].transforms.len(), 7);
    for reference in &fixture.cases[0].transforms {
        let transformed = transform(&reference.levels, reference.code).expect("transform");
        close(&transformed, &reference.transformed, 2e-12);
        let restored = inverse_transform(&transformed, reference.code, &reference.anchors)
            .expect("inverse transform");
        close(&restored, &reference.restored, 2e-12);
    }
}
