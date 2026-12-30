//! Forecast evaluation checks for coverage, joint scores and migration log loss. Replay
//! cases freeze each training sample at its origin and preserve gaps in submissions.

use finstack_quant_econ::{
    GarchSpec, RiskForecast, RiskModel, RiskReplaySpec, RiskSpec, risk_backtest, risk_replay,
};

#[test]
fn migration_log_loss_distinguishes_subnormal_predictions_from_impossible_outcomes() {
    use finstack_quant_econ::{EvaluateMigrationSpec, MigrationOutcome, evaluate_migration};

    let mut spec = EvaluateMigrationSpec {
        grades: vec!["A".into(), "B".into()],
        horizon: 1,
        as_of: 2,
        rows: vec![MigrationOutcome {
            issuer: "alpha".into(),
            origin: 1,
            start: 0,
            probabilities: vec![0.125, 0.125, 0.75],
            end: Some(2),
            available: Some(2),
        }],
    };
    // Exact category probabilities give a Brier loss of 3/32.
    // Negative log probabilities tabulated with 120-digit Decimal on
    // exact binary64 inputs, including the subnormal probability.
    let ordinary = evaluate_migration(&spec).expect("mature default");
    assert_eq!(ordinary.brier, Some(0.09375));
    assert_eq!(ordinary.log_loss, Some(0.287_682_072_451_780_9));
    for (probabilities, expected, tolerance) in [
        (vec![1.0, 0.0, 1e-320], 736.827_240_890_973_9, 1.14e-13),
        (
            vec![1.110_223_024_625_156_5e-16, 0.0, 0.999_999_999_999_999_9],
            1.110_223_024_625_156_5e-16,
            2.47e-32,
        ),
    ] {
        spec.rows[0].probabilities = probabilities;
        let fit = evaluate_migration(&spec).expect("possible outcome");
        assert_eq!(fit.impossible, 0);
        assert!((fit.log_loss.expect("finite loss") - expected).abs() <= tolerance);
    }
    spec.rows[0].probabilities = vec![1.0, 0.0, 0.0];
    let impossible = evaluate_migration(&spec).expect("impossible outcome");
    assert_eq!(impossible.log_loss, None);
    assert_eq!(impossible.impossible, 1);
    assert_eq!(impossible.brier, Some(2.0));
    spec.rows[0].probabilities = vec![1.0, 0.0, -1e-320];
    assert!(evaluate_migration(&spec).is_err());
}

fn close(actual: Option<f64>, expected: f64) {
    let x = actual.unwrap();
    assert!((x - expected).abs() < 1e-11, "{x} vs {expected}");
}

const SETTINGS: RiskSpec = RiskSpec {
    confidence: 0.9,
    bandwidth: 0,
};

#[test]
fn coverage_and_joint_scores_match_independent_r_calculations() {
    // R 4.6.1. Kupiec uses the difference in dbinom(log=TRUE).
    // Independence uses the contingency-table deviance. For the simple
    // Nolde–Ziegel test use scores S=[p-I, ES-q+I*(q-y)/p] and
    // W=colSums(S)' solve(t(S)%*%K%*%S, colSums(S)). K has entries
    // max(0,1-|i-j|/(L+1)). P-values use pchisq(lower.tail=FALSE).
    let y = [
        0.01, 0., -0.08, -0.044, 0.02, -0.02, -0.01, -0.04, 0.03, 0.012, -0.012, 0.014,
    ];
    let q = [
        -0.04, -0.03, -0.07, -0.022, -0.04, -0.028, -0.031, -0.035, -0.042, -0.036, -0.041, -0.052,
    ];
    let es = q.map(|x| 1.3 * x);
    let result = risk_backtest(&y, &q, Some(&es), &SETTINGS).unwrap();
    assert_eq!(result.n_obs, 12);
    assert_eq!(result.breaches, 3);
    close(Some(result.expected_breaches), 1.2);
    assert_eq!(result.transitions, [[6, 2], [2, 1]]);
    close(result.kupiec.statistic, 2.215956368953747);
    close(result.kupiec.p_value, 0.1365903944234568);
    close(result.independence.statistic, 0.07451027900830887);
    close(result.independence.p_value, 0.7848795741418131);
    close(result.conditional_coverage.statistic, 2.290466647962056);
    close(result.conditional_coverage.p_value, 0.3181496771804561);
    close(result.joint_calibration.statistic, 1.2908471038511526);
    close(result.joint_calibration.p_value, 0.5244403673312042);
    close(result.mean_breach_actual, -0.05466666666666667);
    close(result.mean_exceedance, 0.01233333333333333);
    for scale in [1., 1e-200, 1e200] {
        let scaled = risk_backtest(
            &y.map(|x| x * scale),
            &q.map(|x| x * scale),
            Some(&es.map(|x| x * scale)),
            &RiskSpec {
                bandwidth: 2,
                ..SETTINGS
            },
        )
        .unwrap();
        close(scaled.joint_calibration.statistic, 1.1848721127598498);
        close(scaled.joint_calibration.p_value, 0.5529785556729688);
    }
}

