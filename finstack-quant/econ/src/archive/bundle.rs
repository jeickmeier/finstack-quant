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
///
/// # Arguments
///
/// * `spec` - Operation with named production inputs or host-owned archive
///   bytes. Read keys are unique and retain request order. An empty selection
///   inspects the directory, while omitted keys replay every member. Limits are
///   256 entries, 64 KiB of settings per member, a 1 MiB directory and
///   16 MiB each for the archive, expanded records, external source material,
///   verification entries and selected JSON results.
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
