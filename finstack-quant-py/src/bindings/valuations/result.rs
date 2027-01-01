//! Python wrapper for `ValuationResult`.

use crate::bindings::core::money::PyMoney;
use crate::bindings::core::table::PyArrowTable;
use crate::bindings::macros::{
    plot_accessor, py_getters, py_py_getters, serde_getters, tabular_methods, wire_methods,
};
use crate::bindings::models::capture::PyPricingCapture;
use crate::bindings::pydoc::pydoc;
use crate::errors::{core_to_py, serde_json_to_py};
use pyo3::prelude::*;
use pyo3::types::PyDict;

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations._result", "ValuationResult")]
#[pyclass(name = "ValuationResult", module = "finstack_quant.valuations", frozen)]
#[derive(Clone)]
pub(crate) struct PyValuationResult {
    pub(crate) inner: finstack_quant_valuations::results::ValuationResult,
}

impl PyValuationResult {
    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        let table = self.inner.to_table().map_err(core_to_py)?;
        PyArrowTable::from_envelope(&table)
    }
}

tabular_methods!(
    PyValuationResult,
    "ValuationResult",
    module = "finstack_quant.valuations._result"
);

plot_accessor!(
    PyValuationResult,
    "ValuationResult",
    module = "finstack_quant.valuations._result"
);

wire_methods!(
    PyValuationResult,
    finstack_quant_valuations::results::ValuationResult,
    "ValuationResult",
    module = "finstack_quant.valuations._result"
);

#[pymethods]
impl PyValuationResult {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations._result", "ValuationResult.get_metric")]
    #[pyo3(text_signature = "($self, key)")]
    fn get_metric(&self, key: &str) -> Option<f64> {
        self.inner.get_metric(key)
    }

    fn __getitem__(&self, key: &str) -> PyResult<f64> {
        self.inner.get_metric(key).ok_or_else(|| {
            let closest = self.inner.closest_metric_keys(key, 5);
            let hint = if closest.is_empty() {
                String::new()
            } else {
                format!("; closest keys: {}", closest.join(", "))
            };
            crate::errors::key_error(format!(
                "metric '{key}' is not on this result ({} measures){hint}",
                self.inner.get_measures().len()
            ))
        })
    }

    fn __contains__(&self, key: &str) -> bool {
        self.inner.get_metric(key).is_some()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations._result", "ValuationResult.metric_series")]
    #[pyo3(text_signature = "($self, base)")]
    fn metric_series(&self, base: &str) -> PyResult<Vec<(Vec<String>, f64)>> {
        let base = base.parse().map_err(crate::errors::core_to_py)?;
        Ok(self.inner.metric_series(&base))
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations._result", "ValuationResult.metric_series_table")]
    #[pyo3(text_signature = "($self, base)")]
    fn metric_series_table(&self, base: &str) -> PyResult<PyArrowTable> {
        let table = self.inner.metric_series_table(base).map_err(core_to_py)?;
        PyArrowTable::from_envelope(&table)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations._result", "ValuationResult.to_long_table")]
    #[pyo3(text_signature = "($self)")]
    fn to_long_table(&self) -> PyResult<PyArrowTable> {
        let table = self.inner.to_long_table().map_err(core_to_py)?;
        PyArrowTable::from_envelope(&table)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations._result", "ValuationResult.metric_units")]
    #[pyo3(text_signature = "($self)")]
    fn metric_units<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyDict>> {
        let dict = PyDict::new(py);
        for (key, unit) in self.inner.metric_units() {
            dict.set_item(key, unit.as_str())?;
        }
        Ok(dict)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations._result", "ValuationResult.estimates")]
    #[getter]
    fn estimates<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyDict>> {
        let dict = PyDict::new(py);
        for (name, estimate) in self.inner.estimates() {
            dict.set_item(
                name,
                crate::bindings::models::monte_carlo::results::PyMoneyEstimate::from_inner(
                    estimate.clone(),
                ),
            )?;
        }
        Ok(dict)
    }

    #[doc = pydoc!("finstack_quant.valuations._result", "ValuationResult.concat")]
    #[staticmethod]
    fn concat(results: Vec<PyRef<'_, Self>>) -> PyResult<PyArrowTable> {
        let table = finstack_quant_valuations::results::ValuationResult::concat(
            results.iter().map(|result| &result.inner),
        )
        .map_err(core_to_py)?;
        PyArrowTable::from_envelope(&table)
    }

    // Foreign operands compare unequal immediately. Compare persisted JSON values
    // including metadata and propagate serialization errors.
    fn __eq__(&self, other: &Bound<'_, PyAny>) -> PyResult<bool> {
        let Ok(other) = other.cast::<Self>() else {
            return Ok(false);
        };
        let lhs = serde_json::to_value(&self.inner)
            .map_err(|err| serde_json_to_py(err, "ValuationResult comparison"))?;
        let rhs = serde_json::to_value(&other.borrow().inner)
            .map_err(|err| serde_json_to_py(err, "ValuationResult comparison"))?;
        Ok(lhs == rhs)
    }

    fn __repr__(&self) -> String {
        format!(
            "ValuationResult(id={:?}, price={:.4}, currency={}, metrics={})",
            self.inner.instrument_id,
            self.inner.value.amount(),
            self.inner.value.currency(),
            self.inner.get_measures().len()
        )
    }
}

#[pymethods]
impl PyValuationResult {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations._result", "ValuationResult.capture")]
    #[getter]
    fn capture(slf: &Bound<'_, Self>) -> Option<PyPricingCapture> {
        PyPricingCapture::from_parent(slf, |owner| owner.get().inner.capture.as_ref())
    }
}

py_getters!(PyValuationResult("ValuationResult", module = "finstack_quant.valuations._result") |s| {
    instrument_id -> &str = &s.inner.instrument_id;

    schema_version -> u32 = s.inner.schema_version.into();

    price -> f64 = s.inner.value.amount();

    value -> crate::bindings::core::money::PyMoney = PyMoney::from_inner(s.inner.value);

    currency -> String = s.inner.value.currency().to_string();
});

py_py_getters!(PyValuationResult("ValuationResult", module = "finstack_quant.valuations._result") |s, py, 'py| {
    as_of -> PyResult<Bound<'py, PyAny>> = crate::bindings::date_utils::date_to_py(py, s.inner.as_of);
    metrics -> PyResult<Bound<'py, PyDict>> = {
        let dict = PyDict::new(py);
        for (key, value) in s.inner.get_measures() {
            dict.set_item(key.as_str(), *value)?;
        }
        Ok(dict)
    };
    metric_conventions -> PyResult<Bound<'py, PyDict>> = {
        let dict = PyDict::new(py);
        for (key, convention) in s.inner.get_metric_conventions() {
            dict.set_item(
                key.as_str(),
                crate::bindings::json_bridge::serde_to_py(py, convention)?,
            )?;
        }
        Ok(dict)
    };
});

serde_getters!(
    PyValuationResult(
        "ValuationResult",
        module = "finstack_quant.valuations._result"
    ) | s
        | {
            provenance = &s.inner.provenance;
            explanation = &s.inner.explanation;
            meta = &s.inner.meta;
            details = &s.inner.details;
            metric_failure = &s.inner.metric_failure;
        }
);
