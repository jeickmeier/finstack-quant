//! Python bindings for factor-model what-if and factor-stress results
//! (Rust `factor_model::whatif`): `WhatIfResult`, `FactorContributionDelta`,
//! `StressResult` and `StressPnl`.

use crate::bindings::core::table::PyArrowTable;
use crate::bindings::macros::tabular_methods;
use crate::bindings::models::factor::risk::PyRiskDecomposition;
use crate::bindings::module_utils::py_to_serde;
use crate::errors::core_to_py;
use finstack_quant_portfolio::factor_model as fm;
use finstack_quant_portfolio::factor_model::FactorContributionDelta;
use finstack_quant_portfolio::factor_model::StressPnl;
use finstack_quant_portfolio::factor_model::StressResult;
use finstack_quant_portfolio::factor_model::WhatIfResult;
use pyo3::prelude::*;

/// Deserialize what-if position changes straight into the canonical Rust
/// `PositionChange` wire shape (`{"kind": "remove" | "resize", ...}`).
pub(super) fn parse_position_changes(
    py: Python<'_>,
    changes: &Bound<'_, PyAny>,
) -> PyResult<Vec<fm::PositionChange>> {
    py_to_serde(py, changes, "position changes")
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._factor_model.whatif", "FactorContributionDelta")]
#[pyclass(
    name = "FactorContributionDelta",
    module = "finstack_quant.portfolio",
    frozen,
    from_py_object
)]
#[derive(Clone)]
pub(super) struct PyFactorContributionDelta {
    pub(crate) inner: FactorContributionDelta,
}

impl PyFactorContributionDelta {
    fn from_inner(inner: FactorContributionDelta) -> Self {
        Self { inner }
    }
}

#[pymethods]
impl PyFactorContributionDelta {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._factor_model.whatif", "FactorContributionDelta.factor_id")]
    #[getter]
    fn factor_id(&self) -> String {
        self.inner.factor_id.as_str().to_owned()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._factor_model.whatif", "FactorContributionDelta.absolute_change")]
    #[getter]
    fn absolute_change(&self) -> f64 {
        self.inner.absolute_change
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._factor_model.whatif", "FactorContributionDelta.relative_change")]
    #[getter]
    fn relative_change(&self) -> f64 {
        self.inner.relative_change
    }

    fn __repr__(&self) -> String {
        format!(
            "FactorContributionDelta(factor_id={:?}, absolute_change={}, relative_change={})",
            self.inner.factor_id.as_str(),
            self.inner.absolute_change,
            self.inner.relative_change,
        )
    }
}
crate::bindings::macros::wire_methods!(
    PyFactorContributionDelta,
    FactorContributionDelta,
    "FactorContributionDelta",
    module = "finstack_quant.portfolio._factor_model.whatif"
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._factor_model.whatif", "WhatIfResult")]
#[pyclass(
    name = "WhatIfResult",
    module = "finstack_quant.portfolio",
    frozen,
    from_py_object
)]
#[derive(Clone)]
pub(super) struct PyWhatIfResult {
    pub(crate) inner: WhatIfResult,
}

impl PyWhatIfResult {
    pub(super) fn from_inner(inner: WhatIfResult) -> Self {
        Self { inner }
    }
}

#[pymethods]
impl PyWhatIfResult {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._factor_model.whatif", "WhatIfResult.before")]
    #[getter]
    fn before(&self) -> PyRiskDecomposition {
        PyRiskDecomposition::from_inner(self.inner.before.clone())
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._factor_model.whatif", "WhatIfResult.after")]
    #[getter]
    fn after(&self) -> PyRiskDecomposition {
        PyRiskDecomposition::from_inner(self.inner.after.clone())
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._factor_model.whatif", "WhatIfResult.delta")]
    #[getter]
    fn delta(&self) -> Vec<PyFactorContributionDelta> {
        self.inner
            .delta
            .iter()
            .cloned()
            .map(PyFactorContributionDelta::from_inner)
            .collect()
    }

    fn __repr__(&self) -> String {
        format!(
            "WhatIfResult(before_total={}, after_total={}, delta_entries={})",
            self.inner.before.total_risk,
            self.inner.after.total_risk,
            self.inner.delta.len(),
        )
    }
}
crate::bindings::macros::wire_methods!(
    PyWhatIfResult,
    WhatIfResult,
    "WhatIfResult",
    module = "finstack_quant.portfolio._factor_model.whatif"
);

impl PyWhatIfResult {
    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        PyArrowTable::from_envelope(&self.inner.to_table().map_err(core_to_py)?)
    }
}

tabular_methods!(
    PyWhatIfResult,
    "WhatIfResult",
    module = "finstack_quant.portfolio._factor_model.whatif"
);

fn stress_pnl_rows(result: &StressPnl) -> impl Iterator<Item = (String, f64)> + '_ {
    result
        .position_pnl
        .iter()
        .map(|(id, pnl)| (id.as_str().to_owned(), *pnl))
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._factor_model.whatif", "StressResult")]
#[pyclass(
    name = "StressResult",
    module = "finstack_quant.portfolio",
    frozen,
    from_py_object
)]
#[derive(Clone)]
pub(super) struct PyStressResult {
    pub(crate) inner: StressResult,
}

