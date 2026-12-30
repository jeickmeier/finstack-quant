//! Staggered adoption tests check event-time support and restrict later adopters to control
//! periods before treatment.
//! D031/D032. Reference methods and tolerances in reference/adoption.md.

use finstack_quant_econ::{
    AdoptionMethod, AdoptionSpec, BaconSpec, DidSpec, TrendBounds, adoption, bacon,
};
use finstack_quant_test_utils::golden::load_suite_from_str;
use serde::Deserialize;

fn fixture(method: AdoptionMethod) -> AdoptionSpec {
    AdoptionSpec {
        panel: DidSpec {
            entities: vec![
                1, 1, 1, 1, 1, 2, 2, 2, 2, 2, 3, 3, 3, 3, 3, 4, 4, 4, 4, 4, 5, 5, 5, 5, 5, 6, 6, 6,
                6, 6,
            ],
            periods: [1, 2, 3, 4, 5].repeat(6),
            level: 0.95,
        },
        outcomes: vec![
            1., 5., 6., 7., 8., 1., 5., 6., 7., 8., 1., 2., 3., 7., 8., 1., 2., 3., 7., 8., 1., 2.,
            3., 4., 5., 1., 2., 3., 4., 5.,
        ],
        treated: vec![
            false, true, true, true, true, false, true, true, true, true, false, false, false,
            true, true, false, false, false, true, true, false, false, false, false, false, false,
            false, false, false, false,
        ],
        method,
        horizons: vec![0, 1, 2, 3],
        not_yet: false,
        varying_base: false,
        covariates: None,
        projection: None,
        seed: None,
        draws: None,
        sensitivity: None,
    }
}

fn close(actual: f64, expected: f64, tolerance: f64) {
    assert!(
        (actual - expected).abs() <= tolerance,
        "observed {actual} expected {expected}"
    );
}

#[derive(Deserialize)]
struct Study {
    spec: DidSpec,
    y: Vec<f64>,
    treated: Vec<bool>,
    estimates: Vec<f64>,
    covariance: Vec<Vec<f64>>,
}

#[test]
fn noisy_did_matches_independent_r_and_case_weight_derivatives() {
    let suite = load_suite_from_str::<Study>(include_str!("../../../data/econ/did.json")).unwrap();
    let case = &suite.cases[0];
    let mut s = fixture(AdoptionMethod::GroupTime);
    s.panel = case.spec.clone();
    s.outcomes = case.y.clone();
    s.treated = case.treated.clone();
    s.horizons = vec![-2, 0, 1, 2];
    s.seed = Some(419);
    s.sensitivity = Some(TrendBounds {
        relative: 1.5,
        smoothness: 0.1,
    });
    let fit = adoption(&s).unwrap();
    for (i, a) in [8, 10, 11, 12].into_iter().enumerate() {
        close(fit.events[i].effect.unwrap(), case.estimates[a], 5e-9);
        for (j, b) in [8, 10, 11, 12].into_iter().enumerate() {
            close(fit.covariance[i][j], case.covariance[a][b], 5e-9);
        }
        assert!(fit.events[i].simultaneous.is_some());
    }
    close(fit.pooled.unwrap(), 7.257936507936487, 5e-9);
    close(fit.pooled_std_error.unwrap(), 0.6945725061919744, 5e-9);
    close(fit.pretrend.unwrap(), 0.04387175946996492, 5e-9);
    close(fit.pretrend_p_value.unwrap(), 0.8340923856451782, 5e-9);
    close(
        fit.events[1].relative.unwrap().lower,
        2.777651160119925,
        5e-9,
    );
    close(
        fit.events[2].smooth.unwrap().upper,
        12.638787936996996,
        5e-9,
    );

    let single = adoption(&AdoptionSpec {
        horizons: vec![-2, 0],
        ..s.clone()
    })
    .unwrap();
    let interval = single.events[1].smooth.unwrap();
    close(interval.lower, 4.896533149148719, 5e-9);
    close(interval.upper, 9.396396143780574, 5e-9);
    s.sensitivity = None;
    s.seed = None;
    s.method = AdoptionMethod::DynamicTwfe;
    let twfe = adoption(&s).unwrap();
    for (event, target) in twfe.events.iter().zip([
        -3.61102943798145,
        7.268626036530605,
        8.082621302106556,
        8.18841296743912,
    ]) {
        close(event.effect.unwrap(), target, 2e-12);
    }
    s.method = AdoptionMethod::Imputation;
    let bjs = adoption(&s).unwrap();
    for (event, target) in bjs.events.iter().zip([
        0.09090909090919082,
        7.043981481481517,
        8.841435185185212,
        5.877976190476218,
    ]) {
        close(event.effect.unwrap(), target, 2e-12);
    }
    let static_fit = bacon(&BaconSpec {
        panel: s.panel,
        outcomes: s.outcomes,
        treated: s.treated,
    })
    .unwrap();
    assert_eq!(static_fit.pairs.len(), 4);
    close(static_fit.effect, 8.2671933085501, 2e-12);
}
