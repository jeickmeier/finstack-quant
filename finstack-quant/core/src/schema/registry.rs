//! Rust-owned schema artifact registry and rendering.
use schemars::JsonSchema;
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Map, Value};

use super::generator::validate_relative_path;
use crate::{Error, Result};
use std::{collections::BTreeSet, path::Path};

/// JSON Schema dialect used by generated Finstack contracts.
pub const JSON_SCHEMA_DIALECT: &str = "https://json-schema.org/draft/2020-12/schema";

/// Bidirectional contract for inputs and reusable schema components.
/// Computed outputs require only serialization and a derived schema.
pub trait SerdeSchema: Serialize + DeserializeOwned + JsonSchema {}

impl<T> SerdeSchema for T where T: Serialize + DeserializeOwned + JsonSchema {}

/// Build a generated schema with stable canonical metadata.
///
/// The default `serde_json::Map` representation serializes keys in
/// lexicographic order, making pretty-printed output deterministic across
/// repeated runs. Validation assertions come directly from `T`; this helper
/// adds only stable document metadata.
///
/// # Arguments
///
/// * `schema_base` - Canonical URI prefix for the owning schema family,
///   including its trailing slash.
/// * `filename` - Version-directory filename appended to `schema_base`.
/// * `title` - Stable human-readable title for the generated root type.
/// * `description` - Stable description for the persisted contract.
///
/// # Errors
///
/// Returns [`Error::Internal`] if schemars output cannot be serialized as a
/// JSON object.
pub(super) fn generated_schema<T: Serialize + JsonSchema>(
    schema_base: &str,
    filename: &str,
    title: &str,
    description: &str,
) -> Result<Value> {
    let mut settings = schemars::generate::SchemaSettings::draft2020_12().for_deserialize();
    // Avoid replacing a conflicting owner-authored dialect before checking it.
    settings.meta_schema = None;
    let generated = serde_json::to_value(settings.into_generator().into_root_schema_for::<T>())
        .map_err(|error| Error::Internal(format!("serialize generated {title} schema: {error}")))?;
    let generated = generated.as_object().ok_or_else(|| {
        Error::Internal(format!("generated {title} schema must be a JSON object"))
    })?;
    if generated
        .get("$schema")
        .is_some_and(|v| v != JSON_SCHEMA_DIALECT)
        || generated
            .get("$id")
            .is_some_and(|v| v != &format!("{schema_base}{filename}"))
    {
        return Err(Error::Validation(format!(
            "conflicting schema dialect or ID on {title}"
        )));
    }
    let mut output = Map::new();
    output.insert(
        "$id".to_string(),
        Value::String(format!("{schema_base}{filename}")),
    );
    output.insert(
        "$schema".to_string(),
        Value::String(JSON_SCHEMA_DIALECT.to_string()),
    );
    output.insert("title".to_string(), Value::String(title.to_string()));
    output.insert(
        "description".to_string(),
        Value::String(description.to_string()),
    );
    for (key, value) in generated {
        if !matches!(key.as_str(), "$id" | "$schema" | "title" | "description") {
            output.insert(key.clone(), value.clone());
        }
    }
    let schema = Value::Object(output);
    super::compact::check_source(&schema)?;
    Ok(schema)
}

/// Direction of travel for a generated contract.
///
/// A consumer choosing what to send or how to read a reply needs this before it
/// needs anything else, and it cannot be derived from the schema document.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub enum SchemaKind {
    /// A root document callers author and submit.
    Input,
    /// A root document the library emits and callers read.
    Output,
    /// A reusable definition referenced by roots, not submitted on its own.
    Component,
}

impl SchemaKind {
    /// Return the stable snake_case label used in the schema index.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Input => "input",
            Self::Output => "output",
            Self::Component => "component",
        }
    }
}

