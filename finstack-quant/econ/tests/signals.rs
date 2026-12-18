//! Dated signal performance and estimates on pre-aligned cross sections.

use finstack_quant_econ::{
    FamaMacBethSpec, ForwardReturns, ForwardRow, ForwardSpec, ReturnRelease, SignalRelease,
    SignalSpec, fama_macbeth, forward_returns, signal_study,
};

fn close(value: Option<f64>, expected: f64) {
    let x = value.expect("supported statistic");
    assert!((x - expected).abs() < 1e-13, "{x} vs {expected}");
}

fn decision(entity: &str, available: i32, value: f64, member: bool) -> SignalRelease {
    SignalRelease {
        entity: entity.to_owned(),
        period: 10,
        available,
        values: vec![Some(value)],
        member,
    }
}

fn realized(period: i32, available: i32, x: f64) -> ReturnRelease {
    ReturnRelease {
        entity: "A".to_owned(),
        period,
        available,
        value: Some(x),
    }
}

fn releases() -> ForwardSpec {
    ForwardSpec {
        names: vec!["x".to_owned()],
        horizon: 2,
        delays: vec![0, 1, 2],
        as_of: 13,
        signals: vec![
            decision("A", 11, 1.0, false),
            decision("A", 10, 2.0, true),
            decision("A", 9, 3.0, true),
            decision("B", 10, 4.0, false),
            decision("B", 9, 5.0, true),
            decision("C", 11, 6.0, true),
        ],
        returns: vec![
            realized(11, 11, 0.1),
            realized(12, 12, 0.4),
            realized(12, 13, -0.1),
            realized(13, 13, 0.2),
            realized(13, 14, 0.5),
        ],
    }
}

#[test]
fn membership_frozen_at_decision_and_returns_scored_only_at_maturity() {
    let mut spec = releases();
    let panel = forward_returns(&spec).expect("valid releases");
    assert_eq!(panel.rows.len(), 3);
    assert_eq!(
        panel
            .exclusions
            .iter()
            .map(|e| e.source_row)
            .collect::<Vec<_>>(),
        [0, 2, 3, 4, 5]
    );
    for row in &panel.rows {
        assert_eq!(row.entity, "A");
        assert_eq!(row.values, [Some(2.)]);
    }
    close(panel.rows[0].outcome, -0.01);
    close(panel.rows[1].outcome, 0.08);
    assert!(panel.rows[2].outcome.is_none());
    assert!(panel.rows[2].unavailable.is_some());
    spec.signals.reverse();
    spec.returns.reverse();
    assert_eq!(
        panel.rows,
        forward_returns(&spec).expect("shuffled inputs").rows
    );

    spec.as_of = 12;
    let earlier = forward_returns(&spec).expect("earlier cutoff");
    close(earlier.rows[0].outcome, 0.54);
    assert!(earlier.rows[1].outcome.is_none());
}

#[test]
fn missing_periods_remain_missing_and_total_loss_is_absorbing() {
    let mut spec = releases();
    spec.returns.retain(|r| r.period != 12);
    let missing = forward_returns(&spec).expect("missing period");
    for row in missing.rows {
        assert!(row.outcome.is_none());
    }
    spec.returns[0].value = Some(-1.0);
    let loss = forward_returns(&spec).expect("loss");
    assert_eq!(loss.rows[0].outcome, Some(-1.0));
    assert_eq!(loss.rows[1].outcome, None);
}

#[test]
fn decay_keeps_the_window_fixed_and_shifts_entry_for_all_members() {
    let mut spec = ForwardSpec {
        names: vec!["x".into()],
        horizon: 1,
        delays: vec![1, 0],
        as_of: 12,
        signals: vec![],
        returns: vec![],
    };
    for (i, entity) in ["A", "B", "C", "D"].into_iter().enumerate() {
        spec.signals.push(decision(entity, 10, i as f64, true));
        for (period, slope) in [(11, 0.02), (12, -0.01)] {
            spec.returns.push(ReturnRelease {
                entity: entity.to_owned(),
                period,
                available: period,
                value: Some(slope * i as f64),
            });
        }
    }
    let panel = forward_returns(&spec).expect("two holding windows");
    let study = signal_study(&panel, &settings()).expect("delayed entry");
    let fit = fama_macbeth(&panel, &premia()).expect("delayed premia");
    for (i, (sign, premium, spread)) in [(1., 0.02, 0.04), (-1., -0.01, -0.02)]
        .into_iter()
        .enumerate()
    {
        let d = &study.delays[i];
        assert_eq!(d.delay, i);
        close(d.rank_ic.mean, sign);
        close(d.spread.mean, spread);
        close(fit.delays[i].coefficients[1].mean, premium);
        assert!(d.spread.p_value.is_none());
    }
}

