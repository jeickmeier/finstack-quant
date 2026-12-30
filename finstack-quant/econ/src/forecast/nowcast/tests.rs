//! Replay controls for dated bridge and factor nowcasts. Revisions beyond the
//! cutoff must leave current estimates and historical error selection unchanged.

use super::bridge::{Archive, Slot, aggregate, update, validate};
use super::*;
use finstack_quant_core::Result;
use serde::Deserialize;

fn indicator(period: i32, month: u8, delay: i32, value: f64) -> MonthlyRelease {
    MonthlyRelease {
        id: format!("indicator-{period}-{month}-{delay}"),
        name: "orders".into(),
        period,
        month,
        available: period * 90 + delay,
        value,
    }
}

fn study() -> (NowcastSpec, Vec<Release>) {
    let mut releases = Vec::new();
    let mut monthly = Vec::new();
    for p in 0..=15 {
        let first = f64::from((3 * p + 2) % 11 + 2);
        monthly.push(indicator(p, 1, -60, first));
        monthly.push(indicator(p, 2, -30, f64::from(p + 6)));
        monthly.push(indicator(p, 3, 2, 9.0));
        releases.push(Release {
            id: format!("quarter-{p}"),
            entity: "macro".into(),
            name: "output".into(),
            period: p,
            period_end: p * 90,
            available: p * 90 + 12,
            value: 2.0 + 0.4 * first + f64::from((p * p) % 7),
        });
    }
    let spec = NowcastSpec {
        entity: "macro".into(),
        targets: vec!["output".into()],
        releases: releases.clone(),
        factor: None,
        monthly,
        calendar: Vec::new(),
        first: 15,
        last: 15,
        period_end: 15 * 90,
        cutoff: 15 * 90,
        previous_cutoff: None,
        window: None,
        min_history: 4,
        min_errors: 3,
        rules: vec![BridgeRule {
            target: "output".into(),
            indicator: "orders".into(),
            aggregation: Aggregation::Sum,
            weights: None,
            growth: false,
        }],
    };
    (spec, releases)
}

fn run(
    spec: &NowcastSpec,
    releases: &[Release],
    offset: i32,
    first: i32,
    previous: Option<i32>,
) -> Result<NowcastFit> {
    let end = 15 * 90;
    let mut request = spec.clone();
    request.releases = releases.to_vec();
    request.first = first;
    request.last = 15;
    request.period_end = end;
    request.cutoff = end + offset;
    request.previous_cutoff = previous.map(|days| end + days);
    nowcast(&request)
}

#[test]
fn factor_replay_refits_only_comparable_vintages() -> Result<()> {
    use crate::{FactorAggregation, FactorSeries};
    let (mut spec, releases) = study();
    spec.rules.clear();
    spec.factor = Some(NowcastFactors {
        series: [
            ("orders", FactorAggregation::Monthly),
            ("prices", FactorAggregation::Monthly),
            ("output", FactorAggregation::Average),
        ]
        .into_iter()
        .map(|(name, aggregation)| FactorSeries {
            name: name.into(),
            aggregation,
        })
        .collect(),
        factors: 1,
        max_iterations: 160,
        tolerance: 1e-3,
    });
    let prices: Vec<_> = spec
        .monthly
        .iter()
        .map(|row| MonthlyRelease {
            name: "prices".into(),
            id: format!("p-{}", row.id),
            value: (0.62 * row.value + f64::from(row.period)).sin(),
            ..row.clone()
        })
        .collect();
    spec.monthly.extend(prices);
    let observed = run(&spec, &releases, 0, 15, None)?;
    let revised = run(&spec, &releases, 0, 15, Some(-10))?;
    assert!(revised.rows[0].update.is_some());
    let prior_missing = run(&spec, &releases, 0, 15, Some(-1350))?;
    assert!(prior_missing.rows[0].update_reason.is_some());
    assert_eq!(prior_missing.means, observed.means);
    let factor = observed.factor.as_ref().unwrap();
    assert_eq!(factor.names, ["orders", "prices", "output"]);
    assert_eq!(factor.first_month, 0);
    assert_eq!(factor.smoothed.len(), 48);
    assert_eq!(factor.filtered.len(), 48);
    assert_eq!(factor.source_ids.len(), 48 * 3);
    assert_eq!(factor.source_ids[44 * 3 + 2].as_deref(), Some("quarter-14"));
    assert_eq!(factor.source_ids[47 * 3], None);
    assert_eq!(factor.source_ids[47 * 3 + 2], None);
    assert_eq!(revised.factor, observed.factor);
    assert_eq!(prior_missing.factor, observed.factor);
    assert!(observed.errors >= 3 && observed.covariance.is_some());
    let mut revised = releases.clone();
    revised[15].value = -1000.;
    assert_eq!(run(&spec, &revised, 0, 15, None)?, observed);
    let missing = observed.error_periods[0];
    // Force a comparable old fit to run out of iterations even if future
    // changes to the solver reduce the budget needed by the Juniper study.
    let mut refit_spec = spec.clone();
    refit_spec.releases = releases.clone();
    refit_spec.calendar.clear();
    refit_spec.first = 15;
    refit_spec.last = 15;
    refit_spec.period_end = 1350;
    refit_spec.cutoff = 1350;
    refit_spec.previous_cutoff = None;
    refit_spec.window = None;
    let archive = Archive::new(&refit_spec)?;
    let mut forced = spec.factor.clone().unwrap();
    forced.max_iterations = 1;
    let failure = forced
        .refit(
            &archive,
            Slot::new(15, 1350, 1350),
            Slot::new(missing, missing * 90, missing * 90),
            1,
            &["output".into()],
        )
        .unwrap_err();
    assert_eq!(failure.0, NowcastStatus::Convergence);
    spec.monthly
        .retain(|r| !(r.period == missing && r.month == 1 && r.name == "prices"));
    spec.min_errors = 100;
    let sparse = run(&spec, &releases, 0, 15, None)?;
    assert!(sparse.excluded_error_periods.contains(&missing));
    assert!(
        sparse
            .attempts
            .iter()
            .any(|a| a.period == missing && a.status == NowcastStatus::Mask)
    );
    assert!(sparse.means[0].is_some() && sparse.covariance.is_none() && sparse.reason.is_some());
    Ok(())
}

