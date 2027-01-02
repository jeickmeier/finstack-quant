//! Errors emitted by the scenarios crate.

use thiserror::Error;

/// Result alias used across the crate.
pub type Result<T> = std::result::Result<T, Error>;

/// Errors that can occur during scenario execution.
///
/// # Examples
/// ```rust
/// use finstack_quant_scenarios::Error;
///
/// fn classify(err: Error) -> &'static str {
///     match err {
///         Error::MarketDataNotFound { .. } => "market",
///         Error::NodeNotFound { .. } => "statements",
///         _ => "other",
///     }
/// }
///
/// assert_eq!(classify(Error::NodeNotFound { node_id: "Revenue".into() }), "statements");
/// ```
#[derive(Debug, Clone, PartialEq, Error, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum Error {
    /// Market data element not found.
    #[error("Market data not found: {id}")]
    MarketDataNotFound {
        /// Identifier of the missing market data element.
        id: String,
    },

    /// Statement/model node not found (matches [`finstack_quant_statements::Error::NodeNotFound`] wording).
    #[error("Node not found: {node_id}")]
    NodeNotFound {
        /// Identifier of the missing statement node.
        node_id: String,
    },

    /// A statement operation was requested without a statement model in the execution context.
    #[error("Statement model required for scenario operation '{operation}'")]
    MissingStatementModel {
        /// Scenario operation that needs a statement model.
        operation: String,
    },

    /// Core library error.
    #[error(transparent)]
    Core(#[from] finstack_quant_core::Error),

    /// An endpoint accumulation cannot be represented on the requested quote basis.
    #[error("Rate binding {node_id} on {curve_id}: {source}")]
    RateBinding {
        /// Exact statement node receiving the quote.
        node_id: String,
        /// Elected discount or projection evaluator.
        curve_id: String,
        /// Core conversion error preserving validation versus computation.
        source: finstack_quant_core::Error,
    },

    /// Statements library error.
    #[error(transparent)]
    Statements(#[from] finstack_quant_statements::Error),

    /// A type or metadata selector matched no inventory occurrence.
    #[error("No instruments matched {selector}")]
    NoInstrumentMatch {
        /// Exact type set or metadata predicates.
        selector: String,
    },

    /// An occurrence matched but cannot consume the requested override.
    #[error(
        "Instrument '{instrument_id}' ({inst_type}) does not support a {shock_kind} shock on its selected pricing route"
    )]
    UnsupportedInstrumentShock {
        /// Canonical instrument type.
        inst_type: finstack_quant_valuations::pricer::InstrumentType,
        /// Exact selected instrument identifier.
        instrument_id: String,
        /// Price or spread operation.
        shock_kind: String,
    },

    /// Missing, mismatched or non-reproducible immutable scenario inputs.
    #[error("Scenario replay failed: {0}")]
    Replay(String),

    /// General validation error.
    #[error("Validation error: {0}")]
    Validation(String),

    /// Internal error.
    #[error("Internal error: {0}")]
    Internal(String),

    /// Invalid tenor string.
    #[error("Invalid tenor string: {0}")]
    InvalidTenor(String),

    /// Tenor not found in curve.
    #[error("Tenor not found in curve: {tenor} in {curve_id}")]
    TenorNotFound {
        /// Tenor string that was not found.
        tenor: String,
        /// Identifier of the curve.
        curve_id: String,
    },

    /// Invalid time period.
    #[error("Invalid time period: {0}")]
    InvalidPeriod(String),

    /// Unknown built-in scenario template identifier.
    #[error("Unknown template: '{template_id}'")]
    TemplateNotFound {
        /// Identifier of the missing template.
        template_id: String,
    },

    /// Unknown component identifier within a registered scenario template.
    #[error("Unknown component '{component_id}' in template '{template_id}'")]
    TemplateComponentNotFound {
        /// Identifier of the parent template.
        template_id: String,
        /// Identifier of the missing component.
        component_id: String,
    },
}

