//! Stage 3 credit-impaired ECL exposure, evidence, scenario, and calculation bindings.

use crate::bindings::core::dates::daycount::PyDayCount;
use crate::bindings::core::money::{PyMoney, decimal_to_py};
use crate::bindings::core::table::PyArrowTable;
use crate::bindings::date_utils::date_to_py;
use crate::bindings::macros::{
    py_getters, py_py_getters, serde_getters, serde_repr, tabular_methods, wire_methods,
};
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

serde_repr!(PyImpairedExposure, "ImpairedExposure");

#[pymethods]
impl PyImpairedExposure {
    #[new]
    #[pyo3(signature = (**fields), text_signature = "(*, exposure_id, carrying_amount_source, carrying_amount, reporting_date, effective_interest_rate, recovery_day_count)")]
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._ecl.impaired", "ImpairedExposure.__init__")]
    fn new(py: Python<'_>, fields: Option<&Bound<'_, PyDict>>) -> PyResult<Self> {
        Ok(Self {
            inner: crate::bindings::json_bridge::fields_from_py(py, fields, "ImpairedExposure")?,
        })
    }
}

py_getters!(PyImpairedExposure("ImpairedExposure", module = "finstack_quant.statements_analytics._ecl.impaired") |s| {
    exposure_id -> &str = &s.inner.exposure_id;
    carrying_amount_source -> &str = &s.inner.carrying_amount_source;
    carrying_amount -> PyMoney = PyMoney::from_inner(s.inner.carrying_amount);
    recovery_day_count -> PyDayCount = PyDayCount::from_inner(s.inner.recovery_day_count);
});

py_py_getters!(PyImpairedExposure("ImpairedExposure", module = "finstack_quant.statements_analytics._ecl.impaired") |s, py, 'py| {
    reporting_date -> PyResult<Bound<'py, PyAny>> = date_to_py(py, s.inner.reporting_date);
    effective_interest_rate -> PyResult<Bound<'py, PyAny>> = decimal_to_py(py, s.inner.effective_interest_rate.0);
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

serde_repr!(PyRecoveryEvidence, "RecoveryEvidence");

#[pymethods]
impl PyRecoveryEvidence {
    #[new]
    #[pyo3(signature = (**fields), text_signature = "(*, source_id, amount, date)")]
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._ecl.impaired", "RecoveryEvidence.__init__")]
    fn new(py: Python<'_>, fields: Option<&Bound<'_, PyDict>>) -> PyResult<Self> {
        Ok(Self {
            inner: crate::bindings::json_bridge::fields_from_py(py, fields, "RecoveryEvidence")?,
        })
    }
}

py_getters!(PyRecoveryEvidence("RecoveryEvidence", module = "finstack_quant.statements_analytics._ecl.impaired") |s| {
    source_id -> &str = &s.inner.source_id;
    amount -> PyMoney = PyMoney::from_inner(s.inner.amount);
});

py_py_getters!(PyRecoveryEvidence("RecoveryEvidence", module = "finstack_quant.statements_analytics._ecl.impaired") |s, py, 'py| {
    date -> PyResult<Bound<'py, PyAny>> = date_to_py(py, s.inner.date);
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

serde_repr!(PyImpairedEclResult, "ImpairedEclResult");

py_getters!(PyImpairedEclResult("ImpairedEclResult", module = "finstack_quant.statements_analytics._ecl.impaired") |s| {
    exposure -> PyImpairedExposure = PyImpairedExposure { inner: s.inner.exposure.clone() };
    recovery -> PyRecoveryEvidence = PyRecoveryEvidence { inner: s.inner.recovery.clone() };
    present_value_recovery -> PyMoney = PyMoney::from_inner(s.inner.present_value_recovery);
    signed_shortfall -> PyMoney = PyMoney::from_inner(s.inner.signed_shortfall);
    allowance -> PyMoney = PyMoney::from_inner(s.inner.allowance);
    time_to_recovery_years -> f64 = s.inner.time_to_recovery_years;
    discount_factor -> f64 = s.inner.discount_factor;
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
    py: Python<'_>,
    exposure: &PyImpairedExposure,
    recovery: &PyRecoveryEvidence,
) -> PyResult<PyImpairedEclResult> {
    py.detach(|| rust_ecl::compute_impaired_ecl(&exposure.inner, &recovery.inner))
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

serde_repr!(PyImpairedEclScenario, "ImpairedEclScenario");

#[pymethods]
impl PyImpairedEclScenario {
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

py_getters!(PyImpairedEclScenario("ImpairedEclScenario", module = "finstack_quant.statements_analytics._ecl.impaired") |s| {
    id -> &str = &s.inner.id;
    recovery -> Option<PyRecoveryEvidence> = s.inner.recovery.clone().map(|inner| PyRecoveryEvidence { inner });
});

py_py_getters!(PyImpairedEclScenario("ImpairedEclScenario", module = "finstack_quant.statements_analytics._ecl.impaired") |s, py, 'py| {
    weight -> PyResult<Bound<'py, PyAny>> = decimal_to_py(py, s.inner.weight.0);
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

serde_repr!(PyWeightedImpairedEclResult, "WeightedImpairedEclResult");

py_getters!(PyWeightedImpairedEclResult("WeightedImpairedEclResult", module = "finstack_quant.statements_analytics._ecl.impaired") |s| {
    exposure -> PyImpairedExposure = PyImpairedExposure { inner: s.inner.exposure.clone() };
    allowance -> Option<PyMoney> = s.inner.allowance.map(PyMoney::from_inner);
});

serde_getters!(
    PyWeightedImpairedEclResult(
        "WeightedImpairedEclResult",
        module = "finstack_quant.statements_analytics._ecl.impaired"
    ) | s
        | {
            outcomes = &s.inner.outcomes;
        }
);

wire_methods!(
    PyWeightedImpairedEclResult,
    rust_ecl::WeightedImpairedEclResult,
    "WeightedImpairedEclResult",
    module = "finstack_quant.statements_analytics._ecl.impaired"
);

impl PyWeightedImpairedEclResult {
    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        let table = self.inner.to_table().map_err(core_to_py)?;
        PyArrowTable::from_envelope(&table)
    }
}

tabular_methods!(
    PyWeightedImpairedEclResult,
    "WeightedImpairedEclResult",
    module = "finstack_quant.statements_analytics._ecl.impaired"
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._ecl.impaired", "compute_impaired_ecl_weighted")]
#[pyfunction]
pub(super) fn compute_impaired_ecl_weighted(
    py: Python<'_>,
    exposure: &PyImpairedExposure,
    scenarios: Vec<PyImpairedEclScenario>,
) -> PyResult<PyWeightedImpairedEclResult> {
    let scenarios = scenarios
        .into_iter()
        .map(|scenario| scenario.inner)
        .collect::<Vec<_>>();
    py.detach(|| rust_ecl::compute_impaired_ecl_weighted(&exposure.inner, &scenarios))
        .map(|inner| PyWeightedImpairedEclResult { inner })
        .map_err(core_to_py)
}
