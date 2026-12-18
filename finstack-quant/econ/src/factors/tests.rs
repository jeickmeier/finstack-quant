use super::*;
use finstack_quant_core::Error;

fn close(actual: f64, expected: f64) {
    assert!((actual - expected).abs() < 1e-8, "{actual} != {expected}");
}

// tests/golden/factors.R uses dense batch conditioning of all latent states.
#[test]
fn mixed_frequency_em_matches_joint_gaussian_reference() {
    let spec = factor_nowcast_example();
    let out = factor_nowcast(&spec).unwrap();
    assert_eq!(out.model.iterations, 25);
    close(out.model.log_likelihood, -78.69745291593458);
    close(out.model.persistence[0], 0.5589967020016798);
    close(out.value, 12.270627715969082);
    close(out.variance, 3.697220566175544);
    assert!(out.observed_id.is_none());
    assert_eq!(out.model.source_ids.len(), 54);
    assert_eq!(out.model.source_ids[53], None);
    assert_eq!(out.model.filtered.len(), 18);
    assert_eq!(out.model.filtered[17], out.model.smoothed[17]);
    assert_eq!(dynamic_factor(&spec.model).unwrap(), out.model);
}

#[test]
fn revision_joint_news_and_refit_match_independent_conditional_means() {
    let mut spec = news_example();
    let out = news(&spec).unwrap();
    close(out.prior, 12.182972401499283);
    close(out.current, 12.269156045961045);
    close(out.revision, 1.003389673570609e-6);
    close(out.news, 0.1076674746230317);
    close(out.refit, -0.02148483355094299);
    close(out.contributions[0].impact, 1.003389673570609e-6);
    assert_eq!(out.contributions.len(), 3);
    assert_eq!(
        out.contributions[0].previous_id.as_deref(),
        Some("orders-12")
    );
    close(out.contributions[1].impact, 0.03726621664384133);
    close(out.contributions[2].impact, 0.07040125797919039);
    spec.nowcast.model.releases.reverse();
    assert_eq!(news(&spec).unwrap(), out);
    spec.previous_cutoff = 519;
    let flat = news(&spec).unwrap();
    assert!(flat.contributions.is_empty());
    close(flat.current, flat.prior);
}

#[test]
fn only_published_target_pins_nowcast_and_eliminates_variance() {
    let mut spec = factor_nowcast_example();
    let before = factor_nowcast(&spec).unwrap();
    spec.model.releases.push(FactorRelease {
        id: "released".into(),
        name: spec.target.clone(),
        month: 17,
        available: 521,
        value: 13.,
    });
    assert_eq!(factor_nowcast(&spec).unwrap(), before);
    spec.model.cutoff = 521;
    let out = factor_nowcast(&spec).unwrap();
    close(out.value, 13.);
    close(out.variance, 0.);
    assert_eq!(out.observed_id.as_deref(), Some("released"));
    let update = news(&NewsSpec {
        nowcast: spec,
        previous_cutoff: 520,
    })
    .unwrap();
    close(update.news, 0.729372284030918);
    close(update.refit, 0.);
}

#[test]
fn quarter_flows_use_all_three_months_and_growth_uses_five() {
    let mut spec = factor_nowcast_example();
    // Dense Gaussian conditioning as in tests/golden/factors.R, extending
    // the initial state by two months for the five-term growth rule.
    for (rule, estimate, loading, state) in [
        (
            FactorAggregation::Average,
            12.270627715969082,
            0.4420542978998235,
            0.6896457901084735,
        ),
        (
            FactorAggregation::Sum,
            12.270627715969082,
            0.1473514326332743,
            0.6896457901084744,
        ),
        (
            FactorAggregation::Growth,
            13.38069510705454,
            -0.3380740671220419,
            0.6992040884695918,
        ),
        (
            FactorAggregation::Stock,
            13.135467616758113,
            1.0662927193377776,
            0.6897426976851866,
        ),
    ] {
        spec.model.series[2].aggregation = rule;
        let result = factor_nowcast(&spec).unwrap();
        close(result.value, estimate);
        close(result.model.loadings[2][0], loading);
        close(result.model.smoothed[17][0], state);
    }
}

#[test]
fn rejects_invalid_support_and_convergence_failures() {
    let mut spec = factor_nowcast_example();
    spec.month = 16;
    assert!(factor_nowcast(&spec).is_err());
    let mut model = spec.model;
    model.max_iterations = 1;
    assert!(matches!(dynamic_factor(&model), Err(Error::Internal(_))));
    model.max_iterations = 200;
    model.releases.push(model.releases[0].clone());
    assert!(dynamic_factor(&model).is_err());
    model.releases.pop();
    model.cutoff = 120;
    assert!(dynamic_factor(&model).is_err());
    model.first_month = i32::MIN;
    model.last_month = i32::MAX;
    assert!(dynamic_factor(&model).is_err());
}

