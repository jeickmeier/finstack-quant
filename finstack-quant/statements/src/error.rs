//! Error types for the statements crate.
//!
//! Uses a flat `error.rs` layout per the project convention — see
//! `docs/CONVENTIONS_ERROR_NAMING.md` for the module layout and naming rules.

use thiserror::Error;

/// Result type alias for statements operations.
pub type Result<T> = std::result::Result<T, Error>;

/// Comprehensive error type for statements operations.
///
/// # Derive policy
///
/// All Finstack Quant domain error types that may cross FFI boundaries (Python/WASM)
/// derive `Serialize`/`Deserialize`. `PartialEq` is included for ergonomic
/// assertions in tests. Infrastructure errors that wrap opaque driver types
/// may opt out of `Serialize` and `PartialEq`.
#[derive(Debug, Clone, PartialEq, Error, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum Error {
    /// Model building error (e.g., invalid period range, missing periods)
    #[error("Model build error: {0}")]
    Build(String),

    /// Formula parsing error
    #[error("Formula parse error: {0}")]
    FormulaParse(String),

    /// Evaluation error (e.g., circular dependency, undefined node)
    #[error("Evaluation error: {0}")]
    Eval(String),

    /// Node not found in model
    #[error("Node not found: {0}")]
    NodeNotFound(String),

    /// Circular dependency detected
    #[error("Circular dependency detected: {}", .0.join(" → "))]
    CircularDependency(Vec<String>),

    /// Currency mismatch error
    #[error("Currency mismatch: expected {0}, found {1}")]
    CurrencyMismatch(
        finstack_quant_core::currency::Currency,
        finstack_quant_core::currency::Currency,
    ),

    /// Period validation error
    #[error("Period error: {0}")]
    Period(String),

    /// Missing required data
    #[error("Missing required data: {0}")]
    MissingData(String),

    /// Invalid input
    #[error("Invalid input: {0}")]
    InvalidInput(String),

    /// Forecast method error
    #[error("Forecast error: {0}")]
    Forecast(String),

    /// Registry error
    #[error("Registry error: {0}")]
    Registry(String),

    /// Requested registry entry was not found.
    #[error("Registry entry not found: {0}")]
    RegistryNotFound(String),

    /// Capital structure error
    #[error("Capital structure error: {0}")]
    CapitalStructure(String),

    /// Serialization/deserialization error (stored as message string for serde compatibility).
    #[error("Serialization error: {0}")]
    Serde(String),

    /// Core crate error
    #[error(transparent)]
    Core(#[from] finstack_quant_core::Error),
}

/// A failed model load as a statements error.
///
/// A semantic failure is already a typed error and keeps its kind. A decode
/// failure (limits, version, malformed or mis-shaped JSON) becomes
/// [`Error::Serde`] carrying every diagnostic message; callers that need the
/// diagnostic codes and JSON pointers keep the [`ContractError`] instead.
///
/// [`ContractError`]: finstack_quant_core::contract::ContractError
impl From<finstack_quant_core::contract::ContractError> for Error {
    fn from(err: finstack_quant_core::contract::ContractError) -> Self {
        use finstack_quant_core::contract::ContractError;
        match err {
            ContractError::Core(core) => Self::Core(core),
            ContractError::Report(report) if report.truncated() => Self::Serde(report.summary()),
            ContractError::Report(report) => Self::Serde(
                report
                    .get_diagnostics()
                    .iter()
                    .map(|diagnostic| diagnostic.message.as_str())
                    .collect::<Vec<_>>()
                    .join("; "),
            ),
            other => Self::Serde(other.to_string()),
        }
    }
}

impl From<serde_json::Error> for Error {
    fn from(err: serde_json::Error) -> Self {
        Self::Serde(err.to_string())
    }
}

impl Error {
    /// Create a build error with context
    pub fn build(msg: impl Into<String>) -> Self {
        Self::Build(msg.into())
    }

    /// Create an evaluation error with context
    pub fn eval(msg: impl Into<String>) -> Self {
        Self::Eval(msg.into())
    }

    /// Create a formula parse error
    pub fn formula_parse(msg: impl Into<String>) -> Self {
        Self::FormulaParse(msg.into())
    }

    /// Create a period error
    pub fn period(msg: impl Into<String>) -> Self {
        Self::Period(msg.into())
    }

    /// Create a missing data error
    pub fn missing_data(msg: impl Into<String>) -> Self {
        Self::MissingData(msg.into())
    }

    /// Create an invalid input error
    pub fn invalid_input(msg: impl Into<String>) -> Self {
        Self::InvalidInput(msg.into())
    }

    /// Create a registry error with context
    pub fn registry(msg: impl Into<String>) -> Self {
        Self::Registry(msg.into())
    }

    /// Create an error for an absent registry entry.
    pub fn registry_not_found(msg: impl Into<String>) -> Self {
        Self::RegistryNotFound(msg.into())
    }

    /// Create a forecast error with context
    pub fn forecast(msg: impl Into<String>) -> Self {
        Self::Forecast(msg.into())
    }

    /// Create a node not found error
    pub fn node_not_found(node_id: impl Into<String>) -> Self {
        Self::NodeNotFound(node_id.into())
    }

    /// Create a capital structure error
    pub fn capital_structure(msg: impl Into<String>) -> Self {
        Self::CapitalStructure(msg.into())
    }
}

