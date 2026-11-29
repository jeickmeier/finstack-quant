//! Centralized error mapping from Rust crate errors to Python exceptions.
//!
//! All binding callers should route error conversions through [`core_to_py`]
//! (for `finstack_quant_core::Error`), the other kind-aware mappers for typed
//! domain errors, or [`display_to_py`] (only for kind-less parse/serde errors,
//! see [`KindlessError`]). Avoid inline `PyValueError::new_err(e.to_string())` patterns —
//! they bypass this module and break the error-chain-preservation contract
//! the helpers below provide.
//!
//! # Exception hierarchy
//!
//! [`FinstackError`] is the common base for the library's named exceptions, so
//! `except FinstackError` catches each named library exception.
//!
//! ```text
//! ValueError
//! └── FinstackError
//!     ├── AnalyticsError
//!     ├── CalibrationEnvelopeError
//!     ├── CholeskyError
//!     ├── PortfolioError
//!     └── ContractValidationError
//!         ├── UnsupportedContractVersionError
//!         ├── MissingContractVersionError
//!         ├── MalformedContractSchemaError
//!         └── ContractLimitExceededError
//! ```
//!
//! # Exception class from the Rust error kind
//!
//! Every typed Rust error reports a Rust-owned
//! [`ErrorKind`](finstack_quant_core::ErrorKind), and [`kind_to_py`]
//! turns it into the builtin class: `NotFound` → `KeyError`, `Validation` →
//! `ValueError`, `Computation` → `RuntimeError`. A domain subclass is raised
//! for analytics and portfolio validation failures. Their lookup and compute
//! failures raise `KeyError` and `RuntimeError`. Calibration envelope failures
//! use `CalibrationEnvelopeError` for all execution stages and expose the
//! calibration-specific category as `kind` in both bindings.

use finstack_quant_calibration::api::engine::ExecuteError;
use finstack_quant_calibration::api::errors::EnvelopeError;
use finstack_quant_core::format_chain;
use pyo3::exceptions::{PyIndexError, PyKeyError, PyRuntimeError, PyTypeError, PyValueError};
use pyo3::prelude::*;

pyo3::create_exception!(
    finstack_quant.core,
    FinstackError,
    PyValueError,
    crate::bindings::pydoc::pydoc!("finstack_quant.core", "FinstackError")
);

pyo3::create_exception!(
    finstack_quant.calibration,
    CalibrationEnvelopeError,
    FinstackError,
    crate::bindings::pydoc::pydoc!(
        "finstack_quant.calibration._execute",
        "CalibrationEnvelopeError"
    )
);

/// Attach the structured Rust execution-error payload to `CalibrationEnvelopeError`.
pub(crate) fn calibration_execute_to_py(py: Python<'_>, err: ExecuteError) -> PyErr {
    let details = err.details();
    let details_json = details.to_json();
    let exc = CalibrationEnvelopeError::new_err(details.cause.clone());
    let value = exc.value(py);
    use crate::bindings::json_bridge::serde_to_py;
    let converted = serde_to_py(py, &details.diagnostics).and_then(|diagnostics| {
        let solver = details
            .solver_diagnostics
            .as_ref()
            .map(|solver| serde_to_py(py, solver))
            .transpose()?;
        Ok((diagnostics, solver))
    });
    let (diagnostics, solver_diagnostics) = match converted {
        Ok(converted) => converted,
        Err(convert_err) => {
            return runtime_error(format!(
                "failed to convert calibration diagnostics ({}): underlying calibration error: {}",
                convert_err.value(py),
                details.cause
            ));
        }
    };
    let attrs: [(&str, PyResult<()>); 6] = [
        ("kind", value.setattr("kind", details.category)),
        ("stage", value.setattr("stage", details.stage.as_str())),
        ("details", value.setattr("details", details_json)),
        ("step_id", value.setattr("step_id", details.step_id)),
        (
            "solver_diagnostics",
            value.setattr("solver_diagnostics", solver_diagnostics),
        ),
        ("diagnostics", value.setattr("diagnostics", diagnostics)),
    ];
    for (name, result) in attrs {
        if let Err(setattr_err) = result {
            return runtime_error(format!(
                "failed to attach '{name}' attribute to CalibrationEnvelopeError \
                 ({}): underlying calibration error: {}",
                setattr_err.value(py),
                details.cause
            ));
        }
    }
    exc
}

/// Map an envelope-level error into `CalibrationEnvelopeError`.
pub(crate) fn calibration_envelope_to_py(py: Python<'_>, err: EnvelopeError) -> PyErr {
    calibration_execute_to_py(py, ExecuteError::from(err))
}