#[test]
fn quarterly_aggregation_uses_only_the_selected_months() {
    let (mut spec, _) = study();
    let rule = &mut spec.rules[0];
    let months = [
        indicator(1, 1, -20, 3.0),
        indicator(1, 2, -10, 6.0),
        indicator(1, 3, 0, 9.0),
    ];
    let rows = months.each_ref().map(Some);
    for (aggregation, expected) in [
        (Aggregation::Sum, 18.0),
        (Aggregation::Last, 9.0),
        (Aggregation::Average, 6.0),
    ] {
        rule.aggregation = aggregation;
        assert_eq!(
            aggregate(rule, rows, &[true; 3], &mut Vec::new()),
            Some(expected)
        );
    }
    rule.weights = Some(vec![1.0, 2.0, 3.0]);
    assert_eq!(
        aggregate(rule, rows, &[true; 3], &mut Vec::new()),
        Some(7.0)
    );
    let missing = [rows[0], None, rows[2]];
    assert_eq!(aggregate(rule, missing, &[true; 3], &mut Vec::new()), None);
    assert_eq!(
        aggregate(rule, missing, &[true, false, true], &mut Vec::new()),
        Some(7.5)
    );
}

#[test]
fn monthly_inputs_cancel_before_the_quarterly_bridge_rounds() {
    let mut rule = BridgeRule {
        target: "output".into(),
        indicator: "orders".into(),
        aggregation: Aggregation::Sum,
        weights: None,
        growth: false,
    };
    let months = [
        indicator(1, 1, -20, f64::MAX),
        indicator(1, 2, -10, f64::MAX),
        indicator(1, 3, 0, -f64::MAX),
    ];
    assert_eq!(
        aggregate(
            &rule,
            months.each_ref().map(Some),
            &[true; 3],
            &mut Vec::new()
        ),
        Some(f64::MAX)
    );

    // The weights sum to two. The exact numerator is
    // (1 + 2^-27)(1 - 2^-27) - 1, giving a mean of -2^-55.
    rule.aggregation = Aggregation::Average;
    rule.weights = Some(vec![1., 0.9999999925494194, 7.450580596923828e-9]);
    let months = [
        indicator(1, 1, -20, -1.),
        indicator(1, 2, -10, 1.0000000074505806),
        indicator(1, 3, 0, 0.),
    ];
    assert_eq!(
        aggregate(
            &rule,
            months.each_ref().map(Some),
            &[true; 3],
            &mut Vec::new()
        ),
        Some(-2.7755575615628914e-17)
    );
}

