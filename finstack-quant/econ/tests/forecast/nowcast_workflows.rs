//! Multi-estimator vintage nowcasting and forecast evaluation workflows.

use finstack_quant_core::Result;
use finstack_quant_econ::{
    BridgeRule, DynamicFactorSpec, FactorAggregation, FactorNowcastSpec, FactorRelease,
    FactorSeries, FiscalPeriod, ForecastActual, ForecastEvaluationSpec, ForecastLoss,
    ForecastPoint, ForecastSchedule, MonthlyRelease, NowcastFactors, NowcastSpec, NowcastStatus,
    Release, ReleasePolicy, evaluate_forecasts, factor_nowcast, nowcast,
};
use serde::Deserialize;

fn close(actual: f64, expected: f64) {
    assert!((actual - expected).abs() < 1e-8, "{actual} != {expected}");
}

#[derive(Deserialize)]
struct DecisionFixture {
    origin: i32,
    period_end: i32,
    cutoff: i32,
    month: i32,
    actual: ForecastActual,
    bridge: f64,
    factor: f64,
}

#[derive(Deserialize)]
struct BridgeFixture {
    monthly: Vec<MonthlyRelease>,
    rules: Vec<BridgeRule>,
    min_history: usize,
    min_errors: usize,
}

#[derive(Deserialize)]
struct BorrowerFixture {
    calendar: Vec<FiscalPeriod>,
    releases: Vec<Release>,
    nowcast: BridgeFixture,
}

// Same eleven decisions and first-release labels as tests/reference/bridge.R.
// Feed monthly quarter-on-quarter changes to the factor system. Keep the
// arithmetic quarterly output growth in its published units for both fits.
#[test]
fn juniper_bridge_and_factor_compare_on_identical_release_vintages() {
    let case: BorrowerFixture =
        serde_json::from_str(include_str!("../../examples/quarterly_borrower.json")).unwrap();
    let bridge = case.nowcast;
    // The frozen panel records monthly orders and inputs as matched
    // quarter-over-quarter changes, dated at the later publication. Reference
    // predictions use the independent R QR and dense Gaussian fits.
    #[derive(Deserialize)]
    struct Reference {
        releases: Vec<FactorRelease>,
        holdout: Vec<DecisionFixture>,
    }
    let panel: Reference =
        serde_json::from_str(include_str!("../data/quarterly_factor_releases.json")).unwrap();
    let model = DynamicFactorSpec {
        series: vec![
            FactorSeries {
                name: "orders".into(),
                aggregation: FactorAggregation::Monthly,
            },
            FactorSeries {
                name: "inputs".into(),
                aggregation: FactorAggregation::Monthly,
            },
            FactorSeries {
                name: "output".into(),
                aggregation: FactorAggregation::Average,
            },
        ],
        releases: panel.releases,
        first_month: 24120,
        last_month: 17,
        cutoff: 520,
        factors: 1,
        max_iterations: 200,
        tolerance: 1e-4,
    };
    let mut spec = FactorNowcastSpec {
        model,
        target: "output".into(),
        month: 0,
    };
    let mut evaluation = ForecastEvaluationSpec {
        as_of: 20500,
        models: vec!["bridge".into(), "factor".into()],
        loss: ForecastLoss::Absolute,
        policy: ReleasePolicy::First,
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
        evaluation.schedule.push(ForecastSchedule {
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
            evaluation.forecasts.push(ForecastPoint {
                schedule_id: d.actual.id.clone(),
                issued: d.cutoff,
                model: name.into(),
                value,
                ..ForecastPoint::default()
            });
        }
        evaluation.actuals.push(d.actual);
    }
    let report = evaluate_forecasts(&evaluation).unwrap();
    assert_eq!(report.summaries.len(), 1);
    let summary = &report.summaries[0];
    assert_eq!(summary.matched, 11);
    close(summary.scores["bridge"].mae, 0.002851911954430849);
    close(summary.scores["factor"].mae, 0.003168558028300987);
}

#[test]
fn juniper_factor_history_accounts_for_every_refit() -> Result<()> {
    let case: BorrowerFixture =
        serde_json::from_str(include_str!("../../examples/quarterly_borrower.json")).unwrap();
    let factor = NowcastFactors {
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
    let mut spec = NowcastSpec {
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
    let full = nowcast(&spec)?;
    assert_eq!(full.errors, 50);
    assert!(full.covariance.is_some());
    assert!(
        full.rows
            .iter()
            .all(|r| r.update.is_none() && r.update_reason.is_none())
    );
    spec.previous_cutoff = Some(20320);
    spec.factor.as_mut().unwrap().max_iterations = 100;
    let current = nowcast(&spec)?;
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
    let fit = nowcast(&spec)?;
    assert_eq!(fit.means, full.means);
    assert_eq!(fit.errors, 31);
    assert_eq!(
        fit.attempts.len(),
        fit.errors + fit.excluded_error_periods.len()
    );
    assert_eq!(
        fit.attempts
            .iter()
            .filter(|a| a.status == NowcastStatus::Convergence)
            .count(),
        19
    );
    assert!(
        fit.attempts
            .iter()
            .all(|a| (a.status == NowcastStatus::Accepted) == a.reason.is_none())
    );
    assert!(fit.covariance.is_none() && fit.reason.is_some());
    Ok(())
}
