//! Numerical references in tests/reference/survival.R, survival 3.8.6 and nnet 7.3.20.
//!
//! Keep age, calendar quarter and forecast horizon distinct in the fixtures.
//! Scoring cases also exercise dependent facilities, censoring at a tied
//! close and the difference between missing point scores and missing errors.

use super::*;
use crate::schema::credit::{
    competing_risks_example, evaluate_survival_example, predict_survival_example, survival_example,
};
use finstack_quant_core::Result;

fn close(v: f64, target: f64) {
    assert!((v - target).abs() < 1e-12, "{v} != {target}");
}

#[test]
fn aalen_johansen_counts_entries_events_and_censors_at_close() -> Result<()> {
    let mut spec = survival_example();
    let fit = survival(&spec)?;
    assert_eq!(fit.at_risk, [6, 3]);
    assert_eq!(fit.censored, [1, 1]);
    close(fit.curve[0].survival, 0.6666666666666666);
    close(fit.curve[1].survival, 0.2222222222222222);
    close(fit.curve[1].incidence[0], 0.3888888888888889);
    close(fit.curve[1].incidence[1], 0.3888888888888889);
    // The last facility first enters at age two.
    spec.histories[5].entry = 2;
    spec.histories[5].quarters.remove(0);
    let late = survival(&spec)?;
    assert_eq!(late.at_risk, [5, 3]);
    close(late.curve[1].survival, 0.2);
    spec.as_of = 1;
    let earlier = survival(&spec)?;
    assert_eq!(earlier.pending, 1);
    assert_eq!(earlier.at_risk, [5]);
    assert_eq!(earlier.censored, [3]);
    Ok(())
}

#[test]
fn delayed_labels_do_not_change_previous_results() -> Result<()> {
    let mut spec = competing_risks_example();
    spec.sample.as_of = 1;
    let old = competing_risks(&spec)?;
    spec.sample.histories[3].quarters[1].event = Some(ExitCause::Refinancing);
    assert_eq!(competing_risks(&spec)?, old);
    spec.sample.as_of = 2;
    spec.sample.histories[3].quarters[0].available = 3;
    assert_eq!(survival(&spec.sample)?.pending, 1);
    assert_eq!(competing_risks(&spec)?.counts, [4, 1, 2]);
    Ok(())
}

#[test]
fn separate_loan_closure_from_later_issuer_default() -> Result<()> {
    let mut loans = survival_example();
    loans.histories = vec![loans.histories[1].clone(), loans.histories[3].clone()];
    loans.histories[0].issuer = "A".into();
    loans.histories[1].issuer = "A".into();
    loans.histories[1].facility = Some("new".into());
    let loan_fit = survival(&loans)?;
    assert_eq!(loan_fit.at_risk, [2, 1]);
    close(loan_fit.curve[1].incidence[0], 0.5);
    let mut issuer = loans;
    issuer.population = RiskPopulation::Borrower;
    issuer.causes = vec![ExitCause::Default];
    assert!(survival(&issuer).is_err());
    issuer.histories.remove(0);
    issuer.histories[0].facility = None;
    let borrower = survival(&issuer)?;
    close(borrower.curve[0].survival, 1.);
    close(borrower.curve[1].incidence[0], 1.);
    Ok(())
}

#[test]
fn inactive_loans_and_conflicting_keys_are_rejected() {
    let mut spec = survival_example();
    spec.histories[4].quarters[0].event = Some(ExitCause::Default);
    assert!(survival(&spec).is_err());
    spec.histories[4].quarters[0].event = None;
    spec.histories[4].quarters[1].period = 4;
    assert!(survival(&spec).is_err());
    spec.histories[4] = spec.histories[3].clone();
    assert!(survival(&spec).is_err());
    spec.histories.remove(4);
    spec.histories[0].quarters[0].known = 1;
    assert!(survival(&spec).is_err());
}

#[test]
fn hazard_projection_preserves_the_intercept_when_extreme_exposures_cancel() -> Result<()> {
    // The two opposing contributions cancel exactly. The stored intercept
    // is log(1/9), so the conditional default probability is one tenth.
    let saved = predict_survival_example();
    let names = vec!["up".into(), "down".into()];
    let spec = PredictSurvivalSpec {
        fit: CompetingRisksFit {
            names: names.clone(),
            coefficients: vec![vec![-2.1972245773362196, 2., -2.]],
            ..saved.fit
        },
        names,
        x: vec![vec![f64::MAX, f64::MAX]],
        ..saved
    };
    let fit = predict_survival(&spec)?;
    close(fit.curve[0].hazards[0], 0.1);
    Ok(())
}

