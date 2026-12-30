//! Structured, bounded diagnostics for persisted artifact loading.

use serde::{Deserialize, Serialize};

use super::LoadLimits;

/// Stage of persisted artifact loading that produced a diagnostic.
#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum LoadPhase {
    /// Source bytes were parsed into a JSON document.
    Parse,
    /// Contract identity and version policy were checked.
    Version,
    /// Document shape and required fields were checked.
    Structure,
    /// Domain invariants and references were checked.
    Semantic,
    /// A content digest was calculated or checked.
    Hash,
    /// Runtime domain objects were built from the validated payload.
    Build,
}

/// Severity assigned to a persisted artifact diagnostic.
#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Severity {
    /// A finding that prevents successful loading.
    Error,
    /// A recoverable finding that callers should inspect.
    Warning,
}

/// One structured finding produced while loading a persisted artifact.
///
/// Field names and enum representations are a persisted JSON contract. Unknown
/// fields are rejected during deserialization.
#[non_exhaustive]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Diagnostic {
    /// Stable machine-readable code, such as `"contract/version-unsupported"`.
    pub code: String,
    /// Loading stage that produced the finding.
    pub phase: LoadPhase,
    /// Whether the finding is fatal or recoverable.
    pub severity: Severity,
    /// JSON Pointer locating the finding in the source document, when known.
    #[serde(
        default,
        deserialize_with = "read_pointer",
        serialize_with = "write_pointer"
    )]
    pub pointer: Option<String>,
    /// Human-readable explanation with source details such as parse line and column.
    pub message: String,
    /// Stable persisted contract identifier, when the finding is contract-specific.
    pub contract: Option<String>,
    /// Version expected by the loader, when version context is available.
    #[serde(
        default,
        deserialize_with = "read_version",
        serialize_with = "write_version"
    )]
    pub expected_version: Option<u32>,
    /// Version found in the payload, when one was present.
    pub actual_version: Option<u32>,
    /// Canonical artifact digest, including its algorithm prefix, when available.
    pub artifact_hash: Option<String>,
    /// Storage revision identifier associated with the artifact, when available.
    pub revision_id: Option<String>,
    /// Instrument identifier associated with the finding, when available.
    pub instrument_id: Option<String>,
    /// Portfolio-position identifier associated with the finding, when available.
    pub position_id: Option<String>,
}

fn check_pointer(value: &Option<String>) -> Result<(), &'static str> {
    if let Some(text) = value {
        if !text.is_empty() && !text.starts_with('/') {
            return Err("JSON Pointer must be empty or start with '/'");
        }
        let mut chars = text.chars();
        while let Some(ch) = chars.next() {
            if ch == '~' && !matches!(chars.next(), Some('0' | '1')) {
                return Err("invalid JSON Pointer escape");
            }
        }
    }
    Ok(())
}

fn read_pointer<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<String>, D::Error> {
    let value = Option::<String>::deserialize(d)?;
    check_pointer(&value).map_err(serde::de::Error::custom)?;
    Ok(value)
}

fn write_pointer<S: serde::Serializer>(value: &Option<String>, s: S) -> Result<S::Ok, S::Error> {
    check_pointer(value).map_err(serde::ser::Error::custom)?;
    value.serialize(s)
}

fn read_version<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<u32>, D::Error> {
    Option::<std::num::NonZeroU32>::deserialize(d).map(|v| v.map(std::num::NonZeroU32::get))
}

fn write_version<S: serde::Serializer>(value: &Option<u32>, s: S) -> Result<S::Ok, S::Error> {
    if *value == Some(0) {
        return Err(serde::ser::Error::custom(
            "expected version must be positive",
        ));
    }
    value.serialize(s)
}

impl Diagnostic {
    /// Create a diagnostic with no optional context fields.
    ///
    /// # Arguments
    ///
    /// * `code` - Stable machine-readable code used by callers to classify the
    ///   finding, such as `"contract/version-unsupported"`.
    /// * `phase` - Loading stage that produced the finding.
    /// * `severity` - Whether the finding prevents loading or is recoverable.
    /// * `message` - Human-readable explanation suitable for logs and reports.
    pub fn new(
        code: impl Into<String>,
        phase: LoadPhase,
        severity: Severity,
        message: impl Into<String>,
    ) -> Self {
        Self {
            code: code.into(),
            phase,
            severity,
            pointer: None,
            message: message.into(),
            contract: None,
            expected_version: None,
            actual_version: None,
            artifact_hash: None,
            revision_id: None,
            instrument_id: None,
            position_id: None,
        }
    }

