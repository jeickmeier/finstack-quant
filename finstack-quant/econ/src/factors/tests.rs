//! Mixed-frequency reference cases for release selection, joint news and EM.
//! The same target can be a conditional estimate at one cutoff and an exact
//! published observation at the next.

use super::*;
use crate::schema::forecast::{factor_nowcast_example, news_example};
use finstack_quant_core::Error;

fn close(actual: f64, expected: f64) {
    assert!((actual - expected).abs() < 1e-8, "{actual} != {expected}");
}

// tests/reference/factors.R uses dense batch conditioning of all latent states.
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
    // Dense Gaussian conditioning as in tests/reference/factors.R, extending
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
    assert!(matches!(dynamic_factor(&model), Err(Error::Computation(_))));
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

// The dense posterior in reference/factors.R is independent of the Kalman implementation.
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