#[test]
fn binary_duration_and_baseline_paths_conserve_probability() -> Result<()> {
    let spec = predict_survival_example();
    let fit = predict_survival(&spec)?;
    close(fit.curve[0].hazards[0], 0.1);
    close(fit.curve[1].hazards[0], 0.2);
    close(fit.curve[1].incidence[0], 0.28);
    close(fit.curve[1].survival, 0.72);
    // Separate saved duration model with unit log-age slope. Conditional
    // odds are age/9. The table uses the product of conditional survival
    // probabilities over ages 1..12, rounded to double precision.
    let mut spec = PredictSurvivalSpec {
        fit: CompetingRisksFit {
            names: vec![],
            duration: true,
            coefficients: vec![vec![-2.1972245773362196, 1.]],
            ..spec.fit
        },
        names: vec![],
        x: vec![vec![]; 12],
        ..spec
    };
    let path = predict_survival(&spec)?;
    let expected = [
        (0.1, 0.09999999999999998, 0.9),
        (0.18181818181818182, 0.26363636363636367, 0.7363636363636363),
        (0.25, 0.44772727272727275, 0.5522727272727272),
        (0.3076923076923077, 0.6176573426573426, 0.3823426573426573),
        (0.35714285714285715, 0.7542082917082917, 0.24579170829170827),
        (0.4, 0.852524975024975, 0.14747502497502496),
        (0.4375, 0.9170452984515485, 0.08295470154845154),
        (0.47058823529411764, 0.9560828050625845, 0.04391719493741552),
        (0.5, 0.9780414025312922, 0.02195859746870776),
        (0.5263157894736842, 0.98959855909377, 0.010401440906229992),
        (0.55, 0.9953193515921965, 0.004680648407803496),
        (0.5714285714285714, 0.9979940078252271, 0.002005992174772927),
    ];
    assert_eq!(path.curve.len(), expected.len());
    for (row, (hazard, incidence, survival)) in path.curve.iter().zip(expected) {
        close(row.hazards[0], hazard);
        close(row.incidence[0], incidence);
        close(row.survival, survival);
    }
    spec.fit.coefficients[0].pop();
    assert!(predict_survival(&spec).is_err());
    Ok(())
}

fn grouped(groups: &[[usize; 3]], shift: f64, unit: f64) -> CompetingRisksSpec {
    let mut spec = competing_risks_example();
    spec.names = vec!["stress".into()];
    spec.sample.histories.clear();
    for (i, &counts) in groups.iter().enumerate() {
        for (j, n) in counts.into_iter().enumerate() {
            for _ in 0..n {
                let x = vec![shift + unit * i as f64];
                let event = [None, Some(ExitCause::Default), Some(ExitCause::Refinancing)][j];
                spec.sample.histories.push(SurvivalHistory {
                    issuer: format!("issuer-{}", spec.sample.histories.len()),
                    facility: Some("loan".into()),
                    entry: 1,
                    quarters: vec![SurvivalQuarter {
                        period: 1,
                        available: 1,
                        known: 0,
                        x,
                        event,
                    }],
                });
            }
        }
    }
    spec
}

fn with_predictor() -> CompetingRisksSpec {
    grouped(&[[4, 1, 3], [4, 2, 1], [3, 4, 2]], -1., 1.)
}

