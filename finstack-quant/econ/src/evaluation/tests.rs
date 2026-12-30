//! Calendar, release revision, missing-attempt and common-support controls
//! for rolling forecast evaluation. Check source indices after sorting as
//! well as the losses and inference on retained dates.

use super::*;
use crate::schema::evaluation::evaluation_example;
use finstack_quant_core::ErrorKind;

fn two_models(horizon: u32) -> ForecastEvaluationSpec {
    let mut spec = ForecastEvaluationSpec {
        models: vec!["direct".into(), "benchmark".into()],
        as_of: 200,
        forecasts: Vec::new(),
        actuals: Vec::new(),
        schedule: Vec::new(),
        ..evaluation_example()
    };
    for (origin, x, benchmark) in [
        (1i32, 1., 7.),
        (2, 2., 4.),
        (4, 3., 13.),
        (5, 4., 12.),
        (6, 5., 25.),
    ] {
        let period = origin.checked_add_unsigned(horizon).unwrap();
        let id = origin.to_string();
        spec.schedule.push(ForecastSchedule {
            id: id.clone(),
            origin,
            origin_end: origin * 10,
            period,
            decision: origin * 10,
            cutoff: origin * 10 - 1,
            period_end: period * 10,
            ..evaluation_example().schedule.remove(0)
        });
        spec.actuals.push(ForecastActual {
            id: format!("report-{origin}"),
            issuer: "issuer".into(),
            target: "revenue".into(),
            period,
            available: period * 10,
            value: 2. + 3. * x,
        });
        for (model, value) in spec.models.iter().zip([x, benchmark]) {
            spec.forecasts.push(ForecastPoint {
                schedule_id: id.clone(),
                issued: origin * 10 - 1,
                model: model.clone(),
                value: Some(value),
                ..ForecastPoint::default()
            });
        }
    }
    spec
}

fn with_bases(horizon: u32) -> ForecastEvaluationSpec {
    let mut spec = two_models(horizon);
    for (s, forecasts) in spec
        .schedule
        .iter()
        .zip(spec.forecasts.as_chunks_mut::<2>().0)
    {
        let period = s.origin - 1;
        let id = if let Some(release) = spec.actuals.iter().find(|r| r.period == period) {
            release.id.clone()
        } else {
            let id = format!("base-{period}");
            spec.actuals.push(ForecastActual {
                id: id.clone(),
                period,
                available: period * 10,
                ..spec.actuals[0].clone()
            });
            id
        };
        for point in forecasts {
            point.steps = Some(horizon as usize + 1);
            point.base_period = Some(period);
            point.base_id = Some(id.clone());
        }
    }
    spec
}

#[test]
fn test_direction_reverses_without_changing_support_or_p_value() {
    let mut spec = with_bases(2);
    for loss in [ForecastLoss::Absolute, ForecastLoss::Squared] {
        spec.loss = loss;
        let fit = evaluate_forecasts(&spec).unwrap();
        let group = &fit.summaries[0];
        assert_eq!(group.lag_pairs, [5, 3, 2]);
        assert_eq!(group.tested_depth, Some(3));
        let pair = &group.comparisons[0];
        assert_eq!(pair.first, "direct");
        assert_eq!(pair.second, "benchmark");
        assert_eq!(pair.adjustment, ForecastAdjustment::Asymptotic);
        assert!(pair.statistic.unwrap() > 0.);
        assert!(pair.relative_improvement.unwrap() < 0.);
        let calibration = &group.scores["direct"].calibration;
        assert!((calibration.intercept.unwrap() - 2.).abs() < 1e-12);
        assert!((calibration.slope.unwrap() - 3.).abs() < 1e-12);
        assert!(calibration.statistic.is_none());
        assert!(calibration.unavailable.is_some());
        spec.models.reverse();
        let reverse = evaluate_forecasts(&spec).unwrap();
        let flipped = &reverse.summaries[0].comparisons[0];
        assert_eq!(flipped.mean_difference, -pair.mean_difference);
        assert_eq!(flipped.statistic.unwrap(), -pair.statistic.unwrap());
        assert_eq!(flipped.p_value, pair.p_value);
        assert_eq!(reverse.summaries[0].scores, group.scores);
        assert_eq!(reverse.rows[0].forecast_rows, [Some(1), Some(0)]);
        spec.models.reverse();
    }
}

