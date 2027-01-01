//! Independent ESS smoothing and Huber fits. See robust_scale.md for provenance.

use finstack_quant_core::table::TableEnvelope;
use finstack_quant_curve_fit::{ModelSpec, Outcome, fit};
use finstack_quant_goldens::suite::{Expectation, GoldenAssert, load_suite_from_str};
use serde::Deserialize;

#[derive(Deserialize)]
struct Case {
    id: String,
    inputs: Inputs,
    expected: Expected,
}

#[derive(Deserialize)]
struct Inputs {
    spec: ModelSpec,
    data: TableEnvelope,
}

#[derive(Deserialize)]
struct Expected {
    weight_sum: f64,
    effective_sample_size: Expectation,
    scale: Option<Expectation>,
    threshold: Option<Expectation>,
    predictions: [Expectation; 12],
}

#[test]
fn kish_and_frozen_scales_match_scipy_rlm_and_r() {
    let suite =
        load_suite_from_str::<Case>(include_str!("../../../data/curve_fit/robust_scale.json"))
            .expect("scale suite");
    let ids = [
        "kish_smoothing",
        "lower_mad_0",
        "lower_mad_1",
        "lower_mad_5",
    ];
    assert_eq!(suite.cases.len(), ids.len());
    for (case, id) in suite.cases.iter().zip(ids) {
        assert_eq!(case.id, id);
        let model = fit(&case.inputs.spec, &case.inputs.data).expect("fit");
        let diagnostics = model.get_diagnostics();
        assert_eq!(diagnostics.cohorts.len(), 1);
        let cohort = &diagnostics.cohorts[0];
        let reference = &case.expected;
        assert_eq!(cohort.outcome, Outcome::Converged {});
        assert_eq!(cohort.weight_sum, reference.weight_sum);
        let check = GoldenAssert::new(&suite.meta, id);
        check
            .expected(
                "effective sample size",
                cohort.effective_sample_size,
                &reference.effective_sample_size,
            )
            .expect("Kish size");
        for (name, actual, expected) in [
            ("scale", cohort.scale, &reference.scale),
            ("threshold", cohort.threshold, &reference.threshold),
        ] {
            if id == "kish_smoothing" {
                assert!(actual.is_none() && expected.is_none());
            } else {
                check
                    .expected(
                        name,
                        actual.expect("Huber summary"),
                        expected.as_ref().expect("Huber reference"),
                    )
                    .expect("Huber estimate");
            }
        }
        let predictions = model.predict(&case.inputs.data).expect("predictions");
        assert_eq!(predictions.len(), reference.predictions.len());
        for (i, (value, expected)) in predictions.iter().zip(&reference.predictions).enumerate() {
            check
                .expected(&format!("row {i}"), *value, expected)
                .expect("fitted spread");
        }
    }
}