#[test]
fn reject_ambiguous_vintages_and_impossible_return_inputs() {
    let mut s = releases();
    s.signals.push(s.signals[0].clone());
    assert!(forward_returns(&s).is_err());
    s.signals.pop();
    s.returns.push(s.returns[0].clone());
    assert!(forward_returns(&s).is_err());
    s.returns.pop();
    s.returns[0].available = 9;
    assert!(forward_returns(&s).is_err());
    s.returns[0].available = 11;
    s.returns[0].value = Some(-1.01);
    assert!(forward_returns(&s).is_err());
    s.returns.clear();
    s.delays = vec![usize::MAX];
    assert!(forward_returns(&s).is_err());
}

// Five decision periods, six entities with tied characteristics and outcomes.
fn sample() -> ForwardReturns {
    let x = [1., 1., 2., 4., 5., 6.];
    let z = [0., 1., 1., 0., -1., 0.];
    let returns = [
        [2., -1., 4., 0., 1., 3.],
        [1., 1., 0., 3., 4., -1.],
        [-1., 4., 5., 0., 2., 2.],
        [3., 2., 1., 5., 3., 4.],
        [1., 2., 0., 2., 7., 6.],
    ];
    let mut rows = Vec::new();
    for (time, outcomes) in returns.into_iter().enumerate() {
        for (i, r) in outcomes.into_iter().enumerate() {
            rows.push(ForwardRow {
                entity: format!("fund{i}"),
                period: time as i32,
                delay: 0,
                values: vec![Some(x[i]), Some(z[i])],
                outcome: Some(r * 0.01),
                unavailable: None,
            });
        }
    }
    ForwardReturns {
        names: vec!["x".into(), "z".into()],
        horizon: 2,
        rows,
        exclusions: vec![],
    }
}

fn settings() -> SignalSpec {
    SignalSpec {
        signal: "x".into(),
        quantiles: 2,
        bandwidth: 1,
        level: 0.95,
    }
}

fn premia() -> FamaMacBethSpec {
    FamaMacBethSpec {
        bandwidth: 1,
        level: 0.95,
    }
}

// Repeat the independently checked five dates in eight separated blocks.
// The common mean stays fixed, the HAC covariance divides by eight, and
// sample variances scale by 8*(5-1)/(40-1).
fn supported_sample() -> ForwardReturns {
    let mut panel = sample();
    let original = panel.rows.clone();
    for block in 1..8 {
        panel.rows.extend(original.iter().cloned().map(|mut row| {
            row.period += block * 6;
            row
        }));
    }
    panel
}

#[test]
fn short_manual_studies_retain_means_without_inference() {
    let panel = sample();
    let study = signal_study(&panel, &settings()).expect("paired study");
    let d = &study.delays[0];
    close(d.ic.mean, 0.32176808260581435);
    assert_eq!(d.ic.disjoint_windows, 3);
    assert!(d.ic.std_error.is_none());
    assert!(
        d.ic.unavailable
            .as_deref()
            .is_some_and(|r| r.contains("disjoint"))
    );
    let fit = fama_macbeth(&panel, &premia()).expect("regressions");
    assert!(fit.delays[0].covariance.is_none());
    assert!(fit.delays[0].coefficients[1].p_value.is_none());
}

#[test]
fn paired_spreads_and_ic_match_scipy() {
    // SciPy 1.18.1 pearsonr and spearmanr, then NumPy 2.5.1 std(ddof=1)
    // and sqrt((x-mean)' K (x-mean)) / n with Bartlett lag-one weight 0.5.
    // Alphalens Reloaded 0.5.1 factor_information_coefficient on x and
    // the 2D return column independently reproduced these rank ICs.
    let panel = supported_sample();
    let study = signal_study(&panel, &settings()).expect("paired study");
    let d = &study.delays[0];
    assert_eq!(d.dates[0].counts, [3, 3]);
    close(d.dates[0].rank_ic, 0.28988551782622424);
    close(d.ic.mean, 0.32176808260581435);
    close(d.ic.std_dev, 0.34645811994306047);
    close(d.ic.information_ratio, 0.9287358675810402);
    close(d.ic.std_error, 0.059699249709868715);
    close(d.rank_ic.mean, 0.29327122121230365);
    close(d.rank_ic.std_dev, 0.2974223285590306);
    close(d.rank_ic.std_error, 0.05300665620046392);
    close(d.spread.mean, 0.011333333333333334);
    close(d.spread.std_error, 0.0028986586936412886);
    assert_eq!(d.spread.n_dates, 40);
}

