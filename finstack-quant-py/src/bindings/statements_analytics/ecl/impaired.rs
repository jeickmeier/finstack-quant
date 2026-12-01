//! Stage 3 credit-impaired ECL exposure, evidence, scenario, and calculation bindings.

use crate::bindings::core::dates::daycount::PyDayCount;
use crate::bindings::core::money::{PyMoney, decimal_to_py};
use crate::bindings::core::table::PyArrowTable;
use crate::bindings::date_utils::date_to_py;
use crate::bindings::json_bridge::serde_to_py;
use crate::bindings::macros::{py_getters, tabular_methods, wire_methods};
use crate::bindings::pydoc::pydoc;
use crate::errors::core_to_py;
use finstack_quant_statements_analytics::analysis as rust_ecl;
use pyo3::prelude::*;
use pyo3::types::PyDict;

#[pyclass(
    name = "ImpairedExposure",
    module = "finstack_quant.statements_analytics",
    frozen,
    from_py_object
)]
#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._ecl.impaired", "ImpairedExposure")]
#[derive(Clone)]
pub(super) struct PyImpairedExposure {
    inner: rust_ecl::ImpairedExposure,
}

crate::bindings::macros::serde_repr!(PyImpairedExposure, "ImpairedExposure");

#[pymethods]
impl PyImpairedExposure {
    #[getter]
    #[doc = pydoc!("finstack_quant.statements_analytics._ecl.impaired", "ImpairedExposure.reporting_date")]
    fn reporting_date<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        date_to_py(py, self.inner.reporting_date)
    }

    #[getter]
    #[doc = pydoc!("finstack_quant.statements_analytics._ecl.impaired", "ImpairedExposure.effective_interest_rate")]
    fn effective_interest_rate<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        decimal_to_py(py, self.inner.effective_interest_rate.0)
    }

    #[new]
    #[pyo3(signature = (**fields), text_signature = "(*, exposure_id, carrying_amount_source, carrying_amount, reporting_date, effective_interest_rate, recovery_day_count)")]
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._ecl.impaired", "ImpairedExposure.__init__")]
    fn new(py: Python<'_>, fields: Option<&Bound<'_, PyDict>>) -> PyResult<Self> {
        Ok(Self {
            inner: crate::bindings::module_utils::fields_from_py(py, fields, "ImpairedExposure")?,
        })
    }
}

py_getters!(PyImpairedExposure |this| {
    #[doc = pydoc!("finstack_quant.statements_analytics._ecl.impaired", "ImpairedExposure.exposure_id")]
    exposure_id -> &str = &this.inner.exposure_id;
    #[doc = pydoc!("finstack_quant.statements_analytics._ecl.impaired", "ImpairedExposure.carrying_amount_source")]
    carrying_amount_source -> &str = &this.inner.carrying_amount_source;
    #[doc = pydoc!("finstack_quant.statements_analytics._ecl.impaired", "ImpairedExposure.carrying_amount")]
    carrying_amount -> PyMoney = PyMoney::from_inner(this.inner.carrying_amount);
    #[doc = pydoc!("finstack_quant.statements_analytics._ecl.impaired", "ImpairedExposure.recovery_day_count")]
    recovery_day_count -> PyDayCount = PyDayCount::from_inner(this.inner.recovery_day_count);
});

wire_methods!(
    PyImpairedExposure,
    rust_ecl::ImpairedExposure,
    "ImpairedExposure",
    module = "finstack_quant.statements_analytics._ecl.impaired"
);

#[pyclass(
    name = "RecoveryEvidence",
    module = "finstack_quant.statements_analytics",
    frozen,
    from_py_object
)]
#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._ecl.impaired", "RecoveryEvidence")]
#[derive(Clone)]
pub(super) struct PyRecoveryEvidence {
    inner: rust_ecl::RecoveryEvidence,
}

crate::bindings::macros::serde_repr!(PyRecoveryEvidence, "RecoveryEvidence");