#[test]
fn grouped_hazards_agree_with_penalized_newton_after_translation_and_rescaling() -> Result<()> {
    // Independent grouped likelihood, default probabilities and two-step
    // cumulative incidence from reference/survival.R.
    // Raw intercepts and slopes tabulated offline from survival.R using
    // x_new = shift + unit*x and the equivalent squared-slope penalty.
    // Raw intercept uncertainty includes the translated slope uncertainty. Path checks constrain cancellation
    // between the large offset and the slope after translation.
    for (binary, designs, log_likelihood, pd) in [
        (
            false,
            [
                (
                    0.0,
                    1.0,
                    0.01,
                    vec![
                        [-1.757960229582408, 2.834493888916692],
                        [-0.685086326072195, 0.664415439767294],
                    ],
                    2e-06,
                ),
                (
                    10000000.0,
                    1.0,
                    0.01,
                    vec![
                        [-28344940.64712715, 2.834493888916692],
                        [-6644155.082759266, 0.664415439767294],
                    ],
                    2e-06,
                ),
                (
                    10000000.0,
                    100.0,
                    100.0,
                    vec![
                        [-283451.1468518988, 0.02834493888916692],
                        [-66442.22906305548, 0.00664415439767294],
                    ],
                    2e-08,
                ),
            ],
            -18.483_047_451_127_1,
            [0.102834493888917, 0.597165506111083, 0.459044369595466],
        ),
        (
            false,
            [
                (
                    0.0,
                    1.0,
                    0.0,
                    vec![
                        [-1.791759469228049, 2.890371757896159],
                        [-std::f64::consts::LN_2, std::f64::consts::LN_2],
                    ],
                    2e-06,
                ),
                (
                    10000000.0,
                    1.0,
                    0.0,
                    vec![
                        [-28903719.37072106, 2.890371757896159],
                        [-6931472.4987466335, std::f64::consts::LN_2],
                    ],
                    2e-06,
                ),
                (
                    10000000.0,
                    100.0,
                    0.0,
                    vec![
                        [-289038.96754908515, 0.028903717578961593],
                        [-69315.41120317508, 0.006931471805599453],
                    ],
                    2e-08,
                ),
            ],
            -18.482162640900142,
            [0.1, 0.6, 0.46],
        ),
        (
            true,
            [
                (
                    0.0,
                    1.0,
                    0.01,
                    vec![[-2.169056442774188, 2.563850140542642]],
                    2e-06,
                ),
                (
                    10000000.0,
                    1.0,
                    0.01,
                    vec![[-25638503.574482862, 2.563850140542642]],
                    2e-06,
                ),
                (
                    10000000.0,
                    100.0,
                    100.0,
                    vec![[-256387.18311070697, 0.02563850140542642]],
                    2e-08,
                ),
            ],
            -9.981442897996487,
            [0.102563850140543, 0.597436149859457, 0.638724648257272],
        ),
        (
            true,
            [
                (
                    0.0,
                    1.0,
                    0.0,
                    vec![[-2.19722457733622, 2.60268968544438]],
                    2e-06,
                ),
                (
                    10000000.0,
                    1.0,
                    0.0,
                    vec![[-26026899.05166838, 2.60268968544438]],
                    2e-06,
                ),
                (
                    10000000.0,
                    100.0,
                    0.0,
                    vec![[-260271.16576901538, 0.0260268968544438]],
                    2e-08,
                ),
            ],
            -9.98094640400705,
            [0.1, 0.6, 0.64],
        ),
    ] {
        for (shift, unit, penalty, beta, slope_tol) in designs {
            let mut s = if binary {
                let mut sample = grouped(&[[9, 1, 0], [4, 6, 0]], shift, unit);
                sample.sample.causes.truncate(1);
                sample
            } else {
                grouped(&[[6, 1, 3], [2, 6, 2]], shift, unit)
            };
            s.ridge = penalty;
            let fit = competing_risks(&s)?;
            assert_eq!(fit.names, s.names);
            assert_eq!(fit.causes, s.sample.causes);
            assert_eq!(fit.coefficients.len(), beta.len());
            for (b, reference) in fit.coefficients.iter().zip(beta) {
                assert_eq!(b.len(), 2);
                assert!(
                    (b[0] - reference[0]).abs() < 2e-6 + shift * slope_tol,
                    "{b:?} vs {reference:?}"
                );
                assert!((b[1] - reference[1]).abs() < slope_tol);
            }
            assert!((fit.log_likelihood - log_likelihood).abs() < 1e-7);
            let path = predict_survival(&PredictSurvivalSpec {
                names: s.names,
                entry: 1,
                scenario: "base".into(),
                fit,
                x: vec![vec![shift], vec![shift + unit]],
            })?;
            for (actual, target) in [
                path.curve[0].hazards[0],
                path.curve[1].hazards[0],
                path.curve[1].incidence[0],
            ]
            .into_iter()
            .zip(pd)
            {
                assert!((actual - target).abs() < 1e-7, "{actual} vs {target}");
            }
        }
    }
    let s = grouped(&[[6, 1, 3], [2, 6, 2]], 1e15, 1.);
    assert!(competing_risks(&s).is_err());
    Ok(())
}