    /// Create a fatal parse diagnostic that preserves JSON source location.
    ///
    /// The message records the originating `serde_json` error's one-based line
    /// and column. The diagnostic uses the stable code `"contract/parse-error"`
    /// and the [`LoadPhase::Parse`] phase.
    ///
    /// # Arguments
    ///
    /// * `error` - Originating JSON parser error whose message, line, and column
    ///   identify the malformed source.
    /// * `pointer` - Optional JSON Pointer associated with the parse context;
    ///   use `None` when parsing failed before a path could be identified.
    pub fn from_parse_error(error: &serde_json::Error, pointer: Option<String>) -> Self {
        Self::new(
            "contract/parse-error",
            LoadPhase::Parse,
            Severity::Error,
            format!(
                "JSON parse error at line {}, column {}: {error}",
                error.line(),
                error.column()
            ),
        )
        .with_optional_pointer(pointer)
    }

    /// Attach a JSON Pointer into the source document.
    ///
    /// # Arguments
    ///
    /// * `pointer` - RFC 6901 JSON Pointer locating the finding.
    #[must_use]
    pub fn with_pointer(mut self, pointer: impl Into<String>) -> Self {
        self.pointer = Some(pointer.into());
        self
    }

    /// Attach the persisted contract identifier.
    ///
    /// # Arguments
    ///
    /// * `contract` - Stable contract identifier, without a version suffix.
    #[must_use]
    pub fn with_contract(mut self, contract: impl Into<String>) -> Self {
        self.contract = Some(contract.into());
        self
    }

    /// Attach the contract version expected by the loader.
    ///
    /// # Arguments
    ///
    /// * `expected_version` - Positive schema version required or preferred by
    ///   the loading operation.
    #[must_use]
    pub fn with_expected_version(mut self, expected_version: u32) -> Self {
        self.expected_version = Some(expected_version);
        self
    }

    /// Attach the contract version found in the payload.
    ///
    /// # Arguments
    ///
    /// * `actual_version` - Schema version read from the persisted payload.
    #[must_use]
    pub fn with_actual_version(mut self, actual_version: u32) -> Self {
        self.actual_version = Some(actual_version);
        self
    }

    /// Attach the canonical artifact digest.
    ///
    /// # Arguments
    ///
    /// * `artifact_hash` - Digest including its algorithm prefix, such as
    ///   `"sha256:<64-hex>"`.
    #[must_use]
    pub fn with_artifact_hash(mut self, artifact_hash: impl Into<String>) -> Self {
        self.artifact_hash = Some(artifact_hash.into());
        self
    }

    /// Attach the storage revision identifier.
    ///
    /// # Arguments
    ///
    /// * `revision_id` - Revision identifier assigned by the persistence layer.
    #[must_use]
    pub fn with_revision_id(mut self, revision_id: impl Into<String>) -> Self {
        self.revision_id = Some(revision_id.into());
        self
    }

    /// Attach the instrument identifier associated with the finding.
    ///
    /// # Arguments
    ///
    /// * `instrument_id` - Stable instrument identifier from the source
    ///   artifact.
    #[must_use]
    pub fn with_instrument_id(mut self, instrument_id: impl Into<String>) -> Self {
        self.instrument_id = Some(instrument_id.into());
        self
    }

    /// Attach the portfolio-position identifier associated with the finding.
    ///
    /// # Arguments
    ///
    /// * `position_id` - Stable position identifier from the source artifact.
    #[must_use]
    pub fn with_position_id(mut self, position_id: impl Into<String>) -> Self {
        self.position_id = Some(position_id.into());
        self
    }

    fn with_optional_pointer(mut self, pointer: Option<String>) -> Self {
        self.pointer = pointer;
        self
    }
}

/// A fixed-cap log. Severity and omission are independent of the retained entries.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ValidationReport {
    /// Maximum number of findings retained in encounter order.
    #[serde(with = "crate::wire::count")]
    #[schemars(with = "u32")]
    max_diagnostics: usize,
    /// True if any finding, including omitted detail, was fatal.
    has_errors: bool,
    /// True if any finding was omitted.
    truncated: bool,
    /// Retained findings in encounter order.
    diagnostics: Vec<Diagnostic>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct StoredReport<D = Vec<Diagnostic>> {
    #[serde(with = "crate::wire::count")]
    max_diagnostics: usize,
    has_errors: bool,
    truncated: bool,
    diagnostics: D,
}

struct DefaultDiagnostics(Vec<Diagnostic>);

