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
use crate::bindings::macros::{label_enum, tabular_methods, wire_methods};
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
    repr = |inner, _name| Ok(format!("AccountType.{}", label(inner)?)),
    from_str(value) => parse_label(value, "account type"),
    {
        ASSET as "Asset" => Asset,
        LIABILITY as "Liability" => Liability,
        EQUITY as "Equity" => Equity,
    }
);

#[pymethods]
impl PyAccountType {
    #[doc = pydoc!("finstack_quant.statements_analytics._corkscrew", "AccountType.value")]
    #[getter]
    fn value(&self) -> PyResult<String> {
        label(&self.inner)
    }
}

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

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._corkscrew", "CorkscrewAccount.node_id")]
    #[getter]
    fn node_id(&self) -> &str {
        &self.inner.node_id
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._corkscrew", "CorkscrewAccount.account_type")]
    #[getter]
    fn account_type(&self) -> PyAccountType {
        PyAccountType {
            inner: self.inner.account_type,
        }
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._corkscrew", "CorkscrewAccount.changes")]
    #[getter]
    fn changes(&self) -> Vec<String> {
        self.inner.changes.clone()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._corkscrew", "CorkscrewAccount.decreases")]
    #[getter]
    fn decreases(&self) -> Vec<String> {
        self.inner.decreases.clone()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._corkscrew", "CorkscrewAccount.beginning_balance_node")]
    #[getter]
    fn beginning_balance_node(&self) -> Option<&str> {
        self.inner.beginning_balance_node.as_deref()
    }

    fn __repr__(&self) -> String {
        format!(
            "CorkscrewAccount(node_id='{}', account_type={:?}, changes={})",
            self.inner.node_id,
            self.inner.account_type,
            self.inner.changes.len()
        )
    }
}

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
    #[pyo3(signature = (accounts=Vec::new(), tolerance=0.01, fail_on_error=false))]
    fn new(accounts: Vec<PyCorkscrewAccount>, tolerance: f64, fail_on_error: bool) -> Self {
        Self {
            inner: rust_corkscrew::CorkscrewConfig {
                accounts: accounts.into_iter().map(|a| a.inner).collect(),
                tolerance,
                fail_on_error,
            },
        }
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._corkscrew", "CorkscrewConfig.accounts")]
    #[getter]
    fn accounts(&self) -> Vec<PyCorkscrewAccount> {
        self.inner
            .accounts
            .iter()
            .cloned()
            .map(|inner| PyCorkscrewAccount { inner })
            .collect()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._corkscrew", "CorkscrewConfig.tolerance")]
    #[getter]
    fn tolerance(&self) -> f64 {
        self.inner.tolerance
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._corkscrew", "CorkscrewConfig.fail_on_error")]
    #[getter]
    fn fail_on_error(&self) -> bool {
        self.inner.fail_on_error
    }

    fn __repr__(&self) -> String {
        format!(
            "CorkscrewConfig(accounts={}, tolerance={}, fail_on_error={})",
            self.inner.accounts.len(),
            self.inner.tolerance,
            self.inner.fail_on_error
        )
    }
}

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
    #[doc = pydoc!("finstack_quant.statements_analytics._corkscrew", "CorkscrewReport.status")]
    #[getter]
    fn status(&self) -> PyResult<String> {
        crate::bindings::extract::label(&self.inner.status)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._corkscrew", "CorkscrewReport.message")]
    #[getter]
    fn message(&self) -> &str {
        &self.inner.message
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._corkscrew", "CorkscrewReport.warnings")]
    #[getter]
    fn warnings(&self) -> Vec<String> {
        self.inner.warnings.clone()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._corkscrew", "CorkscrewReport.errors")]
    #[getter]
    fn errors(&self) -> Vec<String> {
        self.inner.errors.clone()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._corkscrew", "CorkscrewReport.data")]
    #[getter]
    fn data<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        crate::bindings::json_bridge::serde_to_py(py, &self.inner.data)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._corkscrew", "CorkscrewReport.to_validations_table")]
    fn to_validations_table(&self) -> PyResult<PyArrowTable> {
        let table = self
            .inner
            .to_validations_table()
            .map_err(crate::errors::core_to_py)?;
        PyArrowTable::from_envelope(&table)
    }

    fn __repr__(&self) -> PyResult<String> {
        Ok(format!(
            "CorkscrewReport(status='{}', warnings={}, errors={})",
            self.status()?,
            self.inner.warnings.len(),
            self.inner.errors.len()
        ))
    }
}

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
