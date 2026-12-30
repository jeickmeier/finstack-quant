//! Labelled preparation and restoration schemas. Dated anchors in the original units allow
//! transformed paths to be converted back to levels for each variable and entity.

use super::registry::econ_schema;
use crate::{
    PreparationColumn, PreparationFit, PreparationRow, PreparationSpec, PreparationValues,
    RestorationFit, RestorationPath, RestorationSpec,
};
use finstack_quant_core::schema::SchemaArtifact;

pub(super) const ARTIFACTS: &[SchemaArtifact] = &[
    econ_schema!(
        PreparationSpec,
        "preparation_spec",
        Input,
        "Labelled typed release columns, vintage, missingness and transformation controls.",
        spec()
    ),
    econ_schema!(
        PreparationFit,
        "preparation_fit",
        Output,
        "Frozen sample, group and repair diagnostics, transformed cells and dated anchors.",
        crate::prepare_sample(&spec())?
    ),
    econ_schema!(
        RestorationSpec,
        "restoration_spec",
        Input,
        "Consecutive transformed paths with original-unit anchors and period labels.",
        restore()
    ),
    econ_schema!(
        RestorationFit,
        "restoration_fit",
        Output,
        "Reconstructed levels by variable, entity and period.",
        crate::restore_sample(&restore())?
    ),
];

pub(crate) fn spec() -> PreparationSpec {
    PreparationSpec {
        rows: [("x3", 3), ("x1", 1), ("x2", 2)]
            .into_iter()
            .map(|(id, period)| PreparationRow {
                id: id.into(),
                entity: "a".into(),
                period,
                period_end: period,
                available: period,
                revision: 0,
                label: None,
            })
            .collect(),
        columns: [(
            "price".into(),
            PreparationColumn {
                unit: "USD".into(),
                values: PreparationValues::Integer(vec![Some(121), Some(100), Some(110)]),
                code: 7,
                description: None,
                hp_lambda: None,
                rename: None,
                present: None,
            },
        )]
        .into(),
        peers: vec!["a".into()],
        origin: 3,
        data_cutoff: 3,
        as_of: 3,
        frequency: 12,
        lag: 1,
        lead: 1,
        select: vec![],
        missing: Default::default(),
        common_sample: false,
    }
}

fn restore() -> RestorationSpec {
    RestorationSpec {
        paths: vec![RestorationPath {
            name: "price".into(),
            unit: "USD".into(),
            entity: "a".into(),
            code: 7,
            anchors: vec![100., 110.],
            first: 3,
            values: vec![0.],
        }],
    }
}