#[test]
fn calibration_and_paired_losses_preserve_small_inputs_against_large_levels() {
    let mut spec = two_models(1);
    for (i, (row, outcome)) in spec
        .forecasts
        .as_chunks_mut::<2>()
        .0
        .iter_mut()
        .zip(&mut spec.actuals)
        .enumerate()
    {
        row[0].value = Some((i + 1) as f64 * 1e18);
        row[1].value = row[0].value.map(|x| -x);
        outcome.value = 1.;
    }
    let fit = evaluate_forecasts(&spec).unwrap();
    let group = &fit.summaries[0];
    let calibration = &group.scores["direct"].calibration;
    assert_eq!(calibration.intercept, Some(1.0));
    assert_eq!(calibration.slope, Some(0.0));
    assert_eq!(group.comparisons[0].mean_difference, -2.);
    for (row, outcome) in spec
        .forecasts
        .as_chunks_mut::<2>()
        .0
        .iter_mut()
        .zip(&mut spec.actuals)
    {
        row[0].value = Some(1.);
        row[1].value = Some(2.);
        outcome.value = 1e18;
    }
    for (loss, expected) in [(ForecastLoss::Absolute, 1.), (ForecastLoss::Squared, 2e18)] {
        spec.loss = loss;
        let fit = evaluate_forecasts(&spec).unwrap();
        assert_eq!(fit.summaries[0].comparisons[0].mean_difference, expected);
    }
}

#[test]
fn unavailable_tests_leave_descriptive_results_intact() {
    let mut spec = two_models(1);
    for (row, y) in spec
        .forecasts
        .as_chunks_mut::<2>()
        .0
        .iter_mut()
        .zip(&spec.actuals)
    {
        row[0].value = Some(y.value);
        row[1].value = Some(y.value);
    }
    let fit = evaluate_forecasts(&spec).unwrap();
    let group = &fit.summaries[0];
    assert_eq!(group.scores["direct"].mae, 0.);
    assert!((group.scores["direct"].calibration.slope.unwrap() - 1.0).abs() < 1e-12);
    let pair = &group.comparisons[0];
    assert_eq!(pair.mean_difference, 0.);
    assert_eq!(pair.relative_improvement, None);
    assert!(pair.unavailable.is_some());
    assert!(pair.statistic.is_none() && pair.p_value.is_none());
    for row in &mut spec.forecasts {
        row.value = Some(2.);
    }
    let fit = evaluate_forecasts(&spec).unwrap();
    let model = &fit.summaries[0].scores["benchmark"];
    assert_eq!(model.mae, 9.);
    assert!(model.calibration.intercept.is_none());
    assert!(model.calibration.unavailable.is_some());
    let short = evaluate_forecasts(&with_bases(4)).unwrap();
    let group = &short.summaries[0];
    assert_eq!(group.matched, 5);
    assert!(group.lag_pairs.is_empty());
    assert!(group.comparisons[0].unavailable.is_some());
    assert!(group.scores["benchmark"].calibration.unavailable.is_some());
}

#[test]
fn a_third_model_restricts_every_comparison_to_its_shared_sample() {
    let mut spec = two_models(1);
    spec.models.push("third".into());
    for i in [0, 4, 8] {
        let mut point = spec.forecasts[i].clone();
        point.model = "third".into();
        spec.forecasts.push(point);
    }
    let fit = evaluate_forecasts(&spec).unwrap();
    let group = &fit.summaries[0];
    assert_eq!((group.matched, group.excluded), (3, 2));
    assert_eq!(group.comparisons.len(), 3);
    assert_eq!(group.comparisons[0].mean_difference, 4.);
    assert_eq!(group.comparisons[1].mean_difference, 0.);
    assert_eq!(group.comparisons[2].mean_difference, -4.);
    assert_eq!(fit.rows[1].forecast_rows[2], None);
    assert_eq!(fit.rows[1].exclusion, Some(ForecastExclusion::Incomplete));
    assert_eq!(
        fit.counts,
        ForecastCounts {
            planned: 15,
            attempted: 13,
            missing: 2,
            failed: 0,
            matched: 9,
            pending: 0,
            excluded: 4
        }
    );
}

