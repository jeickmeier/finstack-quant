//! Synthetic balanced accounts for the dataset schemas. The example passes CSV bytes for
//! the 2009 vintage and contains no publisher measurements.

use super::registry::econ_schema;
use crate::{DatasetFile, DatasetFit, DatasetKey, DatasetSpec};
use finstack_quant_core::schema::SchemaArtifact;

fn spec() -> DatasetSpec {
    DatasetSpec {
        key: Some(DatasetKey::Wiot),
        vintage: Some("2009".into()),
        file: Some(DatasetFile {
            bytes: b"key,vintage,sector,Agriculture,Manufacturing,final_demand,value_added,output,employment,CO2\nwiot,2009,Agriculture,3,1,6,5,10,8,1\nwiot,2009,Manufacturing,2,4,4,5,10,6,2\n".to_vec(),
            sha256: "23d79994255ef394f39f260cf0e9c5ee2f7e1a3edc91911bb600a721c0305574".into(),
            source: "Finstack synthetic two-sector example".into(),
            licence: "Original example".into(),
            permitted_uses: "Testing and demonstration".into(),
            synthetic: true,
            variables: vec![],
        }),
    }
}

pub(super) const ARTIFACTS: &[SchemaArtifact] = &[
    econ_schema!(
        DatasetSpec,
        "dataset_spec",
        Input,
        "Offline economic data catalogue filter and optional pinned extract.",
        spec()
    ),
    econ_schema!(
        DatasetFit,
        "dataset_fit",
        Output,
        "Source entries and verified data with ordered axes, measurements and provenance.",
        crate::dataset(&spec())?
    ),
];