#[test]
fn median_uses_only_estimable_equations_on_matching_months() -> Result<()> {
    let (mut spec, mut labels) = study();
    // Construct exact historical responses by hand. Only month one is
    // published at these slots, so neither later month belongs in the fit.
    for p in 1..labels.len() {
        let level = spec.monthly[3 * p].value;
        labels[p].value = 2.0 + 0.5 * labels[p - 1].value + 0.4 * level;
    }
    let originals = spec.monthly.clone();
    for (name, value) in [("high", 15.0), ("low", 2.0), ("constant", 1.0)] {
        spec.rules.push(BridgeRule {
            indicator: name.into(),
            ..spec.rules[0].clone()
        });
        for old in originals.iter().filter(|r| r.month == 1) {
            spec.monthly.push(MonthlyRelease {
                id: format!("{name}-{}", old.id),
                name: name.into(),
                value: if name == "constant" || old.period == 15 {
                    value
                } else {
                    old.value
                },
                ..old.clone()
            });
        }
    }
    let fit = run(&spec, &labels, -40, 15, None)?;
    let row = &fit.rows[0];
    assert!((row.value.unwrap() - labels[15].value).abs() < 1e-11);
    assert!(row.equations[3].reason.is_some());
    for equation in &row.equations[..3] {
        assert_eq!(equation.training_periods, (1..15).collect::<Vec<_>>());
        assert_eq!(equation.coefficients.len(), 3);
        for (&actual, expected) in equation.coefficients.iter().zip([2.0, 0.5, 0.4]) {
            assert!((actual - expected).abs() < 1e-11);
        }
    }
    Ok(())
}

#[test]
fn growth_uses_matched_level_subtotals_and_rejects_missing_base() -> Result<()> {
    let (mut spec, labels) = study();
    spec.rules[0].growth = true;
    spec.monthly.retain(|r| !(r.period == 15 && r.month == 2));
    let fit = run(&spec, &labels, 3, 15, None)?;
    let equation = &fit.rows[0].equations[0];
    assert_eq!(equation.mask, vec![true, false, true]);
    // Current and previous first-month levels are 5 and 2, both third months are 9.
    assert_eq!(equation.signal, Some(0.2727272727272727));
    assert_eq!(equation.source_ids.len(), 5);
    spec.monthly.retain(|r| !(r.period == 14 && r.month == 1));
    let missing = run(&spec, &labels, 3, 15, None)?;
    assert!(missing.means[0].is_none() && missing.covariance.is_none());
    assert!(missing.rows[0].equations[0].reason.is_some());
    Ok(())
}

#[test]
fn revisions_then_news_then_refit_reconcile_without_future_data() -> Result<()> {
    let (mut spec, mut labels) = study();
    let before = run(&spec, &labels, -50, 15, None)?;
    spec.monthly.push(indicator(15, 1, -40, 7.0));
    let revised = run(&spec, &labels, -40, 15, Some(-50))?;
    // Independent 60-digit Python Decimal OLS expanding bridge reference
    // (mask [T,F,F] -> [T,T,F] at lag 1, training cutoffs -50 and -30).
    let details = revised.rows[0].update.as_ref().unwrap();
    assert_eq!(Some(details.prior), before.means[0]);
    assert!((details.prior - 6.232_349_994_433_931).abs() < 1e-11);
    assert!((details.revision - 1.143_978_131_532_400_7).abs() < 1e-11);
    assert_eq!(details.news, 0.0);
    assert_eq!(details.refit, 0.0);
    assert!((details.current - 7.376_328_125_966_332).abs() < 1e-11);
    // A revision and a first monthly observation on the same release day.
    spec.monthly.push(indicator(15, 1, -30, 7.5));
    let both = run(&spec, &labels, -30, 15, Some(-50))?;
    let change = both.rows[0].update.as_ref().unwrap();
    assert!((change.prior - 6.232_349_994_433_931).abs() < 1e-11);
    assert!((change.revision - 1.429_972_664_415_501).abs() < 1e-11);
    assert!((change.news - 1.613_107_269_467_393_1).abs() < 1e-11);
    assert_eq!(change.refit, 0.0);
    assert!((change.current - 9.275_429_928_316_825).abs() < 1e-11);
    spec.monthly.push(indicator(13, 2, -5, 1e8));
    // A late revision to an old indicator cannot enter a historical predictor.
    assert_eq!(both, run(&spec, &labels, -30, 15, Some(-50))?);
    labels[15].value = 1e9;
    labels.reverse();
    spec.monthly.reverse();
    assert_eq!(before, run(&spec, &labels, -50, 15, None)?);
    let check = update(5.0, 4.7, 5.5, 5.6).unwrap();
    assert!((check.revision + 0.3).abs() < 1e-12);
    assert!((check.refit - 0.1).abs() < 1e-12);
    assert!((check.news - 0.8).abs() < 1e-12);
    Ok(())
}

