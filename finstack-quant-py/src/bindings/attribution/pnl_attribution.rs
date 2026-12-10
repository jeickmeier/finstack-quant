//! PnlAttribution Python wrapper.

use crate::bindings::core::table::PyArrowTable;
use crate::bindings::date_utils::date_to_py;
use crate::bindings::json_bridge::serde_to_py;
use crate::bindings::macros::{
    py_getters, py_py_getters, serde_getters, tabular_methods, wire_methods,
};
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

py_getters!(PyPnlAttribution("PnlAttribution", module = "finstack_quant.attribution._pnl_attribution") |s| {
    total_pnl -> f64 = s.inner.total_pnl.amount();
    mark_to_market_pnl -> Option<f64> = s.inner.mark_to_market_pnl.map(|m| m.amount());
    pv_t0 -> Option<f64> = s.inner.pv_t0.map(|m| m.amount());
    pv_t1 -> Option<f64> = s.inner.pv_t1.map(|m| m.amount());
    carry -> f64 = s.inner.carry.amount();
    rates_curves_pnl -> f64 = s.inner.rates_curves_pnl.amount();
    credit_curves_pnl -> f64 = s.inner.credit_curves_pnl.amount();
    inflation_curves_pnl -> f64 = s.inner.inflation_curves_pnl.amount();
    correlations_pnl -> f64 = s.inner.correlations_pnl.amount();
    fx_pnl -> f64 = s.inner.fx_pnl.amount();
    fx_translation_pnl -> f64 = s.inner.fx_translation_pnl.amount();
    vol_pnl -> f64 = s.inner.vol_pnl.amount();
    cross_factor_pnl -> f64 = s.inner.cross_factor_pnl.amount();
    model_params_pnl -> f64 = s.inner.model_params_pnl.amount();
    market_scalars_pnl -> f64 = s.inner.market_scalars_pnl.amount();
    residual -> f64 = s.inner.residual.amount();
    currency -> String = s.inner.total_pnl.currency().to_string();
    instrument_id -> &str = &s.inner.meta.instrument_id;
    method -> String = s.inner.meta.method.as_str().to_owned();
    num_repricings -> usize = s.inner.meta.num_repricings;
    residual_pct -> Option<f64> = s.inner.meta.residual_pct;
    notes -> Vec<String> = s.inner.meta.notes.clone();
    result_invalid -> bool = s.inner.result_invalid;
    tolerance_abs -> f64 = s.inner.meta.tolerance_abs;
    tolerance_pct -> f64 = s.inner.meta.tolerance_pct;
});
py_py_getters!(PyPnlAttribution("PnlAttribution", module = "finstack_quant.attribution._pnl_attribution") |s, py, 'py| {
    t0 -> PyResult<Bound<'py, PyAny>> = date_to_py(py, s.inner.meta.t0);
    t1 -> PyResult<Bound<'py, PyAny>> = date_to_py(py, s.inner.meta.t1);
});
serde_getters!(
    PyPnlAttribution(
        "PnlAttribution",
        module = "finstack_quant.attribution._pnl_attribution"
    ) | s
        | {
            rounding = &s.inner.meta.rounding;
            fx_policy = &s.inner.meta.fx_policy;
            execution_policy = &s.inner.meta.execution_policy;
            waterfall_steps = &s.inner.waterfall_steps;
            sensitivity_steps = &s.inner.sensitivity_steps;
            carry_detail = &s.inner.carry_detail;
            rates_detail = &s.inner.rates_detail;
            credit_detail = &s.inner.credit_detail;
            inflation_detail = &s.inner.inflation_detail;
            correlations_detail = &s.inner.correlations_detail;
            fx_detail = &s.inner.fx_detail;
            vol_detail = &s.inner.vol_detail;
            cross_factor_detail = &s.inner.cross_factor_detail;
            model_params_detail = &s.inner.model_params_detail;
            scalars_detail = &s.inner.scalars_detail;
            credit_factor_detail = &s.inner.credit_factor_detail;
            credit_carry_decomposition = &s.inner.credit_carry_decomposition;
        }
);

#[pymethods]
impl PyPnlAttribution {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.attribution._pnl_attribution", "PnlAttribution.required_metrics")]
    fn required_metrics(&self) -> Vec<String> {
        self.inner
            .required_metrics()
            .into_iter()
            .map(|metric| metric.to_string())
            .collect()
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
            "PnlAttribution(id={:?}, method={}, total_pnl={:.2} {}, residual_pct={})",
            self.inner.meta.instrument_id,
            self.inner.meta.method,
            self.inner.total_pnl.amount(),
            self.inner.total_pnl.currency(),
            self.inner
                .meta
                .residual_pct
                .map_or_else(|| "None".to_string(), |pct| format!("{pct:.2}%")),
        )
    }
}

wire_methods!(
    PyPnlAttribution,
    finstack_quant_attribution::PnlAttribution,
    "PnlAttribution",
    module = "finstack_quant.attribution._pnl_attribution"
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
