//! References in tests/golden/calibration.R and tests/golden/calibration.py.
use super::*;
use crate::{ForecastActual, ForecastPoint, Release};
use finstack_quant_core::Result;
use finstack_quant_core::math::stats::LeastSquares;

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
        for (i, points) in e.forecasts.chunks_exact_mut(2).enumerate() {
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
                .all(|t| t.slope.is_none() && t.p_value.is_none())
        );
        for (i, points) in e.forecasts.chunks_exact_mut(2).enumerate() {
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
    let reference = model_confidence_set(&s)?;
    for a in &mut s.evaluation.actuals {
        a.value *= 1e-20;
    }
    for p in &mut s.evaluation.forecasts {
        p.value = p.value.map(|v| v * 1e-20);
    }
    let fit = model_confidence_set(&s)?;
    assert_eq!(fit.groups[0].retained, reference.groups[0].retained);
    for (got, want) in fit.groups[0].tests.iter().zip(&reference.groups[0].tests) {
        assert_eq!(got.eliminated, want.eliminated);
        assert_eq!(got.p_value, want.p_value);
        assert!((got.statistic - want.statistic).abs() < 1e-11);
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
    spec.evaluation.forecasts[0].base_id = None;
    spec.evaluation.forecasts[0].base_period = None;
    let fit = encompassing(&spec)?;
    assert!(fit.groups[0].tests.iter().all(|t| t.p_value.is_none()
        && t.std_error.is_none()
        && t.slope.is_some()
        && t.unavailable.is_some()));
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
    for row in spec.evaluation.forecasts.chunks_exact_mut(3) {
        row[1].value = row[0].value;
        row[2].value = row[0].value;
    }
    let tied = model_confidence_set(&spec)?;
    assert_eq!(tied.groups[0].retained, spec.evaluation.models);
    assert_eq!(tied.groups[0].tests[0].p_value, 1.);
    for row in spec.evaluation.forecasts.chunks_exact_mut(3) {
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

// Recreate the lag-only Juniper cases at 11 closes. At the current cutoff
// the delayed case has no prior-quarter release. Earlier forecast decisions
// retain their original training history, always predicting with the same lag.
#[test]
fn juniper_lag_only_recalibration_matches_independent_qr_replay() -> Result<()> {
    #[derive(serde::Deserialize)]
    struct Fixture {
        releases: Vec<Release>,
    }
    let source: Fixture =
        serde_json::from_str(include_str!("../../examples/quarterly_borrower.json")).unwrap();
    let mut releases = source
        .releases
        .iter()
        .filter(|r| r.entity == "macro" && r.name == "output" && r.period <= 8102)
        .collect::<Vec<_>>();
    releases.sort_by_key(|r| (r.period, r.available));
    releases.dedup_by_key(|r| r.period);
    let y: Vec<_> = releases.iter().map(|r| r.value).collect();
    for (lag, width, loss) in [
        (1, 4.095267776985307, 0.2985995284782061),
        (2, 4.310647517048533, 0.3079616615075618),
    ] {
        let mut covered = 0;
        let mut widths = 0.;
        let mut pinball = 0.;
        for t in 52..63 {
            let mut spec = recalibrate_example();
            let archive = &mut spec.archive;
            let mut window = archive.schedule[0].clone();
            archive.schedule.clear();
            archive.forecasts.clear();
            spec.vintages.clear();
            spec.window = 64;
            archive.as_of = releases[t].period_end - 1;
            archive.actuals = releases
                .iter()
                .enumerate()
                .map(|(i, r)| ForecastActual {
                    id: r.id.clone(),
                    issuer: window.issuer.clone(),
                    target: "output".into(),
                    period: r.period,
                    value: r.value,
                    available: if lag == 2 && i + 1 == t {
                        archive.as_of + 1
                    } else {
                        r.available
                    },
                })
                .collect();
            for j in 12 + lag..=t {
                let r = releases[j];
                let n = if j == t { j + 1 - lag } else { j };
                let fit = LeastSquares::fit(&y[..n - lag], 1, &y[lag..n], true, None)?;
                let beta = fit.coefficients();
                window.id = r.id.clone();
                window.target = "output".into();
                window.unit = "decimal".into();
                window.origin = r.period;
                window.period = r.period;
                window.origin_end = r.period_end;
                window.period_end = r.period_end;
                window.cutoff = r.period_end - 1;
                window.decision = r.period_end;
                archive.schedule.push(window.clone());
                archive.forecasts.push(ForecastPoint {
                    schedule_id: window.id.clone(),
                    model: archive.models[0].clone(),
                    issued: window.cutoff,
                    value: Some(beta[0] + beta[1] * y[j - lag]),
                    steps: Some(lag),
                    base_id: Some(releases[j - lag].id.clone()),
                    base_period: Some(releases[j - lag].period),
                    ..ForecastPoint::default()
                });
                spec.vintages.push(CalibrationVintage {
                    schedule_id: window.id.clone(),
                    feeds: vec![CalibrationFeed {
                        name: "orders".into(),
                        months: [false; 3],
                        lag,
                    }],
                });
            }
            spec.schedule_id = window.id.clone();
            let adjusted = recalibrate(&spec)?.adjusted.unwrap();
            let (lo, hi) = (adjusted.p10.unwrap(), adjusted.p90.unwrap());
            covered += usize::from((lo..=hi).contains(&y[t]));
            widths += hi - lo;
            for (p, endpoint) in [(0.1, lo), (0.9, hi)] {
                pinball += crate::evaluation::scoring::pinball(p, endpoint, y[t])?;
            }
        }
        assert_eq!(covered, 6);
        assert!((100. * widths / 11. - width).abs() < 1e-9);
        assert!((100. * pinball / 22. - loss).abs() < 1e-9);
    }
    Ok(())
}
