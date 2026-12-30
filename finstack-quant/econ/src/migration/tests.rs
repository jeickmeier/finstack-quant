//! Survivor estimation, grade propagation and release-aware evaluation.
//!
//! Repeated-origin cases check grade chronology and issuer clustering.
//! An outcome may be economically mature without being published by the
//! cutoff, so these tests vary endpoint and release quarters separately.

use super::*;
use crate::RiskPopulation;
use crate::schema::credit::{
    evaluate_migration_example, migration_example, predict_migration_example,
};
use finstack_quant_core::Result;

// MASS 7.3-65 polr estimates, independent compound probabilities
// and cluster moments generated in tests/reference/migration.R.
#[test]
fn matches_polr_and_compounds_survivors() -> Result<()> {
    let mut s = migration_example();
    s.rows.clear();
    s.grades.push("C".into());
    s.names.push("stress".into());
    for (cell, count) in [6, 3, 1, 4, 4, 2, 3, 5, 2, 2, 4, 4, 2, 3, 5, 1, 2, 7]
        .into_iter()
        .enumerate()
    {
        for i in 0..count {
            s.rows.push(MigrationRow {
                issuer: format!("B{cell}-{i}"),
                origin: 4,
                start: cell / 6,
                x: vec![if (cell / 3) % 2 == 0 { -1. } else { 1. }],
                end: Some(cell % 3),
                available: Some(5),
            });
        }
    }
    let fit = migration(&s)?;
    assert_eq!(fit.coefficients.len(), 2);
    assert_eq!(fit.cutpoints.len(), 2);
    for (v, reference) in fit.coefficients.iter().chain(&fit.cutpoints).zip([
        0.62075999427,
        0.23930017809,
        0.01228807362,
        1.05977763748,
    ]) {
        assert!((v - reference).abs() < 2e-6, "{v} != {reference}");
    }
    assert!((fit.log_likelihood + 59.18842883606724).abs() < 1e-8);
    // Both stress levels still differ, but shifting the cutpoints by this
    // much would spoil the fitted probabilities in original units.
    for row in &mut s.rows {
        row.x[0] += 1e15;
    }
    assert!(migration(&s).is_err());
    let mut spec = predict_migration_example();
    spec.fit = fit;
    spec.x = vec![vec![-1.], vec![1.]];
    spec.names = s.names;
    let out = predict_migration(&spec)?;
    assert!((out.transitions[0][0][0] - 0.53938829683).abs() < 2e-6);
    assert!((out.transitions[1][2][1] - 0.23507223656).abs() < 2e-6);
    for row in &out.transitions[1][..3] {
        assert!((row[3] - 0.28).abs() < 1e-13);
    }
    assert_eq!(out.transitions[1][3], [0., 0., 0., 1.]);
    Ok(())
}

#[test]
fn recovers_ordered_latent_scores_with_a_null_predictor() -> Result<()> {
    let mut rng = finstack_quant_core::math::random::Pcg64Rng::new(20261215, 31);
    let mut s = migration_example();
    s.rows.clear();
    s.grades.push("C".into());
    s.names = vec!["stress".into(), "noise".into()];
    for i in 0..3000 {
        let start = i % 3;
        let x = vec![rng.normal(0., 1.)?, rng.normal(0., 1.)?];
        let latent = 0.6 * start as f64 + 0.3 * x[0] + rng.normal(0., 1.)?;
        s.rows.push(MigrationRow {
            issuer: format!("B{i}"),
            origin: 4,
            start,
            x,
            end: Some(usize::from(latent > 0.1) + usize::from(latent > 1.1)),
            available: Some(5),
        });
    }
    let fit = migration(&s)?;
    // Asymptotic Fisher-information SEs at n=3000 (Python quadrature over x0 ~ N(0,1))
    // are (0.0268, 0.0217, 0.0211, 0.0348, 0.0386), so 0.15 spans ~3.9–7.1 SE around DGP truth.
    for (&estimate, target) in fit
        .coefficients
        .iter()
        .chain(&fit.cutpoints)
        .zip([0.6, 0.3, 0., 0.1, 1.1])
    {
        assert!((estimate - target).abs() < 0.15, "{estimate} vs {target}");
    }
    Ok(())
}

#[test]
fn cutoff_excludes_defaults_late_and_censored() -> Result<()> {
    let mut s = migration_example();
    let baseline = migration(&s)?;
    assert!((baseline.coefficients[0] - 1.3489795003921634).abs() < 1e-6);
    for (name, end, available) in [
        ("def", Some(2), Some(5)),
        ("pending", Some(0), Some(6)),
        ("censored", None, None),
    ] {
        s.rows.push(MigrationRow {
            issuer: name.into(),
            end,
            available,
            ..s.rows[0].clone()
        });
    }
    let fit = migration(&s)?;
    assert_eq!(fit.coefficients, baseline.coefficients);
    assert_eq!((fit.defaults, fit.unavailable), (1, 2));
    s.rows.push(s.rows[0].clone());
    assert!(migration(&s).is_err());
    s.rows.pop();
    s.rows.push(MigrationRow {
        issuer: "def".into(),
        origin: 5,
        end: None,
        available: None,
        ..s.rows[0].clone()
    });
    assert!(migration(&s).is_err());
    Ok(())
}

