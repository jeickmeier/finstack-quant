//! Compare matched-sample tests and recalibration against fixed references
//! from `tests/reference/calibration.R` and `tests/reference/calibration.py`.
//! Exercise partial results separately from malformed archives.

use super::*;
use crate::schema::evaluation::{
    encompassing_example, model_confidence_set_example, recalibrate_example,
};
use crate::{ForecastActual, ForecastPoint};
use finstack_quant_core::Result;

fn pair() -> ModelConfidenceSetSpec {
    let mut s = model_confidence_set_example();
    s.evaluation.models.truncate(2);
    s.evaluation.forecasts.retain(|p| p.model != "flat");
    s
}

#[test]
fn matched_comparisons_share_dated_submissions_without_running_cohort_scores() -> Result<()> {
    for mut s in [pair(), model_confidence_set_example()] {
        let e = &mut s.evaluation;
        // Missing peer, delayed filing and a later restatement.
        e.forecasts.remove(0);
        e.actuals[11].available = 1300;
        let mut revised = e.actuals[3].clone();
        revised.id = "restatement".into();
        revised.available = 1130;
        revised.value += 8.;
        e.actuals.push(revised);
        e.policy = crate::ReleasePolicy::Latest;
        let evaluation = crate::evaluate_forecasts(e)?;
        let rows = crate::evaluation::forecast::comparison_rows(e)?;
        assert_eq!(rows, evaluation.rows);
        assert_eq!(rows[1].actual_id.as_deref(), Some("restatement"));
        let input = EncompassingSpec {
            evaluation: e.clone(),
        };
        let directions = encompassing(&input)?;
        let sample = &directions.groups[0].sample;
        assert_eq!(sample.rows, (1..9).collect::<Vec<_>>());
        assert_eq!(sample.tested_depth, Some(2));
        assert_eq!(sample.excluded, 2);
        let confidence = model_confidence_set(&s)?;
        assert_eq!(confidence.groups[0].sample, *sample);

        // Valid tails whose width cannot be scored in f64. Neither point-only
        // operation needs distribution statistics or a cohort bootstrap.
        for p in &mut s.evaluation.forecasts {
            p.p10 = Some(-1e308);
            p.p90 = Some(1e308);
        }
        assert!(crate::evaluate_forecasts(&s.evaluation).is_err());
        assert_eq!(model_confidence_set(&s)?, confidence);
        assert_eq!(
            encompassing(&EncompassingSpec {
                evaluation: s.evaluation
            })?,
            directions
        );
    }
    Ok(())
}

#[test]
fn source_roundoff_cannot_identify_a_challenger_or_break_a_loss_tie() -> Result<()> {
    for unit in [1., 0.01, 1e-10, 1e8] {
        let mut s = pair();
        let e = &mut s.evaluation;
        for (i, points) in e.forecasts.as_chunks_mut::<2>().0.iter_mut().enumerate() {
            let t = i as f64;
            e.actuals[i + 2].value = (40. + 3. * t) * unit;
            points[0].value = Some((45. + t) * unit);
            points[1].value = Some((46. + t) * unit);
        }
        let fit = encompassing(&EncompassingSpec {
            evaluation: e.clone(),
        })?;
        assert!(
            fit.groups[0]
                .tests
                .iter()
                .all(|t| t.slope.is_none() && t.p_value.is_none() && t.adjusted_p_value.is_none())
        );
        for (i, points) in e.forecasts.as_chunks_mut::<2>().0.iter_mut().enumerate() {
            let a = 10. + 3. * i as f64;
            e.actuals[i + 2].value = a * unit;
            points[0].value = Some((a + 1.) * unit);
            points[1].value = Some((a - 1.) * unit);
        }
        for loss in [crate::ForecastLoss::Absolute, crate::ForecastLoss::Squared] {
            s.evaluation.loss = loss;
            let group = &model_confidence_set(&s)?.groups[0];
            assert_eq!(group.retained, s.evaluation.models);
            assert_eq!(group.tests[0].p_value, 1.);
            let evaluation = crate::evaluate_forecasts(&s.evaluation)?;
            let pair = &evaluation.summaries[0].comparisons[0];
            assert_eq!(pair.mean_difference, 0.);
            assert!(pair.p_value.is_none());
            assert_eq!(evaluation.cohorts[0].comparisons[0].mean_difference, 0.);
        }
    }
    Ok(())
}

