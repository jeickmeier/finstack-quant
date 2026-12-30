//! Citation and attribution schemas. The KPSS example requests both a known reference and
//! an unknown key so unresolved references appear in the output.

use super::registry::econ_schema;
use crate::{CitationFit, CitationMethod, CitationSpec};
use finstack_quant_core::schema::SchemaArtifact;

fn example_spec() -> CitationSpec {
    CitationSpec {
        method: Some(CitationMethod::Kpss),
        keys: vec!["kpss1992".into(), "missing".into()],
        ..Default::default()
    }
}
pub(super) const ARTIFACTS: &[SchemaArtifact] = &[
    econ_schema!(
        CitationSpec,
        "citation_spec",
        Input,
        "Method or fitted result, publication keys, data credits and reference format.",
        example_spec()
    ),
    econ_schema!(
        CitationFit,
        "citation_fit",
        Output,
        "Publication records, unresolved keys, statistical calibration and rendered references.",
        crate::citations(&example_spec())?
    ),
];