impl PyStressResult {
    pub(super) fn from_inner(inner: StressResult) -> Self {
        Self { inner }
    }
}

#[pymethods]
impl PyStressResult {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._factor_model.whatif", "StressResult.total_pnl")]
    #[getter]
    fn total_pnl(&self) -> f64 {
        self.inner.pnl.total_pnl
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._factor_model.whatif", "StressResult.position_pnl")]
    #[getter]
    fn position_pnl(&self) -> Vec<(String, f64)> {
        stress_pnl_rows(&self.inner.pnl).collect()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._factor_model.whatif", "StressResult.stressed_decomposition")]
    #[getter]
    fn stressed_decomposition(&self) -> PyRiskDecomposition {
        PyRiskDecomposition::from_inner(self.inner.stressed_decomposition.clone())
    }

    fn __repr__(&self) -> String {
        format!(
            "StressResult(total_pnl={}, positions={}, stressed_total_risk={})",
            self.inner.pnl.total_pnl,
            self.inner.pnl.position_pnl.len(),
            self.inner.stressed_decomposition.total_risk,
        )
    }
}
crate::bindings::macros::wire_methods!(
    PyStressResult,
    StressResult,
    "StressResult",
    module = "finstack_quant.portfolio._factor_model.whatif"
);

impl PyStressResult {
    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        PyArrowTable::from_envelope(&self.inner.pnl.to_table().map_err(core_to_py)?)
    }
}

tabular_methods!(
    PyStressResult,
    "StressResult",
    module = "finstack_quant.portfolio._factor_model.whatif"
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._factor_model.whatif", "StressPnl")]
#[pyclass(
    name = "StressPnl",
    module = "finstack_quant.portfolio",
    frozen,
    from_py_object
)]
#[derive(Clone)]
pub(super) struct PyStressPnl {
    pub(crate) inner: StressPnl,
}

impl PyStressPnl {
    pub(super) fn from_inner(inner: StressPnl) -> Self {
        Self { inner }
    }
}

#[pymethods]
impl PyStressPnl {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._factor_model.whatif", "StressPnl.total_pnl")]
    #[getter]
    fn total_pnl(&self) -> f64 {
        self.inner.total_pnl
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._factor_model.whatif", "StressPnl.position_pnl")]
    #[getter]
    fn position_pnl(&self) -> Vec<(String, f64)> {
        stress_pnl_rows(&self.inner).collect()
    }

    fn __repr__(&self) -> String {
        format!(
            "StressPnl(total_pnl={}, positions={})",
            self.inner.total_pnl,
            self.inner.position_pnl.len(),
        )
    }
}
crate::bindings::macros::wire_methods!(
    PyStressPnl,
    StressPnl,
    "StressPnl",
    module = "finstack_quant.portfolio._factor_model.whatif"
);

impl PyStressPnl {
    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        PyArrowTable::from_envelope(&self.inner.to_table().map_err(core_to_py)?)
    }
}

tabular_methods!(
    PyStressPnl,
    "StressPnl",
    module = "finstack_quant.portfolio._factor_model.whatif"
);