pyo3::create_exception!(
    finstack_quant.analytics,
    AnalyticsError,
    FinstackError,
    crate::bindings::pydoc::pydoc!("finstack_quant.analytics", "AnalyticsError")
);

pyo3::create_exception!(
    finstack_quant.portfolio,
    PortfolioError,
    FinstackError,
    crate::bindings::pydoc::pydoc!("finstack_quant.portfolio", "PortfolioError")
);

pyo3::create_exception!(
    finstack_quant.portfolio,
    ContractValidationError,
    FinstackError,
    crate::bindings::pydoc::pydoc!("finstack_quant.portfolio", "ContractValidationError")
);

pyo3::create_exception!(
    finstack_quant.portfolio,
    UnsupportedContractVersionError,
    ContractValidationError,
    crate::bindings::pydoc::pydoc!(
        "finstack_quant.portfolio",
        "UnsupportedContractVersionError"
    )
);

pyo3::create_exception!(
    finstack_quant.portfolio,
    MissingContractVersionError,
    ContractValidationError,
    crate::bindings::pydoc::pydoc!("finstack_quant.portfolio", "MissingContractVersionError")
);

pyo3::create_exception!(
    finstack_quant.portfolio,
    MalformedContractSchemaError,
    ContractValidationError,
    crate::bindings::pydoc::pydoc!("finstack_quant.portfolio", "MalformedContractSchemaError")
);

pyo3::create_exception!(
    finstack_quant.portfolio,
    ContractLimitExceededError,
    ContractValidationError,
    crate::bindings::pydoc::pydoc!("finstack_quant.portfolio", "ContractLimitExceededError")
);

pyo3::create_exception!(
    finstack_quant.core.math.linalg,
    CholeskyError,
    FinstackError,
    crate::bindings::pydoc::pydoc!("finstack_quant.core.math.linalg", "CholeskyError")
);

/// Map a core Cholesky/eigen error to ``CholeskyError`` for input validation
/// failures, or the standard kinded Python exception (``RuntimeError`` for
/// non-positive-definite / singular computation failures) otherwise.
pub fn cholesky_err(e: finstack_quant_core::math::linalg::CholeskyError) -> PyErr {
    match e.kind() {
        finstack_quant_core::ErrorKind::Validation => CholeskyError::new_err(format_chain(&e)),
        kind => kind_to_py(kind, format_chain(&e)),
    }
}

/// Build the builtin exception for a Rust-owned error kind: `NotFound` →
/// `KeyError`, `Validation` → `ValueError`, `Computation` → `RuntimeError`.
pub fn kind_to_py(kind: finstack_quant_core::ErrorKind, message: String) -> PyErr {
    use finstack_quant_core::ErrorKind;
    match kind {
        ErrorKind::NotFound => PyKeyError::new_err(message),
        ErrorKind::Validation => PyValueError::new_err(message),
        ErrorKind::Computation => PyRuntimeError::new_err(message),
    }
}

/// Construct a Python index error for a sequence access outside its bounds.
///
/// # Arguments
///
/// * `message` - Description of the out-of-bounds access.
pub fn index_error(message: impl Into<String>) -> PyErr {
    PyIndexError::new_err(message.into())
}

/// Construct a Python type error for an argument of the wrong type or shape.
///
/// # Arguments
///
/// * `message` - Description of the expected Python type or shape.
pub fn type_error(message: impl Into<String>) -> PyErr {
    PyTypeError::new_err(message.into())
}

/// Construct a Python `KeyError`, preserving the original missing key.
pub fn key_error(key: impl pyo3::PyErrArguments + 'static) -> PyErr {
    PyKeyError::new_err(key)
}

/// Construct a Python `RuntimeError` for a binding-layer computation failure.
pub fn runtime_error(message: impl Into<String>) -> PyErr {
    PyRuntimeError::new_err(message.into())
}

/// Convert a `finstack_quant_core::Error` into a Python exception.
///
/// The full error source chain (via [`std::error::Error::source`]) is flattened
/// into the Python message. This preserves context from wrappers like
/// [`finstack_quant_valuations::pricer::PricingError`].
///
/// The exception class comes from [`finstack_quant_core::Error::kind`] through
/// [`kind_to_py`]; that method is the only place the variant mapping is written.
pub fn core_to_py(e: finstack_quant_core::Error) -> PyErr {
    kind_to_py(e.kind(), format_chain(&e))
}