impl Error {
    /// Classify this error for host-language exception mapping; agrees with
    /// the `From<Error> for finstack_quant_core::Error` fold.
    ///
    /// Wrapped `Core` and `Statements` errors keep their own kind.
    /// `MarketDataNotFound`, `NodeNotFound`, `TenorNotFound`,
    /// `TemplateNotFound`, and `TemplateComponentNotFound` are not-found
    /// errors, `Internal` a computation error, and every other variant a
    /// validation error.
    #[must_use]
    pub fn kind(&self) -> finstack_quant_core::ErrorKind {
        use finstack_quant_core::ErrorKind;
        match self {
            Error::Core(error) | Error::RateBinding { source: error, .. } => error.kind(),
            Error::Statements(error) => error.kind(),
            Error::MarketDataNotFound { .. }
            | Error::NodeNotFound { .. }
            | Error::TenorNotFound { .. }
            | Error::TemplateNotFound { .. }
            | Error::TemplateComponentNotFound { .. } => ErrorKind::NotFound,
            Error::Internal(_) => ErrorKind::Computation,
            Error::MissingStatementModel { .. }
            | Error::NoInstrumentMatch { .. }
            | Error::UnsupportedInstrumentShock { .. }
            | Error::Replay(_)
            | Error::Validation(_)
            | Error::InvalidTenor(_)
            | Error::InvalidPeriod(_) => ErrorKind::Validation,
        }
    }
}

impl From<Error> for finstack_quant_core::Error {
    /// Lookup misses (`MarketDataNotFound`, `NodeNotFound`, `TenorNotFound`,
    /// `TemplateNotFound`, `TemplateComponentNotFound`) map to core's
    /// `InputError::NotFound` so they keep `ErrorKind::NotFound` (and therefore
    /// `KeyError` in Python); `Internal` stays `Internal`; everything else
    /// becomes a validation error.
    fn from(err: Error) -> Self {
        use finstack_quant_core::InputError;
        match err {
            Error::Core(core) | Error::RateBinding { source: core, .. } => core,
            Error::Statements(statements) => statements.into(),
            Error::Internal(message) => finstack_quant_core::Error::Internal(message),
            Error::MarketDataNotFound { id } => {
                finstack_quant_core::Error::Input(InputError::NotFound { id })
            }
            Error::NodeNotFound { node_id } => {
                finstack_quant_core::Error::Input(InputError::NotFound { id: node_id })
            }
            Error::TenorNotFound { tenor, curve_id } => {
                finstack_quant_core::Error::Input(InputError::NotFound {
                    id: format!("{tenor} in {curve_id}"),
                })
            }
            Error::TemplateNotFound { template_id } => {
                finstack_quant_core::Error::Input(InputError::NotFound { id: template_id })
            }
            Error::TemplateComponentNotFound {
                template_id,
                component_id,
            } => finstack_quant_core::Error::Input(InputError::NotFound {
                id: format!("{template_id}/{component_id}"),
            }),
            other => finstack_quant_core::Error::Validation(other.to_string()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Error;

    #[test]
    fn converts_scenarios_errors_to_core_error() {
        let core: finstack_quant_core::Error = Error::InvalidPeriod("1X".into()).into();
        assert!(matches!(core, finstack_quant_core::Error::Validation(_)));
    }

    #[test]
    fn lookup_misses_keep_not_found_kind() {
        use finstack_quant_core::ErrorKind;
        for err in [
            Error::MarketDataNotFound {
                id: "USD-OIS".into(),
            },
            Error::NodeNotFound {
                node_id: "Revenue".into(),
            },
            Error::TenorNotFound {
                tenor: "7Y".into(),
                curve_id: "USD-OIS".into(),
            },
            Error::TemplateNotFound {
                template_id: "missing".into(),
            },
            Error::TemplateComponentNotFound {
                template_id: "gfc_2008".into(),
                component_id: "missing".into(),
            },
        ] {
            let core: finstack_quant_core::Error = err.into();
            assert_eq!(core.kind(), ErrorKind::NotFound, "{core}");
        }
        let internal: finstack_quant_core::Error = Error::Internal("boom".to_string()).into();
        assert!(matches!(internal, finstack_quant_core::Error::Internal(_)));
    }
}
