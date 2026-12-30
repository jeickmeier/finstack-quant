//! Series transformation checks for all seven codes, including the initial levels needed
//! for inversion and small changes in large positive levels.

use finstack_quant_core::Error;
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
fn seven_codes_match_definitions() {
    let values = [1.0, 2.0, 4.0, 8.0];
    close(&transform(&values, 1).unwrap(), &values, 0.0);
    close(&transform(&values, 2).unwrap(), &[1.0, 2.0, 4.0], 0.0);
    close(&transform(&values, 3).unwrap(), &[1.0, 2.0], 0.0);
    close(
        &transform(&values, 4).unwrap(),
        &[
            0.,
            std::f64::consts::LN_2,
            1.3862943611198906,
            2.0794415416798357,
        ],
        1e-14,
    );
    close(
        &transform(&values, 5).unwrap(),
        &[std::f64::consts::LN_2; 3],
        1e-14,
    );
    close(&transform(&values, 6).unwrap(), &[0.0; 2], 1e-14);
    close(&transform(&values, 7).unwrap(), &[0.0; 2], 1e-14);
}

#[test]
fn transformations_match_base_r_fixture() {
    let fixture = load_suite_from_str::<SeriesFixture>(include_str!("../golden/series.json"))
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

#[test]
fn inverse_restores_levels_using_anchors() {
    let values = [4.0, 5.0, 7.0, 10.0, 14.0];
    for (code, anchor_count) in [(1, 0), (2, 1), (3, 2)] {
        let transformed = transform(&values, code).unwrap();
        let restored = inverse_transform(&transformed, code, &values[..anchor_count]).unwrap();
        close(&restored, &values[values.len() - restored.len()..], 1e-14);
    }

    let positive = [2.0, 3.0, 4.5, 6.75, 10.125];
    for code in 4..=7 {
        let transformed = transform(&positive, code).unwrap();
        let anchor_count = match code {
            4 => 0,
            5 => 1,
            _ => 2,
        };
        let restored = inverse_transform(&transformed, code, &positive[..anchor_count]).unwrap();
        close(
            &restored,
            &positive[positive.len() - restored.len()..],
            1e-12,
        );
    }
}

#[test]
fn invalid_inputs_are_rejected() {
    assert!(matches!(transform(&[1.0], 0), Err(Error::Validation(_))));
    assert!(matches!(
        transform(&[1.0, 2.0], 8),
        Err(Error::Validation(_))
    ));
    assert!(matches!(transform(&[1.0], 2), Err(Error::Validation(_))));
    assert!(matches!(
        transform(&[1.0, 2.0], 3),
        Err(Error::Validation(_))
    ));
    assert!(matches!(
        transform(&[0.0, 1.0], 4),
        Err(Error::Validation(_))
    ));
    assert!(matches!(
        transform(&[1.0, f64::NAN], 1),
        Err(Error::Validation(_))
    ));
    assert!(matches!(
        inverse_transform(&[1.0], 2, &[]),
        Err(Error::Validation(_))
    ));
    assert!(matches!(
        inverse_transform(&[1.0], 5, &[0.0]),
        Err(Error::Validation(_))
    ));
    assert!(matches!(
        inverse_transform(&[f64::INFINITY], 1, &[]),
        Err(Error::Validation(_))
    ));
}

#[test]
fn non_finite_arithmetic_is_rejected() {
    assert!(matches!(
        transform(&[-f64::MAX, f64::MAX], 2),
        Err(Error::Validation(_))
    ));
    assert!(matches!(
        inverse_transform(&[f64::MAX], 4, &[]),
        Err(Error::Validation(_))
    ));
    assert!(matches!(
        inverse_transform(&[f64::MAX], 2, &[f64::MAX]),
        Err(Error::Validation(_))
    ));
    assert!(matches!(
        inverse_transform(&[-2.0], 7, &[1.0, 1.0]),
        Err(Error::Validation(_))
    ));
    assert!(matches!(
        inverse_transform(&[-1000.0], 4, &[]),
        Err(Error::Validation(_))
    ));
}

#[test]
fn log_and_growth_transforms_retain_small_changes_across_large_levels() {
    let levels = [1.0e15, 1.0e15 + 1.0, 1.0e15 + 2.0];
    let t5 = transform(&levels, 5).unwrap();
    assert!((t5[0] - 1.0e-15).abs() < 1e-29);
    assert!((t5[1] - 1.0 / (1.0e15 + 1.0)).abs() < 1e-29);
    let r5 = inverse_transform(&t5, 5, &[levels[0]]).unwrap();
    close(&r5, &levels[1..], 1e-14);

    let t6 = transform(&levels, 6).unwrap();
    assert!((t6[0] + 1.0e-30).abs() < 1e-42, "t6={:?}", t6);
    let r6 = inverse_transform(&t6, 6, &levels[..2]).unwrap();
    close(&r6, &levels[2..], 1e-14);

    let t7 = transform(&levels, 7).unwrap();
    assert!((t7[0] + 1.0e-30).abs() < 1e-42, "t7={:?}", t7);
    let r7 = inverse_transform(&t7, 7, &levels[..2]).unwrap();
    close(&r7, &levels[2..], 1e-14);

    let extreme = [1.0e-200, 1.0e200];
    let te5 = transform(&extreme, 5).unwrap();
    let re5 = inverse_transform(&te5, 5, &[extreme[0]]).unwrap();
    assert!((re5[0] / extreme[1] - 1.0).abs() < 1e-12);
}
