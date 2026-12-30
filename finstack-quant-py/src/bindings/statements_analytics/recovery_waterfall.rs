//! EV-to-tranche absolute-priority recovery waterfall bindings.

use crate::bindings::core::money::PyMoney;
use crate::bindings::core::table::PyArrowTable;
use crate::bindings::macros::{
    plot_accessor, py_getters, serde_getters, serde_repr, tabular_methods, wire_methods,
};
use crate::bindings::pydoc::pydoc;
use crate::bindings::statements::evaluator::PyStatementResult;
use crate::bindings::statements::types::PyFinancialModelSpec;
use crate::errors::statements_to_py;
use finstack_quant_statements_analytics::analysis::{
    self, RecoveryWaterfallReport, RecoveryWaterfallSpec,
};
use pyo3::prelude::*;

#[doc = pydoc!("finstack_quant.statements_analytics._recovery_waterfall", "RecoveryWaterfallReport")]
#[pyclass(
    module = "finstack_quant.statements_analytics",
    name = "RecoveryWaterfallReport",
    frozen
)]
#[derive(Clone)]
pub struct PyRecoveryWaterfallReport {
    /// Inner canonical Rust value.
    pub(crate) inner: RecoveryWaterfallReport,
}

plot_accessor!(
    PyRecoveryWaterfallReport,
    "RecoveryWaterfallReport",
    module = "finstack_quant.statements_analytics._recovery_waterfall"
);

wire_methods!(
    PyRecoveryWaterfallReport,
    RecoveryWaterfallReport,
    "RecoveryWaterfallReport",
    module = "finstack_quant.statements_analytics._recovery_waterfall"
);

serde_repr!(PyRecoveryWaterfallReport, "RecoveryWaterfallReport");

impl PyRecoveryWaterfallReport {
    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        PyArrowTable::from_envelope(&self.inner.to_table().map_err(crate::errors::core_to_py)?)
    }
}

#[pymethods]
impl PyRecoveryWaterfallReport {
    #[doc = pydoc!("finstack_quant.statements_analytics._recovery_waterfall", "RecoveryWaterfallReport.cases_table")]
    #[pyo3(text_signature = "($self)")]
    fn cases_table(&self) -> PyResult<PyArrowTable> {
        PyArrowTable::from_envelope(
            &self
                .inner
                .cases_table()
                .map_err(crate::errors::core_to_py)?,
        )
    }
}

tabular_methods!(
    PyRecoveryWaterfallReport,
    "RecoveryWaterfallReport",
    module = "finstack_quant.statements_analytics._recovery_waterfall"
);

py_getters!(PyRecoveryWaterfallReport("RecoveryWaterfallReport", module = "finstack_quant.statements_analytics._recovery_waterfall") |s| {
    as_of -> String = s.inner.as_of.to_string();
    currency -> String = s.inner.currency.to_string();
    ltm_ebitda -> Option<PyMoney> = s.inner.ltm_ebitda.map(PyMoney::from_inner);
});

serde_getters!(
    PyRecoveryWaterfallReport(
        "RecoveryWaterfallReport",
        module = "finstack_quant.statements_analytics._recovery_waterfall"
    ) | s
        | {
            claims = &s.inner.claims;
            cases = &s.inner.cases;
        }
);

#[doc = pydoc!("finstack_quant.statements_analytics._recovery_waterfall", "recovery_waterfall")]
#[pyfunction]
#[pyo3(text_signature = "(results, model, spec)")]
fn recovery_waterfall<'py>(
    py: Python<'py>,
    results: PyRef<'py, PyStatementResult>,
    model: PyRef<'py, PyFinancialModelSpec>,
    spec: &Bound<'py, PyAny>,
) -> PyResult<PyRecoveryWaterfallReport> {
    let spec: RecoveryWaterfallSpec = crate::bindings::json_bridge::py_to_serde(py, spec, "spec")?;
    let results = &results.inner;
    let model = &model.inner;
    let inner = py
        .detach(|| analysis::recovery_waterfall(results, model, &spec))
        .map_err(statements_to_py)?;
    Ok(PyRecoveryWaterfallReport { inner })
}

/// Register the recovery waterfall bindings on the `statements_analytics` submodule.
pub fn register(_py: Python<'_>, m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_class::<PyRecoveryWaterfallReport>()?;
    m.add_function(pyo3::wrap_pyfunction!(recovery_waterfall, m)?)?;
    Ok(())
}