#[test]
fn rejects_separation_and_incompatible_hazards() -> Result<()> {
    let mut s = migration_example();
    for r in &mut s.rows {
        r.end = Some(r.start);
    }
    assert!(migration(&s).is_err());
    s.ridge = 0.5;
    assert!(migration(&s)?.coefficients[0] > 0.);
    let mut p = predict_migration_example();
    p.default_risk.population = RiskPopulation::Facility;
    assert!(predict_migration(&p).is_err());
    p.default_risk.population = RiskPopulation::Borrower;
    p.scenario = "downside".into();
    assert!(predict_migration(&p).is_err());
    p.scenario = "base".into();
    p.default_risk.curve[0].quarter = 2;
    assert!(predict_migration(&p).is_err());
    p.default_risk.curve[0].quarter = 1;
    p.default_risk.curve[1].hazards[0] = 0.9;
    assert!(predict_migration(&p).is_err());
    Ok(())
}

#[test]
fn clusters_repeated_issuers_and_suppresses_sparse_uncertainty() -> Result<()> {
    let mut spec = evaluate_migration_example();
    let score = evaluate_migration(&spec)?;
    assert!((score.brier.unwrap_or_default() - 0.5733333333333334).abs() < 1e-12);
    assert!((score.brier_se.unwrap_or_default() - 0.3111111111111111).abs() < 1e-12);
    assert_eq!(score.downgrade_auc, Some(1.));
    assert_eq!(score.observed[0], [1, 1, 1]);
    spec.rows[2].available = Some(6);
    let one = evaluate_migration(&spec)?;
    assert!(one.brier_se.is_none() && one.uncertainty_unavailable.is_some());
    assert_eq!(one.scored_rows, [0, 1]);
    spec.rows[0].probabilities = vec![0., 1., 0.];
    let impossible = evaluate_migration(&spec)?;
    assert_eq!(impossible.impossible, 1);
    assert_eq!(impossible.log_loss, None);
    spec.as_of = 1;
    assert_eq!(evaluate_migration(&spec)?.brier, None);
    Ok(())
}

#[test]
fn training_reconciles_released_grades_without_using_future_endpoints() -> Result<()> {
    let mut spec = migration_example();
    spec.rows.push(MigrationRow {
        origin: 3,
        available: Some(6),
        end: Some(2),
        ..spec.rows[0].clone()
    });
    let original = migration(&spec)?;
    for end in [0, 1, 2, 3] {
        spec.rows[8].end = Some(end);
        assert_eq!(migration(&spec)?, original);
    }
    spec.rows[8].available = Some(4);
    for end in [1, 2] {
        spec.rows[8].end = Some(end);
        assert!(migration(&spec).is_err());
    }
    spec.rows[8].end = Some(1);
    spec.rows[0].start = 1;
    // Phi^-1(1/2) - Phi^-1(2/5), from reference/migration.R.
    spec.rows.reverse();
    let corrected = migration(&spec)?;
    assert!((corrected.coefficients[0] - 0.2533471031358).abs() < 1e-6);
    Ok(())
}

#[test]
fn evaluation_respects_absorption_and_overlapping_publication_dates() -> Result<()> {
    let mut spec = evaluate_migration_example();
    for end in [1, 2] {
        spec.rows[0].end = Some(end);
        assert!(evaluate_migration(&spec).is_err());
        spec.rows.reverse();
        assert!(evaluate_migration(&spec).is_err());
        spec.rows.reverse();
    }
    spec.rows[0].available = Some(6);
    let base = evaluate_migration(&spec)?;
    spec.rows[0].end = Some(3);
    assert_eq!(evaluate_migration(&spec)?, base);
    spec.rows[0].end = Some(2);
    spec.rows[0].available = Some(4);
    spec.rows[1].origin = 5;
    spec.rows[1].available = Some(6);
    assert!(evaluate_migration(&spec).is_err());

    // Two open forecasts can have overlapping windows, both ending in default.
    spec.horizon = 2;
    spec.as_of = 6;
    spec.rows[0].available = Some(5);
    spec.rows[1].origin = 4;
    spec.rows[1].end = Some(2);
    spec.rows[2].available = Some(6);
    spec.rows[2].end = Some(0);
    assert_eq!(evaluate_migration(&spec)?.scored_rows.len(), 3);
    spec.rows.reverse();
    assert_eq!(evaluate_migration(&spec)?.scored_rows.len(), 3);
    spec.rows[1].end = Some(1);
    assert!(evaluate_migration(&spec).is_err());
    spec.rows[1].end = None;
    spec.rows[1].available = None;
    assert_eq!(evaluate_migration(&spec)?.unavailable, 1);
    spec.rows[1].origin = i32::MAX;
    assert!(evaluate_migration(&spec).is_err());
    Ok(())
}

#[test]
fn replicated_constant_grade_losses_do_not_create_cluster_variation() -> Result<()> {
    let mut spec = evaluate_migration_example();
    spec.as_of = 40;
    spec.rows = (0..40000)
        .map(|i| MigrationOutcome {
            issuer: (i / 40).to_string(),
            start: 0,
            origin: i % 40,
            end: Some(0),
            available: Some(i % 40 + 1),
            probabilities: vec![0.8, 0.15, 0.05],
        })
        .collect();
    let fit = evaluate_migration(&spec)?;
    assert!((fit.brier.unwrap() - 0.065).abs() < 1e-14);
    assert!(fit.brier_se.is_none() && fit.uncertainty_unavailable.is_some());
    Ok(())
}
