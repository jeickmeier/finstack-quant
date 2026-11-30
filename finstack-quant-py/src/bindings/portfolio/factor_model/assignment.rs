use pyo3::prelude::*;

use finstack_quant_portfolio::factor_model::{
    FactorAssignmentReport, PositionAssignment, UnmatchedEntry,
};

use crate::bindings::core::table::PyArrowTable;
use crate::bindings::json_bridge::serde_to_py;
use crate::bindings::macros::{
    py_getters, py_py_getters, serde_getters, serde_repr, tabular_methods, wire_methods,
};
use crate::bindings::table_builders::TableBuilder;
use crate::errors::display_to_py;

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
        let rows = &self.inner.unmatched;
        let position_ids: Vec<String> = rows
            .iter()
            .map(|e| e.position_id.as_str().to_owned())
            .collect();
        let dependencies: Vec<String> = rows
            .iter()
            .map(|e| serde_json::to_string(&e.dependency).map_err(display_to_py))
            .collect::<PyResult<Vec<_>>>()?;
        TableBuilder::new()
            .utf8("position_id", position_ids)?
            .utf8("dependency_json", dependencies)?
            .build()
    }
}

impl PyFactorAssignmentReport {
    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        let mut position_ids: Vec<String> = Vec::new();
        let mut factor_ids: Vec<String> = Vec::new();
        let mut betas: Vec<f64> = Vec::new();
        let mut dependencies: Vec<String> = Vec::new();
        for assignment in &self.inner.assignments {
            for (dependency, factor_id, beta) in &assignment.mappings {
                position_ids.push(assignment.position_id.as_str().to_owned());
                factor_ids.push(factor_id.as_str().to_owned());
                betas.push(*beta);
                dependencies.push(serde_json::to_string(dependency).map_err(display_to_py)?);
            }
        }
        TableBuilder::new()
            .utf8("position_id", position_ids)?
            .utf8("factor_id", factor_ids)?
            .f64("beta", betas)?
            .utf8("dependency_json", dependencies)?
            .build()
    }
}

tabular_methods!(
    PyFactorAssignmentReport,
    "FactorAssignmentReport",
    module = "finstack_quant.portfolio._factor_model.assignment"
);