#[test]
fn multiple_factor_estimation_is_unchanged_by_pure_forecast_dates() {
    let mut spec = factor_nowcast_example();
    spec.model.series.push(FactorSeries {
        name: "employment".into(),
        aggregation: FactorAggregation::Monthly,
    });
    for month in 0..18 {
        if month != 12 {
            spec.model.releases.push(FactorRelease {
                id: format!("labor-{month}"),
                name: "employment".into(),
                month,
                available: month * 30 + 6,
                value: f64::from((month * 7 + 3) % 13),
            });
        }
    }
    spec.model.factors = 2;
    let base = factor_nowcast(&spec).unwrap();
    spec.model.last_month = 27;
    let extended = factor_nowcast(&spec).unwrap();
    assert_eq!(base.model.persistence.len(), 2);
    assert_eq!(extended.model.persistence, base.model.persistence);
    assert_eq!(extended.model.filtered[..18], base.model.filtered);
    close(base.value, extended.value);
}

#[derive(serde::Deserialize)]
struct DecisionFixture {
    origin: i32,
    period_end: i32,
    cutoff: i32,
    month: i32,
    actual: crate::ForecastActual,
    bridge: f64,
    factor: f64,
}

#[derive(serde::Deserialize)]
struct BridgeFixture {
    monthly: Vec<crate::MonthlyRelease>,
    rules: Vec<crate::BridgeRule>,
    min_history: usize,
    min_errors: usize,
}

#[derive(serde::Deserialize)]
struct BorrowerFixture {
    calendar: Vec<crate::FiscalPeriod>,

    releases: Vec<crate::Release>,
    nowcast: BridgeFixture,
}

// Same eleven decisions and first-release labels as tests/golden/bridge.R.
// Feed monthly quarter-on-quarter changes to the factor system. Keep the
// arithmetic quarterly output growth in its published units for both fits.
#[test]
fn juniper_bridge_and_factor_compare_on_identical_release_vintages() {
    use crate::{NowcastSpec, nowcast};
    let case: BorrowerFixture =
        serde_json::from_str(include_str!("../../examples/quarterly_borrower.json")).unwrap();
    let bridge = case.nowcast;
    // The frozen panel records monthly orders and inputs as matched
    // quarter-over-quarter changes, dated at the later publication. Reference
    // predictions use the independent R QR and dense Gaussian fits.
    #[derive(serde::Deserialize)]
    struct Reference {
        releases: Vec<FactorRelease>,
        holdout: Vec<DecisionFixture>,
    }
    let panel: Reference = serde_json::from_str(include_str!(
        "../../tests/data/quarterly_factor_releases.json"
    ))
    .unwrap();
    let mut model = dynamic_factor_example();
    model.series[1].name = "inputs".into();
    model.first_month = 24120;
    model.releases = panel.releases;
    let mut spec = FactorNowcastSpec {
        model,
        target: "output".into(),
        month: 0,
    };
    let mut evaluation = crate::ForecastEvaluationSpec {
        as_of: 20500,
        models: vec!["bridge".into(), "factor".into()],
        loss: crate::ForecastLoss::Absolute,
        frequency: crate::ForecastFrequency::Quarterly,
        policy: crate::ReleasePolicy::First,
        schedule: vec![],
        bootstrap: None,
        forecasts: vec![],
        actuals: vec![],
    };
    for d in panel.holdout {
        assert!(d.actual.available > d.cutoff);
        spec.month = d.month;
        spec.model.last_month = spec.month;
        spec.model.cutoff = d.cutoff;
        let factor = factor_nowcast(&spec).unwrap();
        assert!(factor.observed_id.is_none());
        let benchmark = nowcast(&NowcastSpec {
            entity: "macro".into(),
            targets: vec!["output".into()],
            releases: case.releases.clone(),
            factor: None,
            monthly: bridge.monthly.clone(),
            rules: bridge.rules.clone(),
            calendar: case.calendar.clone(),
            first: d.origin,
            last: d.origin,
            period_end: d.period_end,
            cutoff: d.cutoff,
            previous_cutoff: None,
            window: None,
            min_history: bridge.min_history,
            min_errors: bridge.min_errors,
        })
        .unwrap();
        close(benchmark.means[0].unwrap(), d.bridge);
        close(factor.value, d.factor);
        evaluation.schedule.push(crate::ForecastSchedule {
            id: d.actual.id.clone(),
            issuer: "macro".into(),
            target: "output".into(),
            unit: "decimal".into(),
            origin: d.origin,
            origin_end: d.period_end,
            period: d.origin,
            period_end: d.period_end,
            decision: d.period_end,
            cutoff: d.cutoff,
            slot: "close".into(),
            scenario: "base".into(),
            cohort: "study".into(),
        });
        for (name, value) in [
            ("bridge", benchmark.means[0]),
            ("factor", Some(factor.value)),
        ] {
            evaluation.forecasts.push(crate::ForecastPoint {
                schedule_id: d.actual.id.clone(),
                issued: d.cutoff,
                model: name.into(),
                value,
                ..crate::ForecastPoint::default()
            });
        }
        evaluation.actuals.push(d.actual);
    }
    let report = crate::evaluate_forecasts(&evaluation).unwrap();
    assert_eq!(report.summaries.len(), 1);
    let summary = &report.summaries[0];
    assert_eq!(summary.matched, 11);
    close(summary.scores["bridge"].mae, 0.002851911954430849);
    close(summary.scores["factor"].mae, 0.003168558028300987);
}

