//! CURVE-FIT-008. At knots with no penalty, each response has its own
//! coefficient. Both a floor and a pin at 2 move just the first ordinate
//! from 1 to 2. Its multiplier is the raw weight times that unit change.
//! The natural spline on (2, 2, 3) has second derivatives (0, 1.5, 0),
//! so both midpoints fall 3/32 below their chord midpoints.

use crate::common::{pooled, spec, x_only, xyw};
use finstack_quant_curve_fit::{Outcome, fit};
use serde_json::json;

fn check(relation: &str, weight: f64, dual_tolerance: f64) {
    let mut declaration = pooled(&[0., 1., 2.], 0.);
    declaration["constraints"] = json!([{
        "kind":"compare", "name":"first", "relation":relation, "gap":0.,
        "high":{"kind":"row", "cohort":"ALL", "effects":[]},
        "low":{"kind":"constant", "value":2.},
        "grid":{"column":"x", "points":{"kind":"fixed","values":[0.]}, "pairing":"same"}
    }]);
    let data = xyw(&[0., 1., 2.], &[1., 2., 3.], &[weight, 1., 1.]);
    let model = fit(&spec(declaration), &data).expect("a feasible endpoint constraint");
    let diagnostics = model.get_diagnostics();
    assert_eq!(diagnostics.cohorts[0].outcome, Outcome::Converged {});
    let row = &diagnostics.constraints[0].rows[0];
    assert!(row.binding);
    // The nominal solver target is 1e-13. Allow 1e-11 on the unit
    // displacement and for relative dual error, with the latter bounded
    // below by a single binary64 quantum when the weight is subnormal.
    assert!(row.slack.abs() <= 1e-11);
    assert!((row.multiplier - weight).abs() <= dual_tolerance, "{row:?}");
    let predictions = model.predict(&x_only(&[0., 0.5, 1., 1.5, 2.])).unwrap();
    assert_eq!(predictions.len(), 5);
    for (actual, expected) in predictions.iter().zip([2., 1.90625, 2., 2.40625, 3.]) {
        assert!((actual - expected).abs() <= 1e-11, "{actual} vs {expected}");
    }
}

#[test]
fn a_floor_survives_a_whitened_normal_whose_square_overflows() {
    check("ge", 1e-310, 1e-321);
}

#[test]
fn a_pin_survives_a_whitened_normal_whose_square_overflows() {
    check("eq", 1e-310, 1e-321);
}

#[test]
fn a_subnormal_weight_survives_the_square_of_the_library_step_underflowing() {
    check("eq", 1e-322, f64::from_bits(1));
}