#[test]
fn delayed_publication_and_revisions_preserve_issued_inputs() {
    let mut spec = evaluation_example();
    spec.forecasts[0].issued = 1;
    let report = evaluate_forecasts(&spec).unwrap();
    let row = &report.rows[0];
    assert_eq!(
        (row.horizon, row.schedule.cutoff, row.schedule.decision),
        (1, 19, 20)
    );
    assert_eq!(row.issued, [Some(19), Some(1), Some(19)]);
    assert_eq!(row.forecast_rows, [Some(2), Some(0), Some(1)]);
    assert_eq!(row.predictions, [Some(101.), Some(110.), Some(96.)]);
    assert_eq!(row.actual_value, Some(100.));
    assert_eq!(row.errors, [Some(1.), Some(10.), Some(-4.)]);
    assert_eq!(row.actual_row, Some(0));
    assert_eq!(row.actual_available, Some(40));
    let summary = &report.summaries[0];
    assert_eq!(summary.comparisons[0].mean_difference, -9.);
    assert_eq!(summary.comparisons[1].mean_difference, -3.);
    assert_eq!(summary.scores["challenger"].coverage, Some(1.));
    spec.actuals[1].value = 101.;
    assert_eq!(evaluate_forecasts(&spec).unwrap(), report);
    for (as_of, expected) in [
        (20, ForecastExclusion::Unmatured),
        (30, ForecastExclusion::ActualUnavailable),
    ] {
        spec.as_of = as_of;
        let waiting = evaluate_forecasts(&spec).unwrap();
        assert_eq!(waiting.counts.pending, 3);
        assert_eq!(waiting.rows[0].exclusion, Some(expected));
        assert!(waiting.rows[0].first_actual_id.is_none());
        assert_eq!(waiting.rows[0].actual_value, None);
        assert_eq!(
            waiting.rows[0].predictions,
            [Some(101.), Some(110.), Some(96.)]
        );
        assert!(waiting.summaries[0].scores.is_empty());
    }
    spec.as_of = 60;
    let latest = evaluate_forecasts(&spec).unwrap();
    assert_eq!(latest.rows[0].first_actual_id.as_deref(), Some("first"));
    assert_eq!(latest.rows[0].actual_id.as_deref(), Some("revision"));
    assert_eq!(latest.rows[0].actual_value, Some(101.));
    assert_eq!(latest.summaries[0].scores["challenger"].rmse, 0.);
    spec.policy = ReleasePolicy::First;
    spec.forecasts.reverse();
    spec.actuals.reverse();
    let first = evaluate_forecasts(&spec).unwrap();
    assert_eq!(first.rows[0].actual_id, row.actual_id);
    assert_eq!(first.rows[0].actual_value, Some(100.));
    assert_eq!(
        first.rows[0].predictions,
        [Some(101.), Some(110.), Some(96.)]
    );
    assert_eq!(first.rows[0].errors, row.errors);
    assert_eq!(first.rows[0].actual_row, Some(1));
    assert_eq!(first.rows[0].forecast_rows, [Some(0), Some(2), Some(1)]);
    assert_eq!(first.summaries[0].scores, summary.scores);
}

#[test]
fn all_missing_and_failed_models_remain_in_the_schedule() {
    let mut spec = evaluation_example();
    let mut attempted = std::mem::take(&mut spec.forecasts);
    let missing = evaluate_forecasts(&spec).unwrap();
    assert_eq!(missing.counts.planned, 3);
    assert_eq!(missing.counts.missing, 3);
    assert_eq!(missing.rows[0].forecast_rows, [None, None, None]);
    assert_eq!(missing.rows[0].predictions, [None, None, None]);
    assert_eq!(missing.rows[0].actual_value, Some(100.));
    assert_eq!(
        missing.rows[0].exclusion,
        Some(ForecastExclusion::Incomplete)
    );
    for p in &mut attempted {
        p.value = None;
        p.lower = None;
        p.upper = None;
        p.p10 = None;
        p.p50 = None;
        p.p90 = None;
        p.reason = Some("Insufficient history".into());
    }
    spec.forecasts = attempted;
    let failed = evaluate_forecasts(&spec).unwrap();
    assert_eq!(failed.counts.attempted, 3);
    assert_eq!(failed.counts.failed, 3);
    assert_eq!(failed.rows[0].predictions, [None, None, None]);
    assert_eq!(
        failed.rows[0].reasons[1].as_deref(),
        Some("Insufficient history")
    );
    assert_eq!(failed.rows[0].exclusion, Some(ForecastExclusion::Failed));
}

