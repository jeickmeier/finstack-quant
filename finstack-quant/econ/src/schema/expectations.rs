//! Request and fitted example for Gaussian expectations. The two powers select a cross
//! moment and a fourth moment of a centered bivariate normal distribution.

use super::registry::econ_schema;
use crate::{ExpectationFit, ExpectationSpec, ForecastLaw, ForecastMoment};
use finstack_quant_core::schema::SchemaArtifact;

fn spec() -> ExpectationSpec {
    ExpectationSpec {
        law: ForecastLaw::Normal {
            mean: vec![0., 0.],
            covariance: vec![vec![4., 1.], vec![1., 1.]],
        },
        terms: vec![
            ForecastMoment {
                powers: vec![1, 1],
                tilt: None,
            },
            ForecastMoment {
                powers: vec![4, 0],
                tilt: None,
            },
        ],
        order: 5,
        tolerance: Some(1e-10),
    }
}

pub(super) const ARTIFACTS: &[SchemaArtifact] = &[
    econ_schema!(
        ExpectationSpec,
        "expectation_spec",
        Input,
        "Forecast distribution and moments to integrate.",
        spec()
    ),
    econ_schema!(
        ExpectationFit,
        "expectation_fit",
        Output,
        "Moment estimates, joint node count and refinement diagnostics.",
        crate::expectation(&spec())?
    ),
];
