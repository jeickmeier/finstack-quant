//! Offline registry with one validated corpus and lazy per-root validator reuse.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, OnceLock};

use serde_json::Value;

use super::SchemaArtifact;
use crate::contract::{Diagnostic, LoadLimits, LoadPhase, Severity, ValidationReport};
use crate::{Error, Result};

struct Offline;
impl jsonschema::Retrieve for Offline {
    fn retrieve(
        &self,
        uri: &jsonschema::Uri<String>,
    ) -> std::result::Result<Value, Box<dyn std::error::Error + Send + Sync>> {
        Err(format!("resource absent from offline corpus: {uri}").into())
    }
}

fn compile(schema: &Value, registry: &jsonschema::Registry<'_>) -> Result<jsonschema::Validator> {
    super::compact::check_source(schema)?;
    jsonschema::options()
        .with_draft(jsonschema::Draft::Draft202012)
        .with_retriever(Offline)
        .should_validate_formats(true)
        .with_registry(registry)
        .build(schema)
        .map_err(|error| Error::Internal(format!("compile schema: {error}")))
}

pub(super) fn check_examples(document: &Value, validator: &jsonschema::Validator) -> Result<()> {
    if let Some(examples) = document.get("examples").and_then(Value::as_array) {
        for (i, example) in examples.iter().enumerate() {
            if let Err(error) = validator.validate(example) {
                return Err(Error::Validation(format!(
                    "schema {} example {i} failed at {}: {error}",
                    document["$id"],
                    error.instance_path()
                )));
            }
        }
    }
    Ok(())
}

type Documents = BTreeMap<&'static str, Arc<Value>>;

struct Corpus {
    documents: Documents,
    registry: jsonschema::Registry<'static>,
}

/// Give the maintained resolver every resource. Relative references and nested
/// scopes cannot be discovered by matching raw reference text against IDs.
pub(super) fn validate_publication(documents: &Documents) -> Result<jsonschema::Registry<'static>> {
    let registry = jsonschema::Registry::new()
        .draft(jsonschema::Draft::Draft202012)
        .retriever(Offline)
        .retrieve_known_draft_meta_schemas(false)
        .extend(documents.iter().map(|(&id, doc)| (id, Arc::clone(doc))))
        .and_then(jsonschema::RegistryBuilder::prepare)
        .map_err(|error| Error::Internal(format!("register schema resources: {error}")))?;
    for document in documents.values() {
        let validator = compile(document, &registry)?;
        check_examples(document, &validator)?;
    }
    Ok(registry)
}

struct CachedArtifactEntry {
    artifact: &'static SchemaArtifact,
    validator: OnceLock<Result<jsonschema::Validator>>,
}

/// Cache one immutable offline snapshot, including its validation outcome.
/// Retain compiled validators only for queried roots to bound resident memory.
pub struct ValidatorCache {
    corpus: OnceLock<Result<Corpus>>,
    metadata: Result<()>,
    entries: BTreeMap<&'static str, CachedArtifactEntry>,
}

impl ValidatorCache {
    /// Construct an empty-slot cache covering every artifact yielded by
    /// `artifacts`, keyed by canonical `$id`.
    ///
    /// Construction performs no schema rendering or validator compilation.
    ///
    /// # Arguments
    ///
    /// * `artifacts` - Registered schema artifacts that may be queried directly
    ///   or resolved as external `$ref` targets.
    #[must_use]
    pub fn new(artifacts: impl IntoIterator<Item = &'static SchemaArtifact>) -> Self {
        let mut entries = BTreeMap::new();
        let mut paths = BTreeSet::new();
        let mut metadata = Ok(());
        for artifact in artifacts {
            metadata = artifact.validate_metadata();
            if metadata.is_err() {
                break;
            }
            if !paths.insert(artifact.relative_path) || entries.contains_key(artifact.id) {
                metadata = Err(Error::Validation(format!(
                    "duplicate schema identity: {}",
                    artifact.id
                )));
                break;
            }
            entries
                .entry(artifact.id)
                .or_insert_with(|| CachedArtifactEntry {
                    artifact,
                    validator: OnceLock::new(),
                });
        }
        Self {
            entries,
            metadata,
            corpus: OnceLock::new(),
        }
    }