/// One generated JSON Schema artifact owned by a Rust contract type.
///
/// The registry stores only stable metadata and a monomorphized
/// `schema_for!(T)` function. Existing checked-in JSON is never consulted when
/// generating the document.
#[derive(Clone, Copy)]
pub struct SchemaArtifact {
    /// Path relative to the owning crate's manifest directory.
    pub relative_path: &'static str,
    /// Canonical absolute `$id` for the schema document.
    pub id: &'static str,
    /// Stable human-readable title.
    pub title: &'static str,
    /// Stable contract description.
    pub description: &'static str,
    /// One-line summary for the schema index, or empty to reuse `description`.
    pub summary: &'static str,
    /// Whether callers author this document, read it, or only reference it.
    pub kind: SchemaKind,
    generator: fn(&SchemaArtifact) -> Result<Value>,
    type_name: fn() -> std::borrow::Cow<'static, str>,
    examples: fn() -> Result<Vec<Value>>,
}

impl SchemaArtifact {
    /// Register a schema artifact generated directly from `T`.
    ///
    /// # Arguments
    ///
    /// * `relative_path` - Destination path relative to the owning crate.
    /// * `id` - Canonical absolute JSON Schema identifier.
    /// * `title` - Stable human-readable schema title.
    /// * `description` - Stable description of the persisted contract.
    #[must_use]
    pub const fn new<T: SerdeSchema>(
        relative_path: &'static str,
        id: &'static str,
        title: &'static str,
        description: &'static str,
    ) -> Self {
        Self {
            kind: SchemaKind::Component,
            generator: generate_bidirectional::<T>,
            ..Self::output::<T>(relative_path, id, title, description)
        }
    }

    /// Register an emitted document without exposing a restore path for derived results.
    ///
    /// # Arguments
    ///
    /// * `relative_path` - Destination path relative to the owning crate.
    /// * `id` - Canonical absolute JSON Schema identifier.
    /// * `title` - Stable human-readable schema title.
    /// * `description` - Stable description of the emitted data.
    #[must_use]
    pub const fn output<T: Serialize + JsonSchema>(
        relative_path: &'static str,
        id: &'static str,
        title: &'static str,
        description: &'static str,
    ) -> Self {
        Self {
            relative_path,
            id,
            title,
            description,
            summary: "",
            kind: SchemaKind::Output,
            generator: generate_output::<T>,
            type_name: <T as JsonSchema>::schema_name,
            examples: empty_examples,
        }
    }

    /// Declare this artifact a root document callers author or read.
    ///
    /// Bidirectional registration defaults to [`SchemaKind::Component`].
    /// An output-only registration cannot generate input or component schemas.
    ///
    /// # Arguments
    ///
    /// * `kind` - Direction of travel for this contract.
    #[must_use]
    pub const fn with_kind(mut self, kind: SchemaKind) -> Self {
        self.kind = kind;
        self
    }

    /// Attach a one-line summary for the schema index.
    ///
    /// Titles alone do not distinguish sibling contracts — every one of the
    /// seventy instrument artifacts shares a single generated description — so
    /// the index carries a per-artifact line instead.
    ///
    /// # Arguments
    ///
    /// * `summary` - One sentence stating what this contract governs.
    #[must_use]
    pub const fn with_summary(mut self, summary: &'static str) -> Self {
        self.summary = summary;
        self
    }

