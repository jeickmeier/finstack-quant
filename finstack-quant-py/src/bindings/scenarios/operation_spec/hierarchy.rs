//! `HierarchyTarget` wrapper for hierarchy-targeted scenario operations.

use crate::bindings::macros::{py_getters, serde_getters, serde_repr, wire_methods};
use crate::bindings::module_utils::opt_py_to_serde;
use finstack_quant_core::market_data::hierarchy::HierarchyTarget;
use pyo3::prelude::*;

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.scenarios._operation_spec.hierarchy", "HierarchyTarget")]
#[pyclass(
    name = "HierarchyTarget",
    module = "finstack_quant.scenarios",
    eq,
    frozen,
    from_py_object
)]
#[derive(Clone, PartialEq)]
pub struct PyHierarchyTarget {
    pub(crate) inner: HierarchyTarget,
}

#[pymethods]
impl PyHierarchyTarget {
    #[new]
    #[pyo3(signature = (path, tag_filter=None))]
    fn new(
        py: Python<'_>,
        path: Vec<String>,
        tag_filter: Option<&Bound<'_, PyAny>>,
    ) -> PyResult<Self> {
        let tag_filter = opt_py_to_serde(py, tag_filter, "HierarchyTarget.tag_filter")?;
        Ok(Self {
            inner: HierarchyTarget::new(path, tag_filter).map_err(crate::errors::core_to_py)?,
        })
    }
}

py_getters!(PyHierarchyTarget("HierarchyTarget", module = "finstack_quant.scenarios._operation_spec.hierarchy") |s| {
    path -> Vec<String> = s.inner.path.clone();
});
serde_getters!(
    PyHierarchyTarget(
        "HierarchyTarget",
        module = "finstack_quant.scenarios._operation_spec.hierarchy"
    ) | s
        | {
            tag_filter = &s.inner.tag_filter;
        }
);
serde_repr!(PyHierarchyTarget, "HierarchyTarget");
wire_methods!(
    PyHierarchyTarget,
    HierarchyTarget,
    "HierarchyTarget",
    module = "finstack_quant.scenarios._operation_spec.hierarchy",
    rust_json
);
