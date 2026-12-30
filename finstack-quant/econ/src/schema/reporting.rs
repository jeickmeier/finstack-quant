//! Report schemas for a fitted linear model with one prediction row. The output example
//! runs the reporting API using the request's term order and 90% confidence level.

use super::registry::econ_schema;
use crate::{ReportFit, ReportModel, ReportOptions, ReportSpec};
use finstack_quant_core::{Result, schema::SchemaArtifact};

pub(super) fn spec() -> Result<ReportSpec> {
    Ok(ReportSpec {
        model: ReportModel::Linear {
            fit: Box::new(super::regression::linear_fit()?),
            x: vec![-2., -1., 0., 1., 2.],
            y: vec![0., 0., 2., 3., 5.],
            response: "output".into(),
            weights: None,
            predict: Some(vec![3.]),
        },
        options: Some(ReportOptions {
            level: Some(0.9),
            terms: Some(vec!["x".into(), "intercept".into()]),
            digits: Some(3),
            replication: Some(true),
            log: Some(true),
            simultaneous: None,
        }),
        scope: None,
    })
}
pub(super) const ARTIFACTS: &[SchemaArtifact] = &[
    econ_schema!(
        ReportSpec,
        "report_spec",
        Input,
        "Model-specific fit or estimation inputs, optional prediction rows or forecast origin and local reporting settings.",
        spec()?
    ),
    econ_schema!(
        ReportFit,
        "report_fit",
        Output,
        "Named post-estimation diagnostics, coefficient and prediction tables, CSV, text, HTML and LaTeX.",
        crate::report(&spec()?)?
    ),
];