#[test]
fn plus_one_tail_at_the_exact_rejection_boundary() -> Result<()> {
    let mut s = model_confidence_set_example();
    s.level = 0.9;
    s.evaluation.bootstrap.as_mut().unwrap().replications = 9;
    let fit = model_confidence_set(&s)?;
    let first = &fit.groups[0].tests[0];
    assert_eq!(first.p_value, 0.1);
    assert_eq!(first.eliminated.as_deref(), Some("flat"));
    Ok(())
}

#[test]
fn resolved_small_gaps_keep_the_same_elimination_sequence() -> Result<()> {
    let mut s = model_confidence_set_example();
    for a in &mut s.evaluation.actuals {
        a.value *= 1e-20;
    }
    for p in &mut s.evaluation.forecasts {
        p.value = p.value.map(|v| v * 1e-20);
    }
    let fit = model_confidence_set(&s)?;
    // The independent resampling controls from reference/calibration.py are dimensionless.
    assert_eq!(fit.groups.len(), 1);
    let group = &fit.groups[0];
    assert_eq!(group.retained, ["analyst", "trend"]);
    assert_eq!(group.tests.len(), 2);
    for (got, (eliminated, statistic, p)) in group.tests.iter().zip([
        (Some("flat"), 13.877962935095411, 0.005),
        (None, 0.9554287187944728, 0.45),
    ]) {
        assert_eq!(got.eliminated.as_deref(), eliminated);
        assert_eq!(got.p_value, p);
        assert!((got.statistic - statistic).abs() < 1e-11);
    }
    Ok(())
}

#[test]
fn ordered_pair_matches_independent_dense_bartlett_projection() -> Result<()> {
    let mut spec = encompassing_example();
    let fit = encompassing(&spec)?;
    assert_eq!(fit.groups[0].sample.tested_depth, Some(2));
    assert_eq!(fit.groups[0].tests.len(), 6);
    let test = &fit.groups[0].tests[0];
    assert_eq!(test.baseline, "analyst");
    assert_eq!(test.challenger, "trend");
    assert!((test.intercept.unwrap() + 0.23255813953488377).abs() < 1e-13);
    assert!((test.slope.unwrap() - 0.4750830564784053).abs() < 1e-13);
    assert!((test.std_error.unwrap() - 0.10917052404709313).abs() < 1e-13);
    assert!((test.p_value.unwrap() - 0.002439525808238443).abs() < 1e-11);
    // Independent dense Bartlett HAC + two-sided Student t(df=8) + Holm (m=6).
    let expected_holm = [
        0.0073185774247151,
        0.0013423402557922,
        0.0053654411429305,
        0.9591708709529396,
        0.0010212265666703,
        0.9591708709529396,
    ];
    for (row, expected) in fit.groups[0].tests.iter().zip(expected_holm) {
        assert!((row.adjusted_p_value.unwrap() - expected).abs() < 1e-11);
    }
    spec.evaluation.forecasts[0].base_id = None;
    spec.evaluation.forecasts[0].base_period = None;
    let fit = encompassing(&spec)?;
    assert!(fit.groups[0].tests.iter().all(|t| t.p_value.is_none()
        && t.adjusted_p_value.is_none()
        && t.std_error.is_none()
        && t.slope.is_some()
        && t.unavailable.is_some()));
    Ok(())
}