/// A typed domain error that reports its own Rust-owned
/// [`ErrorKind`](finstack_quant_core::ErrorKind).
pub trait KindedError: std::error::Error + 'static {
    /// The error's classification (`NotFound`, `Validation`, `Computation`).
    fn error_kind(&self) -> finstack_quant_core::ErrorKind;
}

macro_rules! kinded_error {
    ($($ty:ty),* $(,)?) => {$(
        impl KindedError for $ty {
            fn error_kind(&self) -> finstack_quant_core::ErrorKind {
                self.kind()
            }
        }
    )*};
}

kinded_error!(
    finstack_quant_models::credit::pd::PdCalibrationError,
    finstack_quant_models::credit::migration::MigrationError,
    finstack_quant_models::credit::scoring::CreditScoringError,
    finstack_quant_factor::credit::decomposition::DecompositionError,
);

/// Convert a typed domain error with a Rust-owned kind (PD calibration,
/// migration, credit scoring, factor decomposition) into a Python exception:
/// `NotFound` → `KeyError`, `Validation` → `ValueError`, `Computation` →
/// `RuntimeError`, with the full source chain as the message.
pub fn kinded_to_py<E: KindedError>(e: E) -> PyErr {
    kind_to_py(e.error_kind(), format_chain(&e))
}

/// Convert an analytics-domain core error into a Python `AnalyticsError`.
///
/// `AnalyticsError` inherits from [`FinstackError`], which inherits from
/// `ValueError`, so existing callers catching `ValueError` remain compatible
/// while analytics users can opt into a narrower exception type.
pub fn analytics_to_py(e: finstack_quant_core::Error) -> PyErr {
    match e.kind() {
        finstack_quant_core::ErrorKind::Validation => AnalyticsError::new_err(format_chain(&e)),
        kind => kind_to_py(kind, format_chain(&e)),
    }
}

/// Convert a `finstack_quant_scenarios::Error` into a Python exception by its
/// Rust-owned kind. Wrapped core, statements and valuations errors keep their
/// own message rendering.
pub fn scenarios_to_py(e: finstack_quant_scenarios::Error) -> PyErr {
    use finstack_quant_scenarios::Error as SErr;
    match e {
        SErr::Core(core) => core_to_py(core),
        SErr::Statements(inner) => statements_to_py(inner),
        SErr::Valuations(inner) => core_to_py(inner.into()),
        err => kind_to_py(err.kind(), format_chain(&err)),
    }
}

/// Convert a `finstack_quant_portfolio::Error` into a Python exception by its
/// Rust-owned kind: validation errors raise `PortfolioError` (a `ValueError`),
/// not-found errors (unknown entity, missing market data or FX rate, a
/// valuation that failed on missing data) raise `KeyError`, and computation
/// failures raise `RuntimeError`.
pub fn portfolio_to_py(e: finstack_quant_portfolio::Error) -> PyErr {
    match e {
        finstack_quant_portfolio::Error::Core(core) => core_to_py(core),
        err => match err.kind() {
            finstack_quant_core::ErrorKind::Validation => {
                PortfolioError::new_err(format_chain(&err))
            }
            kind => kind_to_py(kind, format_chain(&err)),
        },
    }
}

/// Convert a typed persisted-contract failure into a Python exception.
///
/// Every [`finstack_quant_core::contract::ContractError`] variant maps without
/// message inspection. The ``report`` attribute defaults to ``None`` on the
/// exception class. Report failures replace it with a list of diagnostics.
pub fn contract_to_py(
    py: Python<'_>,
    error: finstack_quant_core::contract::ContractError,
) -> PyErr {
    use finstack_quant_core::contract::ContractError;

    match error {
        ContractError::UnsupportedVersion { .. } => {
            UnsupportedContractVersionError::new_err(error.to_string())
        }
        ContractError::MissingVersion { .. } => {
            MissingContractVersionError::new_err(error.to_string())
        }
        ContractError::MalformedSchema { .. } => {
            MalformedContractSchemaError::new_err(error.to_string())
        }
        ContractError::LimitExceeded { .. } => {
            ContractLimitExceededError::new_err(error.to_string())
        }
        ContractError::Report(report) => contract_report_to_py(py, &report),
        ContractError::Core(core) => core_to_py(core),
        #[allow(unreachable_patterns)]
        other => ContractValidationError::new_err(other.to_string()),
    }
}

