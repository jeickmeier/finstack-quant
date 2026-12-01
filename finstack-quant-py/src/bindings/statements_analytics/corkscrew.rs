//! Python bindings for the corkscrew (roll-forward / articulation) extension.
//!
//! Wraps [`finstack_quant_statements_analytics::extensions`] types:
//!
//! - [`PyAccountType`] — asset / liability / equity classifier (serialized as the snake_case rust enum).
//! - [`PyCorkscrewAccount`] — single account definition (balance node + change nodes).
//! - [`PyCorkscrewConfig`] — extension configuration (accounts, tolerance, fail-on-error).
//! - [`PyCorkscrewExtension`] — execution entry point against a model + statement results.
//! - [`PyCorkscrewReport`] — validation report (status, message, structured data, warnings, errors).

use crate::bindings::core::table::PyArrowTable;
use crate::bindings::extract::{label, parse_label};
use crate::bindings::macros::{
    label_enum, py_getters, serde_getters, serde_repr, tabular_methods, wire_methods,
};
use crate::bindings::pydoc::pydoc;
use crate::bindings::statements::evaluator::PyStatementResult;
use crate::bindings::statements::types::PyFinancialModelSpec;
use finstack_quant_statements_analytics::extensions as rust_corkscrew;
use pyo3::prelude::*;

#[doc = pydoc!("finstack_quant.statements_analytics._corkscrew", "AccountType")]
#[pyclass(
    name = "AccountType",
    module = "finstack_quant.statements_analytics",
    eq,
    hash,
    frozen,
    from_py_object
)]
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct PyAccountType {
    pub(crate) inner: rust_corkscrew::AccountType,
}

label_enum!(
    PyAccountType,
    rust_corkscrew::AccountType,
    "AccountType",
    module = "finstack_quant.statements_analytics._corkscrew",
    variants = constants,
    repr = |_inner, name| Ok(format!("AccountType.{name}")),
    from_str(value) => parse_label(value, "account type"),
    {
        ASSET as "Asset" => Asset,
        LIABILITY as "Liability" => Liability,
        EQUITY as "Equity" => Equity,
    }
);

py_getters!(PyAccountType("AccountType", module = "finstack_quant.statements_analytics._corkscrew") |s| {
    value -> PyResult<String> = label(&s.inner);
});

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._corkscrew", "CorkscrewAccount")]
#[pyclass(
    name = "CorkscrewAccount",
    module = "finstack_quant.statements_analytics",
    from_py_object
)]
#[derive(Clone)]
pub struct PyCorkscrewAccount {
    pub(crate) inner: rust_corkscrew::CorkscrewAccount,
}

#[pymethods]
impl PyCorkscrewAccount {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._corkscrew", "CorkscrewAccount.__init__")]
    #[new]
    #[pyo3(signature = (node_id, account_type, changes=Vec::new(), decreases=Vec::new(), beginning_balance_node=None))]
    fn new(
        node_id: &str,
        account_type: PyAccountType,
        changes: Vec<String>,
        decreases: Vec<String>,
        beginning_balance_node: Option<&str>,
    ) -> Self {
        Self {
            inner: rust_corkscrew::CorkscrewAccount {
                node_id: node_id.to_string(),
                account_type: account_type.inner,
                changes,
                decreases,
                beginning_balance_node: beginning_balance_node.map(str::to_string),
            },
        }
    }
}

py_getters!(PyCorkscrewAccount("CorkscrewAccount", module = "finstack_quant.statements_analytics._corkscrew") |s| {
    node_id -> &str = &s.inner.node_id;
    account_type -> PyAccountType = PyAccountType {
        inner: s.inner.account_type,
    };
    changes -> Vec<String> = s.inner.changes.clone();
    decreases -> Vec<String> = s.inner.decreases.clone();
    beginning_balance_node -> Option<&str> = s.inner.beginning_balance_node.as_deref();
});

serde_repr!(PyCorkscrewAccount, "CorkscrewAccount");

wire_methods!(
    PyCorkscrewAccount,
    rust_corkscrew::CorkscrewAccount,
    "CorkscrewAccount",
    module = "finstack_quant.statements_analytics._corkscrew"
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._corkscrew", "CorkscrewConfig")]
#[pyclass(
    name = "CorkscrewConfig",
    module = "finstack_quant.statements_analytics",
    from_py_object
)]
#[derive(Clone)]
pub struct PyCorkscrewConfig {
    pub(crate) inner: rust_corkscrew::CorkscrewConfig,
}

#[pymethods]
impl PyCorkscrewConfig {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._corkscrew", "CorkscrewConfig.__init__")]
    #[new]
    #[pyo3(signature = (accounts=None, tolerance=None, fail_on_error=None))]
    fn new(
        accounts: Option<Vec<PyCorkscrewAccount>>,
        tolerance: Option<f64>,
        fail_on_error: Option<bool>,
    ) -> Self {
        let mut inner = rust_corkscrew::CorkscrewConfig::default();
        if let Some(accounts) = accounts {
            inner.accounts = accounts.into_iter().map(|a| a.inner).collect();
        }
        if let Some(tolerance) = tolerance {
            inner.tolerance = tolerance;
        }
        if let Some(fail_on_error) = fail_on_error {
            inner.fail_on_error = fail_on_error;
        }
        Self { inner }
    }
}

