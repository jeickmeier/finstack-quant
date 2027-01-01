//! Typed stochastic pricing result of a structured-credit deal.

use crate::bindings::models::capture::PyPricingCapture;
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
    frozen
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
    module = "finstack_quant.valuations.instruments._structured_credit.stochastic_result"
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

#[pymethods]
impl PyStochasticPricingResult {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._structured_credit.stochastic_result", "StochasticPricingResult.capture")]
    #[getter]
    fn capture(slf: &Bound<'_, Self>) -> Option<PyPricingCapture> {
        PyPricingCapture::from_parent(slf, |owner| owner.get().inner.capture.as_deref())
    }
}

crate::bindings::macros::py_getters!(PyStochasticPricingResult("StochasticPricingResult", module = "finstack_quant.valuations.instruments._structured_credit.stochastic_result") |s| {
    npv -> PyMoney = PyMoney::from_inner(s.inner.npv);

    clean_price -> Option<f64> = s.inner.clean_price;

    dirty_price -> Option<f64> = s.inner.dirty_price;

    expected_loss -> PyMoney = PyMoney::from_inner(s.inner.expected_loss);

    unexpected_loss -> PyMoney = PyMoney::from_inner(s.inner.unexpected_loss);

    expected_shortfall -> PyMoney = PyMoney::from_inner(s.inner.expected_shortfall);

    es_confidence -> f64 = s.inner.es_confidence;

    pv_std_error -> f64 = s.inner.pv_std_error;

    pv_confidence_interval -> (f64, f64) = s.inner.pv_confidence_interval;

    num_paths -> usize = s.inner.num_paths;

    discounting_basis -> PyResult<String> = crate::bindings::extract::label(&s.inner.discounting_basis);

    projection_measure -> PyResult<String> = crate::bindings::extract::label(&s.inner.projection_measure);

    unfunded_draw_path_fraction -> f64 = s.inner.unfunded_draw_path_fraction;

    expected_collateral_draws -> PyMoney = PyMoney::from_inner(s.inner.expected_collateral_draws);

    draw_spread_attribution -> Option<PyMoney> = s.inner.draw_spread_attribution.map(PyMoney::from_inner);
    draw_spread_attribution_std_error -> Option<f64> = s.inner.draw_spread_attribution_std_error;
});