/// Convert a portfolio materialization failure without parsing its message.
pub fn materialization_to_py(py: Python<'_>, error: finstack_quant_portfolio::Error) -> PyErr {
    match error {
        finstack_quant_portfolio::Error::MaterializationFailed(report) => contract_to_py(
            py,
            finstack_quant_core::contract::ContractError::Report(report),
        ),
        error @ finstack_quant_portfolio::Error::ContractLimitExceeded { .. } => {
            ContractLimitExceededError::new_err(error.to_string())
        }
        finstack_quant_portfolio::Error::Core(core) => core_to_py(core),
        other => portfolio_to_py(other),
    }
}

fn contract_report_to_py(
    py: Python<'_>,
    report: &finstack_quant_core::contract::ValidationReport,
) -> PyErr {
    let error = ContractValidationError::new_err(report.summary());
    match diagnostics_to_py(py, report) {
        Ok(diagnostics) => {
            if let Err(setattr_error) = error.value(py).setattr("report", diagnostics) {
                return PyRuntimeError::new_err(format!(
                    "failed to attach 'report' to ContractValidationError: {setattr_error}"
                ));
            }
            error
        }
        Err(conversion_error) => conversion_error,
    }
}

/// Convert a validation report's diagnostics to a Python list of dictionaries.
///
/// Each dictionary is the serde form of the Rust `Diagnostic` (the same keys
/// and enum strings the WASM binding returns), so no label table lives here.
pub(crate) fn diagnostics_to_py(
    py: Python<'_>,
    report: &finstack_quant_core::contract::ValidationReport,
) -> PyResult<Py<PyAny>> {
    crate::bindings::json_bridge::serde_to_py(py, &report.diagnostics).map(Bound::unbind)
}

/// Convert a `finstack_quant_statements::Error` into a Python exception by its
/// Rust-owned [`kind`](finstack_quant_statements::Error::kind): lookup
/// failures (missing node / data / registry entry) raise `KeyError`, cycles
/// and capital-structure failures `RuntimeError`, and malformed input —
/// including formula evaluation errors and deserialization — `ValueError`.
/// Core errors keep their own mapping; the source chain is preserved.
pub fn statements_to_py(e: finstack_quant_statements::Error) -> PyErr {
    match e {
        finstack_quant_statements::Error::Core(core) => core_to_py(core),
        err => kind_to_py(err.kind(), format_chain(&err)),
    }
}

/// Errors that carry no Rust-owned [`ErrorKind`](finstack_quant_core::ErrorKind)
/// and may therefore be raised as a plain `ValueError` by [`display_to_py`].
///
/// Only parse/serde errors from outside the workspace belong here. A typed
/// workspace error (`finstack_quant_core::Error`, `finstack_quant_statements::Error`,
/// `finstack_quant_portfolio::Error`, ...) has a `kind()` and must go through its
/// kind-aware mapper (`core_to_py`, `statements_to_py`, `portfolio_to_py`, ...);
/// leaving it out of this list makes `display_to_py` on it a compile error.
pub trait KindlessError: std::fmt::Display {}

impl KindlessError for serde_json::Error {}
impl KindlessError for String {}
impl KindlessError for time::error::ComponentRange {}

/// Convert a kind-less parse/serde error into a Python `ValueError`.
///
/// Restricted to [`KindlessError`] so a typed workspace error cannot bypass
/// its Rust-owned kind (`KeyError` / `RuntimeError` / domain subclasses).
pub fn display_to_py<E: KindlessError>(e: E) -> PyErr {
    PyValueError::new_err(e.to_string())
}

/// Construct a Python `ValueError` through the centralized binding error path.
pub fn value_error(message: impl Into<String>) -> PyErr {
    PyValueError::new_err(message.into())
}

/// Convert a `serde_json::Error` into a Python `ValueError`, with a caller-
/// supplied context prefix that names what was being (de)serialized.
///
/// Use at every `serde_json::{to_string, from_str, to_value, from_value}`
/// boundary in bindings so the resulting Python messages stay consistent:
///
/// ```ignore
/// serde_json::from_str(json).map_err(|err| serde_json_to_py(err, "invalid config JSON"))?;
/// ```
pub fn serde_json_to_py(err: serde_json::Error, context: &str) -> PyErr {
    PyValueError::new_err(format!("{context}: {err}"))
}

/// Convert a `finstack_quant_models::correlation::Error` into a Python
/// exception through the canonical core taxonomy.
///
/// Iterative failures (nearest-correlation non-convergence, eigendecomposition
/// failure) become `RuntimeError`; every other variant (matrix shape,
/// symmetry, bounds, PSD, volatility, recovery and degrees-of-freedom
/// validation) becomes `ValueError`.
pub fn correlation_to_py(e: finstack_quant_models::correlation::Error) -> PyErr {
    core_to_py(e.into())
}
