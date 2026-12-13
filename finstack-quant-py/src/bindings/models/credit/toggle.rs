//! Credit state and PIK toggle exercise model Python bindings.

use crate::bindings::core::table::PyArrowTable;
use crate::bindings::dataframe_utils::optional_real;
use crate::bindings::extract;
use crate::bindings::json_bridge::{py_to_serde, serde_to_py};
use crate::bindings::macros::{
    py_getters, py_py_getters, serde_repr, tabular_methods, wire_methods,
};
use crate::bindings::pydoc::pydoc;
use crate::errors::core_to_py;
use finstack_quant_models::credit::{
    CreditState, CreditStateVariable, ThresholdDirection, ToggleExerciseModel,
};
use pyo3::prelude::*;

#[doc = pydoc!("finstack_quant.models.credit._toggle", "CreditState")]
#[pyclass(
    name = "CreditState",
    module = "finstack_quant.models.credit",
    frozen,
    skip_from_py_object
)]
#[derive(Clone)]
pub(crate) struct PyCreditState {
    pub(crate) inner: CreditState,
}

#[pymethods]
impl PyCreditState {
    #[doc = pydoc!("finstack_quant.models.credit._toggle", "CreditState.__init__")]
    #[new]
    #[pyo3(text_signature = "(params)")]
    fn new(params: &Bound<'_, PyAny>) -> PyResult<Self> {
        Ok(Self {
            inner: py_to_serde(params.py(), params, "CreditState")?,
        })
    }
}

serde_repr!(PyCreditState, "CreditState");

impl PyCreditState {
    fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        let table = self.inner.to_table().map_err(core_to_py)?;
        PyArrowTable::from_envelope(&table)
    }
}

tabular_methods!(
    PyCreditState,
    "CreditState",
    module = "finstack_quant.models.credit._toggle"
);
wire_methods!(
    PyCreditState,
    CreditState,
    "CreditState",
    module = "finstack_quant.models.credit._toggle"
);

#[doc = pydoc!("finstack_quant.models.credit._toggle", "ToggleExerciseModel")]
#[pyclass(
    name = "ToggleExerciseModel",
    module = "finstack_quant.models.credit",
    frozen,
    eq,
    skip_from_py_object
)]
#[derive(Clone, PartialEq)]
pub(crate) struct PyToggleExerciseModel {
    pub(crate) inner: ToggleExerciseModel,
}

#[pymethods]
impl PyToggleExerciseModel {
    #[doc = pydoc!("finstack_quant.models.credit._toggle", "ToggleExerciseModel.threshold")]
    #[staticmethod]
    #[pyo3(text_signature = "(variable, threshold, direction)")]
    fn threshold(variable: &str, threshold: f64, direction: &str) -> PyResult<Self> {
        let variable =
            crate::bindings::extract::parse_label::<CreditStateVariable>(variable, "variable")?;
        let direction =
            crate::bindings::extract::parse_label::<ThresholdDirection>(direction, "direction")?;
        ToggleExerciseModel::threshold(variable, threshold, direction)
            .map(|inner| Self { inner })
            .map_err(core_to_py)
    }

    #[doc = pydoc!("finstack_quant.models.credit._toggle", "ToggleExerciseModel.stochastic")]
    #[staticmethod]
    #[pyo3(text_signature = "(variable, intercept, sensitivity)")]
    fn stochastic(variable: &str, intercept: f64, sensitivity: f64) -> PyResult<Self> {
        let variable =
            crate::bindings::extract::parse_label::<CreditStateVariable>(variable, "variable")?;
        ToggleExerciseModel::stochastic(variable, intercept, sensitivity)
            .map(|inner| Self { inner })
            .map_err(core_to_py)
    }

    #[doc = pydoc!("finstack_quant.models.credit._toggle", "ToggleExerciseModel.should_pik")]
    #[pyo3(signature = (state, u=None), text_signature = "($self, state, u=None)")]
    fn should_pik(
        &self,
        py: Python<'_>,
        state: &PyCreditState,
        #[pyo3(from_py_with = optional_real)] u: Option<f64>,
    ) -> PyResult<bool> {
        py.detach(|| self.inner.should_pik(&state.inner, u))
            .map_err(core_to_py)
    }

    #[doc = pydoc!("finstack_quant.models.credit._toggle", "ToggleExerciseModel.equity_comparison")]
    #[staticmethod]
    #[pyo3(text_signature = "(params)")]
    fn equity_comparison(params: &Bound<'_, PyAny>) -> PyResult<Self> {
        let params = py_to_serde(params.py(), params, "EquityComparisonParams")?;
        ToggleExerciseModel::equity_comparison(params)
            .map(|inner| Self { inner })
            .map_err(core_to_py)
    }

    #[doc = pydoc!("finstack_quant.models.credit._toggle", "ToggleExerciseModel.compare_equity")]
    #[pyo3(text_signature = "($self, state)")]
    fn compare_equity<'py>(
        &self,
        py: Python<'py>,
        state: &PyCreditState,
    ) -> PyResult<Bound<'py, PyAny>> {
        let result = py
            .detach(|| self.inner.compare_equity(&state.inner))
            .map_err(core_to_py)?;
        serde_to_py(py, &result)
    }
}

py_getters!(PyToggleExerciseModel("ToggleExerciseModel", module = "finstack_quant.models.credit._toggle") |s| {
    kind -> PyResult<String> = extract::tag(&s.inner);
});

py_py_getters!(PyToggleExerciseModel("ToggleExerciseModel", module = "finstack_quant.models.credit._toggle") |s, py, 'py| {
    params -> PyResult<Bound<'py, PyAny>> = match &s.inner {
        ToggleExerciseModel::Threshold(spec) => serde_to_py(py, spec),
        ToggleExerciseModel::Stochastic(spec) => serde_to_py(py, spec),
        ToggleExerciseModel::EquityComparison(spec) => serde_to_py(py, spec),
    };
});

serde_repr!(PyToggleExerciseModel, "ToggleExerciseModel");

wire_methods!(
    PyToggleExerciseModel,
    ToggleExerciseModel,
    "ToggleExerciseModel",
    module = "finstack_quant.models.credit._toggle"
);