#[pymethods]
impl PyRecoveryEvidence {
    #[getter]
    #[doc = pydoc!("finstack_quant.statements_analytics._ecl.impaired", "RecoveryEvidence.date")]
    fn date<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        date_to_py(py, self.inner.date)
    }

    #[new]
    #[pyo3(signature = (**fields), text_signature = "(*, source_id, amount, date)")]
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._ecl.impaired", "RecoveryEvidence.__init__")]
    fn new(py: Python<'_>, fields: Option<&Bound<'_, PyDict>>) -> PyResult<Self> {
        Ok(Self {
            inner: crate::bindings::module_utils::fields_from_py(py, fields, "RecoveryEvidence")?,
        })
    }
}

py_getters!(PyRecoveryEvidence |this| {
    #[doc = pydoc!("finstack_quant.statements_analytics._ecl.impaired", "RecoveryEvidence.source_id")]
    source_id -> &str = &this.inner.source_id;
    #[doc = pydoc!("finstack_quant.statements_analytics._ecl.impaired", "RecoveryEvidence.amount")]
    amount -> PyMoney = PyMoney::from_inner(this.inner.amount);
});

wire_methods!(
    PyRecoveryEvidence,
    rust_ecl::RecoveryEvidence,
    "RecoveryEvidence",
    module = "finstack_quant.statements_analytics._ecl.impaired"
);

#[pyclass(
    name = "ImpairedEclResult",
    module = "finstack_quant.statements_analytics",
    frozen,
    from_py_object
)]
#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._ecl.impaired", "ImpairedEclResult")]
#[derive(Clone)]
pub(super) struct PyImpairedEclResult {
    inner: rust_ecl::ImpairedEclResult,
}

crate::bindings::macros::serde_repr!(PyImpairedEclResult, "ImpairedEclResult");

py_getters!(PyImpairedEclResult |this| {
    #[doc = pydoc!("finstack_quant.statements_analytics._ecl.impaired", "ImpairedEclResult.exposure")]
    exposure -> PyImpairedExposure = PyImpairedExposure { inner: this.inner.exposure.clone() };
    #[doc = pydoc!("finstack_quant.statements_analytics._ecl.impaired", "ImpairedEclResult.recovery")]
    recovery -> PyRecoveryEvidence = PyRecoveryEvidence { inner: this.inner.recovery.clone() };
    #[doc = pydoc!("finstack_quant.statements_analytics._ecl.impaired", "ImpairedEclResult.present_value_recovery")]
    present_value_recovery -> PyMoney = PyMoney::from_inner(this.inner.present_value_recovery);
    #[doc = pydoc!("finstack_quant.statements_analytics._ecl.impaired", "ImpairedEclResult.signed_shortfall")]
    signed_shortfall -> PyMoney = PyMoney::from_inner(this.inner.signed_shortfall);
    #[doc = pydoc!("finstack_quant.statements_analytics._ecl.impaired", "ImpairedEclResult.allowance")]
    allowance -> PyMoney = PyMoney::from_inner(this.inner.allowance);
    #[doc = pydoc!("finstack_quant.statements_analytics._ecl.impaired", "ImpairedEclResult.time_to_recovery_years")]
    time_to_recovery_years -> f64 = this.inner.time_to_recovery_years;
    #[doc = pydoc!("finstack_quant.statements_analytics._ecl.impaired", "ImpairedEclResult.discount_factor")]
    discount_factor -> f64 = this.inner.discount_factor;
});

wire_methods!(
    PyImpairedEclResult,
    rust_ecl::ImpairedEclResult,
    "ImpairedEclResult",
    module = "finstack_quant.statements_analytics._ecl.impaired"
);

impl PyImpairedEclResult {
    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        let table = self.inner.to_table().map_err(core_to_py)?;
        PyArrowTable::from_envelope(&table)
    }
}

tabular_methods!(
    PyImpairedEclResult,
    "ImpairedEclResult",
    module = "finstack_quant.statements_analytics._ecl.impaired"
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._ecl.impaired", "compute_impaired_ecl")]
#[pyfunction]
pub(super) fn compute_impaired_ecl(
    exposure: &PyImpairedExposure,
    recovery: &PyRecoveryEvidence,
) -> PyResult<PyImpairedEclResult> {
    rust_ecl::compute_impaired_ecl(&exposure.inner, &recovery.inner)
        .map(|inner| PyImpairedEclResult { inner })
        .map_err(core_to_py)
}

#[pyclass(
    name = "ImpairedEclScenario",
    module = "finstack_quant.statements_analytics",
    frozen,
    from_py_object
)]
#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._ecl.impaired", "ImpairedEclScenario")]
#[derive(Clone)]
pub(super) struct PyImpairedEclScenario {
    inner: rust_ecl::ImpairedEclScenario,
}