#[test]
fn multinomial_matches_nnet_and_normalizes_across_exits() -> Result<()> {
    let spec = with_predictor();
    let fit = competing_risks(&spec)?;
    let expected = [
        -0.594139208919908,
        0.797601181839115,
        -0.620492236414304,
        -0.111352469067922,
    ];
    assert_eq!(fit.names, spec.names);
    assert_eq!(fit.causes, spec.sample.causes);
    assert_eq!(fit.coefficients.len(), 2);
    assert!(fit.coefficients.iter().all(|b| b.len() == 2));
    for (v, target) in fit.coefficients.iter().flatten().zip(expected) {
        assert!((v - target).abs() < 2e-6, "{v} vs {target}");
    }
    assert!((fit.log_likelihood + 24.4184010148146).abs() < 1e-9);
    let path = predict_survival(&PredictSurvivalSpec {
        fit,
        entry: 1,
        scenario: "base".into(),
        names: spec.names,
        x: vec![vec![0.25]; 12],
    })?;
    assert!((path.curve[0].hazards[0] - 0.306747951368744).abs() < 1e-6);
    for row in path.curve {
        close(row.survival + row.incidence.iter().sum::<f64>(), 1.);
    }
    Ok(())
}

#[test]
fn reject_separation_until_explicitly_penalized() -> Result<()> {
    let mut spec = with_predictor();
    for history in &mut spec.sample.histories {
        let row = &mut history.quarters[0];
        row.x[0] = f64::from(row.event == Some(ExitCause::Default));
    }
    assert!(competing_risks(&spec).is_err());
    spec.ridge = 0.2;
    assert!(competing_risks(&spec)?.coefficients[0][1] > 0.);
    spec.sample.causes.push(ExitCause::Prepayment);
    assert!(competing_risks(&spec).is_err());
    Ok(())
}

#[test]
fn one_exit_fit_uses_logit_with_a_risk_set_per_quarter() -> Result<()> {
    let mut spec = competing_risks_example();
    spec.sample.causes = vec![ExitCause::Default];
    spec.sample.population = RiskPopulation::Borrower;
    for h in &mut spec.sample.histories {
        h.facility = None;
        for q in &mut h.quarters {
            if q.event == Some(ExitCause::Refinancing) {
                q.event = None;
            }
        }
    }
    spec.duration = true;
    let fit = competing_risks(&spec)?;
    assert_eq!(fit.counts, [7, 2]);
    let path = predict_survival(&PredictSurvivalSpec {
        fit,
        entry: 1,
        scenario: "base".into(),
        names: vec![],
        x: vec![vec![]; 2],
    })?;
    let km = survival(&spec.sample)?;
    close(path.curve[0].hazards[0], 0.16666666666666666);
    close(path.curve[1].hazards[0], 0.3333333333333333);
    close(path.curve[1].incidence[0], km.curve[1].incidence[0]);
    Ok(())
}

#[test]
fn compensated_scores_use_exits_before_censoring_and_competing_controls() -> Result<()> {
    let mut spec = evaluate_survival_example();
    let fit = evaluate_survival(&spec)?;
    assert_eq!(fit.count, 6);
    assert_eq!(fit.censored, 1);
    // At the first close two loans exit and one of the four remaining
    // loans is censored. Each fully observed second quarter weighs 4/3.
    close(fit.observed.unwrap(), 0.3888888888888889);
    close(fit.brier.unwrap(), 0.15333333333333332);
    close(fit.auc.unwrap(), 0.8441558441558441);
    close(fit.observed_se.unwrap(), 0.260578653323524);
    close(fit.brier_se.unwrap(), 0.106627597011489);
    close(fit.auc_se.unwrap(), 0.252449786703519);
    spec.rows[0].issuer = spec.rows[4].issuer.clone();
    spec.rows[0].facility = Some("other".into());
    let clustered = evaluate_survival(&spec)?;
    assert_eq!(clustered.issuers, 5);
    assert_eq!(clustered.auc_se, None);
    assert_eq!(clustered.observed_se, None);
    assert_eq!(clustered.brier, fit.brier);
    assert_ne!(clustered.brier_se, fit.brier_se);
    for row in &mut spec.rows {
        row.probability = 0.2;
    }
    close(evaluate_survival(&spec)?.auc.unwrap(), 0.5);
    spec.as_of = 11;
    let pending = evaluate_survival(&spec)?;
    assert_eq!(pending.pending, 6);
    assert!(pending.brier.is_none());
    Ok(())
}

