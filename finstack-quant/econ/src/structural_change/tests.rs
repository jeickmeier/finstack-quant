//! Reference checks for segmented regression and asymmetric quarterly responses.
//!
//! The break fixtures distinguish retrospective dating from the first alert available in
//! real time. The dynamic tests exercise signed multiplier conventions and gaps in the
//! outcome history.

use super::*;
use crate::schema::series::{breaks_example, nardl_example};
use finstack_quant_core::math::random::Pcg64Rng;

fn close(actual: f64, expected: f64) {
    assert!(
        (actual - expected).abs() <= 1.0e-11_f64 * expected.abs().max(1.),
        "{actual} vs {expected}"
    );
}

// Reference values from tests/reference/structural_change.R. Base R 4.6.1
// explicitly enumerates all one- and two-change partitions.
#[test]
fn segmented_means_and_first_detection_match_exhaustive_r() {
    let spec = breaks_example();
    let fit = breaks(&spec).unwrap();
    assert_eq!(fit.break_periods, [106, 112]);
    assert_eq!(fit.coefficients, [vec![1.5], vec![11.5], vec![4.5]]);
    assert_eq!(fit.split_period, 106);
    close(fit.sup_f, 17.84818481848183);
    for (v, expected) in
        fit.bic
            .iter()
            .zip([108.6937200435226, 100.9871238339116, 43.47071924258714])
    {
        close(*v, expected);
    }
    // Independent Python PCG64 XSL-RR (seed=8, stream=0) Box-Muller bootstrap
    // over 49 null draws: 0 draws >= 17.8481848 (max null sup-F 15.266112),
    // giving (0 + 1) / (49 + 1) = 0.02.
    close(fit.p_value, 0.02);
    let alarm = fit.alarm.unwrap();
    assert_eq!(
        (
            alarm.estimated_period,
            alarm.detected_on,
            alarm.observations
        ),
        (106, 209, 10)
    );
    close(alarm.adjusted_p_value, 1.116535248521724e-7);
}

#[test]
fn alert_has_no_lookahead_and_null_is_reproducible() {
    let mut spec = breaks_example();
    spec.max_breaks = 1;
    spec.as_of = 208;
    assert!(breaks(&spec).unwrap().alarm.is_none());
    spec.as_of = 209;
    let fit = breaks(&spec).unwrap();
    assert_eq!(fit.alarm.as_ref().unwrap().detected_on, 209);
    spec.y[10..].fill(-1e10);
    assert_eq!(breaks(&spec).unwrap(), fit);
    spec.as_of = 217;
    for (i, y) in spec.y.iter_mut().enumerate() {
        *y = (i % 2) as f64;
    }
    let stable = breaks(&spec).unwrap();
    assert!(stable.break_periods.is_empty() && stable.alarm.is_none());
}

#[test]
fn validates_boundaries_and_detects_a_slope_change() {
    let mut spec = breaks_example();
    spec.names.push("trend".into());
    for (i, row) in spec.x.iter_mut().enumerate() {
        let x = i as f64;
        row.push(x);
        spec.y[i] = if i < 9 { 1. + 3. * x } else { 1. - 2. * x } + (i % 2) as f64;
    }
    assert_eq!(breaks(&spec).unwrap().split_period, 109);
    spec.x[0][0] = f64::INFINITY;
    assert!(breaks(&spec).is_err());
    let mut spec = breaks_example();
    spec.min_segment = 0;
    assert!(breaks(&spec).is_err());
    spec.min_segment = 4;
    spec.replications = usize::MAX;
    assert!(breaks(&spec).is_err());
}

#[test]
fn whole_search_bootstrap_respects_the_gaussian_null() {
    let mut spec = breaks_example();
    spec.as_of = 211;
    spec.max_breaks = 1;
    spec.replications = 19;
    let mut outcomes = Pcg64Rng::new(20261215, 7);
    let mut rejected = 0;
    for seed in 0..128 {
        spec.seed = seed;
        for y in &mut spec.y {
            *y = outcomes.normal(0., 1.).unwrap();
        }
        rejected += usize::from(breaks(&spec).unwrap().p_value <= 0.10);
    }
    // Predeclared 99.9% range from qbinom(c(.0005,.9995),128,.1).
    assert!(
        (3..=25).contains(&rejected),
        "observed {rejected} rejections"
    );
}

#[test]
fn signed_step_responses_and_wald_tests_match_r() {
    let fit = nardl(&nardl_example()).unwrap();
    assert_eq!(fit.equation.excluded, [0]);
    let response = &fit.responses[0];
    close(response.increase[0], 0.7905344376742128);
    close(response.decrease[1], -0.9673349227514754);
    close(response.increase[4], 0.8546731867070761);
    close(response.decrease[4], -0.8922181257735704);
    close(response.long_run_increase.unwrap(), 0.8566833785815368);
    close(response.long_run_decrease.unwrap(), -0.8973144932318253);
    close(
        response.lag_symmetry.as_ref().unwrap().statistic,
        1.804440581983995,
    );
    close(
        response.long_run_symmetry.as_ref().unwrap().statistic,
        3.129404136615126,
    );
    assert!(response.warnings.is_empty());
}

#[test]
fn signed_history_requires_driver_continuity_but_retains_outcome_gaps() {
    let mut spec = nardl_example();
    spec.y[5] = None;
    let fit = nardl(&spec).unwrap();
    assert_eq!(fit.equation.excluded, [0, 5, 6]);
    spec.periods[8] += 1;
    assert!(nardl(&spec).is_err());
    let mut spec = nardl_example();
    spec.dynamics.orders[0] = crate::ArdlOrder { p: 0, q: 0 };
    let fit = nardl(&spec).unwrap();
    close(
        fit.responses[0].increase[1],
        fit.responses[0].long_run_increase.unwrap(),
    );
    spec.x = (0..16).map(|x| vec![f64::from(x)]).collect();
    assert!(nardl(&spec).is_err());
    spec.horizon = usize::MAX;
    assert!(nardl(&spec).is_err());
}

#[test]
fn unavailable_outcomes_and_later_drivers_cannot_change_the_fitted_equation() {
    let mut spec = nardl_example();
    let baseline = nardl(&spec).unwrap();
    spec.periods.push(16);
    spec.y.push(None);
    spec.x.push(vec![1e10]);
    assert_eq!(baseline, nardl(&spec).unwrap());
}
