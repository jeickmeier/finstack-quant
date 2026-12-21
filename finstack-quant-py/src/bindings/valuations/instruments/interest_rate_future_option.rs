//! Typed options on listed interest rate futures.

use finstack_quant_valuations::instruments::rates::ir_future_option::{
    InterestRateFutureOption, InterestRateFutureOptionBuilder,
};

use super::macros::py_typed_instrument;
use pyo3::prelude::*;

py_typed_instrument!(
    PyInterestRateFutureOption("InterestRateFutureOption"),
    InterestRateFutureOption,
    PyInterestRateFutureOptionBuilder("InterestRateFutureOptionBuilder"),
    InterestRateFutureOptionBuilder,
    module = "finstack_quant.valuations.instruments._interest_rate_future_option",
    seed = InterestRateFutureOption::builder(),
    future_option,
);

#[pymethods]
impl PyInterestRateFutureOption {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._interest_rate_future_option", "InterestRateFutureOption.rate_shifted")]
    #[pyo3(text_signature = "($self, shift_bp)")]
    fn rate_shifted(&self, shift_bp: f64) -> PyResult<Self> {
        self.inner
            .rate_shifted(shift_bp)
            .map(|inner| Self { inner })
            .map_err(crate::errors::core_to_py)
    }
}
