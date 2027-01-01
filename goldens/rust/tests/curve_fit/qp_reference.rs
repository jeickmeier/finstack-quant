//! Public fits against SciPy PAVA, OSQP and LAPACK. See qp_reference.py.
use crate::builders::{x_only, xyw};
use finstack_quant_core::ErrorKind;
use finstack_quant_curve_fit::{ModelSpec, Outcome, fit};
use finstack_quant_goldens::data_path;
use finstack_quant_goldens::suite::{Tolerance, load_suite_from_path};
use serde::Deserialize;

#[derive(Deserialize)]
struct Case {
    id: String,
    inputs: Inputs,
    expected: Expected,
}

#[derive(Deserialize)]
struct Inputs {
    x: Vec<f64>,
    y: Vec<f64>,
    w: Vec<f64>,
    probe: Vec<f64>,
    spec: ModelSpec,
}

#[derive(Deserialize)]
#[serde(untagged, deny_unknown_fields)]
enum Expected {
    Solved {
        values: Vec<f64>,
        tolerance: Tolerance,
        binding: Vec<bool>,
        min_pivot: Option<f64>,
    },
    Refused {
        status: String,
        constraint: String,
        point: String,
    },
}

#[test]
fn constrained_fits_match_external_quadratic_programs() {
    let suite = load_suite_from_path::<Case>(data_path("curve_fit/qp_reference.json")).unwrap();
    assert_eq!(suite.cases.len(), 5);
    for Case {
        id,
        inputs,
        expected,
    } in suite.cases
    {
        let result = fit(&inputs.spec, &xyw(&inputs.x, &inputs.y, &inputs.w));
        match expected {
            Expected::Solved {
                values,
                tolerance,
                binding,
                min_pivot,
            } => {
                let fitted = result.expect("feasible program");
                let diagnostics = fitted.get_diagnostics();
                let summary = &diagnostics.cohorts[0];
                assert_eq!(summary.outcome, Outcome::Converged {}, "{id}");
                let actual = fitted.predict(&x_only(&inputs.probe)).unwrap();
                assert_eq!(actual.len(), values.len());
                for (got, expected) in actual.into_iter().zip(values) {
                    assert!(
                        tolerance.is_within(got, expected),
                        "{id}: {got} vs {expected}"
                    );
                }
                assert_eq!(diagnostics.constraints.len(), 1);
                let rows = &diagnostics.constraints[0].rows;
                assert_eq!(
                    rows.iter().map(|r| r.binding).collect::<Vec<_>>(),
                    binding,
                    "{id}"
                );
                if id == "near_pivot" {
                    // A unit diagonal loses absolute precision in the final Schur complement.
                    assert!(
                        Tolerance::Abs(4e-15)
                            .is_within(summary.min_pivot.unwrap(), min_pivot.unwrap())
                    );
                }
            }
            Expected::Refused {
                status,
                constraint,
                point,
            } => {
                assert!(matches!(
                    id.as_str(),
                    "infeasible_floor" | "infeasible_reverse"
                ));
                assert_eq!(status, "primal infeasible");
                let error = result.expect_err("OSQP certified infeasibility");
                assert_eq!(error.kind(), ErrorKind::Validation);
                let message = error.to_string();
                assert!(message.contains("cannot all hold"), "{message}");
                assert!(
                    message.contains(&format!("constraint '{constraint}'")),
                    "{message}"
                );
                assert!(message.contains(&point), "{message}");
            }
        }
    }
}