impl<'de> Deserialize<'de> for DefaultDiagnostics {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Retained;
        impl<'de> serde::de::Visitor<'de> for Retained {
            type Value = DefaultDiagnostics;
            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("diagnostics within the default retention limit")
            }
            fn visit_seq<A: serde::de::SeqAccess<'de>>(
                self,
                mut seq: A,
            ) -> Result<Self::Value, A::Error> {
                let mut items = Vec::new();
                let limit = LoadLimits::default().max_diagnostics;
                while let Some(item) = seq.next_element()? {
                    if items.len() == limit {
                        return Err(serde::de::Error::custom("diagnostic limit exceeded"));
                    }
                    items.push(item);
                }
                Ok(DefaultDiagnostics(items))
            }
        }
        deserializer.deserialize_seq(Retained)
    }
}

impl StoredReport {
    fn restore(self, limit: usize) -> Result<ValidationReport, &'static str> {
        if self.max_diagnostics > limit || self.diagnostics.len() > self.max_diagnostics {
            return Err("validation report exceeds diagnostic limit");
        }
        let fatal = self
            .diagnostics
            .iter()
            .any(|d| d.severity == Severity::Error);
        if fatal != self.has_errors && (fatal || !self.truncated) {
            return Err("validation report contradicts retained severities");
        }
        Ok(ValidationReport {
            max_diagnostics: self.max_diagnostics,
            has_errors: self.has_errors,
            truncated: self.truncated,
            diagnostics: self.diagnostics,
        })
    }
}

impl<'de> Deserialize<'de> for ValidationReport {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let raw = StoredReport::<DefaultDiagnostics>::deserialize(deserializer)?;
        StoredReport {
            max_diagnostics: raw.max_diagnostics,
            truncated: raw.truncated,
            has_errors: raw.has_errors,
            diagnostics: raw.diagnostics.0,
        }
        .restore(LoadLimits::default().max_diagnostics)
        .map_err(serde::de::Error::custom)
    }
}

impl Default for ValidationReport {
    fn default() -> Self {
        Self::new(&LoadLimits::default())
    }
}

impl ValidationReport {
    /// Start an empty report with a fixed retention policy.
    ///
    /// # Arguments
    ///
    /// * `limits` - Uses only the diagnostic retention count. Zero records status only.
    #[must_use]
    pub fn new(limits: &LoadLimits) -> Self {
        Self {
            max_diagnostics: limits.max_diagnostics,
            has_errors: false,
            truncated: false,
            diagnostics: Vec::new(),
        }
    }

    /// Restore a report without rebinding its retention cap.
    ///
    /// # Arguments
    ///
    /// * `bytes` - Complete persisted JSON report including its original cap and status.
    /// * `limits` - Enclosing byte, nesting and diagnostic limits. The stored cap must fit.
    pub fn from_slice(bytes: &[u8], limits: &LoadLimits) -> Result<Self, ContractError> {
        super::check_json_collections(
            bytes,
            limits,
            &[("/diagnostics", "diagnostics", limits.max_diagnostics)],
        )?;
        let raw: StoredReport = serde_json::from_slice(bytes).map_err(|error| {
            let mut report = ValidationReport::new(limits);
            report.push(Diagnostic::new(
                "contract/structure-invalid",
                LoadPhase::Structure,
                Severity::Error,
                error.to_string(),
            ));
            report.into_error()
        })?;
        if raw.max_diagnostics > limits.max_diagnostics {
            return Err(ContractError::LimitExceeded {
                what: "diagnostics",
                found: raw.max_diagnostics,
                limit: limits.max_diagnostics,
            });
        }
        raw.restore(limits.max_diagnostics)
            .map_err(|msg| crate::Error::Validation(msg.into()).into())
    }

    /// Return the immutable retention limit.
    #[must_use]
    pub fn get_max_diagnostics(&self) -> usize {
        self.max_diagnostics
    }

    /// Return the retained prefix, including warnings.
    #[must_use]
    pub fn get_diagnostics(&self) -> &[Diagnostic] {
        &self.diagnostics
    }

    /// Whether any finding was omitted, including in nested reports.
    #[must_use]
    pub fn truncated(&self) -> bool {
        self.truncated
    }

    /// Whether any finding was fatal, even when no details are retained.
    #[must_use]
    pub fn has_errors(&self) -> bool {
        self.has_errors
    }

    /// Record severity before retaining detail within the fixed limit.
    ///
    /// # Arguments
    ///
    /// * `diagnostic` - Next finding in producer encounter order.
    pub fn push(&mut self, diagnostic: Diagnostic) {
        self.has_errors |= diagnostic.severity == Severity::Error;
        if self.diagnostics.len() < self.max_diagnostics {
            self.diagnostics.push(diagnostic);
        } else {
            self.truncated = true;
        }
    }