#[test]
fn joint_covariance_uses_aligned_matured_errors_and_zero_for_observed() -> Result<()> {
    let (spec, labels) = study();
    let fit = run(&spec, &labels, -85, 14, None)?;
    assert_eq!(fit.rows[1].equations[0].lag, Some(2));
    assert_eq!(fit.rows[1].equations[0].mask, vec![false; 3]);
    // Expanding-window NumPy SVD fits. At day -85 the older period
    // has all three orders months and lag one, the newer has only lag
    // two. Without a published calendar the most recent known close
    // is p-2, so training ends at p-3 and p-2 respectively. Four
    // training rows first exist in both models in period 7.
    assert_eq!(fit.error_periods, [7, 8, 9, 10, 11, 12, 13]);
    assert_eq!(fit.errors, 7);
    assert!((fit.means[0].unwrap() - 7.677218821990171).abs() < 1e-11);
    assert!((fit.means[1].unwrap() - 6.912031536283388).abs() < 1e-11);
    let matrix = fit.covariance.unwrap();
    assert_eq!(matrix.len(), 4);
    for (actual, expected) in matrix.iter().zip([
        8.815288647262937,
        3.767106010114564,
        3.767106010114564,
        4.307747925290906,
    ]) {
        assert!((actual - expected).abs() < 1e-11, "{actual} != {expected}");
    }
    let partly_known = run(&spec, &labels, -40, 14, None)?;
    assert_eq!(
        partly_known.rows[0].observed_id.as_deref(),
        Some("quarter-14")
    );
    assert_eq!(&partly_known.covariance.unwrap()[..3], &[0.0; 3]);
    let mut unsupported_spec = spec;
    unsupported_spec.min_errors = 99;
    let unsupported = run(&unsupported_spec, &labels, -40, 14, None)?;
    assert!(unsupported.means[1].is_some() && unsupported.covariance.is_none());
    assert!(unsupported.reason.is_some());
    let observed = run(&unsupported_spec, &labels, 12, 15, None)?;
    assert_eq!(observed.covariance, Some(vec![0.0]));
    Ok(())
}

#[test]
fn replay_matches_the_missing_feed_and_delayed_target_lag() -> Result<()> {
    let (mut spec, mut labels) = study();
    spec.monthly.retain(|r| r.period != 15);
    labels[14].available = 15 * 90 - 35;
    let fit = run(&spec, &labels, -40, 15, None)?;
    let current = &fit.rows[0].equations[0];
    assert_eq!(current.mask, [false; 3]);
    assert_eq!(current.lag, Some(2));
    assert_eq!(current.source_ids, ["quarter-13"]);
    assert_eq!(current.training_ids[..2], ["quarter-2", "quarter-0"]);
    assert_eq!(fit.error_periods, (6..=13).collect::<Vec<_>>());
    assert_eq!(fit.excluded_error_periods, [0, 1, 2, 3, 4, 5]);
    // Independent rational arithmetic on the study's fifths. At each t in
    // 6..=13 regress y[2..t] on y[0..t-2] with slope Sxy/Sxx and intercept.
    // Predict at y[t-2] and take the eight errors' centered sum of squares / 7.
    assert!((fit.covariance.as_ref().unwrap()[0] - 3.2092378796230023).abs() < 1e-11);
    spec.monthly.clear();
    assert_eq!(run(&spec, &labels, -40, 15, None)?, fit);
    Ok(())
}

#[test]
fn replay_requires_each_current_equation_including_prior_growth_months() -> Result<()> {
    let (mut spec, labels) = study();
    let single = run(&spec, &labels, -40, 15, None)?;
    spec.rules.push(BridgeRule {
        indicator: "sales".into(),
        growth: true,
        ..spec.rules[0].clone()
    });
    for p in 0..=15 {
        spec.monthly.push(MonthlyRelease {
            id: format!("sales-{p}"),
            name: "sales".into(),
            // Month one at 10 arrives too late for either 10 or 11.
            ..indicator(p, 1, if p == 10 { 61 } else { -60 }, f64::from(p + 1))
        });
    }
    let joint = run(&spec, &labels, -40, 15, None)?;
    assert!(joint.rows[0].equations.iter().all(|e| e.value.is_some()));
    assert_eq!(joint.error_periods, [5, 6, 7, 8, 9, 12, 13, 14]);
    assert_eq!(joint.excluded_error_periods, [0, 1, 2, 3, 4, 10, 11]);
    spec.min_errors = 9;
    let unsupported = run(&spec, &labels, -40, 15, None)?;
    assert_eq!(unsupported.means, joint.means);
    assert!(unsupported.covariance.is_none());
    assert!(
        unsupported
            .reason
            .unwrap()
            .contains("8 aligned bridge errors")
    );

    // An unsupported current equation cannot enter a historical median.
    spec.monthly.retain(|r| r.id != "sales-14");
    let reduced = run(&spec, &labels, -40, 15, None)?;
    assert!(reduced.rows[0].equations[1].value.is_none());
    assert_eq!(reduced.covariance, single.covariance);
    assert_eq!(reduced.error_periods, single.error_periods);
    Ok(())
}