#[test]
fn encompassing_holm_adjusts_available_tests_per_group() -> Result<()> {
    let mut spec = encompassing_example();
    let e = &mut spec.evaluation;
    // Group 0 ("Juniper"): shift flat = analyst + 1.0 on every origin so
    // (analyst, flat) and (flat, analyst) lack variation (p_value = None) and
    // must not inflate the Holm family size from m=4 to m=6.
    let maple_actuals: Vec<_> = e
        .actuals
        .iter()
        .map(|a| ForecastActual {
            id: format!("m{}", a.period),
            issuer: "Maple".into(),
            ..a.clone()
        })
        .collect();
    let maple_schedule: Vec<_> = e
        .schedule
        .iter()
        .map(|s| crate::ForecastSchedule {
            id: format!("maple-{}", s.id),
            issuer: "Maple".into(),
            ..s.clone()
        })
        .collect();
    let mut maple_forecasts = Vec::with_capacity(e.forecasts.len());
    for (i, row) in e.forecasts.as_chunks_mut::<3>().0.iter_mut().enumerate() {
        let analyst = row[0].value.unwrap();
        let flat_orig = row[2].value.unwrap();
        row[2].value = Some(analyst + 1.0);
        let sign = if i % 2 == 0 { 1.0 } else { -1.0 };
        for (j, point) in row.iter().enumerate() {
            let value = if j == 2 {
                Some(flat_orig + sign)
            } else {
                point.value
            };
            maple_forecasts.push(ForecastPoint {
                schedule_id: format!("maple-{}", point.schedule_id),
                base_id: Some(format!("m{i}")),
                value,
                ..point.clone()
            });
        }
    }
    e.actuals.extend(maple_actuals);
    e.schedule.extend(maple_schedule);
    e.forecasts.extend(maple_forecasts);

    let fit = encompassing(&spec)?;
    assert_eq!(fit.groups.len(), 2);

    // Independent dense Bartlett HAC + Student t(df=8) + Holm per group.
    // Group 0 has m=4 available tests; Group 1 has m=6 independent tests.
    let expected_g0 = [
        Some(0.005365441142930472),
        None,
        Some(0.005365441142930472),
        Some(0.005365441142930472),
        None,
        Some(0.005365441142930472),
    ];
    let expected_g1 = [
        Some(0.0097581032329535),
        Some(0.0209167797286722),
        Some(0.0067068014286631),
        Some(0.6796687797921801),
        Some(0.0003850883085463),
        Some(0.0280080547836008),
    ];
    for (group_idx, expected_group) in [expected_g0, expected_g1].into_iter().enumerate() {
        for (test, expected) in fit.groups[group_idx].tests.iter().zip(expected_group) {
            match expected {
                Some(ref_p) => assert!((test.adjusted_p_value.unwrap() - ref_p).abs() < 1e-11),
                None => {
                    assert!(test.p_value.is_none());
                    assert!(test.adjusted_p_value.is_none());
                }
            }
        }
    }
    Ok(())
}

#[test]
fn studentized_range_matches_independent_resampling_and_keeps_ties() -> Result<()> {
    let mut spec = model_confidence_set_example();
    let fit = model_confidence_set(&spec)?;
    let group = &fit.groups[0];
    assert_eq!(group.retained, ["analyst", "trend"]);
    assert_eq!(group.tests.len(), 2);
    assert_eq!(group.tests[0].eliminated.as_deref(), Some("flat"));
    for (step, (statistic, p)) in group
        .tests
        .iter()
        .zip([(13.877962935095411, 0.005), (0.9554287187944728, 0.45)])
    {
        assert!((step.statistic - statistic).abs() < 1e-12);
        assert_eq!(step.p_value, p);
    }
    for row in spec.evaluation.forecasts.as_chunks_mut::<3>().0 {
        row[1].value = row[0].value;
        row[2].value = row[0].value;
    }
    let tied = model_confidence_set(&spec)?;
    assert_eq!(tied.groups[0].retained, spec.evaluation.models);
    assert_eq!(tied.groups[0].tests[0].p_value, 1.);
    for row in spec.evaluation.forecasts.as_chunks_mut::<3>().0 {
        row[2].value = Some(row[0].value.unwrap() + 8.);
    }
    spec.evaluation.forecasts.remove(7);
    let gap = model_confidence_set(&spec)?;
    assert_eq!(gap.groups[0].sample.excluded, 1);
    assert!(gap.groups[0].retained.is_empty());
    assert!(
        gap.groups[0]
            .unavailable
            .as_ref()
            .unwrap()
            .contains("consecutive")
    );
    Ok(())
}

