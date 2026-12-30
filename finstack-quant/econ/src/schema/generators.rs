//! Simulation schemas for fixed and seeded innovations. The cross section supplies draws
//! directly and the batch encodes its full-width integer seed as a decimal string.

use super::registry::econ_schema;
use crate::{
    CrossOutcome, GeneratorBatchFit, GeneratorBatchSpec, GeneratorDesign, GeneratorFit,
    GeneratorSource, GeneratorSpec,
};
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

fn batch_spec() -> GeneratorBatchSpec {
    GeneratorBatchSpec {
        sample: GeneratorSpec {
            design: GeneratorDesign::Hac { rho: 0.5 },
            observations: 2,
            burn_in: 0,
            mask: None,
            source: GeneratorSource::Seeded {
                seed: "18446744073709551615".into(),
                replicate: 1_234_567,
            },
        },
        replications: 3,
        chunk_size: 2,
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
    econ_schema!(
        GeneratorBatchSpec,
        "generator_batch_spec",
        Input,
        "Seeded economic design, initial path index, replicate count and chunk size.",
        batch_spec()
    ),
    econ_schema!(
        GeneratorBatchFit,
        "generator_batch_fit",
        Output,
        "Indexed results retaining numerical failures without resampling.",
        crate::generate_batch(&batch_spec())?
    ),
];