#[test]
fn increasing_breach_clustering_changes_only_independence_at_fixed_count() {
    let test = |a: &[f64]| risk_backtest(a, &[-1.; 10], None, &SETTINGS).unwrap();
    let clustered = test(&[-2., -2., -2., -2., 0., 0., 0., 0., 0., 0.]);
    let spread = test(&[0., -2., 0., 0., -2., -2., 0., 0., -2., 0.]);
    assert_eq!(clustered.kupiec, spread.kupiec);
    assert!(clustered.independence.p_value.unwrap() < spread.independence.p_value.unwrap());
    assert!(spread.joint_calibration.unavailable.is_some());
}

#[test]
fn ties_and_boundary_counts_keep_coverage_without_fabricating_transitions() {
    let q = [-1.; 5];
    let es = [-2.; 5];
    let none = risk_backtest(&q, &q, Some(&es), &SETTINGS).unwrap();
    assert_eq!(none.ties, 5);
    assert_eq!(none.breaches, 0);
    assert_eq!(none.mean_exceedance, None);
    close(none.kupiec.statistic, 1.0536051565782627);
    assert!(none.independence.unavailable.is_some());
    assert!(none.conditional_coverage.p_value.is_none());
    let all = risk_backtest(&es, &q, Some(&es), &SETTINGS).unwrap();
    close(all.kupiec.statistic, 23.025850929940457);
    assert!(all.joint_calibration.unavailable.is_some());
    // If each breach lands exactly on ES, the two calibration scores
    // with a constant ES minus VaR are collinear.
    let singular = risk_backtest(&[-2., 0., -2., 0., 0.], &q, Some(&es), &SETTINGS).unwrap();
    assert!(
        singular
            .joint_calibration
            .unavailable
            .unwrap()
            .contains("rank")
    );
}

fn replay_spec() -> RiskReplaySpec {
    RiskReplaySpec {
        confidence: 0.75,
        bandwidth: 0,
        window: 5,
        expanding: false,
        periods: (20..28).collect(),
        model: RiskModel::Historical,
    }
}

#[test]
fn historical_forecasts_use_exact_fractional_tail_and_freeze_each_origin() {
    let y = [-5., -3., 0., 1., 2., -7., 1., 3.];
    let mut spec = replay_spec();
    let replay = risk_replay(&y, &spec).unwrap();
    assert_eq!(replay.failed, 0);
    let first = &replay.forecasts[0];
    assert_eq!(first.training_start, Some(20));
    assert_eq!(first.issued, Some(24));
    assert_eq!(first.period, 25);
    assert_eq!(first.breached, Some(true));
    assert_eq!(replay.forecasts[1].breached, Some(false));
    close(first.var, -3.);
    close(first.es, -4.6);
    let mut changed = y;
    changed[5..].fill(1e6);
    let rerun = risk_replay(&changed, &spec).unwrap();
    assert_eq!(first.var, rerun.forecasts[0].var);
    assert_eq!(first.es, rerun.forecasts[0].es);
    assert_eq!(replay.forecasts[1].training_start, Some(21));
    close(replay.forecasts[1].var, -3.);
    spec.expanding = true;
    let growing = risk_replay(&y, &spec).unwrap();
    assert_eq!(growing.forecasts[1].training_start, Some(20));
    close(growing.forecasts[1].var, -4.5);
    close(growing.forecasts[1].es, -6.333333333333333);
}