    /// Return the cached rendered schema document for `id`, rendering it on
    /// first request.
    ///
    /// Returns `Ok(None)` when `id` is not registered in this cache.
    ///
    /// # Arguments
    ///
    /// * `id` - Canonical `$id` URI of the schema artifact to look up.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Internal`] if rendering the registered artifact fails.
    pub fn document(&self, id: &str) -> Result<Option<&Value>> {
        self.corpus()
            .map(|corpus| corpus.documents.get(id).map(Arc::as_ref))
    }

    fn corpus(&self) -> Result<&Corpus> {
        self.metadata.clone()?;
        self.corpus
            .get_or_init(|| {
                // Work only on local documents until the entire snapshot passes.
                // Initializers never call back into a partially populated cache.
                let documents = self
                    .entries
                    .iter()
                    .map(|(&id, entry)| Ok((id, Arc::new(entry.artifact.capture()?))))
                    .collect::<Result<BTreeMap<_, _>>>()?;
                let registry = validate_publication(&documents)?;
                Ok(Corpus {
                    documents,
                    registry,
                })
            })
            .as_ref()
            .map_err(Clone::clone)
    }

    /// Compile a canonical document in the context of the full offline corpus.
    ///
    /// # Arguments
    ///
    /// * `schema` - Complete root document to compile with format validation enabled.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Internal`] if compiling `schema` or any reachable
    /// external resource fails.
    pub fn build_validator(&self, schema: &Value) -> Result<jsonschema::Validator> {
        compile(schema, &self.corpus()?.registry)
    }

    /// Return the cached validator for `id`, compiling it on first
    /// request.
    ///
    /// Returns `Ok(None)` when `id` is not registered in this cache.
    ///
    /// # Arguments
    ///
    /// * `id` - Canonical `$id` URI of the schema artifact to look up.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Internal`] if rendering or compiling the schema or any
    /// transitively reachable `$ref` target fails.
    pub fn validator(&self, id: &str) -> Result<Option<&jsonschema::Validator>> {
        self.metadata.clone()?;
        let Some(entry) = self.entries.get(id) else {
            return Ok(None);
        };
        entry
            .validator
            .get_or_init(|| {
                let schema = self
                    .document(id)?
                    .ok_or_else(|| Error::Internal(format!("{id} missing from validator cache")))?;
                self.build_validator(schema)
            })
            .as_ref()
            .map(Some)
            .map_err(Clone::clone)
    }

    /// Validate against the registered canonical root and retain bounded diagnostics.
    ///
    /// # Arguments
    ///
    /// * `artifact` - Published root selected by exact identity.
    /// * `payload` - Parsed instance to check under default resource limits.
    pub fn validate_artifact(
        &self,
        artifact: &SchemaArtifact,
        payload: &Value,
    ) -> Result<ValidationReport> {
        self.validate_with_limits(artifact, payload, &LoadLimits::default())
    }

    /// Check the complete payload even when no diagnostic details are retained.
    ///
    /// # Arguments
    ///
    /// * `artifact` - Registered canonical root, never a compact view.
    /// * `payload` - Parsed instance, with duplicate keys already rejected at ingress.
    /// * `limits` - Byte, nesting and retained-detail bounds. Validation work is uncapped.
    pub fn validate_with_limits(
        &self,
        artifact: &SchemaArtifact,
        payload: &Value,
        limits: &LoadLimits,
    ) -> Result<ValidationReport> {
        crate::contract::check_json_value_limits(payload, limits)
            .map_err(|e| Error::Validation(e.to_string()))?;
        let validator = self.validator(artifact.id)?.ok_or_else(|| {
            Error::Input(crate::InputError::NotFound {
                id: artifact.id.into(),
            })
        })?;
        Ok(report(validator, payload, limits))
    }
}

