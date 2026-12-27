//! `fit`, the fitted model and its diagnostics.

use super::publish::PyPublishedCurve;
use super::spec::PyModelSpec;
use crate::bindings::core::table::PyArrowTable;
use crate::bindings::dataframe_utils::table_envelope_from_columns;
use crate::bindings::date_utils::py_to_date;
use crate::bindings::macros::{plot_accessor, serde_getters, serde_repr, wire_methods};
use crate::errors::core_to_py;
use finstack_quant_curve_fit::{Diagnostics, FittedModel, Outcome};
use pyo3::prelude::*;

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.curve_fit._fit", "Diagnostics")]
#[pyclass(name = "Diagnostics", module = "finstack_quant.curve_fit", frozen, eq)]
#[derive(Clone, Debug, PartialEq)]
pub struct PyDiagnostics {
    /// Inner per-cohort diagnostics.
    pub(crate) inner: Diagnostics,
}

serde_getters!(
    PyDiagnostics("Diagnostics", module = "finstack_quant.curve_fit._fit") | s | {
        cohorts = &s.inner.cohorts;
        shared_degrees_of_freedom = &s.inner.shared_degrees_of_freedom;
        constraints = &s.inner.constraints;
    }
);
serde_repr!(PyDiagnostics, "Diagnostics");
plot_accessor!(
    PyDiagnostics,
    "Diagnostics",
    module = "finstack_quant.curve_fit._fit"
);
wire_methods!(
    PyDiagnostics,
    Diagnostics,
    "Diagnostics",
    module = "finstack_quant.curve_fit._fit"
);

#[pymethods]
impl PyDiagnostics {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.curve_fit._fit", "Diagnostics.get_cohort_rows")]
    #[pyo3(text_signature = "($self)")]
    fn get_cohort_rows(&self) -> PyResult<PyArrowTable> {
        PyArrowTable::from_envelope(&self.inner.get_cohort_rows().map_err(core_to_py)?)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.curve_fit._fit", "Diagnostics.get_constraint_rows")]
    #[pyo3(text_signature = "($self)")]
    fn get_constraint_rows(&self) -> PyResult<PyArrowTable> {
        PyArrowTable::from_envelope(&self.inner.get_constraint_rows().map_err(core_to_py)?)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.curve_fit._fit", "Diagnostics.get_constraint_grid_rows")]
    #[pyo3(text_signature = "($self)")]
    fn get_constraint_grid_rows(&self) -> PyResult<PyArrowTable> {
        PyArrowTable::from_envelope(&self.inner.get_constraint_grid_rows().map_err(core_to_py)?)
    }
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.curve_fit._fit", "FittedModel")]
#[pyclass(name = "FittedModel", module = "finstack_quant.curve_fit", frozen)]
#[derive(Clone, Debug)]
pub struct PyFittedModel {
    /// Inner fitted model.
    pub(crate) inner: FittedModel,
}

impl PyFittedModel {
    pub(crate) fn from_inner(inner: FittedModel) -> Self {
        Self { inner }
    }
}

#[pymethods]
impl PyFittedModel {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.curve_fit._fit", "FittedModel.predict")]
    #[pyo3(text_signature = "($self, data)")]
    fn predict(&self, py: Python<'_>, data: &Bound<'_, PyAny>) -> PyResult<Vec<f64>> {
        let columns = self.inner.get_spec().get_prediction_columns();
        let table = table_envelope_from_columns(data, &columns)?;
        py.detach(|| self.inner.predict(&table)).map_err(core_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.curve_fit._fit", "FittedModel.get_diagnostics")]
    #[pyo3(text_signature = "($self)")]
    fn get_diagnostics(&self) -> PyDiagnostics {
        PyDiagnostics {
            inner: self.inner.get_diagnostics().clone(),
        }
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.curve_fit._fit", "FittedModel.publish")]
    #[pyo3(text_signature = "($self, as_of)")]
    fn publish(&self, as_of: &Bound<'_, PyAny>) -> PyResult<PyPublishedCurve> {
        Ok(PyPublishedCurve::from_inner(
            self.inner.publish(py_to_date(as_of)?),
        ))
    }

    fn __repr__(&self) -> String {
        let cohorts = &self.inner.get_diagnostics().cohorts;
        let converged = cohorts
            .iter()
            .filter(|cohort| cohort.outcome == Outcome::Converged {})
            .count();
        format!(
            "FittedModel(cohorts={}, converged={converged})",
            cohorts.len()
        )
    }
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.curve_fit._fit", "fit")]
#[pyfunction]
#[pyo3(text_signature = "(spec, data)")]
pub(super) fn fit(
    py: Python<'_>,
    spec: PyRef<'_, PyModelSpec>,
    data: &Bound<'_, PyAny>,
) -> PyResult<PyFittedModel> {
    let table = table_envelope_from_columns(data, &spec.inner.get_columns())?;
    let spec = spec.inner.clone();
    py.detach(move || finstack_quant_curve_fit::fit(&spec, &table))
        .map(PyFittedModel::from_inner)
        .map_err(core_to_py)
}