#[test]
fn depth_block_and_workspace_limits() -> Result<()> {
    let mut spec = model_confidence_set_example();
    spec.evaluation.bootstrap.as_mut().unwrap().block_length = 1;
    assert!(model_confidence_set(&spec)?.groups[0].unavailable.is_some());
    spec.evaluation.bootstrap.as_mut().unwrap().replications = usize::MAX;
    assert!(model_confidence_set(&spec).is_err());
    let mut spec = model_confidence_set_example();
    let p = &mut spec.evaluation.forecasts[6];
    p.base_period = Some(1);
    p.base_id = Some("a1".into());
    p.steps = Some(3);
    assert!(model_confidence_set(&spec)?.groups[0].unavailable.is_some());
    Ok(())
}

#[test]
fn calibration_requires_matched_released_errors_and_keeps_raw_forecast() -> Result<()> {
    let mut spec = recalibrate_example();
    let fit = recalibrate(&spec)?;
    assert_eq!(fit.rows, (0..8).collect::<Vec<_>>());
    let adjusted = fit.adjusted.as_ref().unwrap();
    assert_eq!(adjusted.value, fit.original.value);
    assert_eq!(adjusted.p10, Some(19.7));
    assert_eq!(adjusted.p90, Some(22.3));
    spec.archive.actuals[10].value = 2e5;
    assert_eq!(recalibrate(&spec)?, fit);
    spec.vintages[3].feeds[0].months[1] = false;
    spec.vintages[6].feeds[0].lag = 2;
    let matched = recalibrate(&spec)?;
    assert_eq!(matched.rows, [0, 1, 2, 4, 5, 7]);
    spec.archive.forecasts[1].base_id = None;
    spec.archive.forecasts[1].base_period = None;
    let sparse = recalibrate(&spec)?;
    assert_eq!(sparse.original, fit.original);
    assert!(sparse.adjusted.is_none() && sparse.unavailable.is_some());
    spec.archive.as_of += 1;
    assert!(recalibrate(&spec).is_err());
    Ok(())
}

#[test]
fn quantile_corrections_are_asymmetric_and_never_reorder_crossings() -> Result<()> {
    let mut spec = recalibrate_example();
    for p in &mut spec.archive.forecasts {
        p.p10 = p.value.map(|x| x - 3.);
        p.p50 = p.value;
        p.p90 = p.value.map(|x| x + 2.);
    }
    let fit = recalibrate(&spec)?;
    assert_eq!(fit.original.p10, Some(18.));
    assert_eq!(fit.original.p90, Some(23.));
    let corrected = fit.adjusted.unwrap();
    assert_eq!(corrected.p10, Some(19.7));
    assert_eq!(corrected.p90, Some(22.3));
    spec.archive.forecasts[9].p10 = Some(20.);
    let fit = recalibrate(&spec)?;
    assert!(fit.adjusted.is_none());
    assert!(fit.unavailable.unwrap().contains("cross"));
    Ok(())
}

#[derive(serde::Deserialize)]
struct LagArchiveFixture {
    actuals: Vec<ForecastActual>,
    archive: Vec<LagArchive>,
}

#[derive(serde::Deserialize)]
struct LagArchive {
    lag: usize,
    submitted: Vec<LagSubmission>,
    cases: Vec<LagCase>,
    width: f64,
    pinball: [f64; 2],
}

#[derive(serde::Deserialize)]
struct LagSubmission {
    id: String,
    period: i32,
    end: i32,
    cutoff: i32,
    base: String,
    base_period: i32,
    value: f64,
}

#[derive(serde::Deserialize)]
struct LagCase {
    count: usize,
    id: String,
    cutoff: i32,
    delay: Option<(String, i32)>,
    value: f64,
    p10: f64,
    p90: f64,
}