impl Error {
    /// Stable snake_case name of the failure, identical to the variant's
    /// serde tag: the code a load diagnostic carries after `statements/`.
    #[must_use]
    pub fn code(&self) -> &'static str {
        match self {
            Error::Build(_) => "build",
            Error::FormulaParse(_) => "formula_parse",
            Error::Eval(_) => "eval",
            Error::NodeNotFound(_) => "node_not_found",
            Error::CircularDependency(_) => "circular_dependency",
            Error::CurrencyMismatch(..) => "currency_mismatch",
            Error::Period(_) => "period",
            Error::MissingData(_) => "missing_data",
            Error::InvalidInput(_) => "invalid_input",
            Error::Forecast(_) => "forecast",
            Error::Registry(_) => "registry",
            Error::RegistryNotFound(_) => "registry_not_found",
            Error::CapitalStructure(_) => "capital_structure",
            Error::Serde(_) => "serde",
            Error::Core(_) => "core",
        }
    }
}

impl Error {
    /// Classify this error for host-language exception mapping.
    ///
    /// | Kind | Variants |
    /// |------|----------|
    /// | [`ErrorKind::NotFound`] | `NodeNotFound`, `MissingData`, `RegistryNotFound` |
    /// | [`ErrorKind::Computation`] | `CircularDependency`, `CapitalStructure` |
    /// | [`ErrorKind::Validation`] | `Build`, `FormulaParse`, `Eval`, `CurrencyMismatch`, `Period`, `InvalidInput`, `Forecast`, `Registry`, `Serde` |
    ///
    /// `Core` keeps its own kind. `Eval` is validation because it almost
    /// always reports a malformed formula (unknown identifier, wrong argument
    /// count, missing reference) rather than a numerical failure.
    ///
    /// [`ErrorKind::NotFound`]: finstack_quant_core::ErrorKind::NotFound
    /// [`ErrorKind::Computation`]: finstack_quant_core::ErrorKind::Computation
    /// [`ErrorKind::Validation`]: finstack_quant_core::ErrorKind::Validation
    #[must_use]
    pub fn kind(&self) -> finstack_quant_core::ErrorKind {
        use finstack_quant_core::ErrorKind;
        match self {
            Error::Core(core) => core.kind(),
            Error::NodeNotFound(_) | Error::MissingData(_) | Error::RegistryNotFound(_) => {
                ErrorKind::NotFound
            }
            Error::CircularDependency(_) | Error::CapitalStructure(_) => ErrorKind::Computation,
            Error::Build(_)
            | Error::FormulaParse(_)
            | Error::Eval(_)
            | Error::CurrencyMismatch(..)
            | Error::Period(_)
            | Error::InvalidInput(_)
            | Error::Forecast(_)
            | Error::Registry(_)
            | Error::Serde(_) => ErrorKind::Validation,
        }
    }
}

impl From<Error> for finstack_quant_core::Error {
    /// Fold a statements error into the core taxonomy, keeping [`Error::kind`]:
    /// lookup misses become `InputError::NotFound`, a dependency cycle becomes
    /// core `CircularDependency`, capital-structure failures become
    /// `Internal`, and the rest validation errors with the full message.
    fn from(err: Error) -> Self {
        use finstack_quant_core::InputError;
        match err {
            Error::Core(core) => core,
            Error::CurrencyMismatch(expected, actual) => {
                finstack_quant_core::Error::CurrencyMismatch { expected, actual }
            }
            Error::CircularDependency(path) => {
                finstack_quant_core::Error::CircularDependency { path }
            }
            other @ (Error::NodeNotFound(_)
            | Error::MissingData(_)
            | Error::RegistryNotFound(_)) => {
                finstack_quant_core::Error::Input(InputError::NotFound {
                    id: other.to_string(),
                })
            }
            other @ Error::CapitalStructure(_) => {
                finstack_quant_core::Error::Internal(other.to_string())
            }
            other => finstack_quant_core::Error::Validation(other.to_string()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Error;

    #[test]
    fn converts_statements_errors_to_core_error() {
        let core: finstack_quant_core::Error = Error::invalid_input("bad assumptions").into();
        assert!(matches!(core, finstack_quant_core::Error::Validation(_)));
    }

    #[test]
    fn kind_is_preserved_by_the_core_fold() {
        use finstack_quant_core::ErrorKind;
        let cases = [
            (Error::NodeNotFound("revenue".into()), ErrorKind::NotFound),
            (Error::MissingData("2025Q1".into()), ErrorKind::NotFound),
            (
                Error::RegistryNotFound("fin.margin".into()),
                ErrorKind::NotFound,
            ),
            (
                Error::CircularDependency(vec!["a".into(), "b".into()]),
                ErrorKind::Computation,
            ),
            (
                Error::CapitalStructure("no tranche".into()),
                ErrorKind::Computation,
            ),
            (
                Error::Eval("unknown identifier".into()),
                ErrorKind::Validation,
            ),
            (Error::Build("no periods".into()), ErrorKind::Validation),
            (Error::FormulaParse("bad".into()), ErrorKind::Validation),
            (Error::Period("bad".into()), ErrorKind::Validation),
            (Error::InvalidInput("bad".into()), ErrorKind::Validation),
            (Error::Forecast("bad".into()), ErrorKind::Validation),
            (Error::Registry("bad".into()), ErrorKind::Validation),
            (Error::Serde("bad".into()), ErrorKind::Validation),
            (
                Error::CurrencyMismatch(
                    finstack_quant_core::currency::Currency::USD,
                    finstack_quant_core::currency::Currency::EUR,
                ),
                ErrorKind::Validation,
            ),
        ];
        for (error, kind) in cases {
            assert_eq!(error.kind(), kind, "{error}");
            let core = finstack_quant_core::Error::from(error);
            assert_eq!(core.kind(), kind, "{core}");
        }
    }
}