crate::bindings::macros::serde_repr!(PyImpairedEclScenario, "ImpairedEclScenario");

#[pymethods]
impl PyImpairedEclScenario {
    #[getter]
    #[doc = pydoc!("finstack_quant.statements_analytics._ecl.impaired", "ImpairedEclScenario.weight")]
    fn weight<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        decimal_to_py(py, self.inner.weight.0)
    }

    #[new]
    #[pyo3(signature = (*, id, weight, recovery=None))]
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._ecl.impaired", "ImpairedEclScenario.__init__")]
    fn new(
        id: String,
        weight: &Bound<'_, PyAny>,
        recovery: Option<&PyRecoveryEvidence>,
    ) -> PyResult<Self> {
        let weight = crate::bindings::core::money::extract_exact_decimal(
            weight,
            "weight must be a decimal probability",
        )?;
        Ok(Self {
            inner: rust_ecl::ImpairedEclScenario {
                id,
                weight: finstack_quant_core::wire::DecimalWire(weight),
                recovery: recovery.map(|source| source.inner.clone()),
            },
        })
    }
}

py_getters!(PyImpairedEclScenario |this| {
    #[doc = pydoc!("finstack_quant.statements_analytics._ecl.impaired", "ImpairedEclScenario.id")]
    id -> &str = &this.inner.id;
    #[doc = pydoc!("finstack_quant.statements_analytics._ecl.impaired", "ImpairedEclScenario.recovery")]
    recovery -> Option<PyRecoveryEvidence> = this.inner.recovery.clone().map(|inner| PyRecoveryEvidence { inner });
});

wire_methods!(
    PyImpairedEclScenario,
    rust_ecl::ImpairedEclScenario,
    "ImpairedEclScenario",
    module = "finstack_quant.statements_analytics._ecl.impaired"
);

#[pyclass(
    name = "WeightedImpairedEclResult",
    module = "finstack_quant.statements_analytics",
    frozen,
    from_py_object
)]
#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._ecl.impaired", "WeightedImpairedEclResult")]
#[derive(Clone)]
pub(super) struct PyWeightedImpairedEclResult {
    inner: rust_ecl::WeightedImpairedEclResult,
}

crate::bindings::macros::serde_repr!(PyWeightedImpairedEclResult, "WeightedImpairedEclResult");

#[pymethods]
impl PyWeightedImpairedEclResult {
    #[getter]
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._ecl.impaired", "WeightedImpairedEclResult.outcomes")]
    fn outcomes<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        serde_to_py(py, &self.inner.outcomes)
    }
}

py_getters!(PyWeightedImpairedEclResult |this| {
    #[doc = pydoc!("finstack_quant.statements_analytics._ecl.impaired", "WeightedImpairedEclResult.exposure")]
    exposure -> PyImpairedExposure = PyImpairedExposure { inner: this.inner.exposure.clone() };
    #[doc = pydoc!("finstack_quant.statements_analytics._ecl.impaired", "WeightedImpairedEclResult.allowance")]
    allowance -> Option<PyMoney> = this.inner.allowance.map(PyMoney::from_inner);
});

wire_methods!(
    PyWeightedImpairedEclResult,
    rust_ecl::WeightedImpairedEclResult,
    "WeightedImpairedEclResult",
    module = "finstack_quant.statements_analytics._ecl.impaired"
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._ecl.impaired", "compute_impaired_ecl_weighted")]
#[pyfunction]
pub(super) fn compute_impaired_ecl_weighted(
    exposure: &PyImpairedExposure,
    scenarios: Vec<PyImpairedEclScenario>,
) -> PyResult<PyWeightedImpairedEclResult> {
    let scenarios = scenarios
        .into_iter()
        .map(|scenario| scenario.inner)
        .collect::<Vec<_>>();
    rust_ecl::compute_impaired_ecl_weighted(&exposure.inner, &scenarios)
        .map(|inner| PyWeightedImpairedEclResult { inner })
        .map_err(core_to_py)
}