fn build_lag_archive_spec(
    actuals: &[ForecastActual],
    panel: &LagArchive,
) -> (RecalibrateSpec, crate::ForecastEvaluationSpec) {
    let mut spec = recalibrate_example();
    let mut window = spec.archive.schedule[0].clone();
    spec.archive.schedule.clear();
    spec.archive.forecasts.clear();
    spec.vintages.clear();
    spec.window = 64;
    spec.archive.actuals = actuals.to_vec();
    let mut evaluation = spec.archive.clone();
    evaluation.as_of = 20500;
    // Evaluate paired submissions before and after interval calibration.
    evaluation.models.push("submitted".into());
    for item in &panel.submitted {
        window.id.clone_from(&item.id);
        window.target = "output".into();
        window.unit = "decimal".into();
        window.origin = item.period;
        window.period = item.period;
        window.origin_end = item.end;
        window.period_end = item.end;
        window.decision = item.end;
        window.cutoff = item.cutoff;
        spec.archive.schedule.push(window.clone());
        spec.archive.forecasts.push(ForecastPoint {
            schedule_id: item.id.clone(),
            model: "analyst".into(),
            issued: item.cutoff,
            value: Some(item.value),
            steps: Some(panel.lag),
            base_id: Some(item.base.clone()),
            base_period: Some(item.base_period),
            ..ForecastPoint::default()
        });
        spec.vintages.push(CalibrationVintage {
            schedule_id: item.id.clone(),
            feeds: vec![CalibrationFeed {
                name: "orders".into(),
                months: [false; 3],
                lag: panel.lag,
            }],
        });
    }
    (spec, evaluation)
}

fn replay_lag_case(
    spec: &RecalibrateSpec,
    evaluation: &mut crate::ForecastEvaluationSpec,
    case: &LagCase,
) -> Result<()> {
    let mut request = spec.clone();
    request.schedule_id.clone_from(&case.id);
    request.vintages.truncate(case.count);
    let archive = &mut request.archive;
    archive.as_of = case.cutoff;
    archive.schedule.truncate(case.count);
    archive.forecasts.truncate(case.count);
    archive.forecasts.last_mut().unwrap().value = Some(case.value);
    if let Some((id, day)) = &case.delay {
        archive
            .actuals
            .iter_mut()
            .find(|r| r.id == *id)
            .unwrap()
            .available = *day;
    }
    evaluation
        .schedule
        .push(archive.schedule.last().unwrap().clone());
    evaluation.forecasts.push(ForecastPoint {
        model: "submitted".into(),
        ..archive.forecasts.last().unwrap().clone()
    });
    let adjusted = recalibrate(&request)?.adjusted.unwrap();
    assert!((adjusted.p10.unwrap() - case.p10).abs() < 1e-11);
    assert!((adjusted.p90.unwrap() - case.p90).abs() < 1e-11);
    evaluation.forecasts.push(adjusted);
    Ok(())
}

// Recreate the lag-only Juniper cases at 11 closes. At the current cutoff
// the delayed case has no prior-quarter release. Earlier forecast decisions
// retain their original training history, always predicting with the same lag.
#[test]
fn juniper_lag_only_recalibration_matches_independent_qr_replay() -> Result<()> {
    // Frozen independently using expanding NumPy SVD regressions, with
    // the first-release labels, holdout and type-7 quantiles of calibration.R.
    // All scores remain in decimal growth units (1e-11 covers QR roundoff).
    let source: LagArchiveFixture =
        serde_json::from_str(include_str!("../../tests/data/quarterly_lag_archive.json")).unwrap();
    assert_eq!(source.archive.len(), 2);
    for panel in &source.archive {
        let (spec, mut evaluation) = build_lag_archive_spec(&source.actuals, panel);
        for case in &panel.cases {
            replay_lag_case(&spec, &mut evaluation, case)?;
        }
        let report = crate::evaluate_forecasts(&evaluation)?;
        let group = &report.summaries[0];
        assert_eq!(group.matched, 11);
        let scores = &group.scores["analyst"];
        let interval = scores.interval.unwrap();
        assert_eq!(interval.count, 11);
        assert!((interval.coverage - 0.5454545454545454).abs() < 1e-11);
        assert!((interval.width - panel.width).abs() < 1e-11);
        assert_eq!(scores.quantiles.len(), 2);
        for (score, expected) in scores.quantiles.iter().zip(panel.pinball) {
            assert!((score.pinball - expected).abs() < 1e-11);
        }
    }
    Ok(())
}
