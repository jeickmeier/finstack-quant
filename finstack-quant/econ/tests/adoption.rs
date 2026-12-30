//! Staggered adoption tests check event-time support and restrict later adopters to control
//! periods before treatment.
//! D031/D032. Reference methods and tolerances in reference/adoption.md.
use finstack_quant_core::Error;
use finstack_quant_econ::{
    AdoptionMethod, AdoptionSpec, BaconSpec, CleanProjection, DidSpec, ExposureRule, TrendBounds,
    adoption, bacon,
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

fn clean(rule: ExposureRule) -> CleanProjection {
    CleanProjection {
        rule,
        stabilization: 1,
        first_only: false,
        baseline: 1,
        outcome_lags: 0,
        difference_lags: 0,
        balanced: false,
        propensity: None,
        entry_covariates: None,
    }
}

fn no_never() -> AdoptionSpec {
    let mut s = fixture(AdoptionMethod::GroupTime);
    s.panel.entities.truncate(20);
    s.panel.periods.truncate(20);
    s.treated.truncate(20);
    s.outcomes.truncate(20);
    s
}

fn close(actual: f64, expected: f64, tolerance: f64) {
    assert!(
        (actual - expected).abs() <= tolerance,
        "observed {actual} expected {expected}"
    );
}

#[test]
fn constant_effect_all_supported_post_dates() {
    use AdoptionMethod::*;
    for method in [
        GroupTime,
        SunAbraham,
        DynamicTwfe,
        Imputation,
        Switching,
        LpDid,
    ] {
        let mut s = fixture(method);
        if method == LpDid {
            s.projection = Some(clean(ExposureRule::Absorbing));
        }
        let fit = adoption(&s).unwrap();
        assert_eq!(fit.supported, [0, 1, 2, 3]);
        for e in fit.events {
            close(e.effect.unwrap(), 3., 2e-12);
        }
        close(fit.pooled.unwrap(), 3., 2e-12);
    }
}

#[test]
fn later_adopters_control_only_until_they_enter() {
    let mut s = no_never();
    s.not_yet = true;
    let att = adoption(&s).unwrap();
    s.method = AdoptionMethod::LpDid;
    s.not_yet = false;
    s.projection = Some(clean(ExposureRule::Absorbing));
    let lp = adoption(&s).unwrap();
    for fit in [att, lp] {
        assert_eq!(fit.supported, [0, 1]);
        assert_eq!(fit.events[0].clusters, 4);
        assert_eq!(fit.events[1].switches, 2);
        assert_eq!(fit.events[2].effect, None);
        assert_eq!(fit.cells[0].switch_rows, [1, 6]);
        assert_eq!(fit.cells[0].control_rows, [11, 16]);
        assert_eq!(fit.cells[2].control_rows, [11, 16]);
        assert_eq!(fit.cells[4].origin, 2);
        assert_eq!(fit.cells[4].horizon, 2);
        assert!(fit.cells[4].control_rows.is_empty());
        assert_eq!(
            fit.cells[4].unavailable.as_deref(),
            Some("no clean controls")
        );
        assert_eq!(fit.cells[1].origin, 4);
        assert!(fit.cells[1].effect.is_none());
        assert!(!fit.warnings.is_empty());
    }
}

#[test]
fn bacon_includes_already_exposed_and_signed_weights() {
    let s = no_never();
    let fit = bacon(&BaconSpec {
        panel: s.panel,
        outcomes: s.outcomes,
        treated: s.treated,
    })
    .unwrap();
    close(fit.effect, 3., 2e-12);
    assert_eq!(fit.pairs.len(), 2);
    assert!(!fit.pairs[0].already_treated);
    assert!(fit.pairs[1].already_treated);
    assert_eq!(fit.pairs[1].control, Some(2));
    close(fit.pairs[1].share, 0.6666666666666666, 2e-12);
    close(fit.negative_weight, -0.6666666666666666, 2e-12);
    assert_eq!(fit.weights[2].row, 3);
    close(fit.weights[2].weight, -0.16666666666666666, 2e-12);
}

#[test]
fn varying_preperiod_uses_adjacent_changes() {
    let mut s = fixture(AdoptionMethod::GroupTime);
    s.horizons = vec![-2, 0];
    s.outcomes[11] = 5.;
    s.outcomes[12] = 6.;
    s.outcomes[16] = 5.;
    s.outcomes[17] = 6.;
    let fixed = adoption(&s).unwrap();
    close(fixed.events[0].effect.unwrap(), 0., 2e-12);
    s.varying_base = true;
    let adjacent = adoption(&s).unwrap();
    close(adjacent.events[0].effect.unwrap(), 3., 2e-12);
}

#[test]
fn reversible_entries_one_off_and_common_support() {
    let mut s = fixture(AdoptionMethod::LpDid);
    s.treated = vec![
        false, true, false, true, false, false, true, false, true, false, false, false, false,
        true, false, false, false, false, true, false, false, false, false, false, false, false,
        false, false, false, false,
    ];
    s.outcomes = vec![
        1., 5., 3., 7., 5., 1., 5., 3., 7., 5., 1., 2., 3., 7., 5., 1., 2., 3., 7., 5., 1., 2., 3.,
        4., 5., 1., 2., 3., 4., 5.,
    ];
    s.projection = Some(clean(ExposureRule::Absorbing));
    assert!(matches!(adoption(&s), Err(Error::Validation(_))));
    s.projection = Some(clean(ExposureRule::Reversible));
    let unrestricted = adoption(&s).unwrap();
    assert_eq!(unrestricted.events[0].switches, 6);
    close(unrestricted.events[0].effect.unwrap(), 3., 2e-12);
    close(unrestricted.events[1].effect.unwrap(), 0., 2e-12);
    s.projection = Some(clean(ExposureRule::OneOff));
    let isolated = adoption(&s).unwrap();
    assert_eq!(isolated.events[2].effect, None);
    s.horizons = vec![0, 1];
    let options = s.projection.as_mut().unwrap();
    options.first_only = true;
    options.balanced = true;
    let first = adoption(&s).unwrap();
    assert_eq!(first.events[0].switches, 4);
    assert_eq!(first.events[1].switches, 4);
    assert_eq!(first.cells[1].switch_rows, [13, 18]);
    s.projection.as_mut().unwrap().stabilization = 2;
    let stable = adoption(&s).unwrap();
    assert_eq!(stable.events[0].switches, 2);
    s.projection.as_mut().unwrap().propensity = Some(vec![1.; 30]);
    assert!(matches!(adoption(&s),Err(Error::Validation(msg)) if msg.contains("overlap")));
}

#[test]
fn switching_exit_direction_and_stable_comparisons() {
    let mut s = fixture(AdoptionMethod::Switching);
    s.horizons = vec![0];
    s.treated = vec![
        false, true, true, false, false, false, true, true, false, false, false, true, true, true,
        true, false, true, true, true, true, false, false, false, false, false, false, false,
        false, false, false,
    ];
    s.outcomes = vec![
        1., 5., 6., 4., 5., 1., 5., 6., 4., 5., 1., 5., 6., 7., 8., 1., 5., 6., 7., 8., 1., 2., 3.,
        4., 5., 1., 2., 3., 4., 5.,
    ];
    let fit = adoption(&s).unwrap();
    assert!(fit.cells[1].exit);
    assert_eq!(fit.cells[1].control_rows, [13, 18]);
    close(fit.cells[1].effect.unwrap(), 3., 2e-12);
    assert_eq!(fit.events[0].switches, 6);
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
    let suite = load_suite_from_str::<Study>(include_str!("golden/did.json")).unwrap();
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

#[test]
fn whole_path_coverage_on_independent_bernoulli_panels() {
    let mut s = fixture(AdoptionMethod::GroupTime);
    s.panel.entities = (1..=96).flat_map(|id| [id; 4]).collect();
    s.panel.periods = [1, 2, 3, 4].repeat(96);
    s.treated = [
        [false, true, true, true].repeat(32),
        [false, false, true, true].repeat(32),
        vec![false; 128],
    ]
    .concat();
    s.horizons = vec![-2, 0, 1, 2];
    s.draws = Some(199);
    let mut covered = 0;
    let mut count = 0;
    for (i, values) in include_str!("data/adoption_coverage.txt")
        .lines()
        .enumerate()
    {
        assert!(values.bytes().all(|b| b == b'0' || b == b'1'));
        s.outcomes = values.bytes().map(|b| f64::from(b == b'1')).collect();
        s.seed = Some(i as u32);
        let fit = adoption(&s).unwrap();
        assert_eq!(fit.supported, [-2, 0, 1, 2]);
        if fit.events.iter().all(|e| {
            e.simultaneous
                .is_some_and(|b| b.lower <= 0. && b.upper >= 0.)
        }) {
            covered += 1;
        }
        count += 1;
    }
    assert_eq!(count, 512);
    assert!(
        (465..=503).contains(&covered),
        "covered {covered} full paths of 512"
    );
}

#[test]
fn conditional_changes_entry_scores_and_predetermined_lags_match_r() {
    let mut s = fixture(AdoptionMethod::GroupTime);
    s.horizons = vec![0];
    s.panel.entities = (1..=8).flat_map(|id| [id; 4]).collect();
    s.panel.periods = [1, 2, 3, 4].repeat(8);
    s.outcomes = vec![
        1., 3., 8., 7., 3., 4., 5., 10., 2., 2., 9., 12., 0., 5., 6., 9., 4., 1., 4., 7., 2., 2.,
        1., 8., 3., 4., 4., 4., 2., 2., 4., 4.,
    ];
    s.treated = [[false, false, true, true].repeat(4), vec![false; 16]].concat();
    // The exhaustive 256-point R sign distribution has its 95% quantile
    // strictly inside one atom, with over five Monte Carlo SEs to either edge.
    let joint = adoption(&AdoptionSpec {
        seed: Some(931),
        draws: Some(65535),
        horizons: vec![-2, 0, 1],
        ..s.clone()
    })
    .unwrap();
    close(joint.critical_value.unwrap(), 2.293658554627823, 2e-12);
    let x: Vec<Vec<f64>> = [0., 0., 0., 1., 0., 1., 1., 1.]
        .into_iter()
        .flat_map(|a| vec![vec![a]; 4])
        .collect();
    s.covariates = Some(x.clone());
    let adjusted = adoption(&s).unwrap();
    close(adjusted.events[0].effect.unwrap(), 1.166666666666666, 2e-12);
    close(
        adjusted.events[0].std_error.unwrap(),
        1.104494186930069,
        5e-9,
    );
    s.method = AdoptionMethod::LpDid;
    s.covariates = None;
    let mut lp = clean(ExposureRule::Absorbing);
    lp.propensity = Some(
        [0.75, 0.75, 0.75, 0.25, 0.75, 0.25, 0.25, 0.25]
            .into_iter()
            .flat_map(|p| [p; 4])
            .collect(),
    );
    s.projection = Some(lp.clone());
    let fixed = adoption(&s).unwrap();
    close(fixed.events[0].effect.unwrap(), 1.166666666666668, 2e-12);
    close(fixed.events[0].std_error.unwrap(), 1.432913376891644, 5e-9);
    lp.propensity = None;
    lp.entry_covariates = Some(x);
    s.projection = Some(lp.clone());
    let fitted = adoption(&s).unwrap();
    let probabilities = fitted.cells[0].propensity.as_ref().unwrap();
    close(probabilities[0], 0.75, 5e-9);
    close(probabilities[5], 0.25, 5e-9);
    close(fitted.events[0].effect.unwrap(), 1.166666666669635, 5e-9);
    close(fitted.events[0].std_error.unwrap(), 1.104494186921692, 5e-9);
    lp.entry_covariates = None;
    lp.outcome_lags = 1;
    lp.difference_lags = 1;
    lp.baseline = 2;
    s.projection = Some(lp);
    let lags = adoption(&s).unwrap();
    close(lags.events[0].effect.unwrap(), 4.393382352941178, 2e-12);
    close(lags.events[0].std_error.unwrap(), 1.352831425309477, 5e-9);
    assert_eq!(lags.cells[0].clean_start, Some(1));
    assert_eq!(lags.cells[0].clean_end, Some(3));
}

#[test]
fn invalid_and_unidentified_paths_are_explicit() {
    let mut s = fixture(AdoptionMethod::GroupTime);
    s.panel.periods[3] = 8;
    assert!(matches!(adoption(&s), Err(Error::Validation(_))));
    s.panel.periods[3] = 4;
    s.horizons = vec![i32::MIN, 0, i32::MAX];
    let extreme = adoption(&s).unwrap();
    assert_eq!(extreme.supported, [0]);
    assert_eq!(extreme.events[0].effect, None);
    assert_eq!(extreme.events[2].effect, None);
    s.horizons = vec![0, 1];
    s.seed = Some(33);
    s.draws = Some(1);
    assert!(matches!(adoption(&s), Err(Error::Validation(_))));
    s.draws = Some(99);
    s.sensitivity = Some(TrendBounds {
        relative: 1.,
        smoothness: 1.,
    });
    assert!(matches!(adoption(&s), Err(Error::Validation(_))));
    s.sensitivity = None;
    s.horizons = vec![0, 0];
    assert!(matches!(adoption(&s), Err(Error::Validation(_))));
    s.horizons = vec![0];
    s.covariates = Some(vec![vec![1.]; 30]);
    assert!(adoption(&s).is_err());
}

#[test]
fn balancing_freezes_the_full_risk_set_and_input_indices() {
    let mut s = fixture(AdoptionMethod::LpDid);
    s.horizons = vec![0, 3];
    s.projection = Some(clean(ExposureRule::Absorbing));
    // Original row numbering is independent of calendar sorting.
    s.panel.entities.swap(1, 26);
    s.panel.periods.swap(1, 26);
    s.outcomes.swap(1, 26);
    s.treated.swap(1, 26);
    let changing = adoption(&s).unwrap();
    assert_eq!(changing.events[0].switches, 4);
    assert_eq!(changing.events[1].switches, 2);
    assert_eq!(changing.cells[0].control_rows, [11, 16, 21, 1]);
    s.projection.as_mut().unwrap().balanced = true;
    let balanced = adoption(&s).unwrap();
    assert_eq!(balanced.events[0].switches, 2);
    assert_eq!(balanced.events[1].switches, 2);
    for index in [0, 2] {
        assert_eq!(balanced.cells[index].switch_rows, [26, 6]);
        assert_eq!(balanced.cells[index].control_rows, [21, 1]);
        assert_eq!(balanced.cells[index].clean_end, Some(5));
        close(balanced.cells[index].effect.unwrap(), 3., 2e-12);
    }
}
