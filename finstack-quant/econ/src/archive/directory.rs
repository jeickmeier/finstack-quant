//! Directory invariants and field-level provenance comparisons.
//!
//! All operations enforce the same version, key and payload boundaries.
//! Verification distinguishes a missing input from a changed field so a
//! partial submission cannot be mistaken for a complete match.

use super::{
    format::{MAX_BYTES, canonical, hash, invalid},
    types::*,
};
use finstack_quant_core::Result;
use serde::Serialize;
use std::collections::BTreeSet;

const MAX_KEYS: usize = 256;
pub(super) fn check_keys<'a>(keys: impl Iterator<Item = &'a str>) -> Result<()> {
    let mut seen = BTreeSet::new();
    for key in keys {
        if key.is_empty()
            || key.len() > 128
            || key == "."
            || key == ".."
            || !key
                .bytes()
                .all(|x| x.is_ascii_alphanumeric() || matches!(x, b'_' | b'-' | b'.'))
        {
            return Err(invalid("invalid study key or dependency name"));
        }
        if !seen.insert(key) {
            return Err(invalid(format!("duplicate key {key}")));
        }
        if seen.len() > MAX_KEYS {
            return Err(invalid("at most 256 keys are supported"));
        }
    }
    Ok(())
}

pub(super) fn fingerprints(sources: &[StudySource]) -> Result<Vec<StudyFingerprint>> {
    check_keys(sources.iter().map(|s| s.name.as_str()))?;
    let mut budget = MAX_BYTES;
    sources
        .iter()
        .map(|s| {
            if s.bytes.len() > budget {
                return Err(invalid("external sources exceed 16 MiB"));
            }
            budget -= s.bytes.len();
            Ok(StudyFingerprint {
                name: s.name.clone(),
                sha256: hash(&s.bytes),
            })
        })
        .collect()
}

fn digest(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|v| v.is_ascii_digit() || (b'a'..=b'f').contains(&v))
}
fn label(value: &str) -> bool {
    !value.trim().is_empty() && value.len() <= 256 && !value.chars().any(char::is_control)
}

fn check_shape(d: &StudyDescriptor) -> Result<()> {
    use StudyMethod::*;
    let shape = d.shape.as_slice();
    let valid = match (d.method, shape) {
        (Regression | Logit | Robust | Quantile | Report, [n, k]) => *n > 0 && *k == d.order.len(),
        (Series | Data | Pca | Ardl, [n, k]) => {
            *n > 0 && *k > 0 && !d.order.is_empty() && (d.method == Data || *k == d.order.len())
        }
        (Structural, [_, n, k, h]) => *n > 0 && *n == d.order.len() && *k > 0 && *h > 0,
        (Posterior, [n, k, draws]) => {
            *n > 0 && *k > 0 && *k == d.order.len() && *draws >= 2 && d.seed.is_some()
        }
        (Generator | Arima | Garch, [n]) => *n > 0 && d.order.is_empty(),
        (Kalman, [n, m, k]) => *n > 0 && *m > 0 && *k > 0 && d.order.is_empty(),
        _ => false,
    };
    if !valid
        || shape.iter().any(|&n| n > MAX_BYTES)
        || d.seed.as_ref().is_some_and(|v| {
            v.is_empty() || !v.bytes().all(|b| b.is_ascii_digit()) || v.parse::<u64>().is_err()
        })
        || (!matches!(d.method, Posterior | Generator | Quantile | Robust | Garch)
            && d.seed.is_some())
    {
        return Err(invalid("invalid method, dimensions or seed"));
    }
    crate::check_names(&d.order, false)?;
    if d.settings.len() > 65536 || serde_json::from_str::<serde_json::Value>(&d.settings).is_err() {
        return Err(invalid("invalid settings metadata"));
    }
    Ok(())
}

pub(super) fn check_manifest(manifest: &StudyManifest, body: usize) -> Result<()> {
    if manifest.version != 1 || manifest.quant_version != env!("CARGO_PKG_VERSION") {
        return Err(invalid("unsupported archive or Quant version"));
    }
    if !label(&manifest.name)
        || manifest.timestamp.as_ref().is_some_and(|x| !label(x))
        || manifest.members.is_empty()
    {
        return Err(invalid("empty study, invalid name or timestamp"));
    }
    check_keys(manifest.members.iter().map(|m| m.descriptor.key.as_str()))?;
    check_keys(manifest.sources.iter().map(|s| s.name.as_str()))?;
    check_keys(manifest.dependencies.iter().map(|d| d.name.as_str()))?;
    if manifest.sources.iter().any(|s| !digest(&s.sha256))
        || manifest
            .dependencies
            .iter()
            .any(|d| !label(&d.version) || !digest(&d.sha256))
    {
        return Err(invalid("invalid source or dependency metadata"));
    }
    let mut offset = 0;
    let mut expanded = 0;
    for m in &manifest.members {
        let d = &m.descriptor;
        if d.method_version != 1 || !d.completed {
            return Err(invalid("unknown method version or incomplete result"));
        }
        check_shape(d)?;
        check_keys(d.functions.iter().map(String::as_str))?;
        for key in &d.functions {
            if !manifest
                .dependencies
                .iter()
                .any(|dep| dep.external_function && dep.name == *key)
            {
                return Err(invalid(format!(
                    "missing external function dependency {key}"
                )));
            }
        }
        if m.offset != offset
            || m.length == 0
            || m.length > body - offset
            || m.expanded == 0
            || m.expanded > MAX_BYTES - expanded
            || (!manifest.compressed && (m.expanded != m.length || m.stored_sha256 != m.sha256))
        {
            return Err(invalid("invalid byte ranges or excessive expansion"));
        }
        if ![
            &d.specification_sha256,
            &d.data_sha256,
            &m.stored_sha256,
            &m.sha256,
        ]
        .into_iter()
        .all(|v| digest(v))
        {
            return Err(invalid("bad digest encoding"));
        }
        offset += m.length;
        expanded += m.expanded;
    }
    if offset != body {
        return Err(invalid("trailing data after last member"));
    }
    Ok(())
}

