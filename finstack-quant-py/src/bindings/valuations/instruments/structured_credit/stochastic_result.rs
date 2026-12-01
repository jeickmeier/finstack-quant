//! Typed stochastic pricing result of a structured-credit deal.

use pyo3::prelude::*;

use crate::bindings::core::money::PyMoney;
use crate::bindings::core::table::PyArrowTable;
use crate::bindings::json_bridge::serde_to_py;
use crate::errors::core_to_py;
use finstack_quant_valuations::results::structured_credit::StochasticPricingResult;

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._structured_credit.stochastic_result", "StochasticPricingResult")]
#[pyclass(
    module = "finstack_quant.valuations.instruments",
    name = "StochasticPricingResult",
    frozen,
    skip_from_py_object
)]
#[derive(Clone)]
pub struct PyStochasticPricingResult {
    /// Inner canonical Rust result.
    pub(crate) inner: StochasticPricingResult,
}

#[pymethods]
impl PyStochasticPricingResult {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._structured_credit.stochastic_result", "StochasticPricingResult.pricing_mode")]
    #[getter]
    fn pricing_mode<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        serde_to_py(py, &self.inner.pricing_mode)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._structured_credit.stochastic_result", "StochasticPricingResult.tranche_results")]
    #[getter]
    fn tranche_results<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        serde_to_py(py, &self.inner.tranche_results)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._structured_credit.stochastic_result", "StochasticPricingResult.draw_option_cost_table")]
    #[pyo3(text_signature = "($self)")]
    fn draw_option_cost_table(&self) -> PyResult<PyArrowTable> {
        let table = self.inner.draw_option_cost_table().map_err(core_to_py)?;
        PyArrowTable::from_envelope(&table)
    }

    fn __repr__(&self) -> String {
        format!(
            "StochasticPricingResult(npv={}, expected_loss={}, num_paths={}, tranches={})",
            self.inner.npv.amount(),
            self.inner.expected_loss.amount(),
            self.inner.num_paths,
            self.inner.tranche_results.len()
        )
    }
}

crate::bindings::macros::wire_methods!(
    PyStochasticPricingResult,
    StochasticPricingResult,
    "StochasticPricingResult",
    module = "finstack_quant.valuations.instruments._structured_credit.stochastic_result",
    to_dict
);

impl PyStochasticPricingResult {
    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        let table = self.inner.to_table().map_err(core_to_py)?;
        PyArrowTable::from_envelope(&table)
    }
}

crate::bindings::macros::tabular_methods!(
    PyStochasticPricingResult,
    "StochasticPricingResult",
    module = "finstack_quant.valuations.instruments._structured_credit.stochastic_result"
);

crate::bindings::macros::py_getters!(PyStochasticPricingResult |s| {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._structured_credit.stochastic_result", "StochasticPricingResult.npv")]
    npv -> PyMoney = PyMoney::from_inner(s.inner.npv);

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._structured_credit.stochastic_result", "StochasticPricingResult.dirty_price")]
    dirty_price -> f64 = s.inner.dirty_price;

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._structured_credit.stochastic_result", "StochasticPricingResult.expected_loss")]
    expected_loss -> PyMoney = PyMoney::from_inner(s.inner.expected_loss);

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._structured_credit.stochastic_result", "StochasticPricingResult.unexpected_loss")]
    unexpected_loss -> PyMoney = PyMoney::from_inner(s.inner.unexpected_loss);

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._structured_credit.stochastic_result", "StochasticPricingResult.expected_shortfall")]
    expected_shortfall -> PyMoney = PyMoney::from_inner(s.inner.expected_shortfall);

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._structured_credit.stochastic_result", "StochasticPricingResult.es_confidence")]
    es_confidence -> f64 = s.inner.es_confidence;

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._structured_credit.stochastic_result", "StochasticPricingResult.pv_std_error")]
    pv_std_error -> f64 = s.inner.pv_std_error;

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._structured_credit.stochastic_result", "StochasticPricingResult.pv_confidence_interval")]
    pv_confidence_interval -> (f64, f64) = s.inner.pv_confidence_interval;

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._structured_credit.stochastic_result", "StochasticPricingResult.num_paths")]
    num_paths -> usize = s.inner.num_paths;

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._structured_credit.stochastic_result", "StochasticPricingResult.unfunded_draw_path_fraction")]
    unfunded_draw_path_fraction -> f64 = s.inner.unfunded_draw_path_fraction;

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._structured_credit.stochastic_result", "StochasticPricingResult.expected_collateral_draws")]
    expected_collateral_draws -> PyMoney = PyMoney::from_inner(s.inner.expected_collateral_draws);

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._structured_credit.stochastic_result", "StochasticPricingResult.draw_option_cost")]
    draw_option_cost -> PyMoney = PyMoney::from_inner(s.inner.draw_option_cost);

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._structured_credit.stochastic_result", "StochasticPricingResult.draw_option_cost_paths")]
    draw_option_cost_paths -> Vec<f64> = s.inner.draw_option_cost_paths.clone();
});
