//! Typed Python wrappers for scenario specifications and template metadata.

use crate::bindings::date_utils::date_to_py;
use crate::bindings::extract::parse_label;
use crate::bindings::pydoc::pydoc;
use crate::errors::{display_to_py, scenarios_to_py};
use pyo3::prelude::*;
use pyo3::types::PyAny;

use super::operation_spec::PyOperationSpec;

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.scenarios._spec", "ScenarioSpec")]
#[pyclass(
    name = "ScenarioSpec",
    module = "finstack_quant.scenarios",
    eq,
    frozen,
    from_py_object
)]
#[derive(Clone, PartialEq)]
pub struct PyScenarioSpec {
    pub(crate) inner: finstack_quant_scenarios::ScenarioSpec,
}

impl PyScenarioSpec {
    pub(crate) fn from_inner(inner: finstack_quant_scenarios::ScenarioSpec) -> Self {
        Self { inner }
    }
}

#[pymethods]
impl PyScenarioSpec {
    #[new]
    #[pyo3(signature = (
        id,
        operations,
        name=None,
        description=None,
        priority=0,
        resolution_mode="most_specific_wins"
    ))]
    fn new(
        id: &str,
        operations: Vec<PyOperationSpec>,
        name: Option<&str>,
        description: Option<&str>,
        priority: i32,
        resolution_mode: &str,
    ) -> PyResult<Self> {
        let inner = finstack_quant_scenarios::ScenarioSpec {
            id: id.to_string(),
            name: name.map(str::to_string),
            description: description.map(str::to_string),
            operations: operations
                .into_iter()
                .map(|operation| operation.inner)
                .collect(),
            priority,
            resolution_mode: parse_label::<
                finstack_quant_core::market_data::hierarchy::ResolutionMode,
            >(resolution_mode, "resolution_mode")?,
        };
        inner.validate().map_err(scenarios_to_py)?;
        Ok(Self { inner })
    }

    fn __add__(&self, other: PyRef<Self>) -> PyResult<Self> {
        finstack_quant_scenarios::compose_scenarios(vec![self.inner.clone(), other.inner.clone()])
            .map(Self::from_inner)
            .map_err(scenarios_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.scenarios._spec", "ScenarioSpec.requires_instruments")]
    fn requires_instruments(&self) -> bool {
        self.inner.requires_instruments()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.scenarios._spec", "ScenarioSpec.mutates_instruments")]
    fn mutates_instruments(&self) -> bool {
        self.inner.mutates_instruments()
    }

    fn __repr__(&self) -> String {
        format!(
            "ScenarioSpec(id={:?}, operations={}, priority={})",
            self.inner.id,
            self.inner.operations.len(),
            self.inner.priority
        )
    }
}

crate::bindings::macros::py_getters!(PyScenarioSpec |s| {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.scenarios._spec", "ScenarioSpec.id")]
    id -> &str = &s.inner.id;
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.scenarios._spec", "ScenarioSpec.name")]
    name -> Option<&str> = s.inner.name.as_deref();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.scenarios._spec", "ScenarioSpec.description")]
    description -> Option<&str> = s.inner.description.as_deref();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.scenarios._spec", "ScenarioSpec.operations")]
    operations -> Vec<PyOperationSpec> = s.inner
            .operations
            .iter()
            .cloned()
            .map(|inner| PyOperationSpec { inner })
            .collect();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.scenarios._spec", "ScenarioSpec.priority")]
    priority -> i32 = s.inner.priority;
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.scenarios._spec", "ScenarioSpec.resolution_mode")]
    resolution_mode -> PyResult<String> = crate::bindings::extract::label(&s.inner.resolution_mode);
});

impl PyScenarioSpec {
    fn encode_json(&self, py: Python<'_>) -> PyResult<String> {
        py.detach(|| serde_json::to_string(&self.inner))
            .map_err(display_to_py)
    }

    fn decode_json(py: Python<'_>, json: &str) -> PyResult<Self> {
        py.detach(|| finstack_quant_scenarios::ScenarioSpec::from_json(json))
            .map(Self::from_inner)
            .map_err(scenarios_to_py)
    }
}

crate::bindings::macros::wire_methods!(
    PyScenarioSpec,
    "ScenarioSpec",
    module = "finstack_quant.scenarios._spec",
    encode = encode_json,
    decode = decode_json
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.scenarios._spec", "TemplateMetadata")]
#[pyclass(
    name = "TemplateMetadata",
    module = "finstack_quant.scenarios",
    eq,
    frozen,
    skip_from_py_object
)]
#[derive(Clone, PartialEq)]
pub struct PyTemplateMetadata {
    pub(crate) inner: finstack_quant_scenarios::TemplateMetadata,
}

impl PyTemplateMetadata {
    pub(crate) fn from_inner(inner: finstack_quant_scenarios::TemplateMetadata) -> Self {
        Self { inner }
    }
}

#[pymethods]
impl PyTemplateMetadata {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.scenarios._spec", "TemplateMetadata.event_date")]
    #[getter]
    fn event_date<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        date_to_py(py, self.inner.event_date)
    }

    fn __repr__(&self) -> String {
        format!(
            "TemplateMetadata(id={:?}, name={:?})",
            self.inner.id, self.inner.name
        )
    }
}