#[test]
fn compare_latest_complete_set_only_within_its_update_slot() {
    let mut spec = evaluation_example();
    for (id, cutoff, slot, n) in [
        ("earlier", 17, "quarter_end", 3),
        ("other", 17, "early", 3),
        ("incomplete", 18, "quarter_end", 1),
    ] {
        let mut schedule = spec.schedule[0].clone();
        schedule.id = id.into();
        schedule.slot = slot.into();
        schedule.cutoff = cutoff;
        spec.schedule.push(schedule);
        for i in 0..n {
            let mut point = spec.forecasts[i].clone();
            point.schedule_id = id.into();
            point.issued = cutoff;
            spec.forecasts.push(point);
        }
    }
    let fit = evaluate_forecasts(&spec).unwrap();
    assert_eq!((fit.matched, fit.excluded), (2, 2));
    assert_eq!(fit.rows[1].schedule.id, "earlier");
    assert_eq!(fit.rows[1].exclusion, Some(ForecastExclusion::Superseded));
    assert_eq!(fit.rows[2].exclusion, Some(ForecastExclusion::Incomplete));
    assert_eq!(fit.rows[3].schedule.id, "review");
    assert_eq!(fit.rows[3].exclusion, None);
    spec.schedule.reverse();
    let reordered = evaluate_forecasts(&spec).unwrap();
    assert_eq!(reordered.summaries, fit.summaries);
    assert_eq!(reordered.rows[3].schedule_row, 3);
}

#[test]
fn post_close_nowcasts_and_delayed_labels_have_no_nominal_grid_tests() {
    let mut spec = two_models(0);
    for s in &mut spec.schedule {
        s.decision -= 1;
        s.cutoff -= 1;
    }
    for p in &mut spec.forecasts {
        p.issued -= 1;
    }
    let current = evaluate_forecasts(&spec).unwrap();
    assert!(current.summaries[0].lag_pairs.is_empty());
    assert!(current.summaries[0].comparisons[0].p_value.is_none());
    assert!(
        current.summaries[0].scores["direct"]
            .calibration
            .unavailable
            .is_some()
    );
    for s in &mut spec.schedule {
        s.decision += 2;
    }
    for a in &mut spec.actuals {
        a.available += 2;
    }
    let closed = evaluate_forecasts(&spec).unwrap();
    assert!(closed.summaries[0].post_close);
    assert!(
        closed.summaries[0].comparisons[0]
            .unavailable
            .as_ref()
            .unwrap()
            .contains("Post-close")
    );
    let mut spec = two_models(1);
    spec.forecasts[0].steps = Some(2);
    let delayed = evaluate_forecasts(&spec).unwrap();
    assert!(delayed.summaries[0].comparisons[0].statistic.is_none());
    spec.forecasts[0].steps = None;
    spec.actuals[0].available += 1;
    let delayed = evaluate_forecasts(&spec).unwrap();
    assert!(delayed.summaries[0].inference_unavailable.is_some());
}

#[test]
fn quantile_loss_and_interval_width_use_only_available_distributions() {
    let mut spec = evaluation_example();
    let p = &mut spec.forecasts[2];
    p.p10 = Some(6.);
    p.p50 = Some(7.);
    p.p90 = Some(8.);
    spec.actuals[0].value = 4.;
    let fit = evaluate_forecasts(&spec).unwrap();
    let score = &fit.summaries[0].scores["challenger"];
    assert_eq!(score.quantiles[0].pinball, 1.8);
    assert_eq!(score.quantiles[0].below, 1);
    let interval = score.interval.as_ref().unwrap();
    assert_eq!(
        (interval.width, interval.score, interval.coverage),
        (2., 22., 0.)
    );
    assert!(fit.summaries[0].scores["management"].quantiles.is_empty());
    spec.forecasts[2].p50 = Some(4.);
    let crossed = evaluate_forecasts(&spec).unwrap();
    let score = &crossed.summaries[0].scores["challenger"];
    assert_eq!(score.crossings, 1);
    assert!(score.interval.is_none());
    assert_eq!(
        (
            score.quantiles[1].below,
            score.quantiles[1].ties,
            score.quantiles[1].coverage
        ),
        (0, 1, 1.)
    );
}

