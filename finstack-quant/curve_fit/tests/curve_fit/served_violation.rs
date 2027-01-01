//! CURVE-FIT-009 §12 measures violations on the curve a consumer reads.

use finstack_quant_core::dates::parse_iso_date;
use finstack_quant_curve_fit::{CurveQuery, fit};
use serde_json::json;

use crate::common::{pooled, spec, with, xyw};

#[test]
fn fine_grid_violation_reads_the_published_nodes_near_the_merge_boundary() {
    let model = spec(with(
        pooled(&[0., 1., 2., 3.], 0.),
        "/constraints",
        json!([{
            "kind": "compare", "name": "cap",
            "high": {"kind": "constant", "value": 0.0},
            "low": {"kind": "row", "cohort": "ALL", "effects": []},
            "grid": {"column": "x", "pairing": "same",
                     "points": {"kind": "fixed", "values": [1., 2.]}},
            "relation": "ge", "gap": 0.0
        }]),
    ));
    // Natural interpolation of the first four observations (CURVE-FIT-001)
    // has interior second derivatives -120, -120 and final slope -120.
    // The fifth point lies on that tail, just outside the merge distance.
    // The unique maximum is 15 bp at x=1.5, a fine-grid point. The cap
    // holds at both fixed points. Allow 1e-8 bp on the 100 bp scale for
    // the close nodes (CURVE-FIT-006, relative error about 2e-11).
    let data = xyw(
        &[0., 1., 2., 3., 3.000006],
        &[-100., 0., 0., -100., -100.00072],
        &[1.; 5],
    );
    let fitted = fit(&model, &data).expect("curve with a cap");
    let curve = fitted.publish(parse_iso_date("2026-12-13").expect("date"));
    let peak = curve
        .value(&CurveQuery {
            cohort: "ALL".into(),
            x: 1.5,
            levels: Default::default(),
        })
        .expect("served peak");
    let violation = fitted.get_diagnostics().constraints[0]
        .max_violation
        .expect("cap enforced");
    assert!((peak - 15.0).abs() < 1e-8);
    assert!((violation - 15.0).abs() < 1e-8);
    // At a zero cap the amount of the miss is exactly the value served.
    assert_eq!(violation, peak);
    assert_eq!(curve.constraints[0].max_violation, Some(peak));
}

#[test]
fn equality_violation_reads_only_the_served_pin() {
    // The same natural spline shifted down by 14.96875 bp has value
    // 0.03125 bp at the pin. A 0.05 bp quote tolerance accepts the fit
    // unchanged. The large tail deviations must not enter this diagnostic.
    let mut specification = pooled(&[0., 1., 2., 3.], 0.);
    specification["control"]["feasibility_tolerance"] = json!(0.05);
    specification["constraints"] = json!([{
        "kind": "compare", "name": "pin",
        "high": {"kind": "row", "cohort": "ALL", "effects": []},
        "low": {"kind": "constant", "value": 0.0},
        "grid": {"column": "x", "pairing": "same",
                 "points": {"kind": "fixed", "values": [1.5]}},
        "relation": "eq", "gap": 0.0
    }]);
    let data = xyw(
        &[0., 1., 2., 3., 3.000006],
        &[-114.96875, -14.96875, -14.96875, -114.96875, -114.96947],
        &[1.; 5],
    );
    let fitted = fit(&spec(specification), &data).expect("within quote tolerance");
    let curve = fitted.publish(parse_iso_date("2026-12-13").expect("date"));
    let pinned = curve
        .value(&CurveQuery {
            cohort: "ALL".into(),
            x: 1.5,
            levels: Default::default(),
        })
        .expect("served pin");
    let violation = fitted.get_diagnostics().constraints[0]
        .max_violation
        .expect("pin enforced");
    assert!((pinned - 0.03125).abs() < 1e-8);
    assert!((violation - 0.03125).abs() < 1e-8);
    assert_eq!(violation, pinned);
    assert_eq!(curve.constraints[0].max_violation, Some(pinned));
}
