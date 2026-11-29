//! Typed per-note pricing without changing the originating waterfall.

use super::PyStructuredCredit;
use crate::bindings::pydoc::pydoc;
use crate::bindings::valuations::instruments::macros::{
    instrument_envelope_methods, instrument_trait_methods,
};
use crate::errors::core_to_py;
use finstack_quant_valuations::instruments::fixed_income::structured_credit::StructuredCreditTranche;
use pyo3::prelude::*;

#[doc = pydoc!("finstack_quant.valuations.instruments._structured_credit.structured_credit_tranche", "StructuredCreditTranche")]
#[pyclass(
    name = "StructuredCreditTranche",
    module = "finstack_quant.valuations.instruments",
    frozen,
    skip_from_py_object
)]
#[derive(Clone)]
pub struct PyStructuredCreditTranche {
    pub(crate) inner: StructuredCreditTranche,
}

crate::bindings::macros::serde_repr!(PyStructuredCreditTranche, "StructuredCreditTranche");

instrument_envelope_methods!(
    PyStructuredCreditTranche(
        "StructuredCreditTranche",
        module =
            "finstack_quant.valuations.instruments._structured_credit.structured_credit_tranche"
    ),
    no_builder,
    context = "StructuredCreditTranche",
);
instrument_trait_methods!(
    PyStructuredCreditTranche,
    "StructuredCreditTranche",
    module = "finstack_quant.valuations.instruments._structured_credit.structured_credit_tranche"
);

#[pymethods]
impl PyStructuredCreditTranche {
    #[doc = pydoc!("finstack_quant.valuations.instruments._structured_credit.structured_credit_tranche", "StructuredCreditTranche.from_deal")]
    #[staticmethod]
    fn from_deal(deal: &PyStructuredCredit, tranche_id: &str) -> PyResult<Self> {
        StructuredCreditTranche::from_deal(deal.inner.clone(), tranche_id)
            .map(|inner| Self { inner })
            .map_err(core_to_py)
    }

    #[doc = pydoc!("finstack_quant.valuations.instruments._structured_credit.structured_credit_tranche", "StructuredCreditTranche.example")]
    #[staticmethod]
    fn example() -> PyResult<Self> {
        StructuredCreditTranche::example()
            .map(|inner| Self { inner })
            .map_err(core_to_py)
    }
}

crate::bindings::macros::py_getters!(PyStructuredCreditTranche |s| {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._structured_credit.structured_credit_tranche", "StructuredCreditTranche.tranche_id")]
    tranche_id -> &str = s.inner.tranche_id();
});