py_getters!(PyCorkscrewConfig("CorkscrewConfig", module = "finstack_quant.statements_analytics._corkscrew") |s| {
    accounts -> Vec<PyCorkscrewAccount> = s
        .inner
        .accounts
        .iter()
        .cloned()
        .map(|inner| PyCorkscrewAccount { inner })
        .collect();
    tolerance -> f64 = s.inner.tolerance;
    fail_on_error -> bool = s.inner.fail_on_error;
});

serde_repr!(PyCorkscrewConfig, "CorkscrewConfig");

wire_methods!(
    PyCorkscrewConfig,
    rust_corkscrew::CorkscrewConfig,
    "CorkscrewConfig",
    module = "finstack_quant.statements_analytics._corkscrew"
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._corkscrew", "CorkscrewReport")]
#[pyclass(
    name = "CorkscrewReport",
    module = "finstack_quant.statements_analytics",
    from_py_object
)]
#[derive(Clone)]
pub struct PyCorkscrewReport {
    pub(crate) inner: rust_corkscrew::CorkscrewReport,
}

#[pymethods]
impl PyCorkscrewReport {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._corkscrew", "CorkscrewReport.to_validations_table")]
    fn to_validations_table(&self) -> PyResult<PyArrowTable> {
        let table = self
            .inner
            .to_validations_table()
            .map_err(crate::errors::core_to_py)?;
        PyArrowTable::from_envelope(&table)
    }
}

py_getters!(PyCorkscrewReport("CorkscrewReport", module = "finstack_quant.statements_analytics._corkscrew") |s| {
    status -> PyResult<String> = label(&s.inner.status);
    message -> &str = &s.inner.message;
    warnings -> Vec<String> = s.inner.warnings.clone();
    errors -> Vec<String> = s.inner.errors.clone();
});

serde_getters!(
    PyCorkscrewReport(
        "CorkscrewReport",
        module = "finstack_quant.statements_analytics._corkscrew"
    ) | s
        | {
            data = &s.inner.data;
        }
);

serde_repr!(PyCorkscrewReport, "CorkscrewReport");

wire_methods!(
    PyCorkscrewReport,
    rust_corkscrew::CorkscrewReport,
    "CorkscrewReport",
    module = "finstack_quant.statements_analytics._corkscrew"
);

impl PyCorkscrewReport {
    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        let table = self.inner.to_table().map_err(crate::errors::core_to_py)?;
        PyArrowTable::from_envelope(&table)
    }
}

tabular_methods!(
    PyCorkscrewReport,
    "CorkscrewReport",
    module = "finstack_quant.statements_analytics._corkscrew"
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._corkscrew", "CorkscrewExtension")]
#[pyclass(
    name = "CorkscrewExtension",
    module = "finstack_quant.statements_analytics",
    frozen,
    skip_from_py_object
)]
pub struct PyCorkscrewExtension {
    pub(crate) inner: rust_corkscrew::CorkscrewExtension,
}

#[pymethods]
impl PyCorkscrewExtension {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._corkscrew", "CorkscrewExtension.__repr__")]
    fn __repr__(&self) -> String {
        crate::bindings::repr_support::repr_from_serde("CorkscrewExtension", self.inner.config())
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._corkscrew", "CorkscrewExtension.__init__")]
    #[new]
    fn new(config: PyCorkscrewConfig) -> Self {
        Self {
            inner: rust_corkscrew::CorkscrewExtension::new(config.inner),
        }
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._corkscrew", "CorkscrewExtension.config")]
    #[getter]
    fn config(&self) -> PyCorkscrewConfig {
        PyCorkscrewConfig {
            inner: self.inner.config().clone(),
        }
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._corkscrew", "CorkscrewExtension.execute")]
    fn execute(
        &self,
        model: PyRef<'_, PyFinancialModelSpec>,
        results: PyRef<'_, PyStatementResult>,
    ) -> PyResult<PyCorkscrewReport> {
        let model = &model.inner;
        let results = &results.inner;
        let inner = self
            .inner
            .execute(model, results)
            .map_err(crate::errors::statements_to_py)?;
        Ok(PyCorkscrewReport { inner })
    }
}

/// Register corkscrew types on the parent module.
pub fn register(_py: Python<'_>, m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_class::<PyAccountType>()?;
    m.add_class::<PyCorkscrewAccount>()?;
    m.add_class::<PyCorkscrewConfig>()?;
    m.add_class::<PyCorkscrewReport>()?;
    m.add_class::<PyCorkscrewExtension>()?;
    Ok(())
}
