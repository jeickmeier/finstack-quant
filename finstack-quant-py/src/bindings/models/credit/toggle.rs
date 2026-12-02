//! Credit state and PIK toggle exercise model Python bindings.

use crate::bindings::core::table::PyArrowTable;
use crate::bindings::extract;
use crate::bindings::json_bridge::serde_to_py;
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
    #[pyo3(signature = (hazard_rate=None, distance_to_default=None, leverage=None, accreted_notional=None, coupon_due=None, asset_value=None))]
    #[pyo3(
        text_signature = "(hazard_rate=None, distance_to_default=None, leverage=None, accreted_notional=None, coupon_due=None, asset_value=None)"
    )]
    fn new(
        hazard_rate: Option<f64>,
        distance_to_default: Option<f64>,
        leverage: Option<f64>,
        accreted_notional: Option<f64>,
        coupon_due: Option<f64>,
        asset_value: Option<f64>,
    ) -> PyResult<Self> {
        let defaults = CreditState::default();
        CreditState::new(
            hazard_rate.unwrap_or(defaults.hazard_rate),
            distance_to_default.or(defaults.distance_to_default),
            leverage.unwrap_or(defaults.leverage),
            accreted_notional.unwrap_or(defaults.accreted_notional),
            coupon_due.unwrap_or(defaults.coupon_due),
            asset_value.or(defaults.asset_value),
        )
        .map(|inner| Self { inner })
        .map_err(core_to_py)
    }
}

serde_repr!(PyCreditState, "CreditState");

py_getters!(PyCreditState("CreditState", module = "finstack_quant.models.credit._toggle") |s| {
    hazard_rate -> f64 = s.inner.hazard_rate;
    distance_to_default -> Option<f64> = s.inner.distance_to_default;
    leverage -> f64 = s.inner.leverage;
    accreted_notional -> f64 = s.inner.accreted_notional;
    coupon_due -> f64 = s.inner.coupon_due;
    asset_value -> Option<f64> = s.inner.asset_value;
});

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
    #[pyo3(text_signature = "($self, state, u)")]
    fn should_pik(&self, py: Python<'_>, state: &PyCreditState, u: f64) -> PyResult<bool> {
        py.detach(|| self.inner.should_pik(&state.inner, u))
            .map_err(core_to_py)
    }

    #[doc = pydoc!("finstack_quant.models.credit._toggle", "ToggleExerciseModel.optimal")]
    #[staticmethod]
    #[pyo3(text_signature = "(nested_paths, asset_vol, risk_free_rate, horizon)")]
    fn optimal(
        nested_paths: usize,
        asset_vol: f64,
        risk_free_rate: f64,
        horizon: f64,
    ) -> PyResult<Self> {
        ToggleExerciseModel::optimal(nested_paths, asset_vol, risk_free_rate, horizon)
            .map(|inner| Self { inner })
            .map_err(core_to_py)
    }
}

py_getters!(PyToggleExerciseModel("ToggleExerciseModel", module = "finstack_quant.models.credit._toggle") |s| {
    kind -> PyResult<String> = extract::tag(&s.inner);
});

py_py_getters!(PyToggleExerciseModel("ToggleExerciseModel", module = "finstack_quant.models.credit._toggle") |s, py, 'py| {
    params -> PyResult<Bound<'py, PyAny>> = match &s.inner {
        ToggleExerciseModel::Threshold(spec) => serde_to_py(py, spec),
        ToggleExerciseModel::Stochastic(spec) => serde_to_py(py, spec),
        ToggleExerciseModel::OptimalExercise(spec) => serde_to_py(py, spec),
    };
});

serde_repr!(PyToggleExerciseModel, "ToggleExerciseModel");

wire_methods!(
    PyToggleExerciseModel,
    ToggleExerciseModel,
    "ToggleExerciseModel",
    module = "finstack_quant.models.credit._toggle"
);
