//! Publication panel schemas with horizons in quarters and responses in percent. A gap in
//! output also leaves both endpoints of its 90% confidence band missing.

use super::registry::econ_schema;
use crate::{
    ExhibitAnnotation, ExhibitBand, ExhibitData, ExhibitFit, ExhibitGrouping, ExhibitInterval,
    ExhibitSeries, ExhibitSpec,
};
use finstack_quant_core::schema::SchemaArtifact;

fn spec() -> ExhibitSpec {
    let row = |variable: &str, y, lower, upper| ExhibitSeries {
        variable: variable.into(),
        unit: "percent".into(),
        shock: Some("Demand".into()),
        group: None,
        x: vec![0., 1., 2., 3.],
        x_labels: None,
        y,
        band: Some(ExhibitBand {
            kind: ExhibitInterval::Confidence,
            level: Some(0.9),
            lower,
            upper,
        }),
    };
    ExhibitSpec {
        title: "Demand <supply> & policy".into(),
        source: "Synthetic study, 2026".into(),
        x_label: "Horizon".into(),
        x_unit: "quarters".into(),
        data: ExhibitData::Series(vec![
            row(
                "Output",
                vec![Some(-2.), Some(-1.), None, Some(0.25)],
                vec![Some(-3.), Some(-2.), None, Some(-0.25)],
                vec![Some(-1.), Some(0.), None, Some(0.75)],
            ),
            row(
                "Prices",
                vec![Some(1.), Some(0.5), Some(0.25), Some(0.125)],
                vec![Some(0.75), Some(0.25), Some(0.), Some(0.)],
                vec![Some(1.25), Some(0.75), Some(0.5), Some(0.25)],
            ),
        ]),
        variables: Some(vec!["Prices".into(), "Output".into()]),
        shocks: Some(vec!["Demand".into()]),
        groups: None,
        panels: ExhibitGrouping::Variable,
        shared_x: true,
        shared_y: true,
        level: None,
        annotations: vec![ExhibitAnnotation {
            variable: Some("Output".into()),
            x: 1.,
            text: "Policy <A> & B".into(),
        }],
    }
}

pub(super) const ARTIFACTS: &[SchemaArtifact] = &[
    econ_schema!(
        ExhibitSpec,
        "exhibit_spec",
        Input,
        "Labelled result coordinates, display order, scales and publication metadata.",
        spec()
    ),
    econ_schema!(
        ExhibitFit,
        "exhibit_fit",
        Output,
        "Ordered exhibit panels with unmodified model estimates, missing values and bands.",
        crate::exhibit(&spec())?
    ),
];
