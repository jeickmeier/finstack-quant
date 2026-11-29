use pyo3::prelude::*;

use crate::bindings::core::money::PyMoney;
use crate::errors::core_to_py;
use finstack_quant_valuations::instruments::fixed_income::structured_credit::{
    Tranche, TrancheStructure,
};

use super::PyTranche;

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._structured_credit.tranche_structure", "TrancheStructure")]
#[pyclass(
    module = "finstack_quant.valuations.instruments",
    name = "TrancheStructure",
    frozen,
    skip_from_py_object
)]
#[derive(Clone)]
pub struct PyTrancheStructure {
    /// Inner canonical Rust tranche structure.
    pub(crate) inner: TrancheStructure,
}

#[pymethods]
impl PyTrancheStructure {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._structured_credit.tranche_structure", "TrancheStructure.__init__")]
    #[new]
    #[pyo3(text_signature = "(tranches)")]
    fn new(tranches: Vec<PyRef<'_, PyTranche>>) -> PyResult<Self> {
        let tranches: Vec<Tranche> = tranches.iter().map(|t| t.inner.clone()).collect();
        let inner = TrancheStructure::new(tranches).map_err(core_to_py)?;
        Ok(Self { inner })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._structured_credit.tranche_structure", "TrancheStructure.from_balances")]
    #[staticmethod]
    #[pyo3(text_signature = "(tranches)")]
    fn from_balances(tranches: Vec<PyRef<'_, PyTranche>>) -> PyResult<Self> {
        let inner = TrancheStructure::from_balances(
            tranches
                .iter()
                .map(|t| t.inner.clone())
                .collect::<Vec<Tranche>>(),
        )
        .map_err(core_to_py)?;
        Ok(Self { inner })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._structured_credit.tranche_structure", "TrancheStructure.tranches")]
    #[getter]
    fn tranches(&self) -> Vec<PyTranche> {
        self.inner
            .tranches
            .iter()
            .map(|t| PyTranche { inner: t.clone() })
            .collect()
    }

    fn __repr__(&self) -> PyResult<String> {
        Ok(format!(
            "TrancheStructure(tranches={}, total_size={})",
            self.inner.tranches.len(),
            self.total_size()?.inner.amount()
        ))
    }
}

crate::bindings::macros::wire_methods!(
    PyTrancheStructure,
    TrancheStructure,
    "TrancheStructure",
    module = "finstack_quant.valuations.instruments._structured_credit.tranche_structure",
    to_dict
);

crate::bindings::macros::py_getters!(PyTrancheStructure |s| {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._structured_credit.tranche_structure", "TrancheStructure.total_size")]
    total_size -> PyResult<PyMoney> =
        s.inner.total_size().map(PyMoney::from_inner).map_err(crate::errors::core_to_py);
});
