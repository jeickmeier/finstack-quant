//! Reproducible simulation requests and observed samples.
use super::registry::econ_schema;
use crate::{CrossOutcome, GeneratorDesign, GeneratorFit, GeneratorSource, GeneratorSpec};
use finstack_quant_core::schema::SchemaArtifact;

pub(super) fn spec() -> GeneratorSpec {
    GeneratorSpec {
        design: GeneratorDesign::Cross {
            beta: vec![1., 0.5],
            outcome: CrossOutcome::Ols,
        },
        observations: 2,
        burn_in: 0,
        mask: None,
        source: GeneratorSource::Fixed {
            innovations: vec![vec![2., 0.], vec![-2., 1.]],
        },
    }
}

pub(super) const ARTIFACTS: &[SchemaArtifact] = &[
    econ_schema!(
        GeneratorSpec,
        "generator_spec",
        Input,
        "Economic design, retained rows, burn-in, observation mask and fixed or indexed standard-normal draws.",
        spec()
    ),
    econ_schema!(
        GeneratorFit,
        "generator_fit",
        Output,
        "Masked sample, innovation stream, latent paths and population targets.",
        crate::generate_sample(&spec())?
    ),
];
