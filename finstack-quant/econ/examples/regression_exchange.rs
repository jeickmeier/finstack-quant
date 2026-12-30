//! Exchange a one-predictor regression with a foreign archive reader.
//!
//! Read a JSON object with source, x, y and predict on standard input.
//! Fit from the checked data in a Quant archive and write the recovered
//! inputs and conditional means as TOML. Files stay with the caller.
use finstack_quant_econ::{
    Covariance, LinearSpec, StudyArchiveSpec, StudyEntry, StudyInput, StudyResult, study_archive,
};
use serde::{Deserialize, Serialize};
use std::io::{self, Read};

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Sample {
    source: String,
    x: Vec<f64>,
    y: Vec<f64>,
    predict: Vec<f64>,
}

#[derive(Serialize)]
struct Exchange {
    #[serde(flatten)]
    data: Sample,
    coefficients: Vec<f64>,
    predictions: Vec<f64>,
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    const LIMIT: u64 = 16 * 1024 * 1024;
    let mut input = Vec::new();
    io::stdin().lock().take(LIMIT + 1).read_to_end(&mut input)?;
    if input.len() as u64 > LIMIT {
        return Err("input exceeds 16 MiB".into());
    }
    let data: Sample = serde_json::from_slice(&input)?;
    let archive = study_archive(&StudyArchiveSpec::Pack {
        name: data.source,
        compress: true,
        timestamp: None,
        sources: vec![],
        dependencies: vec![],
        entries: vec![StudyEntry {
            key: "ols".into(),
            functions: vec![],
            input: StudyInput::Regression {
                spec: LinearSpec {
                    names: vec!["x".into()],
                    intercept: true,
                    covariance: Covariance::Hc0,
                    level: 0.95,
                    periods: None,
                    weights: None,
                    clusters: None,
                    other_clusters: None,
                },
                x: data.x,
                y: data.y,
                predict: Some(data.predict),
            },
        }],
    })?;
    let loaded = study_archive(&StudyArchiveSpec::Read {
        bytes: archive.bytes,
        keys: Some(vec!["ols".into()]),
    })?;
    let record = loaded
        .records
        .into_iter()
        .next()
        .ok_or("missing regression")?;
    let (
        StudyInput::Regression {
            x,
            y,
            predict: Some(predict),
            ..
        },
        StudyResult::Regression {
            fit,
            prediction: Some(prediction),
        },
    ) = (record.entry.input, record.result)
    else {
        return Err("incomplete regression record".into());
    };
    let exchange = Exchange {
        data: Sample {
            source: loaded.manifest.name,
            x,
            y,
            predict,
        },
        coefficients: fit.coefficients,
        predictions: prediction.mean,
    };
    print!("{}", toml::to_string(&exchange)?);
    Ok(())
}