crate::bindings::macros::py_getters!(PyTemplateMetadata |s| {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.scenarios._spec", "TemplateMetadata.id")]
    id -> &str = &s.inner.id;
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.scenarios._spec", "TemplateMetadata.name")]
    name -> &str = &s.inner.name;
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.scenarios._spec", "TemplateMetadata.description")]
    description -> &str = &s.inner.description;
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.scenarios._spec", "TemplateMetadata.asset_classes")]
    asset_classes -> PyResult<Vec<String>> = s.inner
            .asset_classes
            .iter()
            .map(|value| {
                crate::bindings::extract::label(value)
            })
            .collect();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.scenarios._spec", "TemplateMetadata.tags")]
    tags -> Vec<String> = s.inner.tags.clone();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.scenarios._spec", "TemplateMetadata.severity")]
    severity -> PyResult<String> = crate::bindings::extract::label(&s.inner.severity);
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.scenarios._spec", "TemplateMetadata.components")]
    components -> Vec<String> = s.inner.components.clone();
});

crate::bindings::macros::wire_methods!(
    PyTemplateMetadata,
    finstack_quant_scenarios::TemplateMetadata,
    "TemplateMetadata",
    module = "finstack_quant.scenarios._spec"
);

#[doc = pydoc!("finstack_quant.scenarios._spec", "ScenarioValidationReport")]
#[pyclass(
    name = "ScenarioValidationReport",
    module = "finstack_quant.scenarios",
    eq,
    frozen,
    skip_from_py_object
)]
#[derive(PartialEq)]
pub(crate) struct PyScenarioValidationReport {
    inner: finstack_quant_scenarios::ScenarioValidationReport,
}

crate::bindings::macros::serde_repr!(PyScenarioValidationReport, "ScenarioValidationReport");

impl PyScenarioValidationReport {
    pub(super) fn from_inner(inner: finstack_quant_scenarios::ScenarioValidationReport) -> Self {
        Self { inner }
    }
}

crate::bindings::macros::py_getters!(PyScenarioValidationReport |s| {
    #[doc = pydoc!("finstack_quant.scenarios._spec", "ScenarioValidationReport.valid")]
    valid -> bool = s.inner.valid;
    #[doc = pydoc!("finstack_quant.scenarios._spec", "ScenarioValidationReport.errors")]
    errors -> Vec<String> = s.inner.errors.clone();
    #[doc = pydoc!("finstack_quant.scenarios._spec", "ScenarioValidationReport.requires_instruments")]
    requires_instruments -> bool = s.inner.requires_instruments;
    #[doc = pydoc!("finstack_quant.scenarios._spec", "ScenarioValidationReport.mutates_instruments")]
    mutates_instruments -> bool = s.inner.mutates_instruments;
    #[doc = pydoc!("finstack_quant.scenarios._spec", "ScenarioValidationReport.operation_count")]
    operation_count -> usize = s.inner.operation_count;
});

crate::bindings::macros::wire_methods!(
    PyScenarioValidationReport,
    finstack_quant_scenarios::ScenarioValidationReport,
    "ScenarioValidationReport",
    module = "finstack_quant.scenarios._spec"
);