fn text(value: &impl Serialize) -> Result<String> {
    String::from_utf8(canonical(value, 1024 * 1024)?).map_err(invalid)
}

fn compare_field<T: Serialize + PartialEq>(
    differences: &mut Vec<StudyDifference>,
    location: &str,
    field: &str,
    expected: &T,
    actual: &T,
) -> Result<()> {
    if expected != actual {
        differences.push(StudyDifference {
            location: location.to_owned(),
            field: field.to_owned(),
            expected: text(expected)?,
            actual: text(actual)?,
        });
    }
    Ok(())
}

impl StudyArchiveFit {
    pub(super) fn compare(&mut self, other: &StudyManifest, timestamps: bool) -> Result<()> {
        let first = &self.manifest;
        let diff = &mut self.differences;
        compare_field(diff, "study", "name", &first.name, &other.name)?;
        if timestamps {
            compare_field(
                diff,
                "study",
                "timestamp",
                &first.timestamp,
                &other.timestamp,
            )?;
        }
        compare_field(
            diff,
            "study",
            "dependencies",
            &first.dependencies,
            &other.dependencies,
        )?;
        self.verify(other.members.iter().map(|m| &m.descriptor), &other.sources)?;
        for m in &self.manifest.members {
            if let Some(b) = other
                .members
                .iter()
                .find(|v| v.descriptor.key == m.descriptor.key)
            {
                compare_field(
                    &mut self.differences,
                    &m.descriptor.key,
                    "payload_sha256",
                    &m.sha256,
                    &b.sha256,
                )?;
            }
        }
        Ok(())
    }

    pub(super) fn verify<'a>(
        &mut self,
        entries: impl Iterator<Item = &'a StudyDescriptor>,
        sources: &[StudyFingerprint],
    ) -> Result<()> {
        let diff = &mut self.differences;
        let manifest = &self.manifest;
        let entries = entries.collect::<Vec<_>>();
        let keys = entries.iter().map(|d| d.key.clone()).collect::<Vec<_>>();
        check_keys(keys.iter().map(String::as_str))?;
        if keys.len() == self.keys.len() && keys.iter().all(|k| self.keys.contains(k)) {
            compare_field(diff, "study", "order", &self.keys, &keys)?;
        }
        for member in &manifest.members {
            let a = &member.descriptor;
            if let Some(b) = entries.iter().find(|d| d.key == a.key) {
                compare_field(diff, &a.key, "method", &a.method, &b.method)?;
                compare_field(diff, &a.key, "shape", &a.shape, &b.shape)?;
                compare_field(diff, &a.key, "order", &a.order, &b.order)?;
                compare_field(diff, &a.key, "seed", &a.seed, &b.seed)?;
                compare_field(diff, &a.key, "functions", &a.functions, &b.functions)?;
                compare_field(diff, &a.key, "settings", &a.settings, &b.settings)?;
                compare_field(diff, &a.key, "data_sha256", &a.data_sha256, &b.data_sha256)?;
                compare_field(
                    diff,
                    &a.key,
                    "specification_sha256",
                    &a.specification_sha256,
                    &b.specification_sha256,
                )?;
            } else {
                self.missing.push(a.key.clone());
            }
        }
        for key in &keys {
            if !self.keys.contains(key) {
                compare_field(diff, key, "present", &false, &true)?;
            }
        }
        for source in &manifest.sources {
            let location = format!("source/{}", source.name);
            if let Some(b) = sources.iter().find(|s| s.name == source.name) {
                compare_field(diff, &location, "sha256", &source.sha256, &b.sha256)?;
            } else {
                self.missing.push(location);
            }
        }
        for source in sources {
            if !manifest.sources.iter().any(|s| s.name == source.name) {
                compare_field(
                    diff,
                    &format!("source/{}", source.name),
                    "present",
                    &false,
                    &true,
                )?;
            }
        }
        Ok(())
    }
}