    /// Append a child report, including fatal and truncation state even if it retained nothing.
    ///
    /// # Arguments
    ///
    /// * `child` - Owned report from the nested document.
    /// * `path` - Unescaped object keys or array indices locating the child in the parent.
    pub fn merge(&mut self, child: Self, path: &[&str]) {
        self.has_errors |= child.has_errors;
        self.truncated |= child.truncated;
        let mut prefix = String::new();
        for key in path {
            super::load::append_json_pointer_segment(&mut prefix, key);
        }
        for mut d in child.diagnostics {
            if !path.is_empty() {
                d.pointer = Some(format!(
                    "{prefix}{}",
                    d.pointer.as_deref().unwrap_or_default()
                ));
            }
            self.push(d);
        }
    }

    /// Convert a fatal report to a contract failure. Nonfatal input signals a caller bug.
    #[must_use]
    pub fn into_error(self) -> ContractError {
        if self.has_errors {
            ContractError::Report(FailedReport(Box::new(self)))
        } else {
            ContractError::Core(crate::Error::Internal(
                "nonfatal report supplied as failure".into(),
            ))
        }
    }

    /// Summarize retained errors and explicitly indicate omitted detail.
    #[must_use]
    pub fn summary(&self) -> String {
        let mut errors = self
            .diagnostics
            .iter()
            .filter(|d| d.severity == Severity::Error);
        let count = errors.clone().count();
        let mut text = if !self.has_errors {
            "validation passed".to_owned()
        } else if self.truncated {
            format!("validation failed with {count} retained error(s)")
        } else {
            format!("validation failed with {count} error(s)")
        };
        if self.truncated {
            text.push_str(" (additional diagnostics omitted)");
        }
        if let Some(first) = errors.next() {
            text.push_str(": ");
            text.push_str(&first.message);
        }
        text
    }
}

/// Read-only report guaranteed to carry a fatal finding.
#[derive(Debug)]
pub struct FailedReport(Box<ValidationReport>);

impl std::ops::Deref for FailedReport {
    type Target = ValidationReport;
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl AsRef<ValidationReport> for FailedReport {
    fn as_ref(&self) -> &ValidationReport {
        &self.0
    }
}

impl FailedReport {
    /// Recover the owned report for nested merges or domain error conversion.
    #[must_use]
    pub fn into_report(self) -> Box<ValidationReport> {
        self.0
    }
}

/// Failure produced while parsing, validating, or materializing a persisted contract.
#[non_exhaustive]
#[derive(thiserror::Error, Debug)]
pub enum ContractError {
    /// Payload version is zero or outside the descriptor's supported range.
    #[error("unsupported contract version: found {found}, supported {min}..={max} for {contract}")]
    UnsupportedVersion {
        /// Stable contract identifier.
        contract: String,
        /// Unsupported version found in the payload.
        found: u32,
        /// Lowest supported version.
        min: u32,
        /// Highest supported version.
        max: u32,
    },
    /// A strict contract payload omitted its version marker.
    #[error("missing contract version for {contract}; strict loading requires an explicit version")]
    MissingVersion {
        /// Stable contract identifier whose version was missing.
        contract: String,
    },
    /// A schema marker was missing, malformed, or named another contract.
    #[error("malformed contract schema string {value:?}; expected \"{expected}/<version>\"")]
    MalformedSchema {
        /// Rejected schema marker.
        value: String,
        /// Stable contract identifier expected before the version suffix.
        expected: String,
    },
    /// A configured resource bound was exceeded.
    #[error("input exceeds limit: {what} {found} > {limit}")]
    LimitExceeded {
        /// Resource whose bound was exceeded.
        what: &'static str,
        /// Observed resource count or size.
        found: usize,
        /// Configured maximum count or size.
        limit: usize,
    },
    /// Structured validation produced one or more fatal findings.
    #[error("{}", .0.summary())]
    Report(FailedReport),
    /// A core-domain operation failed while processing the contract.
    #[error(transparent)]
    Core(#[from] crate::Error),
}

impl ContractError {
    /// Host exception category, preserving the cause of a failed core operation.
    #[must_use]
    pub fn kind(&self) -> crate::ErrorKind {
        match self {
            Self::UnsupportedVersion { .. }
            | Self::MissingVersion { .. }
            | Self::MalformedSchema { .. }
            | Self::LimitExceeded { .. }
            | Self::Report(_) => crate::ErrorKind::Validation,
            Self::Core(error) => error.kind(),
        }
    }

    /// Stable contract diagnostic code. Wrapped domain failures carry no contract code.
    #[must_use]
    pub fn code(&self) -> Option<&'static str> {
        match self {
            Self::UnsupportedVersion { .. } => Some("unsupported_version"),
            Self::MissingVersion { .. } => Some("missing_version"),
            Self::MalformedSchema { .. } => Some("malformed_schema"),
            Self::LimitExceeded { .. } => Some("limit_exceeded"),
            Self::Report(_) => Some("report"),
            Self::Core(_) => None,
        }
    }
}
