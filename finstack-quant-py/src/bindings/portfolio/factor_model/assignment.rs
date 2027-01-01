use pyo3::prelude::*;

use finstack_quant_portfolio::factor_model::{
    FactorAssignmentReport, PositionAssignment, UnmatchedEntry,
};

use crate::bindings::core::table::PyArrowTable;
use crate::bindings::json_bridge::serde_to_py;
use crate::bindings::macros::{
    py_getters, py_py_getters, serde_getters, serde_repr, tabular_methods, wire_methods,
};
use crate::errors::core_to_py;

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._factor_model.assignment", "PositionAssignment")]
#[pyclass(
    name = "PositionAssignment",
    module = "finstack_quant.portfolio",
    frozen,
    from_py_object
)]
#[derive(Clone)]
pub(super) struct PyPositionAssignment {
    pub(crate) inner: PositionAssignment,
}

impl PyPositionAssignment {
    fn from_inner(inner: PositionAssignment) -> Self {
        Self { inner }
    }
}

wire_methods!(
    PyPositionAssignment,
    PositionAssignment,
    "PositionAssignment",
    module = "finstack_quant.portfolio._factor_model.assignment"
);
py_getters!(PyPositionAssignment("PositionAssignment", module = "finstack_quant.portfolio._factor_model.assignment") |s| {
    position_id -> String = s.inner.position_id.as_str().to_owned();
    n_mappings -> usize = s.inner.mappings.len();
    factor_ids -> Vec<String> = s
        .inner
        .mappings
        .iter()
        .map(|(_, fid, _)| fid.as_str().to_owned())
        .collect();
});
py_py_getters!(PyPositionAssignment("PositionAssignment", module = "finstack_quant.portfolio._factor_model.assignment") |s, py, 'py| {
    mappings -> PyResult<Vec<(Bound<'py, PyAny>, String, f64)>> = s
        .inner
        .mappings
        .iter()
        .map(|(dependency, factor_id, beta)| {
            Ok((serde_to_py(py, dependency)?, factor_id.to_string(), *beta))
        })
        .collect();
    evidence -> PyResult<Vec<(Bound<'py, PyAny>, Bound<'py, PyAny>)>> = s
        .inner
        .evidence
        .iter()
        .map(|(dependency, evidence)| {
            Ok((serde_to_py(py, dependency)?, serde_to_py(py, evidence)?))
        })
        .collect();
});
serde_repr!(PyPositionAssignment, "PositionAssignment");

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._factor_model.assignment", "UnmatchedEntry")]
#[pyclass(
    name = "UnmatchedEntry",
    module = "finstack_quant.portfolio",
    frozen,
    from_py_object
)]
#[derive(Clone)]
pub(super) struct PyUnmatchedEntry {
    pub(crate) inner: UnmatchedEntry,
}

impl PyUnmatchedEntry {
    fn from_inner(inner: UnmatchedEntry) -> Self {
        Self { inner }
    }
}

wire_methods!(
    PyUnmatchedEntry,
    UnmatchedEntry,
    "UnmatchedEntry",
    module = "finstack_quant.portfolio._factor_model.assignment"
);
py_getters!(PyUnmatchedEntry("UnmatchedEntry", module = "finstack_quant.portfolio._factor_model.assignment") |s| {
    position_id -> String = s.inner.position_id.as_str().to_owned();
});
serde_getters!(
    PyUnmatchedEntry(
        "UnmatchedEntry",
        module = "finstack_quant.portfolio._factor_model.assignment"
    ) | s
        | {
            dependency = &s.inner.dependency;
        }
);
serde_repr!(PyUnmatchedEntry, "UnmatchedEntry");

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._factor_model.assignment", "FactorAssignmentReport")]
#[pyclass(
    name = "FactorAssignmentReport",
    module = "finstack_quant.portfolio",
    frozen,
    from_py_object
)]
#[derive(Clone)]
pub(super) struct PyFactorAssignmentReport {
    pub(crate) inner: FactorAssignmentReport,
}

impl PyFactorAssignmentReport {
    pub(crate) fn from_inner(inner: FactorAssignmentReport) -> Self {
        Self { inner }
    }
}

wire_methods!(
    PyFactorAssignmentReport,
    FactorAssignmentReport,
    "FactorAssignmentReport",
    module = "finstack_quant.portfolio._factor_model.assignment"
);
py_getters!(PyFactorAssignmentReport("FactorAssignmentReport", module = "finstack_quant.portfolio._factor_model.assignment") |s| {
    assignments -> Vec<PyPositionAssignment> = s
        .inner
        .assignments
        .iter()
        .cloned()
        .map(PyPositionAssignment::from_inner)
        .collect();
    unmatched -> Vec<PyUnmatchedEntry> = s
        .inner
        .unmatched
        .iter()
        .cloned()
        .map(PyUnmatchedEntry::from_inner)
        .collect();
});
serde_repr!(PyFactorAssignmentReport, "FactorAssignmentReport");

#[pymethods]
impl PyFactorAssignmentReport {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._factor_model.assignment", "FactorAssignmentReport.to_unmatched_table")]
    #[pyo3(text_signature = "($self)")]
    fn to_unmatched_table(&self) -> PyResult<PyArrowTable> {
        PyArrowTable::from_envelope(&self.inner.to_unmatched_table().map_err(core_to_py)?)
    }
}

impl PyFactorAssignmentReport {
    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        PyArrowTable::from_envelope(&self.inner.to_table().map_err(core_to_py)?)
    }
}

tabular_methods!(
    PyFactorAssignmentReport,
    "FactorAssignmentReport",
    module = "finstack_quant.portfolio._factor_model.assignment"
);