    /// Return the index summary, falling back to the contract description.
    #[must_use]
    pub const fn index_summary(&self) -> &'static str {
        if self.summary.is_empty() {
            self.description
        } else {
            self.summary
        }
    }

    /// Attach deterministic examples serialized from Rust values.
    ///
    /// # Arguments
    ///
    /// * `examples` - Function returning stable JSON examples for this
    ///   artifact. It must not read generated output or use time, randomness,
    ///   or environment-dependent values.
    #[must_use]
    pub const fn with_examples(mut self, examples: fn() -> Result<Vec<Value>>) -> Self {
        self.examples = examples;
        self
    }

    /// Return the Rust type name of the root contract type.
    ///
    /// This is the `schemars` schema name of `T`: the same name the type
    /// carries in `$defs` wherever another contract embeds it. Generated host
    /// declarations (the WASM package's TypeScript types) name the root with it,
    /// so a document's type keeps its Rust name rather than its display title.
    #[must_use]
    pub fn type_name(&self) -> std::borrow::Cow<'static, str> {
        (self.type_name)()
    }

    /// Render this artifact exactly as the checked-in file is written.
    ///
    /// Preserve the owner’s local definitions, references, assertions and examples.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Internal`] if the schema or its examples cannot be
    /// built.
    pub fn generate(&self) -> Result<Value> {
        let document = self.capture()?;
        let validator = super::ValidatorCache::new([]).build_validator(&document)?;
        super::validator::check_examples(&document, &validator)?;
        Ok(document)
    }

    pub(super) fn capture(&self) -> Result<Value> {
        self.validate_metadata()?;
        (self.generator)(self)
    }

    pub(super) fn validate_metadata(&self) -> Result<()> {
        validate_relative_path(Path::new(self.relative_path), "schema path")?;
        let uri = jsonschema::Uri::parse(self.id)
            .map_err(|e| Error::Validation(format!("invalid schema ID: {e}")))?;
        let path = uri.path().as_str();
        let parts: Vec<_> = path.split('/').collect();
        if self.title.trim().is_empty()
            || self.description.trim().is_empty()
            || self.index_summary().trim().is_empty()
            || !self.relative_path.starts_with("schemas/")
            || !self.relative_path.ends_with(".schema.json")
            || uri.fragment().is_some()
            || uri.query().is_some()
            || uri.authority().is_none()
            || !path.starts_with("/schemas/")
            || !parts
                .get(3)
                .is_some_and(|v| v.parse::<u32>().is_ok_and(|n| n > 0 && n.to_string() == *v))
            || parts.last().copied() != self.relative_path.rsplit('/').next()
        {
            return Err(Error::Validation(format!(
                "invalid schema metadata for {}",
                self.id
            )));
        }
        validate_relative_path(Path::new(&path[1..]), "schema ID path")
    }
}

pub(super) fn empty_examples() -> Result<Vec<Value>> {
    Ok(Vec::new())
}

/// Serialize one Rust value into the example list of a schema artifact.
///
/// This is the body of most [`SchemaArtifact::with_examples`] functions: build
/// a value through the type's public constructors, then publish its serde
/// form, so the example is a payload the contract itself produced.
///
/// # Arguments
///
/// * `value` - Contract value to publish. Every float in it must be finite:
///   serde renders NaN and infinities as `null`, which no numeric schema
///   accepts. No example is rounded for publication.
///
/// # Errors
///
/// Returns [`Error::Internal`] naming the Rust type if serialization fails.
pub fn example<T: serde::Serialize>(value: &T) -> Result<Vec<Value>> {
    Ok(vec![example_value(value)?])
}

/// Capture one schema example without turning a nonfinite float into null.
///
/// # Arguments
///
/// * `value` - Serializable owner value or reference, preserving explicit wire sentinels.
pub fn example_value<T: serde::Serialize>(value: T) -> Result<Value> {
    serde_json::from_slice(&crate::canonical::to_canonical_bytes(&value)?).map_err(|e| {
        Error::Internal(format!(
            "serialize {} example: {e}",
            std::any::type_name::<T>()
        ))
    })
}

