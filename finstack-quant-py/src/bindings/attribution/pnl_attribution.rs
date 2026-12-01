//! PnlAttribution Python wrapper.

use crate::bindings::core::table::PyArrowTable;
use crate::bindings::date_utils::date_to_py;
use crate::bindings::json_bridge::serde_to_py;
use crate::bindings::macros::tabular_methods;
use crate::errors::core_to_py;
use finstack_quant_attribution::PnlAttribution;
use pyo3::prelude::*;

pub(super) fn wide_attribution_table<'a>(
    attributions: impl IntoIterator<Item = &'a PnlAttribution>,
) -> PyResult<PyArrowTable> {
    PyArrowTable::from_envelope(&PnlAttribution::compare(attributions).map_err(core_to_py)?)
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.attribution._pnl_attribution", "PnlAttribution")]
#[pyclass(
    name = "PnlAttribution",
    module = "finstack_quant.attribution",
    frozen,
    skip_from_py_object
)]
#[derive(Clone)]
pub(crate) struct PyPnlAttribution {
    pub(crate) inner: finstack_quant_attribution::PnlAttribution,
}

#[pymethods]
impl PyPnlAttribution {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.attribution._pnl_attribution", "PnlAttribution.t0")]
    #[getter]
    fn t0<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        date_to_py(py, self.inner.meta.t0)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.attribution._pnl_attribution", "PnlAttribution.t1")]
    #[getter]
    fn t1<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        date_to_py(py, self.inner.meta.t1)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.attribution._pnl_attribution", "PnlAttribution.required_metrics")]
    fn required_metrics(&self) -> Vec<String> {
        self.inner
            .required_metrics()
            .into_iter()
            .map(|metric| metric.to_string())
            .collect()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.attribution._pnl_attribution", "PnlAttribution.rounding")]
    #[getter]
    fn rounding<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        serde_to_py(py, &self.inner.meta.rounding)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.attribution._pnl_attribution", "PnlAttribution.fx_policy")]
    #[getter]
    fn fx_policy<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        serde_to_py(py, &self.inner.meta.fx_policy)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.attribution._pnl_attribution", "PnlAttribution.execution_policy")]
    #[getter]
    fn execution_policy<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        serde_to_py(py, &self.inner.meta.execution_policy)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.attribution._pnl_attribution", "PnlAttribution.waterfall_steps")]
    #[getter]
    fn waterfall_steps<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        serde_to_py(py, &self.inner.waterfall_steps)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.attribution._pnl_attribution", "PnlAttribution.sensitivity_steps")]
    #[getter]
    fn sensitivity_steps<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        serde_to_py(py, &self.inner.sensitivity_steps)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.attribution._pnl_attribution", "PnlAttribution.carry_detail")]
    #[getter]
    fn carry_detail<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        serde_to_py(py, &self.inner.carry_detail)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.attribution._pnl_attribution", "PnlAttribution.rates_detail")]
    #[getter]
    fn rates_detail<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        serde_to_py(py, &self.inner.rates_detail)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.attribution._pnl_attribution", "PnlAttribution.credit_detail")]
    #[getter]
    fn credit_detail<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        serde_to_py(py, &self.inner.credit_detail)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.attribution._pnl_attribution", "PnlAttribution.inflation_detail")]
    #[getter]
    fn inflation_detail<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        serde_to_py(py, &self.inner.inflation_detail)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.attribution._pnl_attribution", "PnlAttribution.correlations_detail")]
    #[getter]
    fn correlations_detail<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        serde_to_py(py, &self.inner.correlations_detail)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.attribution._pnl_attribution", "PnlAttribution.fx_detail")]
    #[getter]
    fn fx_detail<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        serde_to_py(py, &self.inner.fx_detail)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.attribution._pnl_attribution", "PnlAttribution.vol_detail")]
    #[getter]
    fn vol_detail<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        serde_to_py(py, &self.inner.vol_detail)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.attribution._pnl_attribution", "PnlAttribution.cross_factor_detail")]
    #[getter]
    fn cross_factor_detail<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        serde_to_py(py, &self.inner.cross_factor_detail)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.attribution._pnl_attribution", "PnlAttribution.model_params_detail")]
    #[getter]
    fn model_params_detail<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        serde_to_py(py, &self.inner.model_params_detail)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.attribution._pnl_attribution", "PnlAttribution.scalars_detail")]
    #[getter]
    fn scalars_detail<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        serde_to_py(py, &self.inner.scalars_detail)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.attribution._pnl_attribution", "PnlAttribution.credit_factor_detail")]
    #[getter]
    fn credit_factor_detail<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        serde_to_py(py, &self.inner.credit_factor_detail)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.attribution._pnl_attribution", "PnlAttribution.credit_carry_decomposition")]
    #[getter]
    fn credit_carry_decomposition<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        serde_to_py(py, &self.inner.credit_carry_decomposition)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.attribution._pnl_attribution", "PnlAttribution.pct_of_total")]
    #[pyo3(text_signature = "($self, amount)")]
    fn pct_of_total(&self, amount: f64) -> Option<f64> {
        self.inner.pct_of_total(amount)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.attribution._pnl_attribution", "PnlAttribution.pct_of_total_by_bucket")]
    #[pyo3(text_signature = "($self)")]
    fn pct_of_total_by_bucket<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        serde_to_py(py, &self.inner.pct_of_total_by_bucket())
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.attribution._pnl_attribution", "PnlAttribution.residual_within_tolerance")]
    #[pyo3(signature = (pct_tolerance=None, abs_tolerance=None))]
    fn residual_within_tolerance(
        &self,
        pct_tolerance: Option<f64>,
        abs_tolerance: Option<f64>,
    ) -> bool {
        self.inner
            .residual_within_tolerance(pct_tolerance, abs_tolerance)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.attribution._pnl_attribution", "PnlAttribution.validate_currencies")]
    fn validate_currencies(&self) -> PyResult<()> {
        self.inner
            .validate_currencies()
            .map_err(crate::errors::core_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.attribution._pnl_attribution", "PnlAttribution.explain")]
    #[pyo3(signature = (show_zeros = false))]
    fn explain(&self, show_zeros: bool) -> String {
        self.inner.explain(show_zeros)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.attribution._pnl_attribution", "PnlAttribution.compare")]
    #[staticmethod]
    fn compare(attributions: Vec<PyRef<'_, Self>>) -> PyResult<PyArrowTable> {
        wide_attribution_table(attributions.iter().map(|attribution| &attribution.inner))
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.attribution._pnl_attribution", "PnlAttribution.to_long_table")]
    fn to_long_table(&self) -> PyResult<PyArrowTable> {
        PyArrowTable::from_envelope(&self.inner.to_long_table().map_err(core_to_py)?)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.attribution._pnl_attribution", "PnlAttribution.to_waterfall_steps_table")]
    fn to_waterfall_steps_table(&self) -> PyResult<PyArrowTable> {
        PyArrowTable::from_envelope(&self.inner.to_waterfall_steps_table().map_err(core_to_py)?)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.attribution._pnl_attribution", "PnlAttribution.to_sensitivity_steps_table")]
    fn to_sensitivity_steps_table(&self) -> PyResult<PyArrowTable> {
        PyArrowTable::from_envelope(
            &self
                .inner
                .to_sensitivity_steps_table()
                .map_err(core_to_py)?,
        )
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.attribution._pnl_attribution", "PnlAttribution.to_carry_detail_table")]
    fn to_carry_detail_table(&self) -> PyResult<PyArrowTable> {
        PyArrowTable::from_envelope(&self.inner.to_carry_detail_table().map_err(core_to_py)?)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.attribution._pnl_attribution", "PnlAttribution.to_credit_factor_table")]
    fn to_credit_factor_table(&self) -> PyResult<PyArrowTable> {
        PyArrowTable::from_envelope(&self.inner.to_credit_factor_table().map_err(core_to_py)?)
    }

    fn __repr__(&self) -> String {
        format!(
            "PnlAttribution(id={:?}, method={}, total_pnl={:.2} {}, residual_pct={:.2}%)",
            self.inner.meta.instrument_id,
            self.inner.meta.method,
            self.inner.total_pnl.amount(),
            self.inner.total_pnl.currency(),
            self.inner.meta.residual_pct,
        )
    }
}

crate::bindings::macros::py_getters!(PyPnlAttribution |s| {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.attribution._pnl_attribution", "PnlAttribution.total_pnl")]
    total_pnl -> f64 = s.inner.total_pnl.amount();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.attribution._pnl_attribution", "PnlAttribution.mark_to_market_pnl")]
    mark_to_market_pnl -> Option<f64> = s.inner.mark_to_market_pnl.map(|m| m.amount());
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.attribution._pnl_attribution", "PnlAttribution.pv_t0")]
    pv_t0 -> Option<f64> = s.inner.pv_t0.map(|m| m.amount());
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.attribution._pnl_attribution", "PnlAttribution.pv_t1")]
    pv_t1 -> Option<f64> = s.inner.pv_t1.map(|m| m.amount());
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.attribution._pnl_attribution", "PnlAttribution.carry")]
    carry -> f64 = s.inner.carry.amount();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.attribution._pnl_attribution", "PnlAttribution.rates_curves_pnl")]
    rates_curves_pnl -> f64 = s.inner.rates_curves_pnl.amount();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.attribution._pnl_attribution", "PnlAttribution.credit_curves_pnl")]
    credit_curves_pnl -> f64 = s.inner.credit_curves_pnl.amount();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.attribution._pnl_attribution", "PnlAttribution.inflation_curves_pnl")]
    inflation_curves_pnl -> f64 = s.inner.inflation_curves_pnl.amount();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.attribution._pnl_attribution", "PnlAttribution.correlations_pnl")]
    correlations_pnl -> f64 = s.inner.correlations_pnl.amount();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.attribution._pnl_attribution", "PnlAttribution.fx_pnl")]
    fx_pnl -> f64 = s.inner.fx_pnl.amount();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.attribution._pnl_attribution", "PnlAttribution.fx_translation_pnl")]
    fx_translation_pnl -> f64 = s.inner.fx_translation_pnl.amount();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.attribution._pnl_attribution", "PnlAttribution.vol_pnl")]
    vol_pnl -> f64 = s.inner.vol_pnl.amount();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.attribution._pnl_attribution", "PnlAttribution.cross_factor_pnl")]
    cross_factor_pnl -> f64 = s.inner.cross_factor_pnl.amount();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.attribution._pnl_attribution", "PnlAttribution.model_params_pnl")]
    model_params_pnl -> f64 = s.inner.model_params_pnl.amount();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.attribution._pnl_attribution", "PnlAttribution.market_scalars_pnl")]
    market_scalars_pnl -> f64 = s.inner.market_scalars_pnl.amount();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.attribution._pnl_attribution", "PnlAttribution.residual")]
    residual -> f64 = s.inner.residual.amount();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.attribution._pnl_attribution", "PnlAttribution.currency")]
    currency -> String = s.inner.total_pnl.currency().to_string();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.attribution._pnl_attribution", "PnlAttribution.instrument_id")]
    instrument_id -> &str = &s.inner.meta.instrument_id;
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.attribution._pnl_attribution", "PnlAttribution.method")]
    method -> String = s.inner.meta.method.as_str().to_owned();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.attribution._pnl_attribution", "PnlAttribution.num_repricings")]
    num_repricings -> usize = s.inner.meta.num_repricings;
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.attribution._pnl_attribution", "PnlAttribution.residual_pct")]
    residual_pct -> f64 = s.inner.meta.residual_pct;
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.attribution._pnl_attribution", "PnlAttribution.notes")]
    notes -> Vec<String> = s.inner.meta.notes.clone();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.attribution._pnl_attribution", "PnlAttribution.result_invalid")]
    result_invalid -> bool = s.inner.result_invalid;
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.attribution._pnl_attribution", "PnlAttribution.tolerance_abs")]
    tolerance_abs -> f64 = s.inner.meta.tolerance_abs;
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.attribution._pnl_attribution", "PnlAttribution.tolerance_pct")]
    tolerance_pct -> f64 = s.inner.meta.tolerance_pct;
});

crate::bindings::macros::wire_methods!(
    PyPnlAttribution,
    finstack_quant_attribution::PnlAttribution,
    "PnlAttribution",
    module = "finstack_quant.attribution._pnl_attribution",
    to_dict
);

impl PyPnlAttribution {
    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        PyArrowTable::from_envelope(&self.inner.to_table().map_err(core_to_py)?)
    }
}

tabular_methods!(
    PyPnlAttribution,
    "PnlAttribution",
    module = "finstack_quant.attribution._pnl_attribution"
);