#[test]
fn contradictory_evidence_is_rejected_and_unknown_or_mixed_depth_is_descriptive() {
    let valid = with_bases(1);
    for invalid in [0, 1, 3, usize::MAX] {
        let mut s = valid.clone();
        s.forecasts[0].steps = Some(invalid);
        assert!(evaluate_forecasts(&s).is_err());
    }
    let mut s = valid.clone();
    s.forecasts[0].base_id = Some("report-1".into());
    assert!(evaluate_forecasts(&s).is_err());
    let mut s = valid.clone();
    // The previous close is day 0. Even an on-time release is future
    // information for an issue one day before that close.
    s.forecasts[0].issued = -1;
    assert!(evaluate_forecasts(&s).is_err());
    s.forecasts[0].issued = 0;
    assert_eq!(
        evaluate_forecasts(&s).unwrap().summaries[0].tested_depth,
        Some(2)
    );
    let mut s = valid.clone();
    s.forecasts[0].base_id = None;
    s.forecasts[0].base_period = None;
    let unverified = evaluate_forecasts(&s).unwrap();
    assert_eq!(unverified.summaries[0].tested_depth, None);
    assert!(unverified.summaries[0].comparisons[0].p_value.is_none());
    let mut s = valid;
    let mut older = s.forecasts[0].clone();
    older.schedule_id.clone_from(&s.forecasts[2].schedule_id);
    older.steps = Some(3);
    s.forecasts[2] = older;
    let mixed = evaluate_forecasts(&s).unwrap();
    let summary = &mixed.summaries[0];
    assert_eq!(summary.tested_depth, None);
    assert!(
        summary
            .inference_unavailable
            .as_ref()
            .unwrap()
            .contains("differ")
    );
    assert!(summary.scores["benchmark"].calibration.p_value.is_none());
    assert_eq!(summary.matched, 5);
}

#[test]
fn decisions_must_match_origin_and_target_fiscal_ends() {
    let mut spec = two_models(1);
    // Two days before target close but 88 days after the origin closed.
    spec.schedule.truncate(1);
    spec.schedule[0].period_end = 100;
    spec.schedule[0].decision = 98;
    spec.forecasts.truncate(2);
    spec.actuals[0].available = 101;
    assert!(evaluate_forecasts(&spec).is_err());
    let mut spec = two_models(1);
    spec.schedule[1].origin_end += 1;
    assert!(evaluate_forecasts(&spec).is_err());
    let mut spec = two_models(1);
    spec.schedule[1].decision = spec.schedule[0].origin_end;
    spec.schedule[1].cutoff = spec.schedule[1].decision - 1;
    for p in &mut spec.forecasts[2..4] {
        p.issued = spec.schedule[1].cutoff;
    }
    assert!(evaluate_forecasts(&spec).is_err());
}

#[test]
fn unknown_frequency_field_is_rejected_by_serde() {
    for value in ["quarterly", "monthly"] {
        let mut raw = serde_json::to_value(evaluation_example()).unwrap();
        raw["frequency"] = serde_json::json!(value);
        let err = serde_json::from_value::<ForecastEvaluationSpec>(raw)
            .unwrap_err()
            .to_string();
        assert!(err.contains("unknown field `frequency`"), "{err}");

        let fit = evaluate_forecasts(&evaluation_example()).unwrap();
        let mut raw_fit = serde_json::to_value(fit).unwrap();
        raw_fit["frequency"] = serde_json::json!(value);
        let err = serde_json::from_value::<ForecastEvaluation>(raw_fit)
            .unwrap_err()
            .to_string();
        assert!(err.contains("unknown field `frequency`"), "{err}");
    }
}