#[test]
fn juniper_nowcast_uncertainty_tracks_the_current_monthly_outage() -> Result<()> {
    #[derive(Deserialize)]
    struct Bridge {
        monthly: Vec<MonthlyRelease>,
        rules: Vec<BridgeRule>,
        min_history: usize,
        min_errors: usize,
    }
    #[derive(Deserialize)]
    struct Fixture {
        calendar: Vec<FiscalPeriod>,
        releases: Vec<Release>,
        nowcast: Bridge,
    }
    let fixture: Fixture =
        serde_json::from_str(include_str!("../../../examples/quarterly_borrower.json")).unwrap();
    let mut spec = NowcastSpec {
        entity: "macro".into(),
        targets: vec!["output".into(), "cost".into(), "rate".into()],
        releases: fixture.releases,
        monthly: fixture.nowcast.monthly,
        rules: fixture.nowcast.rules,
        calendar: fixture.calendar,
        first: 8102,
        last: 8102,
        period_end: 20361,
        cutoff: 20360,
        previous_cutoff: None,
        window: None,
        min_history: fixture.nowcast.min_history,
        min_errors: fixture.nowcast.min_errors,
        factor: None,
    };
    let full = nowcast(&spec)?;
    spec.monthly.retain(|r| r.period != 8102 || r.month == 1);
    let partial = nowcast(&spec)?;
    spec.monthly.retain(|r| r.period != 8102);
    let sparse = nowcast(&spec)?;
    // Independent expanding QR fits for output from tests/reference/bridge.R.
    for (fit, mean, variance) in [
        (&full, 0.021727210313002, 2.6344948356637e-5),
        (&partial, 0.019005422294573, 3.1614544168328e-5),
        (&sparse, 0.0088413557564358, 2.7729246988785e-4),
    ] {
        assert_eq!(fit.rows[0].target, "output");
        assert_eq!(fit.errors, 49);
        assert!((fit.means[0].unwrap() - mean).abs() < 1e-12);
        assert!((fit.covariance.as_ref().unwrap()[0] - variance).abs() < 1e-14);
    }
    spec.monthly.clear();
    let lag_only = nowcast(&spec)?;
    assert_eq!(lag_only, sparse);
    spec.min_errors = sparse.errors + 1;
    let short = nowcast(&spec)?;
    assert_eq!(short.means, sparse.means);
    assert!(short.covariance.is_none() && short.reason.is_some());
    Ok(())
}

#[test]
fn rolling_window_bounds_every_training_input_and_prior_error() -> Result<()> {
    let (mut spec, _) = study();
    spec.first = 15;
    spec.last = 15;
    spec.period_end = 15 * 90;
    spec.cutoff = 15 * 90 - 40;
    spec.window = Some(6);
    let fit = nowcast(&spec)?;
    let equation = &fit.rows[0].equations[0];
    // The earliest bound is quarter 9. It enters as the lag for quarter 10.
    assert_eq!(equation.training_periods, vec![10, 11, 12, 13, 14]);
    assert_eq!(fit.error_periods, vec![9, 10, 11, 12, 13, 14]);
    assert!(fit.covariance.is_some());
    Ok(())
}

#[test]
fn invalid_vintages_weights_and_missing_support_are_distinct() -> Result<()> {
    let (mut spec, labels) = study();
    spec.min_history = 99;
    let fit = run(&spec, &labels, -40, 15, None)?;
    assert_eq!(fit.means, vec![None]);
    assert!(fit.rows[0].equations[0].reason.is_some());
    let mut duplicate = spec.monthly[0].clone();
    duplicate.id = "second".into();
    spec.monthly.push(duplicate);
    assert!(validate(&spec).is_err());
    spec.monthly.pop();
    spec.rules[0].weights = Some(vec![1.0, 1.0, 1.0]);
    assert!(validate(&spec).is_err());
    spec.rules[0].aggregation = Aggregation::Average;
    spec.rules[0].weights = Some(vec![0.0, 1.0, 1.0]);
    assert!(validate(&spec).is_err());
    let (mut spec, _) = study();
    spec.last = spec.first + 2;
    assert!(validate(&spec).is_err());
    spec.last = spec.first;
    spec.previous_cutoff = Some(spec.cutoff);
    assert!(validate(&spec).is_err());
    Ok(())
}
