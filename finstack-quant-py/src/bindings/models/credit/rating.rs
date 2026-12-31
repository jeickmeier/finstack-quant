//! Rating-factor table Python bindings.

use crate::bindings::core::types::extract_credit_rating;
use crate::bindings::macros::{py_getters, wire_methods};
use crate::bindings::pydoc::pydoc;
use crate::errors::core_to_py;
use finstack_quant_models::credit::RatingFactorTable;
use pyo3::prelude::*;

#[doc = pydoc!("finstack_quant.models.credit._rating", "RatingFactorTable")]
#[pyclass(
    name = "RatingFactorTable",
    module = "finstack_quant.models.credit",
    frozen
)]
#[derive(Clone)]
pub(crate) struct PyRatingFactorTable {
    pub(crate) inner: RatingFactorTable,
}

#[pymethods]
impl PyRatingFactorTable {
    #[doc = pydoc!("finstack_quant.models.credit._rating", "RatingFactorTable.rating_from_warf")]
    #[pyo3(text_signature = "($self, warf)")]
    fn rating_from_warf(&self, warf: f64) -> PyResult<String> {
        self.inner
            .rating_from_warf(warf)
            .and_then(|r| finstack_quant_core::wire::serde_label(&r))
            .map_err(core_to_py)
    }

    #[doc = pydoc!("finstack_quant.models.credit._rating", "RatingFactorTable.get_factor")]
    #[pyo3(text_signature = "($self, rating)")]
    fn get_factor(&self, rating: &Bound<'_, PyAny>) -> PyResult<f64> {
        let rating = extract_credit_rating(rating)?;
        self.inner.get_factor(rating).map_err(core_to_py)
    }
}

crate::bindings::macros::serde_repr!(PyRatingFactorTable, "RatingFactorTable");

py_getters!(PyRatingFactorTable("RatingFactorTable", module = "finstack_quant.models.credit._rating") |s| {
    snapshot_id -> String = s.inner.get_snapshot_id().to_owned();
    methodology -> String = s.inner.methodology().to_string();
});

wire_methods!(
    PyRatingFactorTable,
    RatingFactorTable,
    "RatingFactorTable",
    module = "finstack_quant.models.credit._rating"
);