#[test]
fn no_tail_support_withholds_scores() -> Result<()> {
    let mut spec = evaluate_survival_example();
    spec.rows.truncate(3);
    let fit = evaluate_survival(&spec)?;
    assert!(fit.expected.is_some());
    assert!(fit.observed.is_none() && fit.brier.is_none() && fit.auc.is_none());
    assert!(!fit.warnings.is_empty());
    Ok(())
}

#[test]
fn evaluation_blocks_outcomes_after_loan_closure() {
    let mut spec = evaluate_survival_example();
    spec.as_of = 14;
    let mut later = spec.rows[1].clone();
    later.origin = 11;
    later.observed = 2;
    later.event = None;
    later.available = 13;
    spec.rows.push(later);
    assert!(evaluate_survival(&spec).is_err());
    spec.rows[6].event = Some(ExitCause::Default);
    assert!(evaluate_survival(&spec).is_err());
    spec.rows[6].facility = Some("new".into());
    assert!(evaluate_survival(&spec).is_ok());
}

#[test]
fn contractual_payoff_extinguishes_exposure_exactly_at_term() -> Result<()> {
    let mut spec = competing_risks_example();
    spec.maturity_age = Some(2);
    spec.sample.causes.insert(1, ExitCause::Maturity);
    assert!(competing_risks(&spec).is_err());
    spec.sample.histories[5].quarters[1].event = Some(ExitCause::Maturity);
    let fit = competing_risks(&spec)?;
    assert_eq!(fit.counts, [4, 2, 1, 2]);
    assert_eq!(fit.coefficients.len(), 2);
    let request = PredictSurvivalSpec {
        fit,
        entry: 1,
        scenario: "base".into(),
        names: vec![],
        x: vec![vec![]; 4],
    };
    let curve = predict_survival(&request)?.curve;
    // Four non-events and one terminal payoff form the reference category.
    close(curve[0].survival, 0.5555555555555556);
    close(curve[0].incidence[1], 0.);
    close(curve[1].survival, 0.);
    close(curve[1].incidence[1], 0.30864197530864196);
    close(curve[1].incidence[0], 0.345679012345679);
    close(curve[1].incidence[2], 0.345679012345679);
    assert_eq!(curve[1].incidence, curve[3].incidence);
    assert_eq!(curve[2].hazards, [0.; 3]);
    assert!(
        predict_survival(&PredictSurvivalSpec {
            entry: 3,
            ..request
        })
        .is_err()
    );
    spec.sample.histories[2].quarters[0].event = Some(ExitCause::Maturity);
    assert!(competing_risks(&spec).is_err());
    Ok(())
}

#[test]
fn constant_jackknife_does_not_convert_roundoff_to_uncertainty() -> Result<()> {
    let mut spec = evaluate_survival_example();
    let base = spec.rows.remove(0);
    spec.rows = (0..11)
        .map(|i| SurvivalForecast {
            issuer: format!("borrower-{i}"),
            probability: 0.1,
            observed: 2,
            event: None,
            available: 12,
            ..base.clone()
        })
        .collect();
    let fit = evaluate_survival(&spec)?;
    close(fit.brier.unwrap(), 0.01);
    assert!(fit.brier_se.is_none());
    Ok(())
}