#[test]
fn missed_submissions_preserve_calendar_gaps() {
    let actual = [1., 1., 1., 1., 1., -1., 1., -2.];
    let make = |period| RiskForecast {
        period,
        issued: period - 1,
        var: 0.,
        es: None,
    };
    let mut spec = replay_spec();
    spec.model = RiskModel::External(vec![make(27), make(25)]);
    let matched = risk_replay(&actual, &spec).unwrap();
    assert_eq!(matched.failed, 1);
    assert!(matched.forecasts[1].failure.is_some());
    assert_eq!(matched.forecasts[1].breached, None);
    let ties = risk_replay(&[0.; 8], &spec).unwrap();
    assert_eq!(ties.forecasts[0].breached, Some(false));
    let result = matched.backtest.unwrap();
    assert_eq!(result.n_obs, 2);
    assert_eq!(result.breaches, 2);
    assert_eq!(result.transitions, [[0, 0], [0, 0]]);
    for entries in [
        vec![make(25), make(25)],
        vec![make(24)],
        vec![make(28)],
        vec![RiskForecast {
            issued: 25,
            ..make(25)
        }],
        vec![
            make(25),
            RiskForecast {
                es: Some(-1.),
                ..make(26)
            },
        ],
    ] {
        spec.model = RiskModel::External(entries);
        assert!(risk_replay(&actual, &spec).is_err());
    }
}

#[test]
fn garch_forecasts_use_only_the_training_sample_and_report_failed_dates() {
    let history = [
        0.2, -0.1, 0.1, -0.3, 0.2, -0.2, 2.0, -1.5, 1.7, -1.9, 1.2, -1.0, 0.4, -0.3, 0.3, -0.2,
        0.3, -0.2, 1.6, -1.3, 1.9, -1.6, 1.3, -1.0, 0.3, -0.5, 0.2, -0.2, 0.3, -0.2, 0.2, -0.3,
    ];
    let settings = GarchSpec::default();
    let spec = RiskReplaySpec {
        confidence: 0.95,
        bandwidth: 0,
        window: 32,
        expanding: false,
        periods: (0..33).collect(),
        model: RiskModel::Garch(settings),
    };
    let mut all = history.to_vec();
    all.push(1e6);
    let replay = risk_replay(&all, &spec).unwrap();
    let first = &replay.forecasts[0];
    // Independent R conditional Gaussian MLE with zero mean and
    // mean-square backcast gives variance 0.4394150164324897. R qnorm
    // and dnorm at 5%, allowing 1e-5 for separate likelihood optimizers.
    assert!((first.var.unwrap() + 1.0903469270558572).abs() < 1e-5);
    assert!((first.es.unwrap() + 1.3673390350440207).abs() < 1e-5);
    let failed = risk_replay(&[1.; 33], &spec).unwrap();
    assert_eq!(failed.failed, 1);
    assert!(failed.backtest.is_none());
    assert!(failed.forecasts[0].failure.is_some());
}

#[test]
fn invalid_histories_are_rejected() {
    let y = [0.; 8];
    let q = [-1.; 8];
    assert!(risk_backtest(&y, &q[..7], None, &SETTINGS).is_err());
    assert!(risk_backtest(&y, &q, Some(&y), &SETTINGS).is_err());
    assert!(risk_backtest(&y, &q, Some(&q[..7]), &SETTINGS).is_err());
    assert!(risk_backtest(&y, &[f64::NAN; 8], None, &SETTINGS).is_err());
    for confidence in [0.5, 1., f64::NAN] {
        assert!(
            risk_backtest(
                &y,
                &q,
                None,
                &RiskSpec {
                    confidence,
                    ..SETTINGS
                }
            )
            .is_err()
        );
    }
    assert!(
        risk_backtest(
            &y,
            &q,
            None,
            &RiskSpec {
                bandwidth: 8,
                ..SETTINGS
            }
        )
        .is_err()
    );
    let mut invalid = replay_spec();
    invalid.periods[2] += 1;
    assert!(risk_replay(&y, &invalid).is_err());
    invalid.window = usize::MAX;
    assert!(risk_replay(&y, &invalid).is_err());
}