fn report(
    validator: &jsonschema::Validator,
    payload: &Value,
    limits: &LoadLimits,
) -> ValidationReport {
    let mut result = ValidationReport::new(limits);
    for error in validator.iter_errors(payload) {
        result.push(
            Diagnostic::new(
                "schema/invalid",
                LoadPhase::Structure,
                Severity::Error,
                error.to_string(),
            )
            .with_pointer(error.instance_path().to_string()),
        );
        if result.truncated() {
            break;
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn offline_registry_resolves_relative_references_anchors_and_cycles() {
        let documents = BTreeMap::from([
            (
                "https://example.test/a.schema.json",
                Arc::new(json!({
                    "$id": "https://example.test/a.schema.json",
                    "type": "object",
                    "properties": {"date": {"$ref":"parts/b.schema.json#date"}}
                })),
            ),
            (
                "https://example.test/parts/b.schema.json",
                Arc::new(json!({
                    "$id": "https://example.test/parts/b.schema.json",
                    "$defs": {"Date": {"$anchor":"date", "type":"string", "format":"date"}},
                    "properties": {"origin": {"$ref":"../a.schema.json"}}
                })),
            ),
        ]);
        let registry = validate_publication(&documents).expect("valid offline corpus");
        let root = &documents["https://example.test/a.schema.json"];
        let validator = compile(root, &registry).expect("validator");
        assert!(validator.is_valid(&json!({"date":"2025-01-15"})));
        assert!(!validator.is_valid(&json!({"date":"01/15/2025"})));
        let incomplete = BTreeMap::from([("https://example.test/a.schema.json", Arc::clone(root))]);
        assert!(validate_publication(&incomplete).is_err());
    }

    #[test]
    fn validator_cache_reuses_validators_across_calls_and_replays_compile_errors() {
        let cache = ValidatorCache::new(crate::schema::ARTIFACTS.iter());
        let artifact = &crate::schema::ARTIFACTS[0];

        let first = cache
            .validator(artifact.id)
            .expect("compile")
            .expect("registered");
        let second = cache
            .validator(artifact.id)
            .expect("compile")
            .expect("registered");
        assert!(std::ptr::eq(first, second));
        assert!(
            cache
                .validator("https://example.test/missing.schema.json")
                .expect("lookup")
                .is_none()
        );

        static BAD: SchemaArtifact =
            crate::schema_artifact!(String, "probe", "bad", Output, "Malformed example.")
                .with_examples(|| Ok(vec![json!(false)]));
        let cache = ValidatorCache::new([artifact, &BAD]);
        let failure = cache
            .document(artifact.id)
            .expect_err("unrelated invalid example must fail the corpus");
        assert!(failure.to_string().contains("bad.schema.json"));
        assert_eq!(
            cache.validator(artifact.id).expect_err("replay failure"),
            failure
        );
    }

    #[test]
    fn root_scope_and_cap_preserve_invalidity() {
        let schema = json!({"properties":{"a/b~":{"oneOf":[{"const":"x"},{"const":"x"}]}}});
        let cache = ValidatorCache::new([]);
        let validator = cache.build_validator(&schema).unwrap();
        for value in [json!({"a/b~":"x"}), json!({"a/b~":"y"})] {
            let full = report(&validator, &value, &LoadLimits::default());
            assert!(full.has_errors());
            assert_eq!(
                full.get_diagnostics()[0].pointer.as_deref(),
                Some("/a~1b~0")
            );
            let zero = report(
                &validator,
                &value,
                &LoadLimits::default().with_max_diagnostics(0),
            );
            assert!(zero.has_errors() && zero.truncated());
            assert!(zero.get_diagnostics().is_empty());
        }
        assert!(
            cache
                .build_validator(&json!({"$ref":"https://invalid.example/missing"}))
                .is_err()
        );
        assert!(
            cache
                .build_validator(&json!({"x-finstack-view":"compact-v1"}))
                .is_err()
        );
    }
}