#[test]
fn censored_work_limit_retains_point_scores_and_support_counts() -> Result<()> {
    let mut spec = evaluate_survival_example();
    let base = spec.rows[0].clone();
    spec.rows = (0..23000)
        .map(|i| SurvivalForecast {
            issuer: i.to_string(),
            event: (i % 3 == 0).then_some(ExitCause::Default),
            probability: [0.1, 0.8, 0.2, 0.1][i % 4],
            observed: if i == 1 { 1 } else { 2 },
            available: 12,
            ..base.clone()
        })
        .collect();
    let score = evaluate_survival(&spec)?;
    assert_eq!((score.count, score.censored), (23000, 1));
    close(score.observed.unwrap(), 0.33336232010087397);
    assert!(score.auc.is_some() && score.brier.is_some() && score.brier_se.is_none());
    assert!(score.warnings.iter().any(|s| s.contains("work or memory")));
    spec.rows[1].observed = 2;
    let complete = evaluate_survival(&spec)?;
    close(complete.observed.unwrap(), 0.3333478260869565);
    assert!(complete.brier_se.is_some() && complete.observed_se.is_some());
    Ok(())
}

#[test]
fn multinomial_without_predictor_variation_uses_closed_form_mle() -> Result<()> {
    // Offline Python decimal (prec=50) references for counts [12 open, 3 refinancing, 2 prepayment]:
    //   ln(3/12)  = -1.3862943611198906188344...
    //   ln(2/12)  = -1.7917594692280550008124...
    //   log_lik   = 12*ln(12/17) + 3*ln(3/17) + 2*ln(2/17) = -13.663615824375449948465...
    const EXPECTED_REFI_INTERCEPT: f64 = -1.386_294_361_119_890_6;
    const EXPECTED_PREPAY_INTERCEPT: f64 = -1.791_759_469_228_055;
    const EXPECTED_LOG_LIK: f64 = -13.663_615_824_375_45;

    let build_spec = |names: Vec<String>, x: Vec<f64>, ridge: f64| {
        let mut spec = competing_risks_example();
        spec.sample.population = RiskPopulation::Facility;
        spec.sample.causes = vec![ExitCause::Refinancing, ExitCause::Prepayment];
        spec.sample.as_of = 1;
        spec.sample.histories.clear();
        spec.names = names;
        spec.duration = false;
        spec.ridge = ridge;
        spec.maturity_age = None;
        for (event, count) in [
            (None, 12usize),
            (Some(ExitCause::Refinancing), 3),
            (Some(ExitCause::Prepayment), 2),
        ] {
            for _ in 0..count {
                let idx = spec.sample.histories.len();
                spec.sample.histories.push(SurvivalHistory {
                    issuer: format!("issuer-{idx}"),
                    facility: Some("term".into()),
                    entry: 1,
                    quarters: vec![SurvivalQuarter {
                        period: 1,
                        available: 1,
                        known: 0,
                        x: x.clone(),
                        event,
                    }],
                });
            }
        }
        spec
    };

    let intercept_only = competing_risks(&build_spec(vec![], vec![], 0.0))?;
    assert_eq!(intercept_only.iterations, 0);
    assert_eq!(intercept_only.counts, [12, 3, 2]);
    assert_eq!(intercept_only.coefficients.len(), 2);
    assert_eq!(intercept_only.coefficients[0].len(), 1);
    assert_eq!(intercept_only.coefficients[1].len(), 1);
    assert!((intercept_only.coefficients[0][0] - EXPECTED_REFI_INTERCEPT).abs() < 1e-13);
    assert!((intercept_only.coefficients[1][0] - EXPECTED_PREPAY_INTERCEPT).abs() < 1e-13);
    assert!((intercept_only.log_likelihood - EXPECTED_LOG_LIK).abs() < 1e-13);

    let constant_predictor = competing_risks(&build_spec(vec!["const_x".into()], vec![3.5], 0.5))?;
    assert_eq!(constant_predictor.iterations, 0);
    assert_eq!(constant_predictor.counts, [12, 3, 2]);
    assert_eq!(constant_predictor.coefficients.len(), 2);
    assert_eq!(constant_predictor.coefficients[0].len(), 2);
    assert_eq!(constant_predictor.coefficients[1].len(), 2);
    assert!((constant_predictor.coefficients[0][0] - EXPECTED_REFI_INTERCEPT).abs() < 1e-13);
    assert!((constant_predictor.coefficients[0][1] - 0.0).abs() < 1e-13);
    assert!((constant_predictor.coefficients[1][0] - EXPECTED_PREPAY_INTERCEPT).abs() < 1e-13);
    assert!((constant_predictor.coefficients[1][1] - 0.0).abs() < 1e-13);
    assert!((constant_predictor.log_likelihood - EXPECTED_LOG_LIK).abs() < 1e-13);
    Ok(())
}