/// Publish a literal JSON payload as an example after a serde round trip.
///
/// For contracts with no convenient public constructor - result rows a pricer
/// would otherwise have to run to produce. Deserializing into `T` proves the
/// payload is one the contract accepts; re-serializing publishes the canonical
/// spelling, with defaulted fields filled in.
///
/// # Arguments
///
/// * `payload` - JSON literal in the serde shape of `T`, with finite numbers
///   and ISO-8601 dates.
///
/// # Errors
///
/// Returns [`Error::Internal`] naming the Rust type if the payload does not
/// deserialize into `T` or the value does not serialize back.
pub fn example_from_json<T: serde::Serialize + serde::de::DeserializeOwned>(
    payload: Value,
) -> Result<Vec<Value>> {
    let value: T = serde_json::from_value(payload).map_err(|error| {
        Error::Internal(format!(
            "deserialize {} schema example: {error}",
            std::any::type_name::<T>()
        ))
    })?;
    example(&value)
}

fn generate_bidirectional<T: SerdeSchema>(artifact: &SchemaArtifact) -> Result<Value> {
    let schema = generate_artifact::<T>(artifact)?;
    if let Some(examples) = schema.get("examples").and_then(Value::as_array) {
        for example in examples {
            serde_json::from_value::<T>(example.clone()).map_err(|e| {
                Error::Validation(format!(
                    "{} example failed typed admission: {e}",
                    artifact.id
                ))
            })?;
        }
    }
    Ok(schema)
}

// The public kind is metadata. Reassigning it cannot supply the missing
// Deserialize bound of an input or a component registration.
fn generate_output<T: Serialize + JsonSchema>(artifact: &SchemaArtifact) -> Result<Value> {
    if artifact.kind != SchemaKind::Output {
        return Err(Error::Internal(format!(
            "output-only schema {} cannot be registered as {}",
            artifact.id,
            artifact.kind.as_str()
        )));
    }
    generate_artifact::<T>(artifact)
}

pub(super) fn generate_artifact<T: Serialize + JsonSchema>(
    artifact: &SchemaArtifact,
) -> Result<Value> {
    let (schema_base, filename) = artifact.id.rsplit_once('/').ok_or_else(|| {
        Error::Internal(format!(
            "schema id must contain a filename: {}",
            artifact.id
        ))
    })?;
    let mut schema = generated_schema::<T>(
        &format!("{schema_base}/"),
        filename,
        artifact.title,
        artifact.description,
    )?;
    let examples = (artifact.examples)()?;
    if !examples.is_empty() {
        schema
            .as_object_mut()
            .ok_or_else(|| Error::Internal("generated schema must be an object".to_string()))?
            .insert("examples".to_string(), Value::Array(examples));
    }
    Ok(schema)
}

/// Find an artifact by exact identifier, path, or complete trailing filename.
///
/// # Arguments
///
/// * `artifacts` - Registry entries to search in their published order.
/// * `selector` - Exact schema `$id`, relative path, or trailing filename.
///   Empty strings and partial filename suffixes do not match.
///
/// # Errors
///
/// Returns `InputError::NotFound` (a not-found error) when no entry matches
/// the selector.
pub fn find_schema_artifact<'a>(
    artifacts: impl IntoIterator<Item = &'a SchemaArtifact>,
    selector: &str,
) -> Result<&'a SchemaArtifact> {
    if selector.trim().is_empty() {
        return Err(Error::Validation(
            "schema selector must not be blank".into(),
        ));
    }
    let mut ids = BTreeSet::new();
    let mut paths = BTreeSet::new();
    let mut selected = None;
    for artifact in artifacts {
        artifact.validate_metadata()?;
        if !ids.insert(artifact.id) || !paths.insert(artifact.relative_path) {
            return Err(Error::Validation(format!(
                "duplicate schema identity: {}",
                artifact.id
            )));
        }
        if (artifact.id == selector
            || artifact.relative_path == selector
            || artifact.relative_path.rsplit('/').next() == Some(selector))
            && selected.replace(artifact).is_some()
        {
            return Err(Error::Validation(format!(
                "ambiguous schema selector {selector:?}"
            )));
        }
    }
    selected.ok_or_else(|| {
        Error::Input(crate::InputError::NotFound {
            id: format!("schema {selector:?} (call index() for published artifacts)"),
        })
    })
}
