//! Exchange OLS, logit and VAR studies with Julia's JLD2 reader.
//!
//! With no arguments, send a TOML `StudyArchiveSpec` on stdin. Use `pack` to
//! obtain FQS1 bytes or `read` to replay a dataset. The TOML reply includes
//! coefficients and predictions for comparison in the other host.
//!
//! Native `encode` and `decode` modes use raw binary streams. Encode wraps
//! FQS1 in HDF5. Decode extracts FQS1 from the selected container.
//! The `shared.md` note of the Julia study describes the independent comparison protocol.
use finstack_quant_econ::{StudyArchiveSpec, StudyEntry, StudyResult, study_archive};
use serde::Serialize;
use std::io::{self, Read};

#[derive(Serialize)]
struct Model {
    entry: StudyEntry,
    coefficients: Vec<f64>,
    predictions: Vec<f64>,
}

#[derive(Serialize)]
struct Exchange {
    name: String,
    bytes: Vec<u8>,
    models: Vec<Model>,
}

#[cfg(not(target_arch = "wasm32"))]
fn convert(mode: &std::ffi::OsStr) -> Result<(), Box<dyn std::error::Error>> {
    use finstack_quant_econ::StudyContainer;
    use std::io::Write;

    let mut input = Vec::new();
    io::stdin()
        .lock()
        .take(StudyContainer::MAX_FILE_BYTES as u64 + 1)
        .read_to_end(&mut input)?;
    if input.len() > StudyContainer::MAX_FILE_BYTES {
        return Err("container exceeds 32 MiB".into());
    }
    let output = match mode.to_str() {
        Some("encode") => StudyContainer::encode(&input)?,
        Some("decode") => StudyContainer::decode(input)?,
        _ => return Err("expected encode or decode".into()),
    };
    io::stdout().lock().write_all(&output)?;
    Ok(())
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    #[cfg(not(target_arch = "wasm32"))]
    if let Some(mode) = std::env::args_os().nth(1) {
        return convert(&mode);
    }
    // Allow up to five TOML characters per decimal byte and separators.
    const LIMIT: u64 = 80 * 1024 * 1024;
    let mut input = String::new();
    io::stdin()
        .lock()
        .take(LIMIT + 1)
        .read_to_string(&mut input)?;
    if input.len() as u64 > LIMIT {
        return Err("request exceeds 80 MiB".into());
    }
    let request = toml::from_str::<StudyArchiveSpec>(&input)?;
    drop(input);
    if !matches!(
        request,
        StudyArchiveSpec::Pack { .. } | StudyArchiveSpec::Read { .. }
    ) {
        return Err("expected a pack or read operation".into());
    }
    let result = study_archive(&request)?;
    let mut models = Vec::with_capacity(result.records.len());
    for record in result.records {
        let (coefficients, predictions) = match record.result {
            StudyResult::Regression {
                fit,
                prediction: Some(prediction),
            } => (fit.coefficients, prediction.mean),
            StudyResult::Logit {
                fit,
                prediction: Some(prediction),
            } => (fit.coefficients, prediction),
            StudyResult::Series(fit) => (fit.coefficients, fit.forecasts),
            _ => return Err("expected OLS, logit or VAR with predictions".into()),
        };
        models.push(Model {
            entry: record.entry,
            coefficients,
            predictions,
        });
    }
    let exchange = Exchange {
        name: result.manifest.name,
        bytes: result.bytes,
        models,
    };
    print!("{}", toml::to_string(&exchange)?);
    Ok(())
}
