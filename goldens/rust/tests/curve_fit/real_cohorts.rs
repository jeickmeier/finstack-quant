//! Historical index closes against R. See goldens/data/curve_fit/real_cohorts.md.

use finstack_quant_core::table::TableEnvelope;
use finstack_quant_curve_fit::{CurveQuery, IdentifiabilityCheck, Loss, ModelSpec, Outcome, fit};
use finstack_quant_goldens::{
    data_path,
    suite::{Expectation, GoldenAssert, Tolerance, load_suite_from_path},
};
use serde::Deserialize;
use time::macros::date;

#[derive(Deserialize)]
struct Case {
    id: String,
    inputs: Inputs,
    expected: Expected,
}

#[derive(Deserialize)]
struct Inputs {
    spec: ModelSpec,
    data: TableEnvelope,
    grid: Vec<f64>,
}

#[derive(Deserialize)]
struct Expected {
    knots: Vec<f64>,
    initial_pivot: f64,
    refused: bool,
    nodes: Option<Vec<f64>>,
    tolerance: f64,
    curves: Vec<Reference>,
}

#[derive(Deserialize)]
struct Reference {
    cohort: String,
    scale: Option<f64>,
    values: Vec<f64>,
    served: Vec<f64>,
}

#[test]
fn real_cohorts_match_r() {
    let path = data_path("curve_fit/real_cohorts.json");
    let suite = load_suite_from_path::<Case>(&path).expect("R market panel");
    assert_eq!(suite.meta.suite_id, "curve_fit_real_cohorts");
    assert_eq!(suite.meta.generated.by, "generate_real_cohorts.R");
    assert_eq!(
        suite
            .cases
            .iter()
            .map(|case| case.id.as_str())
            .collect::<Vec<_>>(),
        [
            "earlier",
            "latest",
            "distant",
            "above_gate",
            "below_gate",
            "freeze_0",
            "freeze_5",
            "freeze_20"
        ]
    );
    for Case {
        id,
        inputs,
        expected,
    } in suite.cases
    {
        let check = GoldenAssert::new(&suite.meta, &id);
        let close = |name, actual, value, tolerance| {
            check
                .expected(
                    name,
                    actual,
                    &Expectation::Exact {
                        value,
                        tolerance: Some(Tolerance::Abs(tolerance)),
                        notes: None,
                    },
                )
                .expect("external R reference");
        };
        let model = fit(&inputs.spec, &inputs.data).expect("market fit");
        let published = model.publish(date!(2027 - 01 - 01));
        assert_eq!(published.cohorts.len(), 4);
        assert_eq!(inputs.grid.len(), 18);
        assert_eq!(expected.refused, id == "below_gate");
        if !expected.refused {
            assert_eq!(expected.curves.len(), 4);
        }
        for (index, cohort) in published.cohorts.iter().enumerate() {
            let market = ["DAX", "SMI", "CAC", "FTSE"][index];
            let summary = &cohort.summary;
            assert_eq!(summary.cohort, market);
            assert_eq!(summary.knots, expected.knots);
            if let Loss::Squared {} = inputs.spec.loss {
                close(
                    "minimum pivot",
                    summary.min_pivot.expect("pivot"),
                    expected.initial_pivot,
                    1e-13,
                );
            }
            if expected.refused {
                assert_eq!(
                    summary.outcome,
                    Outcome::Unidentified {
                        check: IdentifiabilityCheck::Pivot
                    }
                );
                assert!(cohort.curve.is_none());
                continue;
            }
            let reference = &expected.curves[index];
            assert_eq!(summary.outcome, Outcome::Converged {});
            assert_eq!(summary.cohort, reference.cohort);
            if let Some(scale) = reference.scale {
                close("MAD", summary.scale.expect("Huber scale"), scale, 1e-7);
            } else {
                assert_eq!(summary.scale, None);
            }
            let nodes = &cohort.curve.as_ref().expect("published").nodes;
            let positions = expected.nodes.as_ref().expect("R abscissae");
            assert_eq!(nodes.len(), positions.len());
            assert_eq!(nodes.len(), reference.values.len());
            for (i, node) in nodes.iter().enumerate() {
                assert_eq!(node.x, positions[i]);
                close("node", node.value, reference.values[i], expected.tolerance);
            }
            assert_eq!(inputs.grid.len(), reference.served.len());
            for (&x, &value) in inputs.grid.iter().zip(&reference.served) {
                let query = CurveQuery {
                    cohort: market.to_owned(),
                    x,
                    levels: Default::default(),
                };
                close(
                    "served",
                    published.value(&query).expect("value"),
                    value,
                    expected.tolerance,
                );
            }
        }
    }
}