#[test]
fn malformed_forecasts_releases_and_duplicate_keys_fail_validation() {
    fn invalid(change: impl FnOnce(&mut ForecastEvaluationSpec)) {
        let mut spec = evaluation_example();
        change(&mut spec);
        assert_eq!(
            evaluate_forecasts(&spec).unwrap_err().kind(),
            ErrorKind::Validation
        );
    }
    invalid(|s| s.schedule.clear());
    invalid(|s| s.models.truncate(1));
    invalid(|s| s.models[0] = s.models[1].clone());
    invalid(|s| s.models[0] = "__proto__".into());
    invalid(|s| s.models[0] = " ".into());
    invalid(|s| s.forecasts[0].model = "undeclared".into());
    invalid(|s| s.schedule.push(s.schedule[0].clone()));
    invalid(|s| {
        let mut duplicate = s.schedule[0].clone();
        duplicate.id = "duplicate".into();
        s.schedule.push(duplicate);
    });
    invalid(|s| s.forecasts.push(s.forecasts[0].clone()));
    invalid(|s| s.actuals.push(s.actuals[0].clone()));
    invalid(|s| s.actuals[1].available = s.actuals[0].available);
    invalid(|s| {
        s.bootstrap = Some(ForecastBootstrap {
            seed: 1,
            block_length: 0,
            replications: 100,
        });
    });
    invalid(|s| {
        s.bootstrap = Some(ForecastBootstrap {
            seed: 1,
            block_length: 1,
            replications: usize::MAX,
        });
    });
    invalid(|s| s.actuals[0].available = 29);
    invalid(|s| s.actuals[0].value = f64::NAN);
    invalid(|s| s.forecasts[0].issued = 20);
    invalid(|s| s.schedule[0].cutoff = 20);
    invalid(|s| s.schedule[0].origin = 4);
    invalid(|s| {
        s.schedule[0].origin = 3;
        s.schedule[0].decision = 40;
    });
    invalid(|s| s.forecasts[0].value = None);
    invalid(|s| s.forecasts[0].value = Some(f64::INFINITY));
    invalid(|s| s.forecasts[2].upper = None);
    invalid(|s| s.forecasts[2].upper = Some(98.));
    invalid(|s| s.forecasts[2].p10 = Some(f64::NEG_INFINITY));
}

#[test]
fn rmse_scales_before_squaring_and_rejects_unrepresentable_errors() {
    let mut spec = evaluation_example();
    spec.actuals[0].value = 0.;
    for size in [1e-240, 1e240] {
        spec.forecasts[0].value = Some(size);
        let fit = evaluate_forecasts(&spec).unwrap();
        assert_eq!(fit.summaries[0].scores["management"].rmse, size);
    }
    spec.forecasts[0].value = Some(f64::MAX);
    spec.actuals[0].value = -f64::MAX;
    assert_eq!(
        evaluate_forecasts(&spec).unwrap_err().kind(),
        ErrorKind::Computation
    );
}

mod crossing_tests {
    use super::*;
    use crate::schema::evaluation::evaluation_example;

    #[test]
    fn crossed_evidence_and_explicit_intervals_are_distinct() {
        let mut spec = evaluation_example();
        let p = &mut spec.forecasts[2];
        p.p10 = Some(7.);
        p.p50 = Some(6.);
        p.p90 = Some(5.);
        p.lower = Some(1.);
        p.upper = Some(11.);
        p.crossed = true;
        let check = |spec: &ForecastEvaluationSpec| {
            let fit = evaluate_forecasts(spec).unwrap();
            let score = &fit.summaries[0].scores["challenger"];
            assert_eq!(score.intervals, 1);
            assert_eq!(score.crossings, 1);
            assert!(score.interval.is_none());
            assert_eq!(fit.cohorts[0].crossings["challenger"], 1);
        };
        check(&spec);
        spec.forecasts[2].crossed = false;
        check(&spec);
        let p = &mut spec.forecasts[2];
        p.crossed = true;
        p.p10 = None;
        p.p90 = None;
        check(&spec);
        spec.forecasts[2].p50 = None;
        assert!(evaluate_forecasts(&spec).is_err());
        let p = &mut spec.forecasts[2];
        p.lower = None;
        p.upper = None;
        p.value = None;
        p.reason = Some("missing".into());
        assert!(evaluate_forecasts(&spec).is_err());
    }
}
