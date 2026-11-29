//! `HierarchyTarget` wrapper for hierarchy-targeted scenario operations.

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

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.scenarios._operation_spec.hierarchy", "HierarchyTarget.tag_filter")]
    #[getter]
    fn tag_filter<'py>(&self, py: Python<'py>) -> PyResult<Option<Bound<'py, PyAny>>> {
        self.inner
            .tag_filter
            .as_ref()
            .map(|filter| crate::bindings::json_bridge::serde_to_py(py, filter))
            .transpose()
    }

    fn __repr__(&self) -> String {
        format!(
            "HierarchyTarget(path={:?}, tag_filter={})",
            self.inner.path,
            match &self.inner.tag_filter {
                None => "None".to_string(),
                Some(filter) => format!("<{} predicates>", filter.predicates.len()),
            }
        )
    }
}

crate::bindings::macros::py_getters!(PyHierarchyTarget |s| {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.scenarios._operation_spec.hierarchy", "HierarchyTarget.path")]
    path -> Vec<String> = s.inner.path.clone();
});

crate::bindings::macros::wire_methods!(
    PyHierarchyTarget,
    HierarchyTarget,
    "HierarchyTarget",
    module = "finstack_quant.scenarios._operation_spec.hierarchy",
    rust_json
);
