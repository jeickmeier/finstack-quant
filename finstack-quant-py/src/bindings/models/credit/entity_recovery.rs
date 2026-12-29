//! Python bindings for `finstack_quant_models::credit::entity_recovery`.

use crate::bindings::core::money::PyMoney;
use crate::bindings::macros::{
    plot_accessor, py_getters, serde_getters, serde_repr, tabular_methods, wire_methods,
};
use crate::bindings::pydoc::pydoc;
use crate::errors::core_to_py;
use finstack_quant_models::credit::entity_recovery::{
    self as recovery, EntityRecovery, RecoveryStructure,
};
use pyo3::prelude::*;
use pyo3::types::PyModule;

#[doc = pydoc!("finstack_quant.models.credit.entity_recovery", "EntityRecovery")]
#[pyclass(
    name = "EntityRecovery",
    module = "finstack_quant.models.credit.entity_recovery",
    frozen,
    eq
)]
#[derive(Clone, Debug, PartialEq)]
pub struct PyEntityRecovery {
    inner: EntityRecovery,
}

serde_repr!(PyEntityRecovery, "EntityRecovery");

py_getters!(PyEntityRecovery("EntityRecovery", module = "finstack_quant.models.credit.entity_recovery") |s| {
    distributable_value -> PyMoney = PyMoney::from_inner(s.inner.distributable_value);
    total_recovered -> PyMoney = PyMoney::from_inner(s.inner.total_recovered);
    outside_equity -> PyMoney = PyMoney::from_inner(s.inner.outside_equity);
});

serde_getters!(
    PyEntityRecovery(
        "EntityRecovery",
        module = "finstack_quant.models.credit.entity_recovery"
    ) | s
        | {
            claims = &s.inner.claims;
            entities = &s.inner.entities;
            intercompany = &s.inner.intercompany;
        }
);

tabular_methods!(
    PyEntityRecovery,
    "EntityRecovery",
    module = "finstack_quant.models.credit.entity_recovery",
    table = to_table
);
plot_accessor!(
    PyEntityRecovery,
    "EntityRecovery",
    module = "finstack_quant.models.credit.entity_recovery"
);
wire_methods!(
    PyEntityRecovery,
    EntityRecovery,
    "EntityRecovery",
    module = "finstack_quant.models.credit.entity_recovery"
);

#[doc = pydoc!("finstack_quant.models.credit.entity_recovery", "entity_recovery")]
#[pyfunction]
#[pyo3(text_signature = "(structure)")]
fn entity_recovery(structure: &Bound<'_, PyAny>) -> PyResult<PyEntityRecovery> {
    let py = structure.py();
    let structure: RecoveryStructure =
        crate::bindings::json_bridge::py_to_serde(py, structure, "RecoveryStructure")?;
    py.detach(|| recovery::entity_recovery(&structure))
        .map(|inner| PyEntityRecovery { inner })
        .map_err(core_to_py)
}

/// Build the `finstack_quant.models.credit.entity_recovery` submodule.
pub fn register(parent: &Bound<'_, PyModule>) -> PyResult<()> {
    crate::bindings::module_utils::register_submodule(
        parent,
        "entity_recovery",
        pydoc!("finstack_quant.models.credit.entity_recovery", "__module__"),
        &["EntityRecovery", "entity_recovery"],
        |m| {
            m.add_class::<PyEntityRecovery>()?;
            m.add_function(wrap_pyfunction!(entity_recovery, m)?)?;
            Ok(())
        },
    )
}
