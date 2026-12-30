//! Study operations share a validated directory and replay recipes.
//!
//! Packing executes the requests. Reading expands only selected records.
//! Comparison and verification inspect provenance without executing archived
//! models, so callers must inspect the returned differences separately.

use super::{
    directory::{check_keys, fingerprints},
    format::{Directory, MAX_BYTES, canonical, invalid, pack},
    types::*,
};
use finstack_quant_core::Result;

fn recipes() -> StudyRecipes {
    StudyRecipes {
        rust: r#"use finstack_quant_econ::{StudyArchiveSpec, study_archive};
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let bytes = std::fs::read("study.fqs")?;
    let result = study_archive(&StudyArchiveSpec::Read { bytes, keys: None })?;
    println!("{:?}", result.records);
    Ok(())
}"#
        .into(),
        python: r#"from pathlib import Path
from finstack_quant import econ
raw = list(Path("study.fqs").read_bytes())
result = econ.study_archive({"read": {"bytes": raw}})
print(result["records"])"#
            .into(),
        wasm: r#"import init, { econ } from "finstack-quant-wasm";
await init();
const response = await fetch("./study.fqs");
if (!response.ok) throw new Error(response.statusText);
const bytes = Array.from(new Uint8Array(await response.arrayBuffer()));
const result = econ.studyArchive({ read: { bytes } });
console.log(result.records);"#
            .into(),
    }
}

fn output(manifest: StudyManifest) -> Result<StudyArchiveFit> {
    let json = serde_json::to_string(&manifest).map_err(invalid)?;
    let toml = toml::to_string(&manifest).map_err(invalid)?;
    Ok(StudyArchiveFit {
        bytes: vec![],
        keys: manifest
            .members
            .iter()
            .map(|m| m.descriptor.key.clone())
            .collect(),
        manifest,
        json,
        toml,
        records: vec![],
        differences: vec![],
        missing: vec![],
        examples: recipes(),
    })
}

/// Pack, inspect, verify, compare or replay a portable Quant study.
///
/// Each record has an independent checksum and optional zlib stream. Inspection
/// hashes the stored bytes without expanding draws. Replay reconstructs private
/// factors and compiled policy kernels from the original typed specifications.
/// A SHA-256 checksum detects corruption and provides no source authentication.
/// Bound input sizes before reading files into memory. Even inspection,
/// comparison and verification require the exact econometrics crate version
/// recorded at pack time. Only non-`wasm32` builds provide `StudyContainer`
/// for HDF5 exchange and `StudyArchiveFit::stage` and `save` for native files.
///
/// # Arguments
///
/// * `spec` - Choose a [`crate::StudyArchiveSpec`] operation. To pack, supply
///   one to 256 uniquely keyed [`crate::StudyEntry`] requests in directory order.
///   Other operations take complete FQS1 bytes. Read with distinct keys in
///   the desired replay order, `Some(vec![])` for directory inspection or
///   `None` for all records. Compare takes a second archive. Verify takes
///   the inputs and external sources the caller has available. Limits are
///   64 KiB of settings per member, a 1 MiB directory and 16 MiB each for
///   the archive, expanded records, external source material, verification
///   entries and selected JSON results.
///
/// # Returns
///
/// Every operation returns the reference manifest and all directory keys.
/// Only packing fills `bytes`. Only reading fills `records`, in requested
/// order. Comparison and verification can succeed with disagreements.
/// Check both `missing` and `differences` before treating inputs as matched.
///
/// # Examples
///
/// Inspect the directory without expanding any member, then replay one key.
///
/// ```
/// use finstack_quant_econ::{StudyArchiveSpec, StudyEntry, StudyInput, VarSpec, study_archive};
/// # fn main() -> finstack_quant_core::Result<()> {
/// let input = StudyInput::Series {
///     spec: VarSpec { names: vec!["y".into()], lags: 1, intercept: false, horizon: 2 },
///     x: vec![1., 1., 0., 0., 1.],
/// };
/// let packed = study_archive(&StudyArchiveSpec::Pack {
///     name: "forecast".into(),
///     entries: vec![StudyEntry { key: "series".into(), input, functions: vec![] }],
///     compress: true, timestamp: None, sources: vec![], dependencies: vec![],
/// })?;
/// let index = study_archive(&StudyArchiveSpec::Read {
///     bytes: packed.bytes.clone(), keys: Some(vec![]),
/// })?;
/// assert_eq!(index.keys, ["series"]);
/// assert!(index.records.is_empty());
/// let replay = study_archive(&StudyArchiveSpec::Read {
///     bytes: packed.bytes, keys: Some(vec!["series".into()]),
/// })?;
/// assert_eq!(replay.records.len(), 1);
/// # Ok(())
/// # }
/// ```
///
/// # Errors
///
/// Rejects unknown versions and operations, unsupported dependencies, duplicate
/// labels, invalid shapes, incomplete records, digest or replay failures,
/// excessive expansion and production validation or estimation errors.
pub fn study_archive(spec: &StudyArchiveSpec) -> Result<StudyArchiveFit> {
    match spec {
        StudyArchiveSpec::Pack {
            name,
            entries,
            compress,
            timestamp,
            sources,
            dependencies,
        } => {
            let mut manifest = StudyManifest {
                version: 1,
                quant_version: env!("CARGO_PKG_VERSION").into(),
                name: name.clone(),
                timestamp: timestamp.clone(),
                compressed: *compress,
                sources: fingerprints(sources)?,
                dependencies: dependencies.clone(),
                members: vec![],
            };
            let bytes = pack(&mut manifest, entries)?;
            let mut result = output(manifest)?;
            result.bytes = bytes;
            Ok(result)
        }
        StudyArchiveSpec::Read { bytes, keys } => {
            let directory = Directory::open(bytes)?;
            let records = directory.read(keys.as_deref())?;
            let mut result = output(directory.manifest)?;
            result.records = records;
            Ok(result)
        }
        StudyArchiveSpec::Compare {
            bytes,
            other,
            timestamps,
        } => {
            let mut result = output(Directory::open(bytes)?.manifest)?;
            result.compare(&Directory::open(other)?.manifest, *timestamps)?;
            Ok(result)
        }
        StudyArchiveSpec::Verify {
            bytes,
            entries,
            sources,
        } => {
            let mut result = output(Directory::open(bytes)?.manifest)?;
            check_keys(entries.iter().map(|e| e.key.as_str()))?;
            let mut remaining = MAX_BYTES;
            let mut supplied = Vec::with_capacity(entries.len());
            for entry in entries {
                remaining -= canonical(entry, remaining)?.len();
                supplied.push(entry.describe()?);
            }
            result.verify(supplied.iter(), &fingerprints(sources)?)?;
            Ok(result)
        }
    }
}
