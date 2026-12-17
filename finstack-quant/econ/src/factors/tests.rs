use super::*;
use finstack_quant_core::Error;
use std::collections::BTreeMap;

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
    close(out.current - out.prior, out.revision + out.news + out.refit);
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
    close(update.news, 13. - before.value);
    close(update.refit, 0.);
}

#[test]
fn quarter_flows_use_all_three_months_and_growth_uses_five() {
    let mut spec = factor_nowcast_example();
    let average = factor_nowcast(&spec).unwrap();
    spec.model.series[2].aggregation = FactorAggregation::Sum;
    let sum = factor_nowcast(&spec).unwrap();
    close(average.value, sum.value);
    close(average.model.loadings[2][0], 3. * sum.model.loadings[2][0]);
    spec.model.series[2].aggregation = FactorAggregation::Growth;
    let growth = factor_nowcast(&spec).unwrap();
    let expected = growth.model.means[2]
        + growth.model.loadings[2][0]
            * [1., 2., 3., 2., 1.]
                .iter()
                .enumerate()
                .map(|(i, w)| w * growth.model.smoothed[17 - i][0])
                .sum::<f64>()
            / 3.;
    close(growth.value, expected);
    spec.model.series[2].aggregation = FactorAggregation::Stock;
    let stock = factor_nowcast(&spec).unwrap();
    close(
        stock.value,
        stock.model.means[2] + stock.model.loadings[2][0] * stock.model.smoothed[17][0],
    );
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
    slot: String,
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
    decisions: Vec<DecisionFixture>,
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
    let quarterly: Vec<_> = case
        .releases
        .iter()
        .filter(|r| r.entity == "macro" && r.name == "output")
        .collect();
    let mut model = dynamic_factor_example();
    model.series[1].name = "inputs".into();
    model.first_month = 3 * case.calendar[0].period;
    model.releases = quarterly
        .iter()
        .map(|r| FactorRelease {
            id: r.id.clone(),
            name: r.name.clone(),
            month: 3 * r.period + 2,
            available: r.available,
            value: r.value,
        })
        .collect();
    // This subset has one publication per cell.
    let mut levels = BTreeMap::new();
    for r in bridge
        .monthly
        .iter()
        .filter(|r| r.name == "orders" || r.name == "inputs")
    {
        assert!(levels.insert((&r.name, r.period, r.month), r).is_none());
    }
    for r in levels.values() {
        if let Some(prev) = levels.get(&(&r.name, r.period - 1, r.month)) {
            model.releases.push(FactorRelease {
                id: r.id.clone(),
                name: r.name.clone(),
                month: 3 * r.period + i32::from(r.month) - 1,
                available: r.available.max(prev.available),
                value: r.value / prev.value - 1.,
            });
        }
    }
    let mut spec = FactorNowcastSpec {
        model,
        target: "output".into(),
        month: 0,
    };
    let mut absolute = [0.; 2];
    let mut dates = 0;
    for d in case
        .decisions
        .iter()
        .filter(|d| d.slot == "close" && (8092..=8102).contains(&d.origin))
    {
        let actual = quarterly
            .iter()
            .filter(|r| r.period == d.origin)
            .min_by_key(|r| r.available)
            .unwrap();
        assert!(actual.available > d.cutoff);
        spec.month = 3 * d.origin + 2;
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
        absolute[0] += (benchmark.means[0].unwrap() - actual.value).abs();
        absolute[1] += (factor.value - actual.value).abs();
        dates += 1;
    }
    assert_eq!(dates, 11);
    let mae = absolute.map(|x| x / f64::from(dates));
    close(mae[0], 0.002851911954430849);
    close(mae[1], 0.003168558028300987);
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
    close(b, a + 1.003389673570609e-6);
    close(c, b + 0.1076674746230317);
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
    for r in &current.rows {
        let u = r.update.as_ref().unwrap();
        close(u.prior + u.revision + u.news + u.refit, r.value.unwrap());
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
