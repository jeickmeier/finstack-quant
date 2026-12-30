//! Pass native shock responses and selected exhibits to the offline publication consumer.
//!
//! Run `cargo run -q -p finstack-quant-econ --example publication`.
//! The JSON output keeps the complete shock response and individual selections,
//! interval and quantile exhibits, and a text summary. Pipe stdout to the
//! Python example's `--stdin` option. See `tests/reference/publication.md`.
use finstack_quant_econ::{
    ExhibitSpec, QuantileSpec, ReportModel, ReportSpec, ShockSpec, exhibit, quantile, report,
    shocks,
};
use serde::Deserialize;
use serde_json::{Value, json};

#[derive(Deserialize)]
struct Study {
    model: ShockSpec,
    response: Value,
    units: Vec<String>,
    intervals: ExhibitSpec,
    distribution: Distribution,
}

#[derive(Deserialize)]
struct Distribution {
    x: Vec<f64>,
    y: Vec<f64>,
    spec: QuantileSpec,
    figure: Value,
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut study: Study = serde_json::from_str(include_str!("publication.json"))?;
    let fit = shocks(&study.model)?;
    study.response["data"] = json!({
        "shocks": {"fit": fit, "units": study.units, "view": "response"}
    });
    // Each selector starts with the complete view, followed by individual labels.
    let mut choices = vec![None];
    choices.extend(study.model.spec.names.iter().map(|name| Some(vec![name])));
    let mut responses = vec![];
    for variables in &choices {
        for selected in &choices {
            study.response["variables"] = json!(variables);
            study.response["shocks"] = json!(selected);
            let spec: ExhibitSpec = serde_json::from_value(study.response.clone())?;
            responses.push(exhibit(&spec)?);
        }
    }
    let d = study.distribution;
    let fit = quantile(&d.x, &d.y, &d.spec)?;
    let mut figure = d.figure;
    figure["data"] = json!({"quantile": {"fit": fit, "units": ["USD", "USD"]}});
    let summary = report(&ReportSpec {
        model: ReportModel::Quantile {
            fit: Box::new(fit),
            response: "Amount".into(),
            predict: None,
        },
        options: None,
        scope: None,
    })?;
    let publication = json!({
        "names": study.model.spec.names,
        "responses": responses,
        "intervals": exhibit(&study.intervals)?,
        "differences": exhibit(&serde_json::from_value(figure)?)?,
        "summary": summary.text
    });
    serde_json::to_writer(std::io::stdout().lock(), &publication)?;
    Ok(())
}
