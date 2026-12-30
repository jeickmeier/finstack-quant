//! Study archive example with one linear regression entry. The request omits a timestamp
//! and leaves storage of the packed bytes to the host.

use super::registry::econ_schema;
use crate::{StudyArchiveFit, StudyArchiveSpec, StudyEntry, StudyInput};
use finstack_quant_core::schema::SchemaArtifact;

pub(super) fn spec() -> StudyArchiveSpec {
    StudyArchiveSpec::Pack {
        name: "example".into(),
        entries: vec![StudyEntry {
            key: "ols".into(),
            input: StudyInput::Regression {
                spec: super::regression::linear_spec(),
                x: vec![-2., -1., 0., 1., 2.],
                y: vec![0., 0., 2., 3., 5.],
                predict: Some(vec![3.]),
            },
            functions: vec![],
        }],
        timestamp: None,
        compress: false,
        sources: vec![],
        dependencies: vec![],
    }
}

pub(super) const ARTIFACTS: &[SchemaArtifact] = &[
    econ_schema!(
        StudyArchiveSpec,
        "study_archive_spec",
        Input,
        "Named study inputs, a host-owned archive or a pair of archives for verification.",
        spec()
    ),
    econ_schema!(
        StudyArchiveFit,
        "study_archive_fit",
        Output,
        "Portable bytes, typed study records, manifests, replication recipes and differences.",
        crate::study_archive(&spec())?
    ),
];
