//! Pass native shock responses and selected exhibits to the offline publication consumer.
//! Pipe stdout to the Python example's --stdin option. See tests/golden/publication.md.
use finstack_quant_econ::{ExhibitSpec, ShockSpec, exhibit, shocks};
use serde::Deserialize;
use serde_json::{Value, json};

#[derive(Deserialize)]
struct Study {
    model: ShockSpec,
    response: Value,
    units: Vec<String>,
    intervals: ExhibitSpec,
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
    let publication = json!({"names": study.model.spec.names, "responses": responses,
                             "intervals": exhibit(&study.intervals)?});
    serde_json::to_writer(std::io::stdout().lock(), &publication)?;
    Ok(())
}