// The dense posterior in golden/factors.R is independent of the Kalman implementation.
#[test]
fn quarterly_factor_updates_match_dense_revisions_and_joint_news() {
    let mut example = news_example();
    let prior = example.previous_cutoff;
    let model = &mut example.nowcast.model;
    let earlier = DynamicFactorSpec {
        cutoff: prior,
        ..model.clone()
    };
    let targets = &["output".to_owned()];
    let levels = |m: &DynamicFactorSpec| quarter_updates(m, &earlier, 1, targets).unwrap()[0];
    let [a, b, c] = levels(model);
    close(a, 12.182972401499283);
    close(b, 12.182973404888957);
    close(c, 12.29064087951199);
    let old = model.releases.pop().unwrap();
    let [a, b, c] = levels(model);
    close(a, b);
    assert!((c - b).abs() > 0.1);
    model.releases.retain(|r| r.available <= prior);
    let [a, b, c] = levels(model);
    close(a, b);
    close(b, c);
    model.releases.push(old);
    let [a, b, c] = levels(model);
    assert!((a - b).abs() > 1e-7);
    close(b, c);
}

#[test]
fn juniper_factor_history_accounts_for_every_refit() -> finstack_quant_core::Result<()> {
    let case: BorrowerFixture =
        serde_json::from_str(include_str!("../../examples/quarterly_borrower.json")).unwrap();
    let factor = crate::NowcastFactors {
        series: ["orders", "inputs", "fixing", "output", "cost", "rate"]
            .into_iter()
            .enumerate()
            .map(|(i, name)| FactorSeries {
                name: name.to_owned(),
                aggregation: if i < 3 {
                    FactorAggregation::Monthly
                } else {
                    FactorAggregation::Average
                },
            })
            .collect(),
        factors: 1,
        max_iterations: 80,
        tolerance: 1e-3,
    };
    let mut spec = crate::NowcastSpec {
        entity: "macro".into(),
        targets: vec!["output".into(), "cost".into(), "rate".into()],
        releases: case.releases,
        factor: Some(factor),
        monthly: case.nowcast.monthly,
        rules: Vec::new(),
        calendar: case.calendar,
        first: 8102,
        last: 8102,
        period_end: 20361,
        cutoff: 20360,
        previous_cutoff: None,
        window: None,
        min_history: case.nowcast.min_history,
        min_errors: case.nowcast.min_errors,
    };
    let full = crate::nowcast(&spec)?;
    assert_eq!(full.errors, 50);
    assert!(full.covariance.is_some());
    assert!(
        full.rows
            .iter()
            .all(|r| r.update.is_none() && r.update_reason.is_none())
    );
    spec.previous_cutoff = Some(20320);
    spec.factor.as_mut().unwrap().max_iterations = 100;
    let current = crate::nowcast(&spec)?;
    assert_eq!(current.means, full.means);
    assert_eq!(current.covariance, full.covariance);
    assert_eq!(current.attempts, full.attempts);
    assert_eq!(current.rows.len(), 3);
    // Dense R posterior at each cutoff, conditioning on the second
    // vintage under the earlier fit to isolate the new observations.
    for (r, [prior, news, refit, estimate]) in current.rows.iter().zip([
        [
            0.007081143895319046,
            0.000062116048766258,
            -0.00003681693253176,
            0.007106443011553543,
        ],
        [
            0.007809125821652981,
            0.000042800712257191,
            -0.00002404673390715,
            0.007827879800003022,
        ],
        [
            0.04186064380922482,
            0.00002225346507402,
            -0.00001178169781199,
            0.04187111557648685,
        ],
    ]) {
        let u = r.update.as_ref().unwrap();
        close(u.prior, prior);
        close(u.revision, 0.);
        close(u.news, news);
        close(u.refit, refit);
        close(r.value.unwrap(), estimate);
    }
    spec.factor.as_mut().unwrap().max_iterations = 24;
    let fit = crate::nowcast(&spec)?;
    assert_eq!(fit.means, full.means);
    assert_eq!(fit.errors, 31);
    assert_eq!(
        fit.attempts.len(),
        fit.errors + fit.excluded_error_periods.len()
    );
    assert_eq!(
        fit.attempts
            .iter()
            .filter(|a| a.status == crate::NowcastStatus::Convergence)
            .count(),
        19
    );
    assert!(
        fit.attempts
            .iter()
            .all(|a| (a.status == crate::NowcastStatus::Accepted) == a.reason.is_none())
    );
    assert!(fit.covariance.is_none() && fit.reason.is_some());
    Ok(())
}