#[test]
fn fama_macbeth_matches_linearmodels_including_joint_covariance() {
    // linearmodels 7.1 FamaMacBeth(panel.ret, panel[['c','x','z']])
    // .fit(cov_type='kernel',debiased=False,bandwidth=1,kernel='bartlett')
    let mut panel = supported_sample();
    let fit = fama_macbeth(&panel, &premia()).expect("regressions");
    let d = &fit.delays[0];
    assert_eq!(fit.names, ["intercept", "x", "z"]);
    assert_eq!(d.coefficients.len(), 3);
    for (summary, expected) in d.coefficients.iter().zip([
        0.01286842105263157,
        0.00286842105263158,
        -0.00171052631578947,
    ]) {
        close(summary.mean, expected);
        assert_eq!(summary.n_dates, 40);
    }
    let cov = d.covariance.as_ref().expect("covariance");
    // Forty dates, Bartlett lag one. Covariance in return units squared.
    let expected = [
        [
            5.400280855647898e-07,
            -1.9849530624807634e-07,
            -4.814769929208985e-07,
        ],
        [
            -1.9849530624807634e-07,
            2.852035241612805e-07,
            -1.572810864881504e-07,
        ],
        [
            -4.814769929208985e-07,
            -1.572810864881504e-07,
            3.1118517236072626e-06,
        ],
    ];
    assert_eq!(cov.len(), 3);
    for (row, reference) in cov.iter().zip(expected) {
        assert_eq!(row.len(), 3);
        for (&x, y) in row.iter().zip(reference) {
            close(Some(x), y);
        }
    }
    close(d.coefficients[1].lower, 1.821713073497763e-3);
    close(d.coefficients[1].upper, 3.915129031765397e-3);
    close(d.coefficients[1].p_value, 7.824588257116131e-8);
    panel.rows.reverse();
    assert_eq!(fit, fama_macbeth(&panel, &premia()).expect("shuffled"));
}

#[test]
fn lag_products_respect_unsupported_cross_sections() {
    let mut panel = supported_sample();
    for row in &mut panel.rows {
        if row.period % 2 == 1 {
            row.values[1] = row.values[0];
        }
    }
    let fit = fama_macbeth(&panel, &premia()).expect("time gaps");
    let d = &fit.delays[0];
    assert!(d.dates[1].unavailable.is_some());
    assert_eq!(d.coefficients[1].n_dates, 24);
    // NumPy OLS on dates 0, 2, 4 repeated in eight separated blocks.
    // The one-period lag has no supported pairs.
    close(d.coefficients[1].mean, 0.0052046783625731025);
    close(d.coefficients[1].std_error, 0.00038419520888286764);
}

#[test]
fn no_outcome_based_sorting_tie_splitting_or_reweighting() {
    let mut panel = sample();
    panel.rows.truncate(6);
    panel.rows[2].values[0] = Some(4.0);
    panel.rows[3].outcome = None;
    let study = signal_study(&panel, &settings()).expect("incomplete");
    let d = &study.delays[0];
    assert_eq!(d.dates[0].counts, [2, 4]);
    assert_eq!(d.dates[0].matched, 5);
    close(d.dates[0].quantiles[0], 0.005);
    assert!(d.dates[0].quantiles[1].is_none());
    assert_eq!(d.spread.n_dates, 0);
    assert!(d.spread.p_value.is_none());
    for r in &mut panel.rows {
        r.values[0] = Some(2.);
    }
    let tied = signal_study(&panel, &settings()).expect("constant");
    assert!(tied.delays[0].dates[0].ic.is_none());
    assert!(tied.delays[0].dates[0].rank_ic.is_none());
    assert!(tied.delays[0].dates[0].unavailable.is_some());
}

#[test]
fn invalid_panel_and_overlap_settings_fail() {
    let mut panel = sample();
    assert!(
        signal_study(
            &panel,
            &SignalSpec {
                bandwidth: 0,
                ..settings()
            }
        )
        .is_err()
    );
    assert!(
        signal_study(
            &panel,
            &SignalSpec {
                quantiles: usize::MAX,
                ..settings()
            }
        )
        .is_err()
    );
    assert!(
        fama_macbeth(
            &panel,
            &FamaMacBethSpec {
                bandwidth: 0,
                ..premia()
            }
        )
        .is_err()
    );
    panel.rows.push(panel.rows[0].clone());
    assert!(signal_study(&panel, &settings()).is_err());
    assert!(fama_macbeth(&panel, &premia()).is_err());
}
