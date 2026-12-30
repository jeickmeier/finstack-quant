//! Read one JSON `StudyArchiveSpec` from stdin and write its result as JSON.
//!
//! Run `cargo run -q -p finstack-quant-econ --example study < request.json`.
//! The 136 MiB input limit accommodates two archives encoded as decimal
//! byte arrays. Individual binary archives still have their own 16 MiB cap.
//! Use `examples/regression_exchange.rs` for the optional Julia conversion study.
use finstack_quant_econ::{StudyArchiveSpec, study_archive};
use std::io::{self, Read, Write};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    // Accommodate two 16 MiB archives encoded as decimal byte arrays.
    const LIMIT: u64 = 136 * 1024 * 1024;
    let mut input = Vec::new();
    io::stdin().lock().take(LIMIT + 1).read_to_end(&mut input)?;
    if input.len() as u64 > LIMIT {
        return Err("study JSON exceeds 136 MiB".into());
    }
    let request: StudyArchiveSpec = serde_json::from_slice(&input)?;
    drop(input);
    let result = study_archive(&request)?;
    let mut output = io::BufWriter::new(io::stdout().lock());
    serde_json::to_writer(&mut output, &result)?;
    output.flush()?;
    Ok(())
}
